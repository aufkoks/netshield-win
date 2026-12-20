//! Full `tokio-rustls` HTTPS MITM `ConnectHandler`.
//!
//! Flow for every `CONNECT host:port`:
//! 1. If `https_inspection_enabled == false`, or `BypassPolicy::decide(host, port)` returns
//!    `Passthrough`, or the local Root CA is not initialized/installed -> transparent TCP passthrough.
//! 2. Otherwise accept client TLS using a cached/generated leaf certificate for `host`.
//!    - If client rejects our leaf cert (certificate pinning / `UnknownCA` / `BadCertificate` alert),
//!      automatically call `bypass_policy.record_pinning_failure(host)` so subsequent connections
//!      bypass transparently!
//! 3. Serve decrypted HTTP/1.1 requests over client TLS via `hyper`:
//!    - Call `http_bridge.handle_decrypted_request(BridgedHttpRequest)` for filtering & telemetry.
//!    - If bridge returns a blocking/direct response (HTTP 403 / `x-netshield-blocked` / status != 100),
//!      immediately send it back to the client WITHOUT contacting upstream.
//!    - Otherwise forward over upstream `tokio-rustls` (`webpki-roots` + `rustls-native-certs`)
//!      and stream the response back to the client.

use std::convert::Infallible;
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use contracts::{
    BoxedStream, BridgedHttpRequest, BridgedHttpResponse, BypassPolicy, ConnectHandler,
    ContractError, DecryptedHttpBridge, TlsDecision,
};
use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper::header::{HeaderName, HeaderValue, CONNECTION, HOST, UPGRADE};
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode, Uri};
use hyper_util::rt::TokioIo;
use rustls::pki_types::ServerName;
use rustls::{AlertDescription, ClientConfig, RootCertStore};
use tokio::io::copy_bidirectional;
use tokio::net::TcpStream;
use tokio::sync::Mutex as AsyncMutex;
use tokio_rustls::{TlsAcceptor, TlsConnector, client::TlsStream as ClientTlsStream};
use tracing::{debug, info, warn};

use crate::bypass::DefaultBypassPolicy;
use crate::ca::LocalCertAuthority;
use crate::passthrough::transparent_tcp_tunnel;

type MitmBody = BoxBody<Bytes, hyper::Error>;

/// Builds the default upstream `rustls::ClientConfig` trusting both Mozilla (`webpki-roots`)
/// and Windows native root certificates (`rustls-native-certs`), speaking HTTP/1.1 ALPN.
pub fn build_default_upstream_tls_config() -> Result<Arc<ClientConfig>, ContractError> {
    let mut roots = RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());

    let native = rustls_native_certs::load_native_certs();
    let (added, ignored) = roots.add_parsable_certificates(native.certs);
    debug!(added, ignored, errors = native.errors.len(), "Native Windows Root-CAs für Upstream-TLS geladen");

    let provider = crate::ring_crypto_provider();
    let mut cfg = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| ContractError::TlsError(format!("Upstream ClientConfig-Protokolle: {e}")))?
        .with_root_certificates(roots)
        .with_no_client_auth();

    cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(Arc::new(cfg))
}

/// HTTPS MITM + safe passthrough fallback handler.
pub struct MitmConnectHandler {
    ca: Arc<LocalCertAuthority>,
    bypass_policy: Arc<dyn BypassPolicy>,
    https_inspection_enabled: bool,
    upstream_tls_config: Arc<ClientConfig>,
}

impl MitmConnectHandler {
    pub fn new(
        ca: Arc<LocalCertAuthority>,
        bypass_policy: Arc<dyn BypassPolicy>,
        https_inspection_enabled: bool,
    ) -> Result<Self, ContractError> {
        let upstream_tls_config = build_default_upstream_tls_config()?;
        Ok(Self {
            ca,
            bypass_policy,
            https_inspection_enabled,
            upstream_tls_config,
        })
    }

