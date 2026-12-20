use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::RwLock;

use async_trait::async_trait;
use contracts::{
    ContractError, FilterDecision, FilterEngine, FilterListEntry, FilterRequest, FilterStats,
    HtmlTransformResult, ListUpdateItem, ListUpdateReport, UserRule, UserRuleKind,
};

const BUILTIN_STARTER_RULES: &str = r#"
! NetShieldWin M1 Offline Starter-Regelset
||doubleclick.net^
||googlesyndication.com^
||googleadservices.com^
||adservice.google.com^
||ads.example.test^
0.0.0.0 tracker.example.test
0.0.0.0 telemetry.example.test
@@||allowed-ads.example.test^
"#;

#[derive(Default)]
struct RuleIndex {
    user_allow_domains: HashSet<String>,
    user_block_domains: HashSet<String>,
    user_custom_allow_domains: HashSet<String>,
    user_custom_block_domains: HashSet<String>,
    user_custom_url_blocks: Vec<String>,
    user_custom_url_allows: Vec<String>,
    list_allow_domains: HashSet<String>,
    list_block_domains: HashSet<String>,
    list_url_blocks: Vec<String>,
    list_url_allows: Vec<String>,
    active_lists: usize,
    total_rules: usize,
    cosmetic_enabled: bool,
}

/// M1-Basis-Filter-Engine (Hosts-Format, `||domain^`, `@@||domain^`, URL-Substrings, `UserRule`).
/// Worker 2 ersetzt die Internals durch Brave `adblock`, ETag-Listen-Updater und `lol_html`-CSS-Injection.
pub struct BasicFilterEngine {
    index: RwLock<RuleIndex>,
    #[allow(dead_code)]
    cache_dir: PathBuf,
}

impl BasicFilterEngine {
    pub fn new(
        lists: &[FilterListEntry],
        user_rules: Vec<UserRule>,
        cosmetic_enabled: bool,
        data_dir: PathBuf,
    ) -> Self {
        let mut idx = RuleIndex {
            cosmetic_enabled,
            ..Default::default()
        };
        Self::parse_rules_text(
            BUILTIN_STARTER_RULES,
            &mut idx.list_block_domains,
            &mut idx.list_allow_domains,
            &mut idx.list_url_blocks,
            &mut idx.list_url_allows,
        );
        idx.active_lists = lists.iter().filter(|l| l.enabled).count();
        Self::apply_user_rules_to_index(&mut idx, &user_rules);
        Self::recount(&mut idx);

        Self {
            index: RwLock::new(idx),
            cache_dir: data_dir.join("lists"),
        }
    }

    pub fn from_rules_text(rules: &str, cosmetic_enabled: bool) -> Self {
        let mut idx = RuleIndex {
            cosmetic_enabled,
            ..Default::default()
        };
        Self::parse_rules_text(
            rules,
            &mut idx.list_block_domains,
            &mut idx.list_allow_domains,
            &mut idx.list_url_blocks,
            &mut idx.list_url_allows,
        );
        idx.active_lists = 1;
        Self::recount(&mut idx);
        Self {
            index: RwLock::new(idx),
            cache_dir: PathBuf::new(),
        }
    }

    fn normalize_host(host: &str) -> String {
        host.trim()
            .trim_end_matches('.')
            .split(':')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
    }

    fn domain_or_parent_in(set: &HashSet<String>, host: &str) -> Option<String> {
        let mut candidate = host;
        loop {
            if set.contains(candidate) {
                return Some(candidate.to_string());
            }
            let pos = candidate.find('.')?;
            candidate = &candidate[pos + 1..];
        }
    }

