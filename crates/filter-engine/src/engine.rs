use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

use adblock::lists::{FilterFormat, FilterSet, ParseOptions};
use adblock::request::Request as AdblockRequest;
use adblock::sourcemap::FilterRuleDebugInfo;
use adblock::Engine;
use async_trait::async_trait;
use chrono::Utc;
use contracts::{
    AppConfig, ContractError, FilterDecision, FilterEngine, FilterListEntry, FilterListFormat,
    FilterRequest, FilterStats, HtmlTransformResult, ListUpdateItem, ListUpdateReport,
    ResourceType, UserRule, UserRuleKind,
};
use tracing::{debug, info, warn};

use crate::cosmetic::transform_html_with_engines;
use crate::lists::{CachedListMeta, FetchOutcome, ListStore, ListUpdater};
use crate::rules::{
    domain_or_parent_in, extract_host_from_url, normalize_host, normalize_list_content,
    BUILTIN_STARTER_RULES,
};

pub const ENGINE_NAME: &str = "adblock-rust";

struct EngineSnapshot {
    user_allow_domains: HashSet<String>,
    user_block_domains: HashSet<String>,
    disable_cosmetic_domains: HashSet<String>,
    custom_engine: Option<Arc<Engine>>,
    list_engine: Arc<Engine>,
    source_map: Arc<Vec<String>>,
    list_rule_count: usize,
    user_rule_count: usize,
    active_lists: usize,
}

struct EngineConfigState {
    lists: Vec<FilterListEntry>,
    user_rules: Vec<UserRule>,
}

/// Production adblock filter engine backed by Brave's `adblock-rust`,
/// ETag-aware disk caching, and `lol_html` cosmetic CSS injection.
pub struct AdblockFilterEngine {
    snapshot: RwLock<Arc<EngineSnapshot>>,
    config_state: RwLock<EngineConfigState>,
    cosmetic_enabled: AtomicBool,
    list_store: ListStore,
    list_updater: ListUpdater,
}

impl AdblockFilterEngine {
    pub fn new(config: &AppConfig, data_dir: &Path) -> Result<Self, ContractError> {
        let list_store = ListStore::in_data_dir(data_dir);
        let list_updater = ListUpdater::new()?;

        let (list_engine, source_map, list_rule_count, active_lists) =
            build_list_engine(&config.filter_lists, &list_store);

        let user_parts = build_user_rule_parts(&config.user_rules);

        let snapshot = EngineSnapshot {
            user_allow_domains: user_parts.allow_domains,
            user_block_domains: user_parts.block_domains,
            disable_cosmetic_domains: user_parts.disable_cosmetic_domains,
            custom_engine: user_parts.custom_engine,
            list_engine: Arc::new(list_engine),
            source_map: Arc::new(source_map),
            list_rule_count,
            user_rule_count: user_parts.rule_count,
            active_lists,
        };

        Ok(Self {
            snapshot: RwLock::new(Arc::new(snapshot)),
            config_state: RwLock::new(EngineConfigState {
                lists: config.filter_lists.clone(),
                user_rules: config.user_rules.clone(),
            }),
            cosmetic_enabled: AtomicBool::new(config.settings.cosmetic_filtering_enabled),
            list_store,
            list_updater,
        })
    }

    /// Builds an in-memory engine directly from raw rules text (useful for tests).
    pub fn from_rules_text(rules: &str, cosmetic_enabled: bool) -> Result<Self, ContractError> {
        let list_updater = ListUpdater::new()?;
        let (normalized, count) = normalize_list_content(rules, FilterListFormat::Auto);
        let mut filter_set = FilterSet::new(true);
        let mut source_map = Vec::new();
        filter_set.add_filter_list(
            normalized,
            ParseOptions {
                format: FilterFormat::Standard,
                ..ParseOptions::default()
            },
        );
        source_map.push("inline-rules".to_string());

        let list_engine = Engine::new_with_filter_set(filter_set);
        let parsed_count = count_engine_rules(&list_engine).max(count);

        let snapshot = EngineSnapshot {
            user_allow_domains: HashSet::new(),
            user_block_domains: HashSet::new(),
            disable_cosmetic_domains: HashSet::new(),
            custom_engine: None,
            list_engine: Arc::new(list_engine),
            source_map: Arc::new(source_map),
            list_rule_count: parsed_count,
            user_rule_count: 0,
            active_lists: 1,
        };

        Ok(Self {
            snapshot: RwLock::new(Arc::new(snapshot)),
            config_state: RwLock::new(EngineConfigState {
                lists: Vec::new(),
                user_rules: Vec::new(),
            }),
            cosmetic_enabled: AtomicBool::new(cosmetic_enabled),
            list_store: ListStore::in_data_dir(Path::new("")),
            list_updater,
        })
    }