    /// Constructor allowing a custom upstream `rustls::ClientConfig` (e.g. trusting a local
    /// ephemeral test TLS server in unit tests).
    pub fn with_upstream_tls_config(
        ca: Arc<LocalCertAuthority>,
        bypass_policy: Arc<dyn BypassPolicy>,
        https_inspection_enabled: bool,
        upstream_tls_config: Arc<ClientConfig>,
    ) -> Self {
        Self {
            ca,
            bypass_policy,
            https_inspection_enabled,
            upstream_tls_config,
        }
    }

    fn is_pinning_or_cert_alert(err: &std::io::Error) -> bool {
        if let Some(inner) = err.get_ref() {
            if let Some(rustls::Error::AlertReceived(alert)) = inner.downcast_ref::<rustls::Error>() {
                return matches!(
                    alert,
                    AlertDescription::BadCertificate
                        | AlertDescription::UnsupportedCertificate
                        | AlertDescription::CertificateRevoked
                        | AlertDescription::CertificateExpired
                        | AlertDescription::CertificateUnknown
                        | AlertDescription::UnknownCA
                        | AlertDescription::AccessDenied
                        | AlertDescription::DecryptError
                );
            }
        }

        let msg = err.to_string().to_ascii_lowercase();
        msg.contains("unknownca")
            || msg.contains("unknown ca")
            || msg.contains("badcertificate")
            || msg.contains("bad certificate")
            || msg.contains("certificateunknown")
            || msg.contains("certificate unknown")
            || msg.contains("certificateexpired")
            || msg.contains("unsupportedcertificate")
    }
}

