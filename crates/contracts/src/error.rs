use thiserror::Error;

#[derive(Debug, Error)]
pub enum ContractError {
    #[error("Ungültige Adresse: {0}")]
    InvalidAddress(String),

    #[error("Proxy-Fehler: {0}")]
    ProxyError(String),

    #[error("Windows-Systemproxy-Fehler: {0}")]
    SystemProxyError(String),

    #[error("Filter-Engine-Fehler: {0}")]
    FilterError(String),

    #[error("TLS/CA-Fehler: {0}")]
    TlsError(String),

    #[error("Konfigurationsfehler: {0}")]
    ConfigError(String),

    #[error("IPC-Fehler: {0}")]
    IpcError(String),

    #[error("In diesem Meilenstein noch nicht implementiert: {0}")]
    NotSupported(String),

    #[error("I/O-Fehler: {0}")]
    Io(#[from] std::io::Error),
}
