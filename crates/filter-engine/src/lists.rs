use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{DateTime, Utc};
use contracts::{ContractError, FilterEngine, FilterListEntry, ListUpdateReport};
use reqwest::header::{ETAG, IF_NONE_MATCH};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tracing::{debug, info, warn};

static TMP_COUNTER: AtomicU64 = AtomicU64::new(1);

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedListMeta {
    pub etag: Option<String>,
    pub last_updated: Option<DateTime<Utc>>,
    pub rule_count: usize,
    pub url: String,
}

/// Sanitizes a filter list ID into a safe filename stem (no path traversal).
pub fn sanitize_list_id(id: &str) -> String {
    let cleaned: String = id
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "list".to_string()
    } else {
        cleaned
    }
}

/// Disk cache for downloaded filter lists stored atomically under `<data_dir>/lists/`.
#[derive(Debug, Clone)]
pub struct ListStore {
    cache_dir: PathBuf,
}

impl ListStore {
    pub fn in_data_dir(data_dir: &Path) -> Self {
        Self {
            cache_dir: data_dir.join("lists"),
        }
    }

    pub fn cache_dir(&self) -> &Path {
        &self.cache_dir
    }

    pub fn list_path(&self, id: &str) -> PathBuf {
        self.cache_dir.join(format!("{}.txt", sanitize_list_id(id)))
    }

    pub fn meta_path(&self, id: &str) -> PathBuf {
        self.cache_dir
            .join(format!("{}.meta.json", sanitize_list_id(id)))
    }

    pub fn has_cached_list(&self, id: &str) -> bool {
        self.list_path(id).is_file()
    }

    pub fn load_list(&self, id: &str) -> Option<String> {
        let path = self.list_path(id);
        match fs::read_to_string(&path) {
            Ok(content) => Some(content),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => {
                warn!(path = %path.display(), error = %err, "Failed to read cached filter list");
                None
            }
        }
    }

    pub fn load_meta(&self, id: &str) -> Option<CachedListMeta> {
        let path = self.meta_path(id);
        let raw = fs::read_to_string(&path).ok()?;
        serde_json::from_str(&raw).ok()
    }

    pub fn save_list_atomic(
        &self,
        id: &str,
        content: &str,
        meta: &CachedListMeta,
    ) -> Result<(), ContractError> {
        fs::create_dir_all(&self.cache_dir)?;
        write_atomic(&self.list_path(id), content.as_bytes())?;
        let meta_json = serde_json::to_vec_pretty(meta)
            .map_err(|e| ContractError::FilterError(format!("Metadata serialization error: {e}")))?;
        write_atomic(&self.meta_path(id), &meta_json)?;
        Ok(())
    }

    pub fn save_meta_atomic(&self, id: &str, meta: &CachedListMeta) -> Result<(), ContractError> {
        fs::create_dir_all(&self.cache_dir)?;
        let meta_json = serde_json::to_vec_pretty(meta)
            .map_err(|e| ContractError::FilterError(format!("Metadata serialization error: {e}")))?;
        write_atomic(&self.meta_path(id), &meta_json)?;
        Ok(())
    }
}

