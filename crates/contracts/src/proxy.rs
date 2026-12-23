use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::{CaStatus, FilterStats, LoopbackAddr};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ProtectionMode {
    Running,
    Paused { until: DateTime<Utc> },
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrafficDisposition {
    Allowed,
    Blocked,
    Bypassed,
    PausedAllow,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrafficEvent {
    pub id: u64,
    pub timestamp: DateTime<Utc>,
    pub method: String,
    pub host: String,
    pub url: String,
    pub is_https: bool,
    pub disposition: TrafficDisposition,
    pub matched_rule: Option<String>,
    pub list_id: Option<String>,
    pub status_code: Option<u16>,
    pub cosmetic_applied: bool,
    /// Dateiname des anfragenden Programms, falls ermittelbar (z. B. `chrome.exe`).
    #[serde(default)]
    pub process: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProxyStats {
    pub total_requests: u64,
    pub blocked_requests: u64,
    pub allowed_requests: u64,
    pub bypassed_connections: u64,
    pub paused_allowed_requests: u64,
    pub error_requests: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DomainStats {
    pub domain: String,
    pub total_requests: u64,
    pub blocked_requests: u64,
    pub allowed_requests: u64,
    pub bypassed_connections: u64,
    pub is_whitelisted: bool,
    pub is_blocked_by_user: bool,
    pub is_bypassed: bool,
    pub cosmetic_disabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppStatus {
    pub mode: ProtectionMode,
    pub bind_addr: Option<LoopbackAddr>,
    pub system_proxy_active: bool,
    pub cosmetic_filtering_enabled: bool,
    pub https_inspection_enabled: bool,
    pub recovered_stale_proxy: bool,
    pub proxy_stats: ProxyStats,
    pub filter_stats: FilterStats,
    pub ca_status: CaStatus,
}
