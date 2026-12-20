use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use contracts::{
    default_bypass_entries, default_filter_lists, default_user_rules, AppConfig, ContractError,
    UserRuleKind, DEFAULT_PROXY_OVERRIDE,
};

pub const CONFIG_FILE_NAME: &str = "config.json";

#[derive(Debug, Clone)]
pub struct ConfigStore {
    path: PathBuf,
}

impl ConfigStore {
    pub fn in_dir(data_dir: &Path) -> Self {
        Self {
            path: data_dir.join(CONFIG_FILE_NAME),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load_or_default(&self) -> Result<AppConfig, ContractError> {
        if !self.path.exists() {
            let cfg = AppConfig::default();
            self.save(&cfg)?;
            return Ok(cfg);
        }
        let bytes = fs::read(&self.path)?;
        let mut cfg: AppConfig = serde_json::from_slice(&bytes)
            .map_err(|e| ContractError::ConfigError(format!("config.json ungültig: {e}")))?;

        // Nahtlose Migration: fehlende Builtin-Listen aus default_filter_lists() ergänzen,
        // ohne bestehende Aktivierungsstände, Regelzahlen, ETags oder eigene Listen zu überschreiben.
        let existing_ids: HashSet<String> =
            cfg.filter_lists.iter().map(|l| l.id.clone()).collect();
        let mut migrated = false;
        for builtin in default_filter_lists() {
            if !existing_ids.contains(&builtin.id) {
                cfg.filter_lists.push(builtin);
                migrated = true;
            }
        }

        // Einmalige Migration auf schema_version 4 (v1/v2/v3 -> v4):
        // Ergänzt fehlende Builtin-Bypass-Einträge (inkl. Spotify, Discord, TeamSpeak, Gaming,
        // Twitch-Chat, Windows-NCSI, Cloud/Passwort-Manager, Cloudflare Challenges/Access) und
        // fehlende AllowDomain-Einträge aus default_user_rules(), ohne spätere manuelle
        // Änderungen/Löschungen (ab v4) zu überschreiben.
        if cfg.schema_version < 4 {
            let existing_bypass: HashSet<String> = cfg
                .bypass_entries
                .iter()
                .map(|b| b.pattern.trim().to_ascii_lowercase())
                .collect();
            for entry in default_bypass_entries() {
                let key = entry.pattern.trim().to_ascii_lowercase();
                if !existing_bypass.contains(&key) {
                    cfg.bypass_entries.push(entry);
                }
            }

            let existing_domains: HashSet<String> = cfg
                .user_rules
                .iter()
                .filter(|r| matches!(r.kind, UserRuleKind::AllowDomain | UserRuleKind::BlockDomain))
                .map(|r| normalize_rule_domain(&r.value))
                .collect();
            for rule in default_user_rules() {
                let key = normalize_rule_domain(&rule.value);
                if !existing_domains.contains(&key) {
                    cfg.user_rules.push(rule);
                }
            }

            cfg.schema_version = 4;
            migrated = true;
        }

        // Einmalige Migration auf schema_version 5:
        // Ergänzt direkte Windows-ProxyOverride-Ausnahmen (0 ms Proxy-Hop für Discord VC,
        // TeamSpeak, Steam, Riot, Battle.net & Spotify) ohne eigene Einträge zu verlieren.
        if cfg.schema_version < 5 {
            let mut parts: Vec<String> = cfg
                .settings
                .proxy_override
                .split(';')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("<local>"))
                .collect();
            let mut seen: HashSet<String> =
                parts.iter().map(|s| s.to_ascii_lowercase()).collect();

            for item in DEFAULT_PROXY_OVERRIDE.split(';') {
                let trimmed = item.trim();
                if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("<local>") {
                    continue;
                }
                let lower = trimmed.to_ascii_lowercase();
                if seen.insert(lower) {
                    parts.push(trimmed.to_string());
                }
            }
            parts.push("<local>".to_string());
            cfg.settings.proxy_override = parts.join(";");
            cfg.schema_version = 5;
            migrated = true;
        }

        if migrated {
            self.save(&cfg)?;
        }

        Ok(cfg)
    }

    pub fn save(&self, config: &AppConfig) -> Result<(), ContractError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec_pretty(config)
            .map_err(|e| ContractError::ConfigError(format!("config.json serialisieren: {e}")))?;
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, bytes)?;
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}