    pub fn list_store(&self) -> &ListStore {
        &self.list_store
    }

    fn current_snapshot(&self) -> Arc<EngineSnapshot> {
        Arc::clone(
            &self
                .snapshot
                .read()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        )
    }

    async fn swap_list_engine_async(&self, lists: Vec<FilterListEntry>) -> Result<FilterStats, ContractError> {
        let store = self.list_store.clone();
        let lists_for_build = lists.clone();

        // Compile the new adblock engine on a blocking thread OUTSIDE any lock
        // so neither request evaluation nor Tokio worker threads stall.
        let (new_list_engine, new_source_map, list_rule_count, active_lists) =
            tokio::task::spawn_blocking(move || build_list_engine(&lists_for_build, &store))
                .await
                .map_err(|e| {
                    ContractError::FilterError(format!("Filter engine reload task panicked: {e}"))
                })?;

        let new_list_engine = Arc::new(new_list_engine);
        let new_source_map = Arc::new(new_source_map);

        {
            let mut cfg = self
                .config_state
                .write()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            cfg.lists = lists;
        }

        let mut slot = self
            .snapshot
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let prev = Arc::clone(&slot);
        let next = Arc::new(EngineSnapshot {
            user_allow_domains: prev.user_allow_domains.clone(),
            user_block_domains: prev.user_block_domains.clone(),
            disable_cosmetic_domains: prev.disable_cosmetic_domains.clone(),
            custom_engine: prev.custom_engine.clone(),
            list_engine: new_list_engine,
            source_map: new_source_map,
            list_rule_count,
            user_rule_count: prev.user_rule_count,
            active_lists,
        });
        let stats = FilterStats {
            active_rules: next.list_rule_count + next.user_rule_count,
            active_lists: next.active_lists,
            cosmetic_enabled: self.cosmetic_enabled.load(Ordering::Relaxed),
            engine_name: ENGINE_NAME.to_string(),
        };
        *slot = next;
        Ok(stats)
    }
}

struct UserRuleParts {
    allow_domains: HashSet<String>,
    block_domains: HashSet<String>,
    disable_cosmetic_domains: HashSet<String>,
    custom_engine: Option<Arc<Engine>>,
    rule_count: usize,
}

fn build_user_rule_parts(rules: &[UserRule]) -> UserRuleParts {
    let mut allow_domains = HashSet::new();
    let mut block_domains = HashSet::new();
    let mut disable_cosmetic_domains = HashSet::new();
    let mut custom_raw = String::new();

    for rule in rules {
        if !rule.enabled {
            continue;
        }
        match rule.kind {
            UserRuleKind::AllowDomain => {
                let norm = normalize_host(&rule.value);
                if !norm.is_empty() {
                    allow_domains.insert(norm);
                }
            }
            UserRuleKind::BlockDomain => {
                let norm = normalize_host(&rule.value);
                if !norm.is_empty() {
                    block_domains.insert(norm);
                }
            }
            UserRuleKind::DisableCosmeticDomain => {
                let norm = normalize_host(&rule.value);
                if !norm.is_empty() {
                    disable_cosmetic_domains.insert(norm);
                }
            }
            UserRuleKind::CustomAdblock => {
                if !rule.value.trim().is_empty() {
                    custom_raw.push_str(&rule.value);
                    custom_raw.push('\n');
                }
            }
        }
    }

    let (custom_engine, custom_count) = if custom_raw.trim().is_empty() {
        (None, 0)
    } else {
        let (normalized, norm_count) = normalize_list_content(&custom_raw, FilterListFormat::Auto);
        if norm_count == 0 {
            (None, 0)
        } else {
            let mut set = FilterSet::new(true);
            set.add_filter_list(
                normalized,
                ParseOptions {
                    format: FilterFormat::Standard,
                    ..ParseOptions::default()
                },
            );
            let eng = Engine::new_with_filter_set(set);
            let parsed = count_engine_rules(&eng);
            (Some(Arc::new(eng)), parsed)
        }
    };

    let rule_count =
        allow_domains.len() + block_domains.len() + disable_cosmetic_domains.len() + custom_count;

    UserRuleParts {
        allow_domains,
        block_domains,
        disable_cosmetic_domains,
        custom_engine,
        rule_count,
    }
}

