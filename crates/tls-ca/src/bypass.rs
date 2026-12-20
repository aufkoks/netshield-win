//! Bypass policy for HTTPS inspection (banking, payment, Windows Update, Auth, Gaming/Anti-Cheat,
//! custom user domains, and automatic TLS certificate-pinning fallback).

use std::collections::HashSet;
use std::sync::RwLock;

use contracts::{BypassCategory, BypassEntry, BypassPolicy, TlsDecision};

/// Comprehensive supplemental built-in bypass rules merged with `AppConfig::bypass_entries`
/// so sensitive categories (banking, payment, Windows Update, MS/Google Auth, Steam/Games/Anti-Cheat)
/// are reliably bypassed out of the box.
pub fn supplemental_bypass_entries() -> Vec<BypassEntry> {
    let entries: &[(&str, BypassCategory, &str)] = &[
        // Additional Banking (DE / EU / International)
        ("*.consorsbank.de", BypassCategory::Banking, "Online-Banking"),
        ("*.comdirect.de", BypassCategory::Banking, "Online-Banking"),
        ("*.hypovereinsbank.de", BypassCategory::Banking, "Online-Banking"),
        ("*.targobank.de", BypassCategory::Banking, "Online-Banking"),
        ("*.vr.de", BypassCategory::Banking, "Online-Banking"),
        ("*.sparda.de", BypassCategory::Banking, "Online-Banking"),
        ("*.revolut.com", BypassCategory::Banking, "Online-Banking"),
        ("*.wise.com", BypassCategory::Banking, "Online-Banking"),
        // Additional Payment providers
        ("*.adyen.com", BypassCategory::Payment, "Zahlungsanbieter"),
        ("*.braintreegateway.com", BypassCategory::Payment, "Zahlungsanbieter"),
        ("*.visa.com", BypassCategory::Payment, "Zahlungsanbieter"),
        ("*.mastercard.com", BypassCategory::Payment, "Zahlungsanbieter"),
        ("*.applepay.apple.com", BypassCategory::Payment, "Zahlungsanbieter"),
        // Additional Windows Update & OS Trust / Telemetry-critical cert endpoints
        ("*.download.windowsupdate.com", BypassCategory::WindowsUpdate, "Windows Update"),
        ("ctldl.windowsupdate.com", BypassCategory::WindowsUpdate, "Windows Root Cert List"),
        ("*.mp.microsoft.com", BypassCategory::WindowsUpdate, "Windows Defender / Update"),
        ("*.ws.microsoft.com", BypassCategory::WindowsUpdate, "Windows Update"),
        ("*.msftconnecttest.com", BypassCategory::WindowsUpdate, "Windows Connectivity Check"),
        // Additional Microsoft & Google Auth
        ("*.msauth.net", BypassCategory::Auth, "Microsoft Auth"),
        ("*.msftauth.net", BypassCategory::Auth, "Microsoft Auth"),
        ("login.windows.net", BypassCategory::Auth, "Microsoft Auth"),
        ("*.accounts.google.com", BypassCategory::Auth, "Google Auth"),
        ("accounts.youtube.com", BypassCategory::Auth, "Google Auth"),
        // Additional Gaming & Anti-Cheat
        ("*.steamstatic.com", BypassCategory::GamingAntiCheat, "Steam"),
        ("*.valvesoftware.com", BypassCategory::GamingAntiCheat, "Steam / Valve"),
        ("*.battle.net", BypassCategory::GamingAntiCheat, "Battle.net"),
        ("*.blizzard.com", BypassCategory::GamingAntiCheat, "Blizzard"),
        ("*.riotgames.com", BypassCategory::GamingAntiCheat, "Riot Games / Vanguard"),
        ("*.pvp.net", BypassCategory::GamingAntiCheat, "Riot Games"),
        ("*.ea.com", BypassCategory::GamingAntiCheat, "EA"),
        ("*.ubisoft.com", BypassCategory::GamingAntiCheat, "Ubisoft"),
        ("*.xboxlive.com", BypassCategory::GamingAntiCheat, "Xbox Live"),
    ];

    entries
        .iter()
        .map(|(pattern, category, note)| BypassEntry {
            pattern: (*pattern).to_string(),
            category: *category,
            enabled: true,
            builtin: true,
            note: Some((*note).to_string()),
        })
        .collect()
}

/// Default bypass policy supporting exact domains, `*.domain.tld` and glob `*` wildcards
/// (case-insensitive), plus automatic TLS pinning fallback memory.
pub struct DefaultBypassPolicy {
    entries: RwLock<Vec<BypassEntry>>,
    pinning_fallbacks: RwLock<HashSet<String>>,
}

impl DefaultBypassPolicy {
    /// Creates a policy seeded with `entries` and augmented with supplemental built-in bypass rules
    /// (without duplicating existing patterns).
    pub fn new(mut entries: Vec<BypassEntry>) -> Self {
        let mut seen: HashSet<String> = entries
            .iter()
            .map(|e| Self::normalize(&e.pattern))
            .collect();

        for extra in supplemental_bypass_entries() {
            let key = Self::normalize(&extra.pattern);
            if seen.insert(key) {
                entries.push(extra);
            }
        }

        let mut pinning = HashSet::new();
        for entry in &entries {
            if entry.enabled && entry.category == BypassCategory::AutoPinningFallback {
                pinning.insert(Self::normalize(&entry.pattern));
            }
        }

        Self {
            entries: RwLock::new(entries),
            pinning_fallbacks: RwLock::new(pinning),
        }
    }

    /// Creates a policy containing strictly the provided entries (useful for targeted tests).
    pub fn from_exact_entries(entries: Vec<BypassEntry>) -> Self {
        Self {
            entries: RwLock::new(entries),
            pinning_fallbacks: RwLock::new(HashSet::new()),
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
        self.entries.read().unwrap().clone()
    }

    fn set_entries(&self, entries: Vec<BypassEntry>) {
        // Keep pinning_fallbacks synchronized with AutoPinningFallback entries if user edits list,
        // while preserving runtime pinning entries unless explicitly removed.
        let new_pinning: HashSet<String> = entries
            .iter()
            .filter(|e| e.enabled && e.category == BypassCategory::AutoPinningFallback)
            .map(|e| Self::normalize(&e.pattern))
            .collect();
        *self.entries.write().unwrap() = entries;
        *self.pinning_fallbacks.write().unwrap() = new_pinning;
    }

    fn record_pinning_failure(&self, host: &str) {
        let norm = Self::normalize(host);
        if norm.is_empty() {
            return;
        }
        self.pinning_fallbacks.write().unwrap().insert(norm.clone());

        let mut entries = self.entries.write().unwrap();
        if let Some(existing) = entries
            .iter_mut()
            .find(|e| Self::normalize(&e.pattern) == norm)
        {
            existing.enabled = true;
        } else {
            entries.push(BypassEntry {
                pattern: norm,
                category: BypassCategory::AutoPinningFallback,
                enabled: true,
                builtin: false,
                note: Some("Automatischer Fallback nach TLS-Pinning-Fehler".to_string()),
            });
        }
    }
}
