use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use contracts::{
    bypass_key, default_filter_lists, is_catalog_domain, AppConfig, BypassCategory, BypassEntry,
    ContractError, CURRENT_SCHEMA_VERSION, DEFAULT_CONTROL_PIPE_NAME, OLD_CONTROL_PIPE_NAME,
};
use tracing::warn;

use crate::legacy::{BUILTIN_ALLOW_PREFIX, BYPASS_PATTERNS_V5, PROXY_OVERRIDE_V5};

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
        let mut cfg: AppConfig = match serde_json::from_slice(&bytes) {
            Ok(cfg) => cfg,
            Err(err) => {
                // Eine kaputte Datei (z. B. nach Stromausfall) darf den Start nicht verhindern.
                let broken = self.path.with_extension("defekt.json");
                warn!(error = %err, backup = %broken.display(), "config.json unlesbar, starte mit Standardwerten");
                fs::rename(&self.path, &broken)?;
                let cfg = AppConfig::default();
                self.save(&cfg)?;
                return Ok(cfg);
            }
        };

        // Nahtlose Migration: fehlende Builtin-Listen aus default_filter_lists() ergänzen,
        // ohne bestehende Aktivierungsstände, Regelzahlen, ETags oder eigene Listen zu überschreiben.
        let existing_ids: HashSet<String> = cfg.filter_lists.iter().map(|l| l.id.clone()).collect();
        let mut migrated = false;
        for builtin in default_filter_lists() {
            if !existing_ids.contains(&builtin.id) {
                cfg.filter_lists.push(builtin);
                migrated = true;
            }
        }

        if cfg.schema_version < CURRENT_SCHEMA_VERSION {
            migrate_to_app_catalog(&mut cfg);
            migrated = true;
        }

        if cfg.settings.control_pipe_name == OLD_CONTROL_PIPE_NAME {
            cfg.settings.control_pipe_name = DEFAULT_CONTROL_PIPE_NAME.to_string();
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
        // Erst vollständig auf die Platte, dann umbenennen: sonst droht nach Stromausfall eine leere Datei.
        let mut file = fs::File::create(&tmp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}

/// Schema 6: Die Werks-Ausnahmen und die mitgelieferte Whitelist wandern in den App-Katalog.
/// `config.json` behält nur eigene Einträge und bewusst abgewählte Werks-Ausnahmen.
fn migrate_to_app_catalog(cfg: &mut AppConfig) {
    let legacy: HashSet<String> = BYPASS_PATTERNS_V5.iter().map(|p| bypass_key(p)).collect();
    let active: HashSet<String> = cfg
        .bypass_entries
        .iter()
        .filter(|e| e.enabled)
        .map(|e| bypass_key(&e.pattern))
        .collect();
    cfg.bypass_entries
        .retain(|e| !e.builtin && !is_catalog_domain(&e.pattern));

    // Vor Schema 4 hieß „fehlt“ nur „gab es noch nicht“. Erst danach war es eine Entscheidung.
    if cfg.schema_version >= 4 {
        let mut removed: Vec<_> = legacy.difference(&active).cloned().collect();
        removed.sort();
        cfg.bypass_entries
            .extend(removed.into_iter().map(disabled_builtin));
    }

    cfg.user_rules
        .retain(|r| !r.id.starts_with(BUILTIN_ALLOW_PREFIX));

    let own_override: Vec<&str> = cfg
        .settings
        .proxy_override
        .split(';')
        .map(str::trim)
        .filter(|item| {
            !item.is_empty()
                && !PROXY_OVERRIDE_V5
                    .iter()
                    .any(|v5| v5.eq_ignore_ascii_case(item))
        })
        .collect();
    cfg.settings.proxy_override = own_override.join(";");
    cfg.schema_version = CURRENT_SCHEMA_VERSION;
}

/// Eintrag, der eine Werks-Ausnahme gezielt abschaltet.
pub(crate) fn disabled_builtin(domain: String) -> BypassEntry {
    BypassEntry {
        pattern: domain,
        category: BypassCategory::UserCustom,
        enabled: false,
        builtin: true,
        note: Some("Standard-Ausnahme abgeschaltet".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use contracts::{FilterListEntry, FilterListFormat, UserRule, UserRuleKind};
    use uuid::Uuid;

    #[test]
    fn migrates_missing_builtin_filter_lists_without_overwriting_existing_state() {
        let dir = std::env::temp_dir().join(format!("nopane-cfg-mig-{}", Uuid::new_v4()));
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
    fn catalog_covers_every_legacy_bypass() {
        for pattern in BYPASS_PATTERNS_V5 {
            let covered = contracts::effective_bypass_entries(&AppConfig::default())
                .iter()
                .any(|e| {
                    let (new, old) = (bypass_key(&e.pattern), bypass_key(pattern));
                    old == new || old.ends_with(&format!(".{new}"))
                });
            assert!(covered, "{pattern} fehlt im App-Katalog");
        }
    }

    fn entry(pattern: &str, builtin: bool) -> BypassEntry {
        BypassEntry {
            pattern: pattern.to_string(),
            category: BypassCategory::Auth,
            enabled: true,
            builtin,
            note: None,
        }
    }

    fn v5_config() -> AppConfig {
        let mut cfg = AppConfig {
            schema_version: 5,
            bypass_entries: BYPASS_PATTERNS_V5.iter().map(|p| entry(p, true)).collect(),
            user_rules: ["builtin-allow-discord-com", "eigene-regel"]
                .map(|id| UserRule {
                    id: id.to_string(),
                    kind: UserRuleKind::AllowDomain,
                    value: "example.org".to_string(),
                    enabled: true,
                    note: None,
                })
                .to_vec(),
            ..Default::default()
        };
        cfg.settings.proxy_override = format!("intranet.firma.de;{}", PROXY_OVERRIDE_V5.join(";"));
        cfg
    }

    #[test]
    fn migrates_v5_to_catalog_and_keeps_user_decisions() {
        let dir = std::env::temp_dir().join(format!("nopane-cfg-v6-{}", Uuid::new_v4()));
        let store = ConfigStore::in_dir(&dir);

        let mut v5 = v5_config();
        v5.bypass_entries.retain(|e| e.pattern != "*.discord.media");
        v5.bypass_entries.push(entry("meine-firma.example", false));
        store.save(&v5).unwrap();

        let cfg = store.load_or_default().unwrap();
        assert_eq!(cfg.schema_version, CURRENT_SCHEMA_VERSION);
        // Übrig bleiben nur die eigene Ausnahme und die bewusst gelöschte Werks-Ausnahme.
        let left: Vec<_> = cfg
            .bypass_entries
            .iter()
            .map(|e| (e.pattern.as_str(), e.enabled))
            .collect();
        assert_eq!(
            left,
            [("meine-firma.example", true), ("discord.media", false)]
        );
        assert_eq!(cfg.user_rules.len(), 1);
        assert_eq!(cfg.user_rules[0].id, "eigene-regel");
        assert_eq!(cfg.settings.proxy_override, "intranet.firma.de");
        assert!(cfg.settings.browser_only_inspection);

        // Zweites Laden ändert nichts mehr.
        let before = fs::read(store.path()).unwrap();
        store.load_or_default().unwrap();
        assert_eq!(before, fs::read(store.path()).unwrap());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn old_installations_get_missing_defaults_instead_of_tombstones() {
        let mut v1 = AppConfig {
            schema_version: 1,
            ..Default::default()
        };
        migrate_to_app_catalog(&mut v1);
        assert!(v1.bypass_entries.is_empty());
    }

    #[test]
    fn broken_or_incomplete_config_never_blocks_the_start() {
        let dir = std::env::temp_dir().join(format!("nopane-cfg-broken-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let store = ConfigStore::in_dir(&dir);

        fs::write(store.path(), b"{ kaputt").unwrap();
        let cfg = store.load_or_default().unwrap();
        assert_eq!(cfg.schema_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(
            fs::read(dir.join("config.defekt.json")).unwrap(),
            b"{ kaputt"
        );

        fs::write(
            store.path(),
            br#"{"schema_version":6,"settings":{"proxy_port":9001}}"#,
        )
        .unwrap();
        let cfg = store.load_or_default().unwrap();
        assert_eq!(cfg.settings.proxy_port, 9001);
        assert_eq!(cfg.filter_lists.len(), default_filter_lists().len());
        let _ = fs::remove_dir_all(&dir);
    }
}
