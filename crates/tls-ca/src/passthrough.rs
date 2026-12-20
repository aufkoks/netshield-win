//! Transparent bidirectional TCP passthrough tunnel for bypassed or non-MITM CONNECT traffic.

use std::sync::Arc;

use async_trait::async_trait;
use contracts::{BoxedStream, ConnectHandler, ContractError, DecryptedHttpBridge};
use tokio::io::copy_bidirectional;
use tokio::net::TcpStream;
use tracing::debug;

/// Opens a direct TCP connection to `host:port` and copies bytes bidirectionally without TLS decryption.
pub async fn transparent_tcp_tunnel(
    host: &str,
    port: u16,
    mut client_stream: BoxedStream,
) -> Result<(), ContractError> {
    let target = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    debug!(%target, "CONNECT-Passthrough-Tunnel wird aufgebaut");
    let mut upstream = TcpStream::connect(&target)
        .await
        .map_err(|e| ContractError::TlsError(format!("Upstream-Connect {target}: {e}")))?;

    let _ = copy_bidirectional(&mut client_stream, &mut upstream).await;
    Ok(())
}

/// Pure passthrough `ConnectHandler` (always tunnels without decryption).
pub struct PassthroughConnectHandler;

#[async_trait]
impl ConnectHandler for PassthroughConnectHandler {
    async fn handle_connect(
        &self,
        host: String,
        port: u16,
        client_stream: BoxedStream,
        _http_bridge: Arc<dyn DecryptedHttpBridge>,
    ) -> Result<(), ContractError> {
        transparent_tcp_tunnel(&host, port, client_stream).await
    }
}
