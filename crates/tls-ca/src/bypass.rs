//! Bypass policy for HTTPS inspection (banking, payment, Windows Update, Auth, Gaming/Anti-Cheat,
//! custom user domains, and automatic TLS certificate-pinning fallback).

use std::collections::BTreeSet;
use std::sync::RwLock;

use contracts::{BypassCategory, BypassEntry, BypassPolicy, TlsDecision};

/// Default bypass policy supporting exact domains, `*.domain.tld` and glob `*` wildcards
/// (case-insensitive), plus automatic TLS pinning fallback memory.
pub struct DefaultBypassPolicy {
    entries: RwLock<Vec<BypassEntry>>,
    /// Zur Laufzeit gelernt; bewusst nicht in `config.json`, damit ein Fehlalarm nicht für immer gilt.
    pinning_fallbacks: RwLock<BTreeSet<String>>,
}

impl DefaultBypassPolicy {
    pub fn new(entries: Vec<BypassEntry>) -> Self {
        Self {
            entries: RwLock::new(entries),
            pinning_fallbacks: RwLock::new(BTreeSet::new()),
        }
    }

    pub(crate) fn normalize(host: &str) -> String {
        let trimmed = host.trim().trim_end_matches('.');
        let unbracketed = trimmed
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .unwrap_or(trimmed);
        unbracketed.to_ascii_lowercase()
    }

    /// Matches a normalized host against a bypass pattern:
    /// - `*.example.com` matches both `sub.example.com`, `a.b.example.com`, AND apex `example.com`.
    /// - General `*` wildcards (e.g. `api-*.bank.de`) use glob matching.
    /// - Plain domain `example.com` matches `example.com` and any subdomain `*.example.com`.
    pub(crate) fn matches_pattern(host: &str, pattern: &str) -> bool {
        let p = Self::normalize(pattern);
        if p.is_empty() || host.is_empty() {
            return false;
        }
        if let Some(suffix) = p.strip_prefix("*.") {
            if !suffix.contains('*') {
                return host == suffix || host.ends_with(&format!(".{suffix}"));
            }
        }
        if p.contains('*') {
            return glob_match(&p, host);
        }
        host == p || host.ends_with(&format!(".{p}"))
    }
}

/// Simple iterative `*`-wildcard glob matcher (O(N*M) worst case, zero regex overhead).
fn glob_match(pattern: &str, text: &str) -> bool {
    let p = pattern.as_bytes();
    let t = text.as_bytes();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_idx: Option<usize> = None;
    let mut match_idx = 0usize;

    while ti < t.len() {
        if pi < p.len() && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == b'*' {
            star_idx = Some(pi);
            match_idx = ti;
            pi += 1;
        } else if let Some(si) = star_idx {
            pi = si + 1;
            match_idx += 1;
            ti = match_idx;
        } else {
            return false;
        }
    }

    while pi < p.len() && p[pi] == b'*' {
        pi += 1;
    }

    pi == p.len()
}

impl BypassPolicy for DefaultBypassPolicy {
    fn decide(&self, host: &str, _port: u16) -> TlsDecision {
        let norm = Self::normalize(host);
        if norm.is_empty() {
            return TlsDecision::Passthrough {
                reason: "empty_host".to_string(),
            };
        }

        if self.pinning_fallbacks.read().unwrap().contains(&norm) {
            return TlsDecision::Passthrough {
                reason: "auto_pinning_fallback".to_string(),
            };
        }

        for entry in self.entries.read().unwrap().iter() {
            if entry.enabled && Self::matches_pattern(&norm, &entry.pattern) {
                return TlsDecision::Passthrough {
                    reason: format!("bypass_rule:{}", entry.pattern),
                };
            }
        }

        TlsDecision::Inspect
    }

    fn list_entries(&self) -> Vec<BypassEntry> {
        let mut entries = self.entries.read().unwrap().clone();
        entries.extend(
            self.pinning_fallbacks
                .read()
                .unwrap()
                .iter()
                .map(|host| BypassEntry {
                    pattern: host.clone(),
                    category: BypassCategory::AutoPinningFallback,
                    enabled: true,
                    builtin: false,
                    note: Some("Automatisch erkannt (bis zum Neustart)".to_string()),
                }),
        );
        entries
    }

    fn set_entries(&self, entries: Vec<BypassEntry>) {
        *self.entries.write().unwrap() = entries;
    }

    fn record_pinning_failure(&self, host: &str) {
        let norm = Self::normalize(host);
        if !norm.is_empty() {
            self.pinning_fallbacks.write().unwrap().insert(norm);
        }
    }

    fn forget_pinning_failure(&self, host: &str) {
        self.pinning_fallbacks
            .write()
            .unwrap()
            .remove(&Self::normalize(host));
    }
}