    fn parse_rules_text(
        text: &str,
        block_domains: &mut HashSet<String>,
        allow_domains: &mut HashSet<String>,
        url_blocks: &mut Vec<String>,
        url_allows: &mut Vec<String>,
    ) {
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('!') || line.starts_with('#') || line.starts_with('[')
            {
                continue;
            }
            // Kosmetische Selektoren werden in M1 ignoriert (Worker 2 verarbeitet sie).
            if line.contains("##") || line.contains("#@#") || line.contains("#?#") {
                continue;
            }

            if let Some(exc) = line.strip_prefix("@@") {
                if let Some(domain) = Self::extract_domain_rule(exc) {
                    allow_domains.insert(domain);
                } else {
                    let needle = Self::strip_options(exc).to_ascii_lowercase();
                    if !needle.is_empty() {
                        url_allows.push(needle);
                    }
                }
                continue;
            }

            if let Some(domain) = Self::extract_domain_rule(line) {
                block_domains.insert(domain);
                continue;
            }

            if let Some(domain) = Self::extract_hosts_domain(line) {
                block_domains.insert(domain);
                continue;
            }

            let needle = Self::strip_options(line).to_ascii_lowercase();
            if !needle.is_empty() {
                url_blocks.push(needle);
            }
        }
    }

    fn strip_options(rule: &str) -> &str {
        rule.split('$').next().unwrap_or(rule).trim()
    }

    fn extract_domain_rule(rule: &str) -> Option<String> {
        let base = Self::strip_options(rule);
        let rest = base.strip_prefix("||")?;
        let domain = rest.trim_end_matches('^').trim_end_matches('/');
        if domain.is_empty() || domain.contains('/') || domain.contains('*') {
            return None;
        }
        Some(Self::normalize_host(domain))
    }

    fn extract_hosts_domain(line: &str) -> Option<String> {
        let without_comment = line.split('#').next().unwrap_or(line).trim();
        let mut parts = without_comment.split_whitespace();
        let ip = parts.next()?;
        if !matches!(ip, "0.0.0.0" | "127.0.0.1" | "::1" | "::") {
            return None;
        }
        let domain = Self::normalize_host(parts.next()?);
        if domain.is_empty() || domain == "localhost" || domain == "localhost.localdomain" {
            return None;
        }
        Some(domain)
    }

    fn apply_user_rules_to_index(idx: &mut RuleIndex, rules: &[UserRule]) {
        idx.user_allow_domains.clear();
        idx.user_block_domains.clear();
        idx.user_custom_allow_domains.clear();
        idx.user_custom_block_domains.clear();
        idx.user_custom_url_blocks.clear();
        idx.user_custom_url_allows.clear();

        for rule in rules {
            if !rule.enabled {
                continue;
            }
            match rule.kind {
                UserRuleKind::AllowDomain => {
                    let d = Self::normalize_host(&rule.value);
                    if !d.is_empty() {
                        idx.user_allow_domains.insert(d);
                    }
                }
                UserRuleKind::BlockDomain => {
                    let d = Self::normalize_host(&rule.value);
                    if !d.is_empty() {
                        idx.user_block_domains.insert(d);
                    }
                }
                UserRuleKind::CustomAdblock => {
                    Self::parse_rules_text(
                        &rule.value,
                        &mut idx.user_custom_block_domains,
                        &mut idx.user_custom_allow_domains,
                        &mut idx.user_custom_url_blocks,
                        &mut idx.user_custom_url_allows,
                    );
                }
                UserRuleKind::DisableCosmeticDomain => {}
            }
        }
    }

    fn recount(idx: &mut RuleIndex) {
        idx.total_rules = idx.user_allow_domains.len()
            + idx.user_block_domains.len()
            + idx.user_custom_allow_domains.len()
            + idx.user_custom_block_domains.len()
            + idx.user_custom_url_blocks.len()
            + idx.user_custom_url_allows.len()
            + idx.list_allow_domains.len()
            + idx.list_block_domains.len()
            + idx.list_url_blocks.len()
            + idx.list_url_allows.len();
    }
}

