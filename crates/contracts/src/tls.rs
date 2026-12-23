use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncWrite};

use crate::{BypassEntry, CaStoreScope, ContractError, HtmlTransformResult};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaStatus {
    pub initialized: bool,
    pub installed_in_store: bool,
    pub store_scope: CaStoreScope,
    pub subject: String,
    pub thumbprint_sha256: Option<String>,
    pub cert_path: Option<PathBuf>,
    pub not_after: Option<DateTime<Utc>>,
    pub requires_uac_for_store_ops: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum TlsDecision {
    Passthrough { reason: String },
    Inspect,
}

/// Kombinierter Async-Stream-Trait für `BoxedStream`.
pub trait AsyncIo: AsyncRead + AsyncWrite {}
impl<T: AsyncRead + AsyncWrite + ?Sized> AsyncIo for T {}

pub type BoxedStream = Pin<Box<dyn AsyncIo + Send + Unpin>>;

/// Entschlüsselter HTTP-Request aus `tls-ca` an `proxy-core`,
/// ohne `tls-ca` direkt an `hyper`-Internals zu koppeln.
#[derive(Debug, Clone)]
pub struct BridgedHttpRequest {
    pub method: String,
    pub url: String,
    pub host: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct BridgedHttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

#[async_trait]
pub trait DecryptedHttpBridge: Send + Sync {
    async fn handle_decrypted_request(
        &self,
        req: BridgedHttpRequest,
    ) -> Result<BridgedHttpResponse, ContractError>;

    /// Meldet eine an den Zielserver weitergeleitete Anfrage, sobald ihr Ergebnis feststeht.
    /// `status` ist `None`, wenn der Zielserver nicht erreichbar war.
    fn complete_request(
        &self,
        _method: &str,
        _host: &str,
        _url: &str,
        _status: Option<u16>,
        _cosmetic_applied: bool,
    ) {
    }

    /// Ob HTML-Antworten überhaupt umgeschrieben werden (sonst werden sie direkt gestreamt).
    fn wants_html(&self) -> bool {
        false
    }

    fn transform_html(
        &self,
        _url: &str,
        _content_type: &str,
        _content_encoding: Option<&str>,
        body: Vec<u8>,
    ) -> HtmlTransformResult {
        HtmlTransformResult::unchanged(body)
    }

    /// Meldet eine Verbindung, die trotz geplanter Prüfung unverändert durchgeleitet wurde.
    fn record_tunnel(&self, _host: &str, _port: u16, _reason: &str) {}
}

#[async_trait]
pub trait CertAuthority: Send + Sync {
    fn status(&self) -> CaStatus;
    async fn ensure_initialized(&self) -> Result<CaStatus, ContractError>;
    async fn install_to_windows_store(&self) -> Result<CaStatus, ContractError>;
    async fn uninstall_from_windows_store(&self) -> Result<CaStatus, ContractError>;
}

pub trait BypassPolicy: Send + Sync {
    fn decide(&self, host: &str, port: u16) -> TlsDecision;
    fn list_entries(&self) -> Vec<BypassEntry>;
    fn set_entries(&self, entries: Vec<BypassEntry>);
    fn record_pinning_failure(&self, host: &str);
    /// Vergisst automatisch gelernte Ausnahmen für `host`.
    fn forget_pinning_failure(&self, host: &str);
}

#[async_trait]
pub trait ConnectHandler: Send + Sync {
    /// Entscheidet vorab, ob eine Verbindung entschlüsselt oder durchgeleitet wird.
    fn plan(&self, host: &str, port: u16) -> TlsDecision;

    fn set_https_inspection(&self, _enabled: bool) {}

    /// Führt die mit `plan` (oder vom Proxy strenger) getroffene Entscheidung aus.
    async fn handle_connect(
        &self,
        host: String,
        port: u16,
        client_stream: BoxedStream,
        decision: TlsDecision,
        http_bridge: Arc<dyn DecryptedHttpBridge>,
    ) -> Result<(), ContractError>;
}

#[derive(Clone)]
pub struct TlsStack {
    pub cert_authority: Arc<dyn CertAuthority>,
    pub bypass_policy: Arc<dyn BypassPolicy>,
    pub connect_handler: Arc<dyn ConnectHandler>,
}
