//! App-Katalog: Programme, die NetShieldWin ab Werk in Ruhe lässt (Spiele, Launcher, Chats,
//! Banking …). Einzige Quelle ist `data/app_profiles.json`; `config.json` speichert nur, welche
//! Profile ausgeschaltet wurden.

use std::collections::HashSet;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::{AppConfig, BypassCategory, BypassEntry, BASE_PROXY_OVERRIDE};

/// Obergrenze für die Windows-`ProxyOverride`-Liste; ältere WinINet-Dialoge schneiden sonst ab.
const MAX_PROXY_OVERRIDE_LEN: usize = 2000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppProfile {
    pub id: String,
    pub name: String,
    pub category: String,
    /// Jede Domain gilt inklusive aller Subdomains.
    pub domains: Vec<String>,
    /// Kleingeschriebene Dateinamen, z. B. `escapefromtarkov.exe`.
    pub processes: Vec<String>,
    /// Domains, die Windows ganz ohne Umweg über den lokalen Proxy verbindet.
    pub direct: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppCategory {
    pub id: String,
    pub name: String,
    pub bypass_category: BypassCategory,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppCatalog {
    pub browsers: Vec<String>,
    pub categories: Vec<AppCategory>,
    pub profiles: Vec<AppProfile>,
}

/// Profil inklusive Schalterstellung (DTO für das Dashboard).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppProfileState {
    #[serde(flatten)]
    pub profile: AppProfile,
    pub enabled: bool,
}

pub fn app_catalog() -> &'static AppCatalog {
    static CATALOG: OnceLock<AppCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str(include_str!("../data/app_profiles.json"))
            .expect("eingebetteter App-Katalog muss gültiges JSON sein")
    })
}

pub fn app_profile_states(config: &AppConfig) -> Vec<AppProfileState> {
    app_catalog()
        .profiles
        .iter()
        .map(|profile| AppProfileState {
            profile: profile.clone(),
            enabled: !config.disabled_app_profiles.contains(&profile.id),
        })
        .collect()
}

fn enabled_profiles(config: &AppConfig) -> impl Iterator<Item = &'static AppProfile> + '_ {
    app_catalog()
        .profiles
        .iter()
        .filter(|p| !config.disabled_app_profiles.contains(&p.id))
}

/// Vergleichsschlüssel: `*.Example.com.` und `example.com` meinen dieselbe Ausnahme.
pub fn bypass_key(pattern: &str) -> String {
    let lower = pattern.trim().trim_end_matches('.').to_ascii_lowercase();
    lower.strip_prefix("*.").unwrap_or(&lower).to_string()
}

pub fn is_catalog_domain(pattern: &str) -> bool {
    let key = bypass_key(pattern);
    app_catalog()
        .profiles
        .iter()
        .any(|p| p.domains.contains(&key))
}

/// Alle wirksamen Ausnahmen: aktive App-Profile plus eigene Einträge aus der Konfiguration.
/// Ein eigener Eintrag ersetzt den Katalog-Eintrag mit derselben Domain; so schaltet
/// `enabled: false` eine einzelne Standard-Ausnahme gezielt ab.
pub fn effective_bypass_entries(config: &AppConfig) -> Vec<BypassEntry> {
    let own: HashSet<String> = config
        .bypass_entries
        .iter()
        .map(|e| bypass_key(&e.pattern))
        .collect();
    let mut entries = config.bypass_entries.clone();
    for profile in enabled_profiles(config) {
        let category = app_catalog()
            .categories
            .iter()
            .find(|c| c.id == profile.category)
            .map_or(BypassCategory::App, |c| c.bypass_category);
        entries.extend(
            profile
                .domains
                .iter()
                .filter(|d| !own.contains(*d))
                .map(|domain| BypassEntry {
                    pattern: domain.clone(),
                    category,
                    enabled: true,
                    builtin: true,
                    note: Some(profile.name.clone()),
                }),
        );
    }
    entries
}

/// `(Dateiname, Profilname)` aller Programme aus aktiven Profilen.
pub fn exempt_processes(config: &AppConfig) -> Vec<(String, String)> {
    enabled_profiles(config)
        .flat_map(|p| p.processes.iter().map(|exe| (exe.clone(), p.name.clone())))
        .collect()
}

