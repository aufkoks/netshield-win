use serde::{Deserialize, Serialize};

use crate::{AppStatus, DomainStats, TrafficEvent};

/// Maximale Größe einer einzelnen JSON-IPC-Nachricht über die Named Pipe (1 MiB).
pub const MAX_IPC_FRAME_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ControlCommand {
    Ping,
    GetStatus,
    StartProtection,
    StopProtection,
    Pause {
        duration_secs: u64,
    },
    Resume,
    QuickAllowDomain {
        domain: String,
    },
    QuickBlockDomain {
        domain: String,
    },
    RemoveDomainRules {
        domain: String,
    },
    AddBypassDomain {
        domain: String,
    },
    RemoveBypassDomain {
        domain: String,
    },
    SetDomainCosmeticDisabled {
        domain: String,
        disabled: bool,
    },
    GetDomainStats {
        domain: String,
    },
    RecentEvents {
        limit: usize,
        domain_filter: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum ControlPayload {
    Pong { version: String },
    Status(AppStatus),
    DomainStats(DomainStats),
    Events(Vec<TrafficEvent>),
    Ack,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlRequest {
    pub id: String,
    pub command: ControlCommand,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlResponse {
    pub id: String,
    pub ok: bool,
    pub payload: Option<ControlPayload>,
    pub error: Option<String>,
}

impl ControlResponse {
    pub fn ok(id: impl Into<String>, payload: ControlPayload) -> Self {
        Self {
            id: id.into(),
            ok: true,
            payload: Some(payload),
            error: None,
        }
    }

    pub fn err(id: impl Into<String>, error: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            ok: false,
            payload: None,
            error: Some(error.into()),
        }
    }
}
