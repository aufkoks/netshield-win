pub mod config_store;
pub mod ipc_server;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use chrono::Utc;
use contracts::{
    AppConfig, AppController, AppSettings, AppStatus, BypassCategory, BypassEntry, CaStatus,
    ContractError, ControlCommand, ControlPayload, DomainStats, FilterEngine, FilterListEntry,
    FilterListFormat, ListUpdateReport, LoopbackAddr, ProtectionMode, SystemProxyManager,
    TlsStack, TrafficEvent, UserRule, UserRuleKind,
};
use filter_engine::lists::FetchOutcome;
use filter_engine::rules::normalize_list_content;
use filter_engine::{CachedListMeta, ListStore, ListUpdater};
use proxy_core::{normalize_domain, ProxyHandle, ProxyServer, Telemetry};
use tokio::sync::{broadcast, watch, Mutex as AsyncMutex};
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;
use tracing::{info, warn};
use uuid::Uuid;
use win_sysproxy::{recover_stale_backup, ProxyBackupStore, ProxyGuard, WinInetProxyManager};

pub use config_store::{ConfigStore, CONFIG_FILE_NAME};
pub use ipc_server::{start_ipc_server, IpcServerHandle};

pub struct RuntimeOptions {
    pub data_dir: PathBuf,
    pub bind_addr: LoopbackAddr,
    pub manage_system_proxy: bool,
    pub enable_ipc_server: bool,
    pub control_pipe_name: Option<String>,
    pub register_global_cleanup: bool,
}

struct RunningState {
    proxy_handle: ProxyHandle,
    proxy_guard: Option<ProxyGuard>,
    bound_addr: LoopbackAddr,
}

struct AutoListUpdaterHandle {
    shutdown_tx: watch::Sender<bool>,
    task: JoinHandle<()>,
}

impl AutoListUpdaterHandle {
    async fn shutdown(self) {
        let _ = self.shutdown_tx.send(true);
        let _ = self.task.await;
    }
}

const AUTO_UPDATE_INITIAL_DELAY: Duration = Duration::from_secs(2);
const AUTO_UPDATE_CHECK_INTERVAL: Duration = Duration::from_secs(15 * 60);

pub struct RuntimeController {
    options: RuntimeOptions,
    config_store: ConfigStore,
    backup_store: ProxyBackupStore,
    proxy_manager: Arc<dyn SystemProxyManager>,
    config: Mutex<AppConfig>,
    filter_engine: Arc<dyn FilterEngine>,
    tls_stack: TlsStack,
    telemetry: Arc<Telemetry>,
    paused: Arc<AtomicBool>,
    mode: Mutex<ProtectionMode>,
    recovered_stale_proxy: bool,
    running: AsyncMutex<Option<RunningState>>,
    pause_timer: Mutex<Option<JoinHandle<()>>>,
    ipc_handle: AsyncMutex<Option<IpcServerHandle>>,
    list_update_lock: AsyncMutex<()>,
    list_updater_handle: AsyncMutex<Option<AutoListUpdaterHandle>>,
}

impl RuntimeController {
    /// Erstellt den Controller für den Produktivbetrieb (mit `WinInetProxyManager`).
    pub fn new(options: RuntimeOptions) -> Result<Arc<Self>, ContractError> {
        Self::with_proxy_manager(options, Arc::new(WinInetProxyManager::new()))
    }

    /// Erstellt den Controller mit injizierbarem `SystemProxyManager` (für seiteneffektfreie Tests).
    pub fn with_proxy_manager(
        options: RuntimeOptions,
        proxy_manager: Arc<dyn SystemProxyManager>,
    ) -> Result<Arc<Self>, ContractError> {
        std::fs::create_dir_all(&options.data_dir)?;
        let config_store = ConfigStore::in_dir(&options.data_dir);
        let backup_store = ProxyBackupStore::in_dir(&options.data_dir);

        // Crash-Recovery: verwaistes Backup vom vorherigen Absturz sofort bereinigen.
        let recovered_stale_proxy = recover_stale_backup(proxy_manager.as_ref(), &backup_store)?;
        if recovered_stale_proxy {
            info!("Verwaiste Systemproxy-Einstellung nach früherem Absturz wiederhergestellt");
        }

        let mut config = config_store.load_or_default()?;
        if let Some(ref pipe) = options.control_pipe_name {
            config.settings.control_pipe_name = pipe.clone();
        }
        config.settings.manage_system_proxy = options.manage_system_proxy;

        let filter_engine = filter_engine::build_filter_engine(&config, &options.data_dir)?;
        let tls_stack = tls_ca::build_tls_stack(&config, &options.data_dir)?;

        Ok(Arc::new(Self {
            options,
            config_store,
            backup_store,
            proxy_manager,
            config: Mutex::new(config),
            filter_engine,
            tls_stack,
            telemetry: Arc::new(Telemetry::new()),
            paused: Arc::new(AtomicBool::new(false)),
            mode: Mutex::new(ProtectionMode::Stopped),
            recovered_stale_proxy,
            running: AsyncMutex::new(None),
            pause_timer: Mutex::new(None),
            ipc_handle: AsyncMutex::new(None),
            list_update_lock: AsyncMutex::new(()),
            list_updater_handle: AsyncMutex::new(None),
        }))
    }

