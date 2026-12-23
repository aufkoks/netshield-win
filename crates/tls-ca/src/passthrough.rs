//! Transparent bidirectional TCP passthrough tunnel for bypassed or non-MITM CONNECT traffic.

use std::sync::Arc;

use async_trait::async_trait;
use contracts::{BoxedStream, ConnectHandler, ContractError, DecryptedHttpBridge, TlsDecision};
use tokio::io::copy_bidirectional;
use tracing::debug;

use crate::net::connect_tcp;

/// Opens a direct TCP connection to `host:port` and copies bytes bidirectionally without TLS decryption.
pub async fn transparent_tcp_tunnel(
    host: &str,
    port: u16,
    mut client_stream: BoxedStream,
) -> Result<(), ContractError> {
    debug!(%host, port, "CONNECT-Passthrough-Tunnel wird aufgebaut");
    let mut upstream = connect_tcp(host, port)
        .await
        .map_err(|e| ContractError::TlsError(format!("Upstream-Connect {host}:{port}: {e}")))?;

    let _ = copy_bidirectional(&mut client_stream, &mut upstream).await;
    Ok(())
}

/// Pure passthrough `ConnectHandler` (always tunnels without decryption).
pub struct PassthroughConnectHandler;

#[async_trait]
impl ConnectHandler for PassthroughConnectHandler {
    fn plan(&self, _host: &str, _port: u16) -> TlsDecision {
        TlsDecision::Passthrough {
            reason: "inspection_off".to_string(),
        }
    }

    async fn handle_connect(
        &self,
        host: String,
        port: u16,
        client_stream: BoxedStream,
        _decision: TlsDecision,
        _http_bridge: Arc<dyn DecryptedHttpBridge>,
    ) -> Result<(), ContractError> {
        transparent_tcp_tunnel(&host, port, client_stream).await
    }
}
