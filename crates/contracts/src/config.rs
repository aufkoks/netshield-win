use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::net::{DEFAULT_CONTROL_PIPE_NAME, DEFAULT_PROXY_PORT};

/// Zielspeicher für das öffentliche lokale Root-CA-Zertifikat.
/// Standard ist gemäß Projektentscheidung `LocalMachineRoot` (systemweit, per UAC-Helper).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaStoreScope {
    LocalMachineRoot,
    CurrentUserRoot,
}

impl Default for CaStoreScope {
    fn default() -> Self {
        Self::LocalMachineRoot
    }
}

impl CaStoreScope {
    pub const fn requires_uac(self) -> bool {
        matches!(self, Self::LocalMachineRoot)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub proxy_port: u16,
    pub auto_start_windows: bool,
    pub manage_system_proxy: bool,
    /// Kosmetisches Filtern (CSS-Injection): Standardmäßig EIN.
    pub cosmetic_filtering_enabled: bool,
    pub https_inspection_enabled: bool,
    /// Nur Webbrowser entschlüsseln. Andere Programme werden höchstens nach Domain gefiltert.
    pub browser_only_inspection: bool,
    pub ca_store_scope: CaStoreScope,
    pub list_update_interval_hours: u32,
    pub control_pipe_name: String,
    /// Zusätzliche eigene `ProxyOverride`-Einträge, mit `;` getrennt.
    pub proxy_override: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            proxy_port: DEFAULT_PROXY_PORT,
            auto_start_windows: false,
            manage_system_proxy: true,
            cosmetic_filtering_enabled: true,
            https_inspection_enabled: true,
            browser_only_inspection: true,
            ca_store_scope: CaStoreScope::LocalMachineRoot,
            list_update_interval_hours: 24,
            control_pipe_name: DEFAULT_CONTROL_PIPE_NAME.to_string(),
            proxy_override: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UserRuleKind {
    AllowDomain,
    BlockDomain,
    CustomAdblock,
    DisableCosmeticDomain,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserRule {
    pub id: String,
    pub kind: UserRuleKind,
    pub value: String,
    pub enabled: bool,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterListFormat {
    Adblock,
    Hosts,
    Auto,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterListEntry {
    pub id: String,
    pub name: String,
    pub url: String,
    pub format: FilterListFormat,
    pub enabled: bool,
    pub builtin: bool,
    pub rule_count: usize,
    pub last_updated: Option<DateTime<Utc>>,
    pub etag: Option<String>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BypassCategory {
    Banking,
    Payment,
    WindowsUpdate,
    Auth,
    GamingAntiCheat,
    App,
    UserCustom,
    AutoPinningFallback,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BypassEntry {
    pub pattern: String,
    pub category: BypassCategory,
    pub enabled: bool,
    pub builtin: bool,
    pub note: Option<String>,
}

pub const CURRENT_SCHEMA_VERSION: u32 = 6;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub schema_version: u32,
    pub settings: AppSettings,
    pub filter_lists: Vec<FilterListEntry>,
    pub user_rules: Vec<UserRule>,
    /// Nur eigene Ausnahmen. Die Standard-Ausnahmen kommen aus dem App-Katalog (`apps.rs`).
    pub bypass_entries: Vec<BypassEntry>,
    /// IDs der App-Profile, die ausgeschaltet wurden.
    pub disabled_app_profiles: Vec<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            settings: AppSettings::default(),
            filter_lists: default_filter_lists(),
            user_rules: Vec::new(),
            bypass_entries: Vec::new(),
            disabled_app_profiles: Vec::new(),
        }
    }
}

pub fn default_filter_lists() -> Vec<FilterListEntry> {
    vec![
        FilterListEntry {
            id: "easylist".to_string(),
            name: "EasyList".to_string(),
            url: "https://easylist.to/easylist/easylist.txt".to_string(),
            format: FilterListFormat::Adblock,
            enabled: true,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "easyprivacy".to_string(),
            name: "EasyPrivacy".to_string(),
            url: "https://easylist.to/easylist/easyprivacy.txt".to_string(),
            format: FilterListFormat::Adblock,
            enabled: true,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "easylist-germany".to_string(),
            name: "EasyList Germany".to_string(),
            url: "https://easylist.to/easylistgermany/easylistgermany.txt".to_string(),
            format: FilterListFormat::Adblock,
            enabled: true,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "hagezi-light".to_string(),
            name: "HaGeZi Multi Light".to_string(),
            url: "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/hosts/light.txt"
                .to_string(),
            format: FilterListFormat::Hosts,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "oisd-big".to_string(),
            name: "OISD Big".to_string(),
            url: "https://big.oisd.nl/".to_string(),
            format: FilterListFormat::Auto,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "ublock-filters".to_string(),
            name: "uBlock Origin – Filters".to_string(),
            url: "https://ublockorigin.github.io/uAssetsCDN/filters/filters.min.txt".to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "ublock-privacy".to_string(),
            name: "uBlock Origin – Privacy".to_string(),
            url: "https://ublockorigin.github.io/uAssetsCDN/filters/privacy.min.txt".to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "ublock-badware".to_string(),
            name: "uBlock Origin – Badware Risks".to_string(),
            url: "https://ublockorigin.github.io/uAssetsCDN/filters/badware.min.txt".to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "ublock-annoyances".to_string(),
            name: "uBlock Origin – Annoyances (Cookies & Popups)".to_string(),
            url: "https://ublockorigin.github.io/uAssetsCDN/filters/annoyances.min.txt"
                .to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "adguard-base".to_string(),
            name: "AdGuard Base Filter".to_string(),
            url: "https://filters.adtidy.org/extension/ublock/filters/2.txt".to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "adguard-tracking".to_string(),
            name: "AdGuard Tracking Protection".to_string(),
            url: "https://filters.adtidy.org/extension/ublock/filters/3.txt".to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "adguard-annoyances".to_string(),
            name: "AdGuard Annoyances (Cookies & Overlays)".to_string(),
            url: "https://filters.adtidy.org/extension/ublock/filters/14.txt".to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "adguard-german".to_string(),
            name: "AdGuard German Filter".to_string(),
            url: "https://filters.adtidy.org/extension/ublock/filters/6.txt".to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "easylist-cookie".to_string(),
            name: "EasyList Cookie Notices (Fanboy)".to_string(),
            url: "https://secure.fanboy.co.nz/fanboy-cookiemonster.txt".to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "fanboy-annoyance".to_string(),
            name: "Fanboy's Annoyance List".to_string(),
            url: "https://easylist.to/easylist/fanboy-annoyance.txt".to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "peter-lowe".to_string(),
            name: "Peter Lowe's Ad & Tracking List".to_string(),
            url: "https://pgl.yoyo.org/adservers/serverlist.php?hostformat=adblockplus&showintro=1&mimetype=plaintext"
                .to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "hagezi-pro".to_string(),
            name: "HaGeZi Multi PRO (Adblock)".to_string(),
            url: "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/adblock/pro.txt"
                .to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "hagezi-ultimate".to_string(),
            name: "HaGeZi Multi ULTIMATE (Aggressiv)".to_string(),
            url:
                "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/adblock/ultimate.txt"
                    .to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "hagezi-tif".to_string(),
            name: "HaGeZi Threat Intelligence (Malware/Phishing)".to_string(),
            url: "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/adblock/tif.txt"
                .to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "stevenblack-hosts".to_string(),
            name: "StevenBlack Unified Hosts (Adware + Malware)".to_string(),
            url: "https://raw.githubusercontent.com/StevenBlack/hosts/master/hosts".to_string(),
            format: FilterListFormat::Hosts,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
    ]
}

/// Standard-Datenverzeichnis: `%LOCALAPPDATA%\NetShieldWin`.
pub fn default_app_data_dir() -> PathBuf {
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local_app_data).join("NetShieldWin")
    } else if let Ok(home) = std::env::var("USERPROFILE") {
        PathBuf::from(home)
            .join("AppData")
            .join("Local")
            .join("NetShieldWin")
    } else {
        std::env::temp_dir().join("NetShieldWin")
    }
}