    /// Startet den automatischen Listen-Check beim Start (~2 s Verzögerung) sowie die
    /// periodische Hintergrund-Aktualisierung (Ticker alle 15 Min prüft dynamisch
    /// `settings.list_update_interval_hours`).
    ///
    /// Wird **nicht** automatisch in `with_proxy_manager` gestartet, damit Offline-Tests
    /// keine unerwarteten Internet-Requests auslösen.
    pub async fn start_auto_list_updater(
        self: &Arc<Self>,
        on_updated: Option<Arc<dyn Fn(ListUpdateReport) + Send + Sync>>,
    ) -> Result<(), ContractError> {
        self.start_auto_list_updater_with_timing(
            AUTO_UPDATE_INITIAL_DELAY,
            AUTO_UPDATE_CHECK_INTERVAL,
            on_updated,
        )
        .await
    }

    /// Wie `start_auto_list_updater`, jedoch mit konfigurierbarer Startverzögerung und
    /// Check-Intervall (nützlich für lokale Mock-HTTP-Tests).
    pub async fn start_auto_list_updater_with_timing(
        self: &Arc<Self>,
        initial_delay: Duration,
        check_interval: Duration,
        on_updated: Option<Arc<dyn Fn(ListUpdateReport) + Send + Sync>>,
    ) -> Result<(), ContractError> {
        let mut slot = self.list_updater_handle.lock().await;
        if slot.is_some() {
            return Ok(());
        }

        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
        let ctrl = Arc::clone(self);
        let safe_check_interval = check_interval.max(Duration::from_millis(50));

        let task = tokio::spawn(async move {
            // Kurze Startverzögerung (damit GUI sofort erscheint), sauber abbrechbar.
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        return;
                    }
                }
                _ = tokio::time::sleep(initial_delay) => {}
            }

            if *shutdown_rx.borrow() {
                return;
            }

            // Initialer ETag-basierter Listen-Check beim Start.
            run_auto_list_update_once(&ctrl, on_updated.as_deref()).await;
            let mut last_check = Instant::now();

            let start_at = tokio::time::Instant::now() + safe_check_interval;
            let mut ticker = tokio::time::interval_at(start_at, safe_check_interval);
            ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);

            loop {
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            break;
                        }
                    }
                    _ = ticker.tick() => {
                        let hours = {
                            ctrl.config
                                .lock()
                                .unwrap()
                                .settings
                                .list_update_interval_hours
                                .max(1)
                        };
                        let required = Duration::from_secs(u64::from(hours) * 3600);
                        if last_check.elapsed() >= required {
                            run_auto_list_update_once(&ctrl, on_updated.as_deref()).await;
                            last_check = Instant::now();
                        }
                    }
                }
            }
        });

        *slot = Some(AutoListUpdaterHandle { shutdown_tx, task });
        Ok(())
    }

    /// Startet optional den Named-Pipe-Control-Server für Chrome Native Messaging.
    pub async fn start_ipc(self: &Arc<Self>) -> Result<(), ContractError> {
        if !self.options.enable_ipc_server {
            return Ok(());
        }
        let mut slot = self.ipc_handle.lock().await;
        if slot.is_some() {
            return Ok(());
        }
        let pipe_name = self.config.lock().unwrap().settings.control_pipe_name.clone();
        let ctrl: Arc<dyn AppController> = Arc::clone(self) as Arc<dyn AppController>;
        let handle = start_ipc_server(pipe_name, ctrl)?;
        *slot = Some(handle);
        Ok(())
    }

    pub fn bound_addr(&self) -> Option<LoopbackAddr> {
        self.running
            .try_lock()
            .ok()
            .and_then(|g| g.as_ref().map(|r| r.bound_addr))
    }

    pub fn proxy_manager(&self) -> &Arc<dyn SystemProxyManager> {
        &self.proxy_manager
    }

    fn cancel_pause_timer(&self) {
        if let Some(handle) = self.pause_timer.lock().unwrap().take() {
            handle.abort();
        }
    }

    fn save_config(&self, cfg: &AppConfig) -> Result<(), ContractError> {
        self.config_store.save(cfg)
    }

    fn upsert_domain_rule(
        &self,
        domain: &str,
        kind: UserRuleKind,
        note: Option<String>,
    ) -> Result<(), ContractError> {
        let norm = normalize_domain(domain);
        if norm.is_empty() {
            return Err(ContractError::ConfigError("Leere Domain".to_string()));
        }
        let rules = {
            let mut cfg = self.config.lock().unwrap();
            cfg.user_rules.retain(|r| {
                let same_domain = normalize_domain(&r.value) == norm;
                let conflict = matches!(
                    (kind, r.kind),
                    (UserRuleKind::AllowDomain, UserRuleKind::AllowDomain | UserRuleKind::BlockDomain)
                        | (UserRuleKind::BlockDomain, UserRuleKind::AllowDomain | UserRuleKind::BlockDomain)
                        | (UserRuleKind::DisableCosmeticDomain, UserRuleKind::DisableCosmeticDomain)
                );
                !(same_domain && conflict)
            });
            cfg.user_rules.push(UserRule {
                id: Uuid::new_v4().to_string(),
                kind,
                value: norm,
                enabled: true,
                note,
            });
            self.save_config(&cfg)?;
            cfg.user_rules.clone()
        };
        self.filter_engine.set_user_rules(rules)
    }
}