/// Baut die Windows-`ProxyOverride`-Liste aus Grundeinträgen, eigenen Einträgen und aktiven
/// Profilen. `*.x.de` trifft bei WinINet nicht `x.de`, deshalb stehen immer beide Formen drin.
pub fn effective_proxy_override(config: &AppConfig) -> String {
    let masked: HashSet<String> = config
        .bypass_entries
        .iter()
        .filter(|e| !e.enabled)
        .map(|e| bypass_key(&e.pattern))
        .collect();
    let mut seen = HashSet::new();
    let mut out = String::new();
    let mut push = |item: &str| {
        let item = item.trim();
        if item.is_empty()
            || item.eq_ignore_ascii_case("<local>")
            || !seen.insert(item.to_ascii_lowercase())
            || out.len() + item.len() + "<local>".len() + 1 > MAX_PROXY_OVERRIDE_LEN
        {
            return;
        }
        out.push_str(item);
        out.push(';');
    };

    BASE_PROXY_OVERRIDE.split(';').for_each(&mut push);
    config
        .settings
        .proxy_override
        .split(';')
        .for_each(&mut push);
    for domain in enabled_profiles(config).flat_map(|p| &p.direct) {
        if !masked.contains(domain) {
            push(domain);
            push(&format!("*.{domain}"));
        }
    }
    out.push_str("<local>");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_consistent() {
        let cat = app_catalog();
        assert!(cat.profiles.len() >= 100);
        let mut ids = HashSet::new();
        let mut domains = HashSet::new();
        let mut processes = HashSet::new();
        for p in &cat.profiles {
            assert!(ids.insert(&p.id), "doppelte ID {}", p.id);
            assert!(
                cat.categories.iter().any(|c| c.id == p.category),
                "{}",
                p.id
            );
            for d in &p.domains {
                assert!(domains.insert(d), "doppelte Domain {d}");
                assert_eq!(*d, bypass_key(d), "nicht normalisiert: {d}");
                assert!(d.contains('.'), "{d}");
            }
            for exe in &p.processes {
                assert!(processes.insert(exe), "doppeltes Programm {exe}");
                assert_eq!(*exe, exe.to_ascii_lowercase());
                assert!(
                    !cat.browsers.contains(exe),
                    "Browser darf nie ausgenommen sein: {exe}"
                );
            }
        }
        // Werbefinanzierte Seiten dürfen nie pauschal ausgenommen sein.
        for d in [
            "twitch.tv",
            "youtube.com",
            "google.com",
            "microsoft.com",
            "amazon.de",
        ] {
            assert!(!is_catalog_domain(d), "{d}");
        }
    }

    #[test]
    fn override_lists_apex_and_subdomains_within_limit() {
        let mut cfg = AppConfig::default();
        cfg.settings.proxy_override = "intranet.firma.de;<local>".into();
        let value = effective_proxy_override(&cfg);
        let items: Vec<&str> = value.split(';').collect();
        for item in [
            "localhost",
            "intranet.firma.de",
            "escapefromtarkov.com",
            "*.escapefromtarkov.com",
            "battleye.com",
            "irc.chat.twitch.tv",
            "discord.media",
        ] {
            assert!(items.contains(&item), "{item} fehlt");
        }
        // Kein Profil darf der Längengrenze zum Opfer fallen.
        for d in app_catalog().profiles.iter().flat_map(|p| &p.direct) {
            assert!(
                items.contains(&format!("*.{d}").as_str()),
                "{d} abgeschnitten"
            );
        }
        assert!(value.ends_with(";<local>") && value.len() <= MAX_PROXY_OVERRIDE_LEN);

        cfg.disabled_app_profiles.push("tarkov".into());
        assert!(!effective_proxy_override(&cfg).contains("escapefromtarkov"));
    }

    #[test]
    fn own_entry_masks_catalog_entry() {
        let mut cfg = AppConfig::default();
        cfg.bypass_entries.push(BypassEntry {
            pattern: "*.discord.com".into(),
            category: BypassCategory::App,
            enabled: false,
            builtin: true,
            note: None,
        });
        let entries = effective_bypass_entries(&cfg);
        let discord: Vec<_> = entries
            .iter()
            .filter(|e| bypass_key(&e.pattern) == "discord.com")
            .collect();
        assert_eq!(discord.len(), 1);
        assert!(!discord[0].enabled);
        assert!(!effective_proxy_override(&cfg).contains(";discord.com;"));
    }
}