fn build_list_engine(
    lists: &[FilterListEntry],
    store: &ListStore,
) -> (Engine, Vec<String>, usize, usize) {
    let mut filter_set = FilterSet::new(true);
    let mut source_map = Vec::new();

    // Always include the built-in offline starter ruleset first.
    let (starter_normalized, _) =
        normalize_list_content(BUILTIN_STARTER_RULES, FilterListFormat::Auto);
    let starter_record = filter_set.add_filter_list(
        starter_normalized,
        ParseOptions {
            format: FilterFormat::Standard,
            ..ParseOptions::default()
        },
    );
    push_source_id(&mut source_map, starter_record.source_index, "builtin-starter");

    let mut active_lists = 0usize;
    for entry in lists {
        if !entry.enabled {
            continue;
        }
        active_lists += 1;
        if let Some(raw_content) = store.load_list(&entry.id) {
            let (normalized, count) = normalize_list_content(&raw_content, entry.format);
            if count > 0 {
                let record = filter_set.add_filter_list(
                    normalized,
                    ParseOptions {
                        format: FilterFormat::Standard,
                        ..ParseOptions::default()
                    },
                );
                push_source_id(&mut source_map, record.source_index, &entry.id);
                debug!(
                    list_id = %entry.id,
                    normalized_lines = count,
                    "Loaded cached filter list into adblock engine"
                );
            }
        }
    }

    let engine = Engine::new_with_filter_set(filter_set);
    let total_rules = count_engine_rules(&engine);
    (engine, source_map, total_rules, active_lists)
}

fn push_source_id(source_map: &mut Vec<String>, index: usize, id: &str) {
    if source_map.len() <= index {
        source_map.resize(index + 1, "filter-list".to_string());
    }
    source_map[index] = id.to_string();
}

fn count_engine_rules(engine: &Engine) -> usize {
    let info = engine.get_debug_info();
    info.source_info
        .iter()
        .map(|s| (s.network_filter_count as usize) + (s.cosmetic_filter_count as usize))
        .sum()
}

fn resource_type_str(rt: ResourceType) -> &'static str {
    match rt {
        ResourceType::Document => "document",
        ResourceType::Script => "script",
        ResourceType::Image => "image",
        ResourceType::Stylesheet => "stylesheet",
        ResourceType::XmlHttpRequest => "xmlhttprequest",
        ResourceType::Font => "font",
        ResourceType::Media => "media",
        ResourceType::SubDocument => "subdocument",
        ResourceType::Other => "other",
    }
}

fn build_adblock_request(req: &FilterRequest, norm_host: &str) -> AdblockRequest {
    let effective_url = if req.url.contains("://") {
        req.url.clone()
    } else if !norm_host.is_empty() {
        format!("http://{norm_host}/")
    } else {
        format!("http://{}/", req.url.trim_start_matches('/'))
    };

    let source_url = match req.source_url.as_deref() {
        Some(s) if !s.trim().is_empty() => s,
        _ if req.resource_type == ResourceType::Document => effective_url.as_str(),
        _ => "",
    };

    let req_type = resource_type_str(req.resource_type);

    AdblockRequest::new(&effective_url, source_url, req_type, "get").unwrap_or_else(|_| {
        let source_host = extract_host_from_url(source_url).unwrap_or_default();
        let is_third_party = if source_host.is_empty() {
            req.resource_type != ResourceType::Document
        } else {
            source_host != norm_host
        };
        AdblockRequest::preparsed(
            &effective_url,
            norm_host,
            &source_host,
            req_type,
            is_third_party,
            "get",
        )
    })
}

fn extract_debug_rule_and_list(
    info: Option<&FilterRuleDebugInfo>,
    source_map: &[String],
    default_list_id: &str,
) -> (String, String) {
    let rule = info
        .and_then(|d| d.raw_line.clone())
        .unwrap_or_else(|| "adblock-rule".to_string());
    let list_id = info
        .and_then(|d| d.source_location.as_ref())
        .and_then(|loc| source_map.get(loc.source_index as usize))
        .cloned()
        .unwrap_or_else(|| default_list_id.to_string());
    (rule, list_id)
}