#[async_trait]
impl AppController for RuntimeController {
    async fn start_protection(&self) -> Result<AppStatus, ContractError> {
        let mut slot = self.running.lock().await;
        if slot.is_some() {
            drop(slot);
            return self.resume().await;
        }

        let proxy_handle = ProxyServer::start(
            self.options.bind_addr,
            Arc::clone(&self.filter_engine),
            self.tls_stack.clone(),
            Arc::clone(&self.paused),
            Arc::clone(&self.telemetry),
        )
        .await?;
        let bound_addr = proxy_handle.bound_addr;

        let (manage_sysproxy, proxy_override) = {
            let cfg = self.config.lock().unwrap();
            (cfg.settings.manage_system_proxy, cfg.settings.proxy_override.clone())
        };

        let proxy_guard = if manage_sysproxy {
            match ProxyGuard::activate(
                Arc::clone(&self.proxy_manager),
                self.backup_store.clone(),
                bound_addr,
                &proxy_override,
                self.options.register_global_cleanup,
            ) {
                Ok(guard) => Some(guard),
                Err(err) => {
                    proxy_handle.shutdown().await;
                    return Err(err);
                }
            }
        } else {
            None
        };

        self.paused.store(false, Ordering::SeqCst);
        *self.mode.lock().unwrap() = ProtectionMode::Running;
        *slot = Some(RunningState {
            proxy_handle,
            proxy_guard,
            bound_addr,
        });
        drop(slot);

        Ok(self.status())
    }

    async fn stop_protection(&self) -> Result<AppStatus, ContractError> {
        self.cancel_pause_timer();
        let state = self.running.lock().await.take();
        if let Some(state) = state {
            if let Some(guard) = state.proxy_guard {
                if let Err(err) = guard.restore_now() {
                    warn!(error = %err, "Fehler beim Zurücksetzen des Systemproxys");
                }
            }
            state.proxy_handle.shutdown().await;
        }
        self.paused.store(false, Ordering::SeqCst);
        *self.mode.lock().unwrap() = ProtectionMode::Stopped;
        Ok(self.status())
    }

    async fn pause_for(&self, duration: Duration) -> Result<AppStatus, ContractError> {
        self.cancel_pause_timer();
        let until = Utc::now()
            + chrono::Duration::from_std(duration).unwrap_or_else(|_| chrono::Duration::seconds(300));
        self.paused.store(true, Ordering::SeqCst);
        *self.mode.lock().unwrap() = ProtectionMode::Paused { until };

        let paused_flag = Arc::clone(&self.paused);
        let status_handle = self.status();
        // Hintergrund-Timer hebt Pause automatisch wieder auf.
        let handle = tokio::spawn(async move {
            tokio::time::sleep(duration).await;
            paused_flag.store(false, Ordering::SeqCst);
        });
        *self.pause_timer.lock().unwrap() = Some(handle);

        Ok(status_handle)
    }

    async fn resume(&self) -> Result<AppStatus, ContractError> {
        self.cancel_pause_timer();
        self.paused.store(false, Ordering::SeqCst);
        let is_running = self.running.lock().await.is_some();
        *self.mode.lock().unwrap() = if is_running {
            ProtectionMode::Running
        } else {
            ProtectionMode::Stopped
        };
        Ok(self.status())
    }

    fn status(&self) -> AppStatus {
        let mut mode = self.mode.lock().unwrap().clone();
        if let ProtectionMode::Paused { .. } = mode {
            if !self.paused.load(Ordering::SeqCst) {
                mode = ProtectionMode::Running;
            }
        }
        let (bind_addr, system_proxy_active) = match self.running.try_lock() {
            Ok(g) => match g.as_ref() {
                Some(r) => (Some(r.bound_addr), r.proxy_guard.is_some()),
                None => (None, false),
            },
            Err(_) => (None, false),
        };
        let cfg = self.config.lock().unwrap();
        AppStatus {
            mode,
            bind_addr,
            system_proxy_active,
            cosmetic_filtering_enabled: cfg.settings.cosmetic_filtering_enabled,
            https_inspection_enabled: cfg.settings.https_inspection_enabled,
            recovered_stale_proxy: self.recovered_stale_proxy,
            proxy_stats: self.telemetry.stats(),
            filter_stats: self.filter_engine.stats(),
            ca_status: self.tls_stack.cert_authority.status(),
        }
    }

