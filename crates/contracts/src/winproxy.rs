use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::{ContractError, LoopbackAddr};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProxySnapshot {
    pub proxy_enable: Option<u32>,
    pub proxy_server: Option<String>,
    pub proxy_override: Option<String>,
    pub captured_at: DateTime<Utc>,
}

impl ProxySnapshot {
    pub fn disabled() -> Self {
        Self {
            proxy_enable: Some(0),
            proxy_server: None,
            proxy_override: None,
            captured_at: Utc::now(),
        }
    }
}

pub trait SystemProxyManager: Send + Sync {
    fn capture_snapshot(&self) -> Result<ProxySnapshot, ContractError>;
    fn enable_proxy(&self, addr: LoopbackAddr, bypass_list: &str) -> Result<(), ContractError>;
    fn restore_snapshot(&self, snapshot: &ProxySnapshot) -> Result<(), ContractError>;
    fn emergency_disable(&self) -> Result<(), ContractError>;
}