#[async_trait]
impl FilterEngine for AdblockFilterEngine {
    fn evaluate(&self, req: &FilterRequest) -> FilterDecision {
        let norm_host = if !req.host.trim().is_empty() {
            normalize_host(&req.host)
        } else {
            extract_host_from_url(&req.url).unwrap_or_default()
        };

        let snap = self.current_snapshot();

        // 1. Highest precedence: UserRuleKind::AllowDomain
        if let Some(domain) = domain_or_parent_in(&snap.user_allow_domains, &norm_host) {
            return FilterDecision::allow_with_rule(format!("@@||{domain}^"), "user-allow");
        }

        // 2. Second precedence: UserRuleKind::BlockDomain
        if let Some(domain) = domain_or_parent_in(&snap.user_block_domains, &norm_host) {
            return FilterDecision::block(format!("||{domain}^"), "user-block");
        }

        let adblock_req = build_adblock_request(req, &norm_host);

        // 3. Third precedence: UserRuleKind::CustomAdblock (exceptions & blocks override lists)
        if let Some(ref custom_engine) = snap.custom_engine {
            let custom_res = custom_engine.check_network_request_subset(&adblock_req, false, true);
            if custom_res.important {
                let rule = custom_res
                    .filter
                    .as_ref()
                    .and_then(|d| d.raw_line.clone())
                    .unwrap_or_else(|| "user-custom-important".to_string());
                return FilterDecision::block(rule, "user-custom");
            }
            if let Some(ref exc) = custom_res.exception {
                let rule = exc
                    .raw_line
                    .clone()
                    .unwrap_or_else(|| "user-custom-exception".to_string());
                return FilterDecision::allow_with_rule(rule, "user-custom");
            }
            if let Some(ref flt) = custom_res.filter {
                let rule = flt
                    .raw_line
                    .clone()
                    .unwrap_or_else(|| "user-custom-block".to_string());
                return FilterDecision::block(rule, "user-custom");
            }
        }

        // 4. Filter lists (starter + cached EasyList/EasyPrivacy/HaGeZi/OISD; exceptions beat blocks)
        let res = snap.list_engine.check_network_request(&adblock_req);
        if res.should_block() {
            let (rule, list_id) =
                extract_debug_rule_and_list(res.filter.as_ref(), &snap.source_map, "filter-list");
            return FilterDecision::block(rule, list_id);
        }
        if let Some(ref exc) = res.exception {
            let (rule, list_id) =
                extract_debug_rule_and_list(Some(exc), &snap.source_map, "filter-list");
            return FilterDecision::allow_with_rule(rule, list_id);
        }

        FilterDecision::allow()
    }

    fn transform_html(
        &self,
        url: &str,
        content_type: &str,
        content_encoding: Option<&str>,
        body: Vec<u8>,
    ) -> HtmlTransformResult {
        if !self.cosmetic_enabled.load(Ordering::Relaxed) {
            return HtmlTransformResult::unchanged(body);
        }

        let snap = self.current_snapshot();

        if let Some(host) = extract_host_from_url(url) {
            if domain_or_parent_in(&snap.disable_cosmetic_domains, &host).is_some() {
                return HtmlTransformResult::unchanged(body);
            }
        }

        transform_html_with_engines(
            &snap.list_engine,
            snap.custom_engine.as_deref(),
            url,
            content_type,
            content_encoding,
            body,
        )
    }

    async fn reload_lists(&self, lists: &[FilterListEntry]) -> Result<FilterStats, ContractError> {
        self.swap_list_engine_async(lists.to_vec()).await
    }