    fn config(&self) -> AppConfig {
        self.config.lock().unwrap().clone()
    }

    fn subscribe_events(&self) -> broadcast::Receiver<TrafficEvent> {
        self.telemetry.subscribe()
    }

    fn recent_events(&self, limit: usize, domain_filter: Option<&str>) -> Vec<TrafficEvent> {
        self.telemetry.recent_events(limit, domain_filter)
    }

    fn domain_stats(&self, domain: &str) -> DomainStats {
        let norm = normalize_domain(domain);
        let (total, blocked, allowed, bypassed) = self.telemetry.domain_counts(&norm);
        let cfg = self.config.lock().unwrap();
        let is_whitelisted = cfg.user_rules.iter().any(|r| {
            r.enabled && r.kind == UserRuleKind::AllowDomain && normalize_domain(&r.value) == norm
        });
        let is_blocked_by_user = cfg.user_rules.iter().any(|r| {
            r.enabled && r.kind == UserRuleKind::BlockDomain && normalize_domain(&r.value) == norm
        });
        let cosmetic_disabled = cfg.user_rules.iter().any(|r| {
            r.enabled
                && r.kind == UserRuleKind::DisableCosmeticDomain
                && normalize_domain(&r.value) == norm
        });
        let is_bypassed = matches!(
            self.tls_stack.bypass_policy.decide(&norm, 443),
            contracts::TlsDecision::Passthrough { .. }
        );
        DomainStats {
            domain: norm,
            total_requests: total,
            blocked_requests: blocked,
            allowed_requests: allowed,
            bypassed_connections: bypassed,
            is_whitelisted,
            is_blocked_by_user,
            is_bypassed,
            cosmetic_disabled,
        }
    }

    async fn quick_allow_domain(&self, domain: &str) -> Result<(), ContractError> {
        self.upsert_domain_rule(
            domain,
            UserRuleKind::AllowDomain,
            Some("1-Klick-Whitelist".to_string()),
        )
    }

    async fn quick_block_domain(&self, domain: &str) -> Result<(), ContractError> {
        self.upsert_domain_rule(
            domain,
            UserRuleKind::BlockDomain,
            Some("1-Klick-Block".to_string()),
        )
    }

    async fn remove_domain_rules(&self, domain: &str) -> Result<(), ContractError> {
        let norm = normalize_domain(domain);
        let rules = {
            let mut cfg = self.config.lock().unwrap();
            cfg.user_rules.retain(|r| normalize_domain(&r.value) != norm);
            self.save_config(&cfg)?;
            cfg.user_rules.clone()
        };
        self.filter_engine.set_user_rules(rules)
    }

    async fn set_domain_cosmetic_disabled(
        &self,
        domain: &str,
        disabled: bool,
    ) -> Result<(), ContractError> {
        let norm = normalize_domain(domain);
        if norm.is_empty() {
            return Err(ContractError::ConfigError("Leere Domain".to_string()));
        }
        let rules = {
            let mut cfg = self.config.lock().unwrap();
            cfg.user_rules.retain(|r| {
                !(r.kind == UserRuleKind::DisableCosmeticDomain
                    && normalize_domain(&r.value) == norm)
            });
            if disabled {
                cfg.user_rules.push(UserRule {
                    id: Uuid::new_v4().to_string(),
                    kind: UserRuleKind::DisableCosmeticDomain,
                    value: norm,
                    enabled: true,
                    note: Some("Kosmetisches Filtern deaktiviert".to_string()),
                });
            }
            self.save_config(&cfg)?;
            cfg.user_rules.clone()
        };
        self.filter_engine.set_user_rules(rules)
    }

    async fn set_user_rules(&self, rules: Vec<UserRule>) -> Result<(), ContractError> {
        {
            let mut cfg = self.config.lock().unwrap();
            cfg.user_rules = rules.clone();
            self.save_config(&cfg)?;
        }
        self.filter_engine.set_user_rules(rules)
    }

    async fn add_bypass_domain(&self, domain: &str) -> Result<(), ContractError> {
        let norm = normalize_domain(domain);
        if norm.is_empty() {
            return Err(ContractError::ConfigError("Leere Bypass-Domain".to_string()));
        }
        let entries = {
            let mut cfg = self.config.lock().unwrap();
            if !cfg
                .bypass_entries
                .iter()
                .any(|e| normalize_domain(&e.pattern) == norm)
            {
                cfg.bypass_entries.push(BypassEntry {
                    pattern: norm,
                    category: BypassCategory::UserCustom,
                    enabled: true,
                    builtin: false,
                    note: Some("Manuell hinzugefügt".to_string()),
                });
            }
            self.save_config(&cfg)?;
            cfg.bypass_entries.clone()
        };
        self.tls_stack.bypass_policy.set_entries(entries);
        Ok(())
    }