#[async_trait]
impl FilterEngine for BasicFilterEngine {
    fn evaluate(&self, req: &FilterRequest) -> FilterDecision {
        let host = Self::normalize_host(&req.host);
        let url_lower = req.url.to_ascii_lowercase();
        let idx = self.index.read().unwrap();

        // 1. User-Allow hat höchste Priorität
        if let Some(d) = Self::domain_or_parent_in(&idx.user_allow_domains, &host) {
            return FilterDecision::allow_with_rule(format!("@@||{d}^"), "user-allow");
        }
        if let Some(d) = Self::domain_or_parent_in(&idx.user_custom_allow_domains, &host) {
            return FilterDecision::allow_with_rule(format!("@@||{d}^"), "user-custom");
        }
        for needle in &idx.user_custom_url_allows {
            if url_lower.contains(needle) {
                return FilterDecision::allow_with_rule(format!("@@{needle}"), "user-custom");
            }
        }

        // 2. User-Block
        if let Some(d) = Self::domain_or_parent_in(&idx.user_block_domains, &host) {
            return FilterDecision::block(format!("||{d}^"), "user-block");
        }
        if let Some(d) = Self::domain_or_parent_in(&idx.user_custom_block_domains, &host) {
            return FilterDecision::block(format!("||{d}^"), "user-custom");
        }
        for needle in &idx.user_custom_url_blocks {
            if url_lower.contains(needle) {
                return FilterDecision::block(needle.clone(), "user-custom");
            }
        }

        // 3. Listen-Exceptions schlagen Listen-Blocks
        if let Some(d) = Self::domain_or_parent_in(&idx.list_allow_domains, &host) {
            return FilterDecision::allow_with_rule(format!("@@||{d}^"), "starter-list");
        }
        for needle in &idx.list_url_allows {
            if url_lower.contains(needle) {
                return FilterDecision::allow_with_rule(format!("@@{needle}"), "starter-list");
            }
        }

        // 4. Listen-Blocks
        if let Some(d) = Self::domain_or_parent_in(&idx.list_block_domains, &host) {
            return FilterDecision::block(format!("||{d}^"), "starter-list");
        }
        for needle in &idx.list_url_blocks {
            if url_lower.contains(needle) {
                return FilterDecision::block(needle.clone(), "starter-list");
            }
        }

        FilterDecision::allow()
    }

    fn transform_html(
        &self,
        _url: &str,
        _content_type: &str,
        _content_encoding: Option<&str>,
        body: Vec<u8>,
    ) -> HtmlTransformResult {
        // M1-No-Op: Worker 2 implementiert `lol_html`-Streaming-CSS-Injection.
        HtmlTransformResult::unchanged(body)
    }

    async fn reload_lists(&self, lists: &[FilterListEntry]) -> Result<FilterStats, ContractError> {
        let mut idx = self.index.write().unwrap();
        idx.active_lists = lists.iter().filter(|l| l.enabled).count();
        Self::recount(&mut idx);
        Ok(FilterStats {
            active_rules: idx.total_rules,
            active_lists: idx.active_lists,
            cosmetic_enabled: idx.cosmetic_enabled,
            engine_name: "basic-m1".to_string(),
        })
    }

    async fn update_lists_now(
        &self,
        lists: &mut [FilterListEntry],
    ) -> Result<ListUpdateReport, ContractError> {
        let items = lists
            .iter()
            .filter(|l| l.enabled)
            .map(|l| ListUpdateItem {
                id: l.id.clone(),
                name: l.name.clone(),
                updated: false,
                not_modified: true,
                rule_count: l.rule_count,
                error: Some(
                    "Automatischer Listen-Download wird von Worker 2 (crates/filter-engine) umgesetzt"
                        .to_string(),
                ),
            })
            .collect();
        let stats = self.stats();
        Ok(ListUpdateReport {
            items,
            total_active_rules: stats.active_rules,
        })
    }

    fn set_user_rules(&self, rules: Vec<UserRule>) -> Result<(), ContractError> {
        let mut idx = self.index.write().unwrap();
        Self::apply_user_rules_to_index(&mut idx, &rules);
        Self::recount(&mut idx);
        Ok(())
    }

    fn set_cosmetic_enabled(&self, enabled: bool) {
        self.index.write().unwrap().cosmetic_enabled = enabled;
    }

    fn stats(&self) -> FilterStats {
        let idx = self.index.read().unwrap();
        FilterStats {
            active_rules: idx.total_rules,
            active_lists: idx.active_lists,
            cosmetic_enabled: idx.cosmetic_enabled,
            engine_name: "basic-m1".to_string(),
        }
    }
}