#[async_trait]
impl ConnectHandler for MitmConnectHandler {
    async fn handle_connect(
        &self,
        host: String,
        port: u16,
        client_stream: BoxedStream,
        http_bridge: Arc<dyn DecryptedHttpBridge>,
    ) -> Result<(), ContractError> {
        // 1. Global HTTPS inspection toggle
        if !self.https_inspection_enabled {
            debug!(%host, port, "HTTPS-Inspektion deaktiviert -> Passthrough");
            return transparent_tcp_tunnel(&host, port, client_stream).await;
        }

        // 2. Bypass policy (banking, payment, Windows Update, Auth, Gaming/Anti-Cheat, user, pinning)
        match self.bypass_policy.decide(&host, port) {
            TlsDecision::Passthrough { reason } => {
                debug!(%host, port, %reason, "BypassPolicy -> Passthrough");
                return transparent_tcp_tunnel(&host, port, client_stream).await;
            }
            TlsDecision::Inspect => {}
        }

        // 3. Safe fallback if local Root CA is not yet initialized or not installed in store
        if !self.ca.is_ready_for_mitm() {
            debug!(
                %host,
                port,
                "Lokale Root-CA nicht initialisiert oder nicht im Store -> sicherer Passthrough-Fallback"
            );
            return transparent_tcp_tunnel(&host, port, client_stream).await;
        }

        // 4. Obtain cached or freshly minted leaf ServerConfig for `host`
        let server_config = match self.ca.server_config_for_host(&host) {
            Ok(cfg) => cfg,
            Err(err) => {
                warn!(%host, port, error = %err, "Leaf-Zertifikat konnte nicht erstellt werden -> Passthrough");
                return transparent_tcp_tunnel(&host, port, client_stream).await;
            }
        };

        // 5. Perform client-side TLS handshake
        let acceptor = TlsAcceptor::from(server_config);
        let client_tls = match acceptor.accept(client_stream).await {
            Ok(stream) => stream,
            Err(err) => {
                if Self::is_pinning_or_cert_alert(&err) {
                    info!(
                        %host,
                        port,
                        error = %err,
                        "TLS-Zertifikat vom Client abgewiesen (Pinning / UnknownCA) -> Auto-Bypass aktiviert"
                    );
                    self.bypass_policy.record_pinning_failure(&host);
                } else {
                    debug!(%host, port, error = %err, "Client-TLS-Handshake fehlgeschlagen");
                }
                return Err(ContractError::TlsError(format!(
                    "Client-TLS-Handshake für {host}:{port} fehlgeschlagen: {err}"
                )));
            }
        };

        // 6. Serve decrypted HTTP/1.1 requests over the client TLS stream
        let upstream_sender: Arc<AsyncMutex<Option<hyper::client::conn::http1::SendRequest<Full<Bytes>>>>> =
            Arc::new(AsyncMutex::new(None));
        let upstream_tls_config = Arc::clone(&self.upstream_tls_config);
        let bypass_policy = Arc::clone(&self.bypass_policy);
        let target_host = Arc::new(host);

        let service = service_fn(move |req: Request<Incoming>| {
            let bridge = Arc::clone(&http_bridge);
            let upstream_sender = Arc::clone(&upstream_sender);
            let upstream_tls_config = Arc::clone(&upstream_tls_config);
            let bypass_policy = Arc::clone(&bypass_policy);
            let target_host = Arc::clone(&target_host);

            async move {
                let resp = handle_decrypted_http_request(
                    req,
                    &target_host,
                    port,
                    bridge,
                    bypass_policy,
                    upstream_sender,
                    upstream_tls_config,
                )
                .await;
                Ok::<Response<MitmBody>, Infallible>(resp)
            }
        });

        let io = TokioIo::new(client_tls);
        if let Err(err) = hyper::server::conn::http1::Builder::new()
            .keep_alive(true)
            .serve_connection(io, service)
            .with_upgrades()
            .await
        {
            debug!(error = %err, "Entschlüsselte HTTP/1.1-Verbindung beendet");
        }

        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
async fn handle_decrypted_http_request(
    mut req: Request<Incoming>,
    connect_host: &str,
    port: u16,
    http_bridge: Arc<dyn DecryptedHttpBridge>,
    bypass_policy: Arc<dyn BypassPolicy>,
    upstream_sender: Arc<AsyncMutex<Option<hyper::client::conn::http1::SendRequest<Full<Bytes>>>>>,
    upstream_tls_config: Arc<ClientConfig>,
) -> Response<MitmBody> {
    let is_upgrade = is_upgrade_request(req.headers());
    let client_on_upgrade = if is_upgrade {
        Some(hyper::upgrade::on(&mut req))
    } else {
        None
    };

    let (parts, incoming_body) = req.into_parts();
    let method = parts.method.clone();
    let path_and_query = parts
        .uri
        .path_and_query()
        .map(|pq| pq.as_str().to_string())
        .unwrap_or_else(|| "/".to_string());

    let effective_host = parts
        .headers
        .get(HOST)
        .and_then(|v| v.to_str().ok())
        .map(|raw| {
            let trimmed = raw.trim();
            if let Some(rest) = trimmed.strip_prefix('[') {
                rest.split(']').next().unwrap_or(connect_host).to_string()
            } else {
                trimmed
                    .rsplit_once(':')
                    .filter(|(_, p)| p.chars().all(|c| c.is_ascii_digit()))
                    .map(|(h, _)| h.to_string())
                    .unwrap_or_else(|| trimmed.to_string())
            }
        })
        .map(|h| DefaultBypassPolicy::normalize(&h))
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| DefaultBypassPolicy::normalize(connect_host));

    let full_url = if port == 443 {
        format!("https://{effective_host}{path_and_query}")
    } else {
        format!("https://{effective_host}:{port}{path_and_query}")
    };

    let body_bytes = match incoming_body.collect().await {
        Ok(collected) => collected.to_bytes(),
        Err(err) => {
            return plain_text_response(
                StatusCode::BAD_REQUEST,
                &format!("Request-Body Lesefehler: {err}"),
            );
        }
    };

    let bridged_headers: Vec<(String, String)> = parts
        .headers
        .iter()
        .filter_map(|(k, v)| v.to_str().ok().map(|s| (k.as_str().to_string(), s.to_string())))
        .collect();

    let bridged_req = BridgedHttpRequest {
        method: method.to_string(),
        url: full_url.clone(),
        host: effective_host.clone(),
        headers: bridged_headers,
        body: body_bytes.to_vec(),
    };

    // Consult proxy-core bridge for filtering & telemetry.
    match http_bridge.handle_decrypted_request(bridged_req).await {
        Ok(bridged_resp) => {
            let is_blocked = bridged_resp.status == StatusCode::FORBIDDEN.as_u16()
                || bridged_resp
                    .headers
                    .iter()
                    .any(|(k, _)| k.eq_ignore_ascii_case("x-netshield-blocked"));
            if is_blocked || bridged_resp.status != StatusCode::CONTINUE.as_u16() {
                debug!(%full_url, status = bridged_resp.status, "HTTPS-Request durch Bridge beantwortet/blockiert");
                return response_from_bridged(bridged_resp);
            }
        }
        Err(err) => {
            warn!(%full_url, error = %err, "DecryptedHttpBridge-Fehler");
            return plain_text_response(
                StatusCode::BAD_GATEWAY,
                &format!("Bridge-Fehler: {err}"),
            );
        }
    }

    // Handle WebSocket / HTTP Upgrade on a dedicated upstream TLS connection.
    if let Some(client_on_upgrade) = client_on_upgrade {
        return handle_upgrade_request(
            connect_host,
            port,
            &method,
            &path_and_query,
            &parts.headers,
            &effective_host,
            body_bytes,
            &full_url,
            &upstream_tls_config,
            client_on_upgrade,
        )
        .await;
    }

    // Forward to upstream HTTPS server via tokio-rustls.
    let mut guard = upstream_sender.lock().await;
    let mut attempted_reconnect = false;

    loop {
        if guard.is_none() {
            match open_upstream_http1(connect_host, port, &upstream_tls_config).await {
                Ok(sender) => *guard = Some(sender),
                Err(err) => {
                    warn!(%connect_host, port, error = %err, "Upstream-TLS-Verbindung fehlgeschlagen");
                    return plain_text_response(
                        StatusCode::BAD_GATEWAY,
                        &format!("Upstream-TLS-Fehler: {err}"),
                    );
                }
            }
        }

        let upstream_req = match build_upstream_request(
            &method,
            &path_and_query,
            &parts.headers,
            &effective_host,
            port,
            body_bytes.clone(),
            false,
        ) {
            Ok(r) => r,
            Err(err) => {
                return plain_text_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("Upstream-Request-Aufbau fehlgeschlagen: {err}"),
                );
            }
        };

        let sender = guard.as_mut().unwrap();
        if let Err(err) = sender.ready().await {
            *guard = None;
            if !attempted_reconnect {
                attempted_reconnect = true;
                debug!(%connect_host, port, error = %err, "Upstream-Verbindung geschlossen, öffne neu");
                continue;
            }
            return plain_text_response(
                StatusCode::BAD_GATEWAY,
                &format!("Upstream nicht bereit: {err}"),
            );
        }

        match sender.send_request(upstream_req).await {
            Ok(upstream_resp) => {
                let (resp_parts, resp_body) = upstream_resp.into_parts();
                let cf_mitigated =
                    is_cloudflare_challenge_or_waf(resp_parts.status, &resp_parts.headers);
                if cf_mitigated {
                    info!(
                        host = %effective_host,
                        status = resp_parts.status.as_u16(),
                        "Cloudflare-Challenge/WAF erkannt -> Auto-Bypass aktiviert (nächster Aufruf nutzt nativen Browser-TLS-Fingerprint)"
                    );
                    bypass_policy.record_pinning_failure(&effective_host);
                    if !connect_host.eq_ignore_ascii_case(&effective_host) {
                        bypass_policy.record_pinning_failure(connect_host);
                    }
                }
                let mut builder = Response::builder().status(resp_parts.status);
                for (name, val) in resp_parts.headers.iter() {
                    if is_hop_by_hop_header(name) {
                        continue;
                    }
                    builder = builder.header(name, val);
                }
                if cf_mitigated {
                    // Keep-Alive-MITM-Socket schließen, damit der nächste Request sofort den
                    // neuen Auto-Bypass (Passthrough mit echtem Browser-TLS) öffnet.
                    builder = builder.header("connection", "close");
                }
                return builder
                    .body(resp_body.boxed())
                    .unwrap_or_else(|_| {
                        plain_text_response(StatusCode::INTERNAL_SERVER_ERROR, "Response-Aufbau fehlgeschlagen")
                    });
            }
            Err(err) => {
                *guard = None;
                if !attempted_reconnect && err.is_closed() {
                    attempted_reconnect = true;
                    debug!(%connect_host, port, error = %err, "Upstream-KeepAlive geschlossen, wiederhole einmal");
                    continue;
                }
                warn!(%full_url, error = %err, "Upstream-HTTPS-Request fehlgeschlagen");
                return plain_text_response(
                    StatusCode::BAD_GATEWAY,
                    &format!("Upstream-HTTPS-Fehler: {err}"),
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn handle_upgrade_request(
    connect_host: &str,
    port: u16,
    method: &hyper::Method,
    path_and_query: &str,
    headers: &hyper::HeaderMap,
    effective_host: &str,
    body_bytes: Bytes,
    full_url: &str,
    upstream_tls_config: &Arc<ClientConfig>,
    client_on_upgrade: hyper::upgrade::OnUpgrade,
) -> Response<MitmBody> {
    let tls_stream = match connect_upstream_tls(connect_host, port, upstream_tls_config).await {
        Ok(s) => s,
        Err(err) => {
            warn!(%connect_host, port, error = %err, "Upstream-TLS-Verbindung für Upgrade fehlgeschlagen");
            return plain_text_response(
                StatusCode::BAD_GATEWAY,
                &format!("Upstream-TLS-Fehler: {err}"),
            );
        }
    };

    let (mut sender, conn) = match hyper::client::conn::http1::handshake(TokioIo::new(tls_stream)).await {
        Ok(pair) => pair,
        Err(err) => {
            warn!(%connect_host, port, error = %err, "Upstream HTTP/1.1-Handshake für Upgrade fehlgeschlagen");
            return plain_text_response(
                StatusCode::BAD_GATEWAY,
                &format!("Upstream HTTP/1.1-Handshake fehlgeschlagen: {err}"),
            );
        }
    };

    tokio::spawn(async move {
        if let Err(err) = conn.with_upgrades().await {
            debug!(error = %err, "Upstream Upgrade-Verbindungstreiber beendet");
        }
    });

    let upstream_req = match build_upstream_request(
        method,
        path_and_query,
        headers,
        effective_host,
        port,
        body_bytes,
        true,
    ) {
        Ok(r) => r,
        Err(err) => {
            return plain_text_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Upstream-Upgrade-Request-Aufbau fehlgeschlagen: {err}"),
            );
        }
    };

    let mut upstream_resp = match sender.send_request(upstream_req).await {
        Ok(r) => r,
        Err(err) => {
            warn!(%full_url, error = %err, "Upstream-Upgrade-Request fehlgeschlagen");
            return plain_text_response(
                StatusCode::BAD_GATEWAY,
                &format!("Upstream-Upgrade-Fehler: {err}"),
            );
        }
    };

    if upstream_resp.status() == StatusCode::SWITCHING_PROTOCOLS {
        let upstream_on_upgrade = hyper::upgrade::on(&mut upstream_resp);
        let url_for_log = full_url.to_string();

        // Spawn upgrade pump BEFORE returning 101 Switching Protocols to the client (Hyper v1 rule).
        tokio::spawn(async move {
            match tokio::try_join!(client_on_upgrade, upstream_on_upgrade) {
                Ok((client_upgraded, upstream_upgraded)) => {
                    let mut client_io = TokioIo::new(client_upgraded);
                    let mut upstream_io = TokioIo::new(upstream_upgraded);
                    if let Err(err) = copy_bidirectional(&mut client_io, &mut upstream_io).await {
                        debug!(url = %url_for_log, error = %err, "WebSocket-Tunnel beendet");
                    }
                }
                Err(err) => {
                    debug!(url = %url_for_log, error = %err, "HTTP-Upgrade-Handshake fehlgeschlagen");
                }
            }
        });

        let (resp_parts, _resp_body) = upstream_resp.into_parts();
        let mut builder = Response::builder().status(StatusCode::SWITCHING_PROTOCOLS);
        for (name, val) in resp_parts.headers.iter() {
            if is_upgrade_excluded_header(name) {
                continue;
            }
            builder = builder.header(name, val);
        }
        let empty_body = Full::new(Bytes::new())
            .map_err(|never| match never {})
            .boxed();
        return builder.body(empty_body).unwrap_or_else(|_| {
            plain_text_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "101-Response-Aufbau fehlgeschlagen",
            )
        });
    }

    // Upstream declined upgrade (e.g. 401/403/400/200): return its HTTP response normally.
    let (resp_parts, resp_body) = upstream_resp.into_parts();
    let mut builder = Response::builder().status(resp_parts.status);
    for (name, val) in resp_parts.headers.iter() {
        if is_hop_by_hop_header(name) {
            continue;
        }
        builder = builder.header(name, val);
    }
    builder.body(resp_body.boxed()).unwrap_or_else(|_| {
        plain_text_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Response-Aufbau fehlgeschlagen",
        )
    })
}

async fn connect_upstream_tls(
    host: &str,
    port: u16,
    tls_config: &Arc<ClientConfig>,
) -> Result<ClientTlsStream<TcpStream>, ContractError> {
    let connect_target = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };

    let tcp = TcpStream::connect(&connect_target).await.map_err(|e| {
        ContractError::TlsError(format!("Upstream TCP-Connect {connect_target}: {e}"))
    })?;

    let norm_sni = DefaultBypassPolicy::normalize(host);
    let server_name = ServerName::try_from(norm_sni.clone()).map_err(|e| {
        ContractError::TlsError(format!("Ungültiger SNI-Host '{norm_sni}': {e}"))
    })?;

    let connector = TlsConnector::from(Arc::clone(tls_config));
    connector.connect(server_name, tcp).await.map_err(|e| {
        ContractError::TlsError(format!("Upstream TLS-Handshake {connect_target}: {e}"))
    })
}

async fn open_upstream_http1(
    host: &str,
    port: u16,
    tls_config: &Arc<ClientConfig>,
) -> Result<hyper::client::conn::http1::SendRequest<Full<Bytes>>, ContractError> {
    let tls_stream = connect_upstream_tls(host, port, tls_config).await?;

    let (sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(tls_stream))
        .await
        .map_err(|e| ContractError::TlsError(format!("Upstream HTTP/1.1-Handshake: {e}")))?;

    tokio::spawn(async move {
        if let Err(err) = conn.await {
            debug!(error = %err, "Upstream HTTP/1.1-Verbindungstreiber beendet");
        }
    });

    Ok(sender)
}

fn build_upstream_request(
    method: &hyper::Method,
    path_and_query: &str,
    headers: &hyper::HeaderMap,
    effective_host: &str,
    port: u16,
    body: Bytes,
    preserve_upgrade_headers: bool,
) -> Result<Request<Full<Bytes>>, String> {
    let uri: Uri = path_and_query
        .parse()
        .map_err(|e| format!("Ungültige URI '{path_and_query}': {e}"))?;

    let mut builder = Request::builder().method(method.clone()).uri(uri);
    for (name, val) in headers.iter() {
        let skip = if preserve_upgrade_headers {
            is_upgrade_excluded_header(name)
        } else {
            is_hop_by_hop_header(name)
        };
        if skip {
            continue;
        }
        builder = builder.header(name, val);
    }

    if !headers.contains_key(HOST) {
        let host_header = if port == 443 {
            effective_host.to_string()
        } else {
            format!("{effective_host}:{port}")
        };
        if let Ok(hv) = HeaderValue::from_str(&host_header) {
            builder = builder.header(HOST, hv);
        }
    }

    builder
        .body(Full::new(body))
        .map_err(|e| format!("Request::body: {e}"))
}

pub(crate) fn is_upgrade_request(headers: &hyper::HeaderMap) -> bool {
    let has_upgrade = headers
        .get(UPGRADE)
        .and_then(|v| v.to_str().ok())
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    if !has_upgrade {
        return false;
    }
    headers.get_all(CONNECTION).iter().any(|val| {
        val.to_str()
            .ok()
            .map(|s| {
                s.split(',')
                    .any(|token| token.trim().eq_ignore_ascii_case("upgrade"))
            })
            .unwrap_or(false)
    })
}

fn is_upgrade_excluded_header(name: &HeaderName) -> bool {
    matches!(
        name.as_str(),
        "proxy-connection"
            | "keep-alive"
            | "proxy-authenticate"
            | "proxy-authorization"
            | "te"
            | "trailer"
            | "transfer-encoding"
    )
}

fn response_from_bridged(bridged: BridgedHttpResponse) -> Response<MitmBody> {
    let status = StatusCode::from_u16(bridged.status).unwrap_or(StatusCode::FORBIDDEN);
    let mut builder = Response::builder().status(status);
    for (k, v) in bridged.headers {
        if let (Ok(name), Ok(val)) = (
            HeaderName::from_bytes(k.as_bytes()),
            HeaderValue::from_str(&v),
        ) {
            builder = builder.header(name, val);
        }
    }
    let body = Full::new(Bytes::from(bridged.body))
        .map_err(|never| match never {})
        .boxed();
    builder.body(body).unwrap_or_else(|_| {
        plain_text_response(StatusCode::FORBIDDEN, "Blocked by NetShieldWin")
    })
}

fn plain_text_response(status: StatusCode, msg: &str) -> Response<MitmBody> {
    let body = Full::new(Bytes::from(msg.to_string()))
        .map_err(|never| match never {})
        .boxed();
    Response::builder()
        .status(status)
        .header("content-type", "text/plain; charset=utf-8")
        .body(body)
        .unwrap()
}

/// Erkennt Cloudflare-Managed-Challenges (`cf-mitigated: challenge`) und
/// Cloudflare-WAF-Blocks (`403`/`503` mit `server: cloudflare` + `cf-ray`),
/// die durch den Rustls-TLS-Fingerprint bei HTTPS-MITM ausgelöst werden können.
pub(crate) fn is_cloudflare_challenge_or_waf(
    status: StatusCode,
    headers: &hyper::HeaderMap,
) -> bool {
    if headers.contains_key("cf-mitigated") {
        return true;
    }
    if matches!(status, StatusCode::FORBIDDEN | StatusCode::SERVICE_UNAVAILABLE) {
        let is_cf_server = headers
            .get(hyper::header::SERVER)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_ascii_lowercase().contains("cloudflare"))
            .unwrap_or(false);
        let has_cf_ray = headers.contains_key("cf-ray");
        return is_cf_server && has_cf_ray;
    }
    false
}