    async fn remove_bypass_domain(&self, domain: &str) -> Result<(), ContractError> {
        let norm = normalize_domain(domain);
        let entries = {
            let mut cfg = self.config.lock().unwrap();
            cfg.bypass_entries
                .retain(|e| normalize_domain(&e.pattern) != norm);
            self.save_config(&cfg)?;
            cfg.bypass_entries.clone()
        };
        self.tls_stack.bypass_policy.set_entries(entries);
        Ok(())
    }

    fn list_bypass_entries(&self) -> Vec<BypassEntry> {
        self.tls_stack.bypass_policy.list_entries()
    }

    fn list_filter_lists(&self) -> Vec<FilterListEntry> {
        self.config.lock().unwrap().filter_lists.clone()
    }

    async fn toggle_filter_list(&self, id: &str, enabled: bool) -> Result<(), ContractError> {
        let (lists, toggled_entry) = {
            let mut cfg = self.config.lock().unwrap();
            let entry_copy = if let Some(entry) = cfg.filter_lists.iter_mut().find(|l| l.id == id) {
                entry.enabled = enabled;
                entry.clone()
            } else {
                return Err(ContractError::ConfigError(format!(
                    "Filterliste nicht gefunden: {id}"
                )));
            };
            self.save_config(&cfg)?;
            (cfg.filter_lists.clone(), entry_copy)
        };
        self.filter_engine.reload_lists(&lists).await?;

        // Wenn eine Liste frisch eingeschaltet wird und noch nie geladen wurde (oder Cache leer ist),
        // lade sie direkt nach, damit sie im Dashboard sofort Regeln liefert.
        // Fehler beim Auto-Fetch werden nur geloggt — `toggle_filter_list` schlägt offline nicht fehl.
        if enabled {
            let store = ListStore::in_data_dir(&self.options.data_dir);
            let cache_path = store.list_path(&toggled_entry.id);
            let cache_missing_or_empty = std::fs::metadata(&cache_path)
                .map(|m| m.len() == 0)
                .unwrap_or(true);
            let needs_fetch = toggled_entry.last_updated.is_none() || cache_missing_or_empty;

            if needs_fetch {
                if let Ok(_guard) = self.list_update_lock.try_lock() {
                    if let Ok(updater) = ListUpdater::new() {
                        let cached_etag = if !cache_missing_or_empty {
                            toggled_entry.etag.as_deref()
                        } else {
                            None
                        };
                        match updater.fetch_list(&toggled_entry, cached_etag).await {
                            FetchOutcome::Updated { content, etag } => {
                                let (_, rule_count) =
                                    normalize_list_content(&content, toggled_entry.format);
                                let now = Utc::now();
                                let meta = CachedListMeta {
                                    etag: etag.clone(),
                                    last_updated: Some(now),
                                    rule_count,
                                    url: toggled_entry.url.clone(),
                                };
                                match store.save_list_atomic(&toggled_entry.id, &content, &meta) {
                                    Ok(()) => {
                                        let refreshed = {
                                            let mut cfg = self.config.lock().unwrap();
                                            if let Some(entry) =
                                                cfg.filter_lists.iter_mut().find(|l| l.id == id)
                                            {
                                                entry.rule_count = rule_count;
                                                entry.last_updated = Some(now);
                                                entry.etag = etag;
                                                entry.last_error = None;
                                            }
                                            if let Err(err) = self.save_config(&cfg) {
                                                warn!(list_id = %id, error = %err, "Konfiguration nach Auto-Fetch konnte nicht gespeichert werden");
                                            }
                                            cfg.filter_lists.clone()
                                        };
                                        if let Err(err) =
                                            self.filter_engine.reload_lists(&refreshed).await
                                        {
                                            warn!(list_id = %id, error = %err, "Hot-Reload nach Auto-Fetch fehlgeschlagen");
                                        }
                                    }
                                    Err(err) => {
                                        warn!(list_id = %id, error = %err, "Cache-Write nach Auto-Fetch fehlgeschlagen");
                                    }
                                }
                            }
                            FetchOutcome::NotModified => {
                                let mut cfg = self.config.lock().unwrap();
                                if let Some(entry) =
                                    cfg.filter_lists.iter_mut().find(|l| l.id == id)
                                {
                                    if entry.last_updated.is_none() {
                                        entry.last_updated = Some(Utc::now());
                                    }
                                    entry.last_error = None;
                                }
                                let _ = self.save_config(&cfg);
                            }
                            FetchOutcome::Failed(err_msg) => {
                                warn!(list_id = %id, error = %err_msg, "Auto-Fetch beim Aktivieren der Filterliste fehlgeschlagen");
                                let mut cfg = self.config.lock().unwrap();
                                if let Some(entry) =
                                    cfg.filter_lists.iter_mut().find(|l| l.id == id)
                                {
                                    entry.last_error = Some(err_msg);
                                }
                                let _ = self.save_config(&cfg);
                            }
                        }
                    }
                }
            }
        }

        Ok(())
    }