    async fn update_lists_now(
        &self,
        lists: &mut [FilterListEntry],
    ) -> Result<ListUpdateReport, ContractError> {
        let mut items = Vec::new();

        for entry in lists.iter_mut() {
            if !entry.enabled {
                continue;
            }

            let has_cached = self.list_store.has_cached_list(&entry.id);
            let cached_meta = self.list_store.load_meta(&entry.id);
            let effective_etag = if has_cached {
                entry
                    .etag
                    .as_deref()
                    .or_else(|| cached_meta.as_ref().and_then(|m| m.etag.as_deref()))
            } else {
                None
            };

            match self.list_updater.fetch_list(entry, effective_etag).await {
                FetchOutcome::NotModified => {
                    let rule_count = cached_meta
                        .as_ref()
                        .map(|m| m.rule_count)
                        .unwrap_or(entry.rule_count);
                    entry.rule_count = rule_count;
                    if entry.etag.is_none() {
                        entry.etag = cached_meta.as_ref().and_then(|m| m.etag.clone());
                    }
                    if entry.last_updated.is_none() {
                        entry.last_updated = cached_meta
                            .as_ref()
                            .and_then(|m| m.last_updated)
                            .or_else(|| Some(Utc::now()));
                    }
                    entry.last_error = None;

                    items.push(ListUpdateItem {
                        id: entry.id.clone(),
                        name: entry.name.clone(),
                        updated: false,
                        not_modified: true,
                        rule_count,
                        error: None,
                    });
                }
                FetchOutcome::Updated { content, etag } => {
                    let (_, rule_count) = normalize_list_content(&content, entry.format);
                    let now = Utc::now();
                    let meta = CachedListMeta {
                        etag: etag.clone(),
                        last_updated: Some(now),
                        rule_count,
                        url: entry.url.clone(),
                    };

                    match self
                        .list_store
                        .save_list_atomic(&entry.id, &content, &meta)
                    {
                        Ok(()) => {
                            entry.rule_count = rule_count;
                            entry.last_updated = Some(now);
                            entry.etag = etag;
                            entry.last_error = None;
                            info!(
                                list_id = %entry.id,
                                rule_count,
                                "Updated filter list and cached to disk"
                            );
                            items.push(ListUpdateItem {
                                id: entry.id.clone(),
                                name: entry.name.clone(),
                                updated: true,
                                not_modified: false,
                                rule_count,
                                error: None,
                            });
                        }
                        Err(err) => {
                            let msg = format!("Cache write error: {err}");
                            warn!(list_id = %entry.id, error = %msg, "Failed to persist filter list");
                            entry.last_error = Some(msg.clone());
                            items.push(ListUpdateItem {
                                id: entry.id.clone(),
                                name: entry.name.clone(),
                                updated: false,
                                not_modified: false,
                                rule_count: entry.rule_count,
                                error: Some(msg),
                            });
                        }
                    }
                }
                FetchOutcome::Failed(err_msg) => {
                    warn!(list_id = %entry.id, error = %err_msg, "Filter list update failed");
                    entry.last_error = Some(err_msg.clone());
                    items.push(ListUpdateItem {
                        id: entry.id.clone(),
                        name: entry.name.clone(),
                        updated: false,
                        not_modified: false,
                        rule_count: entry.rule_count,
                        error: Some(err_msg),
                    });
                }
            }
        }

        // Hot-reload the engine atomically with all newly cached & existing lists.
        let stats = self.swap_list_engine_async(lists.to_vec()).await?;

        Ok(ListUpdateReport {
            items,
            total_active_rules: stats.active_rules,
        })
    }

    fn set_user_rules(&self, rules: Vec<UserRule>) -> Result<(), ContractError> {
        let user_parts = build_user_rule_parts(&rules);

        {
            let mut cfg = self
                .config_state
                .write()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            cfg.user_rules = rules;
        }

        let mut slot = self
            .snapshot
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let prev = Arc::clone(&slot);
        *slot = Arc::new(EngineSnapshot {
            user_allow_domains: user_parts.allow_domains,
            user_block_domains: user_parts.block_domains,
            disable_cosmetic_domains: user_parts.disable_cosmetic_domains,
            custom_engine: user_parts.custom_engine,
            list_engine: Arc::clone(&prev.list_engine),
            source_map: Arc::clone(&prev.source_map),
            list_rule_count: prev.list_rule_count,
            user_rule_count: user_parts.rule_count,
            active_lists: prev.active_lists,
        });

        Ok(())
    }

    fn set_cosmetic_enabled(&self, enabled: bool) {
        self.cosmetic_enabled.store(enabled, Ordering::Relaxed);
    }

    fn stats(&self) -> FilterStats {
        let snap = self.current_snapshot();
        FilterStats {
            active_rules: snap.list_rule_count + snap.user_rule_count,
            active_lists: snap.active_lists,
            cosmetic_enabled: self.cosmetic_enabled.load(Ordering::Relaxed),
            engine_name: ENGINE_NAME.to_string(),
        }
    }
}