fn write_atomic(target: &Path, bytes: &[u8]) -> Result<(), ContractError> {
    let parent = target.parent().ok_or_else(|| {
        ContractError::FilterError(format!("Invalid target path without parent: {}", target.display()))
    })?;
    fs::create_dir_all(parent)?;

    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let file_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("list");
    let tmp_path = parent.join(format!("{file_name}.tmp.{pid}.{seq}"));

    let write_res = (|| -> std::io::Result<()> {
        let mut file = fs::File::create(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(ContractError::Io(err));
    }

    if let Err(err) = fs::rename(&tmp_path, target) {
        let _ = fs::remove_file(&tmp_path);
        return Err(ContractError::Io(err));
    }

    Ok(())
}

#[derive(Debug)]
pub enum FetchOutcome {
    Updated { content: String, etag: Option<String> },
    NotModified,
    Failed(String),
}

/// Asynchronous HTTP filter list downloader with ETag / `If-None-Match` support.
#[derive(Clone)]
pub struct ListUpdater {
    client: reqwest::Client,
}

impl ListUpdater {
    pub fn new() -> Result<Self, ContractError> {
        let client = reqwest::Client::builder()
            .no_proxy()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .user_agent(concat!("NetShieldWin/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| {
                ContractError::FilterError(format!("Failed to initialize HTTP list client: {e}"))
            })?;
        Ok(Self { client })
    }

    pub async fn fetch_list(
        &self,
        entry: &FilterListEntry,
        etag_if_cached: Option<&str>,
    ) -> FetchOutcome {
        let url = entry.url.trim();
        if url.is_empty() {
            return FetchOutcome::Failed("Empty filter list URL".to_string());
        }

        let mut req = self.client.get(url);
        if let Some(etag) = etag_if_cached.filter(|s| !s.trim().is_empty()) {
            req = req.header(IF_NONE_MATCH, etag.trim());
        }

        let resp = match req.send().await {
            Ok(r) => r,
            Err(err) => {
                debug!(list_id = %entry.id, url, error = %err, "Filter list download failed");
                return FetchOutcome::Failed(format!("Download failed: {err}"));
            }
        };

        let status = resp.status();
        if status == StatusCode::NOT_MODIFIED {
            return FetchOutcome::NotModified;
        }
        if !status.is_success() {
            return FetchOutcome::Failed(format!("HTTP error {}", status.as_u16()));
        }

        let response_etag = resp
            .headers()
            .get(ETAG)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        match resp.text().await {
            Ok(content) => FetchOutcome::Updated {
                content,
                etag: response_etag,
            },
            Err(err) => FetchOutcome::Failed(format!("Failed to read response body: {err}")),
        }
    }
}

pub type ListUpdateCallback = Arc<dyn Fn(&[FilterListEntry], &ListUpdateReport) + Send + Sync>;

/// Optional, cleanly cancellable background task for periodic filter list updates.
///
/// Not started automatically by `build_filter_engine` so offline runs and unit tests
/// never trigger unsolicited network traffic.
pub struct PeriodicListUpdater {
    shutdown_tx: watch::Sender<bool>,
    handle: Option<JoinHandle<()>>,
}

impl PeriodicListUpdater {
    pub fn spawn(
        engine: Arc<dyn FilterEngine>,
        lists: Arc<Mutex<Vec<FilterListEntry>>>,
        interval: Duration,
        on_updated: Option<ListUpdateCallback>,
    ) -> Self {
        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
        let safe_interval = interval.max(Duration::from_secs(60));

        let handle = tokio::spawn(async move {
            let mut ticker = tokio::time::interval(safe_interval);
            // Skip immediate tick at t=0; first periodic refresh runs after `interval`.
            ticker.tick().await;

            loop {
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            break;
                        }
                    }
                    _ = ticker.tick() => {
                        let mut snapshot = match lists.lock() {
                            Ok(guard) => guard.clone(),
                            Err(_) => break,
                        };
                        match engine.update_lists_now(&mut snapshot).await {
                            Ok(report) => {
                                info!(
                                    total_active_rules = report.total_active_rules,
                                    lists = report.items.len(),
                                    "Periodic filter list update completed"
                                );
                                if let Ok(mut guard) = lists.lock() {
                                    *guard = snapshot.clone();
                                }
                                if let Some(ref cb) = on_updated {
                                    cb(&snapshot, &report);
                                }
                            }
                            Err(err) => {
                                warn!(error = %err, "Periodic filter list update failed");
                            }
                        }
                    }
                }
            }
        });

        Self {
            shutdown_tx,
            handle: Some(handle),
        }
    }

    pub async fn stop(mut self) {
        let _ = self.shutdown_tx.send(true);
        if let Some(handle) = self.handle.take() {
            let _ = handle.await;
        }
    }
}

impl Drop for PeriodicListUpdater {
    fn drop(&mut self) {
        let _ = self.shutdown_tx.send(true);
        if let Some(handle) = self.handle.take() {
            handle.abort();
        }
    }
}