    async fn add_custom_list(&self, name: &str, url: &str) -> Result<(), ContractError> {
        let lists = {
            let mut cfg = self.config.lock().unwrap();
            cfg.filter_lists.push(FilterListEntry {
                id: format!("custom-{}", Uuid::new_v4().simple()),
                name: name.trim().to_string(),
                url: url.trim().to_string(),
                format: FilterListFormat::Auto,
                enabled: true,
                builtin: false,
                rule_count: 0,
                last_updated: None,
                etag: None,
                last_error: None,
            });
            self.save_config(&cfg)?;
            cfg.filter_lists.clone()
        };
        self.filter_engine.reload_lists(&lists).await?;
        Ok(())
    }

    async fn update_filter_lists(&self) -> Result<ListUpdateReport, ContractError> {
        let _guard = self.list_update_lock.lock().await;
        let mut lists = self.config.lock().unwrap().filter_lists.clone();
        let report = self.filter_engine.update_lists_now(&mut lists).await?;
        let needs_resync = {
            let mut cfg = self.config.lock().unwrap();
            let mut resync = false;
            // Nur Update-Metadaten anhand der `id` zusammenführen, damit parallele
            // `enabled`-Toggles oder neu hinzugefügte Custom-Listen nicht überschrieben werden.
            for updated in &lists {
                if let Some(current) = cfg.filter_lists.iter_mut().find(|l| l.id == updated.id) {
                    if current.enabled != updated.enabled {
                        resync = true;
                    }
                    current.rule_count = updated.rule_count;
                    current.last_updated = updated.last_updated;
                    current.etag = updated.etag.clone();
                    current.last_error = updated.last_error.clone();
                }
            }
            if cfg.filter_lists.len() != lists.len() {
                resync = true;
            }
            self.save_config(&cfg)?;
            resync.then(|| cfg.filter_lists.clone())
        };
        if let Some(latest_lists) = needs_resync {
            let _ = self.filter_engine.reload_lists(&latest_lists).await;
        }
        Ok(report)
    }

    async fn install_ca(&self) -> Result<CaStatus, ContractError> {
        self.tls_stack.cert_authority.install_to_windows_store().await
    }

    async fn uninstall_ca(&self) -> Result<CaStatus, ContractError> {
        self.tls_stack
            .cert_authority
            .uninstall_from_windows_store()
            .await
    }

    async fn reset_system_proxy(&self) -> Result<(), ContractError> {
        self.proxy_manager.emergency_disable()?;
        self.backup_store.clear()?;
        Ok(())
    }

    async fn update_settings(&self, settings: AppSettings) -> Result<(), ContractError> {
        let cosmetic = settings.cosmetic_filtering_enabled;
        {
            let mut cfg = self.config.lock().unwrap();
            cfg.settings = settings;
            self.save_config(&cfg)?;
        }
        self.filter_engine.set_cosmetic_enabled(cosmetic);
        Ok(())
    }

    async fn handle_control_command(
        &self,
        command: ControlCommand,
    ) -> Result<ControlPayload, ContractError> {
        match command {
            ControlCommand::Ping => Ok(ControlPayload::Pong {
                version: env!("CARGO_PKG_VERSION").to_string(),
            }),
            ControlCommand::GetStatus => Ok(ControlPayload::Status(self.status())),
            ControlCommand::StartProtection => {
                Ok(ControlPayload::Status(self.start_protection().await?))
            }
            ControlCommand::StopProtection => {
                Ok(ControlPayload::Status(self.stop_protection().await?))
            }
            ControlCommand::Pause { duration_secs } => Ok(ControlPayload::Status(
                self.pause_for(Duration::from_secs(duration_secs)).await?,
            )),
            ControlCommand::Resume => Ok(ControlPayload::Status(self.resume().await?)),
            ControlCommand::QuickAllowDomain { domain } => {
                self.quick_allow_domain(&domain).await?;
                Ok(ControlPayload::Ack)
            }
            ControlCommand::QuickBlockDomain { domain } => {
                self.quick_block_domain(&domain).await?;
                Ok(ControlPayload::Ack)
            }
            ControlCommand::RemoveDomainRules { domain } => {
                self.remove_domain_rules(&domain).await?;
                Ok(ControlPayload::Ack)
            }
            ControlCommand::AddBypassDomain { domain } => {
                self.add_bypass_domain(&domain).await?;
                Ok(ControlPayload::Ack)
            }
            ControlCommand::RemoveBypassDomain { domain } => {
                self.remove_bypass_domain(&domain).await?;
                Ok(ControlPayload::Ack)
            }
            ControlCommand::SetDomainCosmeticDisabled { domain, disabled } => {
                self.set_domain_cosmetic_disabled(&domain, disabled).await?;
                Ok(ControlPayload::Ack)
            }
            ControlCommand::GetDomainStats { domain } => {
                Ok(ControlPayload::DomainStats(self.domain_stats(&domain)))
            }
            ControlCommand::RecentEvents {
                limit,
                domain_filter,
            } => Ok(ControlPayload::Events(
                self.recent_events(limit, domain_filter.as_deref()),
            )),
        }
    }