fn normalize_rule_domain(raw: &str) -> String {
    raw.trim()
        .trim_end_matches('.')
        .to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use contracts::{FilterListEntry, FilterListFormat};
    use uuid::Uuid;

    #[test]
    fn migrates_missing_builtin_filter_lists_without_overwriting_existing_state() {
        let dir = std::env::temp_dir().join(format!("netshield-cfg-mig-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let store = ConfigStore::in_dir(&dir);

        let now = Utc::now();
        let mut old_cfg = AppConfig::default();
        // Simuliere alte config.json mit nur den ursprünglichen 5 Builtin-Listen + 1 eigenen Liste
        old_cfg.filter_lists.retain(|l| {
            matches!(
                l.id.as_str(),
                "easylist" | "easyprivacy" | "easylist-germany" | "hagezi-light" | "oisd-big"
            )
        });
        assert_eq!(old_cfg.filter_lists.len(), 5);

        let el = old_cfg
            .filter_lists
            .iter_mut()
            .find(|l| l.id == "easylist")
            .unwrap();
        el.enabled = false;
        el.rule_count = 74123;
        el.etag = Some("\"etag-easylist-v1\"".to_string());
        el.last_updated = Some(now);

        let hz = old_cfg
            .filter_lists
            .iter_mut()
            .find(|l| l.id == "hagezi-light")
            .unwrap();
        hz.enabled = true;
        hz.rule_count = 51200;
        hz.etag = Some("\"etag-hz\"".to_string());

        old_cfg.filter_lists.push(FilterListEntry {
            id: "custom-user-list".to_string(),
            name: "My Custom List".to_string(),
            url: "https://example.test/custom.txt".to_string(),
            format: FilterListFormat::Auto,
            enabled: true,
            builtin: false,
            rule_count: 42,
            last_updated: Some(now),
            etag: Some("\"etag-custom\"".to_string()),
            last_error: None,
        });
        store.save(&old_cfg).unwrap();

        let loaded = store.load_or_default().unwrap();
        assert_eq!(loaded.filter_lists.len(), 21);

        // Bestehende Werte blieben unberührt
        let loaded_el = loaded
            .filter_lists
            .iter()
            .find(|l| l.id == "easylist")
            .unwrap();
        assert!(!loaded_el.enabled);
        assert_eq!(loaded_el.rule_count, 74123);
        assert_eq!(loaded_el.etag.as_deref(), Some("\"etag-easylist-v1\""));
        assert_eq!(loaded_el.last_updated, Some(now));

        let loaded_hz = loaded
            .filter_lists
            .iter()
            .find(|l| l.id == "hagezi-light")
            .unwrap();
        assert!(loaded_hz.enabled);
        assert_eq!(loaded_hz.rule_count, 51200);
        assert_eq!(loaded_hz.etag.as_deref(), Some("\"etag-hz\""));

        let loaded_custom = loaded
            .filter_lists
            .iter()
            .find(|l| l.id == "custom-user-list")
            .unwrap();
        assert!(loaded_custom.enabled);
        assert_eq!(loaded_custom.rule_count, 42);
        assert_eq!(loaded_custom.etag.as_deref(), Some("\"etag-custom\""));

        // Neue Builtin-Listen wurden ergänzt (alle standardmäßig deaktiviert)
        let ublock = loaded
            .filter_lists
            .iter()
            .find(|l| l.id == "ublock-filters")
            .unwrap();
        assert!(!ublock.enabled);
        assert!(ublock.builtin);

        let sb = loaded
            .filter_lists
            .iter()
            .find(|l| l.id == "stevenblack-hosts")
            .unwrap();
        assert_eq!(sb.format, FilterListFormat::Hosts);
        assert!(!sb.enabled);

        // Migration wurde persistiert
        let reloaded_raw: AppConfig =
            serde_json::from_slice(&fs::read(store.path()).unwrap()).unwrap();
        assert_eq!(reloaded_raw.filter_lists.len(), 21);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn defaults_contain_no_duplicate_bypass_or_whitelist_entries() {
        let bypass = default_bypass_entries();
        let bypass_keys: HashSet<String> = bypass
            .iter()
            .map(|b| b.pattern.trim().to_ascii_lowercase())
            .collect();
        assert_eq!(bypass.len(), bypass_keys.len(), "Doppelte Bypass-Patterns gefunden");
        assert!(bypass.len() >= 100);
        // Nicht pauschal ganz *.twitch.tv im Bypass
        assert!(!bypass_keys.contains("*.twitch.tv"));

        let rules = default_user_rules();
        let rule_ids: HashSet<String> = rules.iter().map(|r| r.id.clone()).collect();
        let rule_domains: HashSet<String> = rules
            .iter()
            .map(|r| normalize_rule_domain(&r.value))
            .collect();
        assert_eq!(rules.len(), rule_ids.len(), "Doppelte Whitelist-IDs gefunden");
        assert_eq!(rules.len(), rule_domains.len(), "Doppelte Whitelist-Domains gefunden");
        assert_eq!(AppConfig::default().schema_version, 5);
    }

    #[test]
    fn migrates_v1_and_v2_to_v3_and_respects_user_deletion() {
        let dir = std::env::temp_dir().join(format!("netshield-cfg-v3-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let store = ConfigStore::in_dir(&dir);

        // 1. v1 -> v3 Migration mit eigener BlockDomain auf scdn.co
        let mut v1 = AppConfig {
            schema_version: 1,
            user_rules: vec![contracts::UserRule {
                id: "user-block-scdn".to_string(),
                kind: UserRuleKind::BlockDomain,
                value: "scdn.co".to_string(),
                enabled: true,
                note: Some("Bewusste Nutzerregel".to_string()),
            }],
            ..Default::default()
        };
        v1.bypass_entries
            .retain(|b| !b.pattern.contains("spotify") && !b.pattern.contains("discord") && !b.pattern.contains("riot"));
        store.save(&v1).unwrap();

        let migrated_v1 = store.load_or_default().unwrap();
        assert_eq!(migrated_v1.schema_version, 5);
        assert!(migrated_v1
            .settings
            .proxy_override
            .contains("*.discord.media"));
        assert!(migrated_v1
            .settings
            .proxy_override
            .ends_with("<local>"));

        for pattern in [
            "*.spotify.com",
            "*.scdn.co",
            "*.discord.com",
            "*.teamspeak.com",
            "*.riotgames.com",
            "*.battle.net",
            "irc-ws.chat.twitch.tv",
            "*.msftconnecttest.com",
            "*.1password.com",
            "*.bitwarden.com",
            "*.github.com",
            "challenges.cloudflare.com",
            "*.cloudflareaccess.com",
        ] {
            assert!(
                migrated_v1
                    .bypass_entries
                    .iter()
                    .any(|b| b.pattern == pattern && b.enabled && b.builtin),
                "Fehlender Bypass nach v1->v3: {pattern}"
            );
        }

        // Bestehende BlockDomain auf scdn.co darf nicht durch AllowDomain überschrieben werden
        assert!(!migrated_v1
            .user_rules
            .iter()
            .any(|r| r.id == "builtin-allow-scdn-co"));
        assert!(migrated_v1
            .user_rules
            .iter()
            .any(|r| r.id == "user-block-scdn" && r.kind == UserRuleKind::BlockDomain));

        for id in [
            "builtin-allow-spotify-com",
            "builtin-allow-discord-com",
            "builtin-allow-teamspeak-com",
            "builtin-allow-riotgames-com",
            "builtin-allow-twitch-irc-ws",
            "builtin-allow-msftconnecttest-com",
            "builtin-allow-1password-com",
            "builtin-allow-bitwarden-com",
            "builtin-allow-challenges-cloudflare-com",
            "builtin-allow-cloudflareaccess-com",
        ] {
            assert!(
                migrated_v1.user_rules.iter().any(|r| r.id == id && r.enabled),
                "Fehlende Whitelist nach v1->v3: {id}"
            );
        }

        // 2. v2 -> v3 Migration (Spotify bereits vorhanden, Discord/Gaming/Twitch fehlen noch)
        let mut v2 = AppConfig {
            schema_version: 2,
            ..Default::default()
        };
        v2.bypass_entries
            .retain(|b| !b.pattern.contains("discord") && !b.pattern.contains("twitch"));
        v2.user_rules
            .retain(|r| !r.id.contains("discord") && !r.id.contains("riotgames"));
        store.save(&v2).unwrap();

        let migrated_v2 = store.load_or_default().unwrap();
        assert_eq!(migrated_v2.schema_version, 5);
        assert!(migrated_v2
            .bypass_entries
            .iter()
            .any(|b| b.pattern == "*.discord.com"));
        assert!(migrated_v2
            .bypass_entries
            .iter()
            .any(|b| b.pattern == "irc-ws.chat.twitch.tv"));
        assert!(migrated_v2
            .user_rules
            .iter()
            .any(|r| r.id == "builtin-allow-discord-com"));
        assert!(migrated_v2
            .user_rules
            .iter()
            .any(|r| r.id == "builtin-allow-riotgames-com"));

        // 3. Nutzer löscht Regeln bei schema_version == 3 -> bleibt respektiert
        let mut edited = migrated_v2;
        edited
            .user_rules
            .retain(|r| r.id != "builtin-allow-discord-com");
        edited
            .bypass_entries
            .retain(|b| b.pattern != "*.discord.media");
        store.save(&edited).unwrap();

        let reloaded = store.load_or_default().unwrap();
        assert_eq!(reloaded.schema_version, 5);
        assert!(!reloaded
            .user_rules
            .iter()
            .any(|r| r.id == "builtin-allow-discord-com"));
        assert!(!reloaded
            .bypass_entries
            .iter()
            .any(|b| b.pattern == "*.discord.media"));

        let _ = fs::remove_dir_all(&dir);
    }
}