fn is_hop_by_hop_header(name: &HeaderName) -> bool {
    matches!(
        name.as_str(),
        "connection"
            | "proxy-connection"
            | "keep-alive"
            | "proxy-authenticate"
            | "proxy-authorization"
            | "te"
            | "trailer"
            | "transfer-encoding"
            | "upgrade"
    )
}

#[cfg(test)]
mod cloudflare_tests {
    use super::*;

    #[test]
    fn detects_cloudflare_challenge_and_waf_blocks() {
        let mut h_challenge = hyper::HeaderMap::new();
        h_challenge.insert("cf-mitigated", HeaderValue::from_static("challenge"));
        assert!(is_cloudflare_challenge_or_waf(StatusCode::FORBIDDEN, &h_challenge));

        let mut h_waf = hyper::HeaderMap::new();
        h_waf.insert(hyper::header::SERVER, HeaderValue::from_static("cloudflare"));
        h_waf.insert("cf-ray", HeaderValue::from_static("8a1b2c3d4e5f-FRA"));
        assert!(is_cloudflare_challenge_or_waf(StatusCode::FORBIDDEN, &h_waf));
        assert!(is_cloudflare_challenge_or_waf(StatusCode::SERVICE_UNAVAILABLE, &h_waf));
        // Normale 200-OK-Antwort hinter Cloudflare darf KEINEN Auto-Bypass auslösen
        assert!(!is_cloudflare_challenge_or_waf(StatusCode::OK, &h_waf));

        // Nicht-Cloudflare 403 darf KEINEN Auto-Bypass auslösen
        let mut h_other = hyper::HeaderMap::new();
        h_other.insert(hyper::header::SERVER, HeaderValue::from_static("nginx"));
        assert!(!is_cloudflare_challenge_or_waf(StatusCode::FORBIDDEN, &h_other));
    }
}