    async fn shutdown(&self) -> Result<(), ContractError> {
        if let Some(updater) = self.list_updater_handle.lock().await.take() {
            updater.shutdown().await;
        }
        let _ = self.stop_protection().await?;
        if let Some(ipc) = self.ipc_handle.lock().await.take() {
            ipc.shutdown().await;
        }
        Ok(())
    }
}

async fn run_auto_list_update_once(
    ctrl: &Arc<RuntimeController>,
    on_updated: Option<&(dyn Fn(ListUpdateReport) + Send + Sync)>,
) {
    match ctrl.update_filter_lists().await {
        Ok(report) => {
            info!(
                total_active_rules = report.total_active_rules,
                lists = report.items.len(),
                "Automatischer Filterlisten-Check abgeschlossen"
            );
            if let Some(cb) = on_updated {
                cb(report);
            }
        }
        Err(err) => {
            warn!(error = %err, "Automatischer Filterlisten-Check fehlgeschlagen");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contracts::{FilterRequest, ResourceType};
    use std::sync::atomic::AtomicUsize;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use win_sysproxy::InMemoryProxyManager;

    struct MockHttpState {
        etag: String,
        body: String,
        hits_200: AtomicUsize,
        hits_304: AtomicUsize,
    }

    async fn start_mock_list_server(state: Arc<Mutex<MockHttpState>>) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let state = Arc::clone(&state);
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 4096];
                    let n = match stream.read(&mut buf).await {
                        Ok(n) if n > 0 => n,
                        _ => return,
                    };
                    let req_text = String::from_utf8_lossy(&buf[..n]);
                    let if_none_match = req_text.lines().find_map(|line| {
                        let (k, v) = line.split_once(':')?;
                        if k.eq_ignore_ascii_case("if-none-match") {
                            Some(v.trim().to_string())
                        } else {
                            None
                        }
                    });

                    let (etag, body, is_304) = {
                        let guard = state.lock().unwrap();
                        if if_none_match.as_deref() == Some(guard.etag.as_str()) {
                            guard.hits_304.fetch_add(1, Ordering::SeqCst);
                            (guard.etag.clone(), String::new(), true)
                        } else {
                            guard.hits_200.fetch_add(1, Ordering::SeqCst);
                            (guard.etag.clone(), guard.body.clone(), false)
                        }
                    };

                    let resp = if is_304 {
                        format!(
                            "HTTP/1.1 304 Not Modified\r\nETag: {etag}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        )
                    } else {
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nETag: {etag}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        )
                    };
                    let _ = stream.write_all(resp.as_bytes()).await;
                    let _ = stream.flush().await;
                });
            }
        });
        port
    }

    fn make_temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("netshield-rt-{label}-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[tokio::test]
    async fn auto_list_updater_fetches_mock_server_and_shuts_down_cleanly() {
        let state = Arc::new(Mutex::new(MockHttpState {
            etag: "\"v1\"".to_string(),
            body: "! mock\n||auto-blocked.example.test^\n".to_string(),
            hits_200: AtomicUsize::new(0),
            hits_304: AtomicUsize::new(0),
        }));
        let port = start_mock_list_server(Arc::clone(&state)).await;

        let data_dir = make_temp_dir("auto-updater");
        let ctrl = RuntimeController::with_proxy_manager(
            RuntimeOptions {
                data_dir: data_dir.clone(),
                bind_addr: LoopbackAddr::ephemeral(),
                manage_system_proxy: false,
                enable_ipc_server: false,
                control_pipe_name: None,
                register_global_cleanup: false,
            },
            Arc::new(InMemoryProxyManager::disabled()),
        )
        .unwrap();

        // Alle Remote-Builtin-Listen deaktivieren, damit keinerlei Internet-Traffic entsteht.
        let mut cfg = ctrl.config();
        for l in &mut cfg.filter_lists {
            l.enabled = false;
        }
        cfg.filter_lists.push(FilterListEntry {
            id: "mock-auto".to_string(),
            name: "Mock Auto".to_string(),
            url: format!("http://127.0.0.1:{port}/list.txt"),
            format: FilterListFormat::Adblock,
            enabled: true,
            builtin: false,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        });
        {
            let mut guard = ctrl.config.lock().unwrap();
            *guard = cfg.clone();
            ctrl.save_config(&guard).unwrap();
        }

        let (notify_tx, mut notify_rx) = tokio::sync::mpsc::channel::<ListUpdateReport>(4);
        ctrl.start_auto_list_updater_with_timing(
            Duration::from_millis(50),
            Duration::from_millis(100),
            Some(Arc::new(move |report| {
                let _ = notify_tx.try_send(report);
            })),
        )
        .await
        .unwrap();

        let report = tokio::time::timeout(Duration::from_secs(5), notify_rx.recv())
            .await
            .expect("Auto-Updater muss initialen Report liefern")
            .expect("Callback-Channel darf nicht geschlossen sein");

        assert_eq!(report.items.len(), 1);
        assert!(report.items[0].updated);
        assert_eq!(report.items[0].rule_count, 1);
        assert_eq!(state.lock().unwrap().hits_200.load(Ordering::SeqCst), 1);

        // Engine hat die heruntergeladene Regel atomar per Hot-Reload übernommen.
        let decision = ctrl.filter_engine.evaluate(&FilterRequest {
            url: "https://auto-blocked.example.test/ad.js".to_string(),
            host: "auto-blocked.example.test".to_string(),
            source_url: None,
            resource_type: ResourceType::Script,
        });
        assert!(decision.is_blocked());

        // Zweiter Aufruf liefert 304 Not Modified dank persistiertem ETag.
        let report2 = ctrl.update_filter_lists().await.unwrap();
        assert!(report2.items[0].not_modified);
        assert_eq!(state.lock().unwrap().hits_304.load(Ordering::SeqCst), 1);

        // Sauberes Beenden über watch-Channel.
        ctrl.shutdown().await.unwrap();
        assert!(ctrl.list_updater_handle.lock().await.is_none());
        let _ = std::fs::remove_dir_all(&data_dir);
    }

    #[tokio::test]
    async fn toggle_filter_list_auto_fetches_newly_enabled_uncached_list_and_ignores_offline_error() {
        let state = Arc::new(Mutex::new(MockHttpState {
            etag: "\"toggle-v1\"".to_string(),
            body: "||toggle-fetched.example.test^\n".to_string(),
            hits_200: AtomicUsize::new(0),
            hits_304: AtomicUsize::new(0),
        }));
        let port = start_mock_list_server(Arc::clone(&state)).await;

        let data_dir = make_temp_dir("toggle-fetch");
        let ctrl = RuntimeController::with_proxy_manager(
            RuntimeOptions {
                data_dir: data_dir.clone(),
                bind_addr: LoopbackAddr::ephemeral(),
                manage_system_proxy: false,
                enable_ipc_server: false,
                control_pipe_name: None,
                register_global_cleanup: false,
            },
            Arc::new(InMemoryProxyManager::disabled()),
        )
        .unwrap();

        {
            let mut guard = ctrl.config.lock().unwrap();
            for l in &mut guard.filter_lists {
                l.enabled = false;
            }
            guard.filter_lists.push(FilterListEntry {
                id: "toggle-mock".to_string(),
                name: "Toggle Mock".to_string(),
                url: format!("http://127.0.0.1:{port}/toggle.txt"),
                format: FilterListFormat::Adblock,
                enabled: false,
                builtin: false,
                rule_count: 0,
                last_updated: None,
                etag: None,
                last_error: None,
            });
            guard.filter_lists.push(FilterListEntry {
                id: "toggle-offline".to_string(),
                name: "Toggle Offline".to_string(),
                // Unbenutzter lokaler Port (sofort Connection Refused)
                url: "http://127.0.0.1:1/unreachable.txt".to_string(),
                format: FilterListFormat::Adblock,
                enabled: false,
                builtin: false,
                rule_count: 0,
                last_updated: None,
                etag: None,
                last_error: None,
            });
            ctrl.save_config(&guard).unwrap();
        }

        // Aktivieren der ungeladenen Liste lädt sie sofort nach und aktiviert die Regel.
        ctrl.toggle_filter_list("toggle-mock", true).await.unwrap();
        let entry = ctrl
            .list_filter_lists()
            .into_iter()
            .find(|l| l.id == "toggle-mock")
            .unwrap();
        assert!(entry.enabled);
        assert_eq!(entry.rule_count, 1);
        assert!(entry.last_updated.is_some());
        assert!(entry.last_error.is_none());
        assert!(ctrl
            .filter_engine
            .evaluate(&FilterRequest {
                url: "https://toggle-fetched.example.test/a.js".to_string(),
                host: "toggle-fetched.example.test".to_string(),
                source_url: None,
                resource_type: ResourceType::Script,
            })
            .is_blocked());

        // Nicht erreichbare URL darf `toggle_filter_list` nicht fehlschlagen lassen.
        ctrl.toggle_filter_list("toggle-offline", true)
            .await
            .unwrap();
        let offline_entry = ctrl
            .list_filter_lists()
            .into_iter()
            .find(|l| l.id == "toggle-offline")
            .unwrap();
        assert!(offline_entry.enabled);
        assert!(offline_entry.last_error.is_some());

        ctrl.shutdown().await.unwrap();
        let _ = std::fs::remove_dir_all(&data_dir);
    }
}
