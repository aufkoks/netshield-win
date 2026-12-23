use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use contracts::{
    BridgedHttpRequest, BridgedHttpResponse, BypassPolicy, ContractError, DecryptedHttpBridge,
    FilterEngine, FilterRequest, HtmlTransformResult, ResourceType, TlsDecision,
    TrafficDisposition,
};
use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt, Full};
use hyper::body::{Body, Incoming};
use hyper::header::{
    HeaderName, HeaderValue, ACCEPT_ENCODING, CONTENT_ENCODING, CONTENT_LENGTH, CONTENT_TYPE, HOST,
};
use hyper::{HeaderMap, Method, Request, Response, StatusCode, Uri};
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::client::legacy::Client;
use hyper_util::rt::TokioExecutor;
use tracing::{debug, warn};

use crate::client::{ClientClass, ClientInfo};
use crate::connect_handler::connect_url;
use crate::telemetry::{normalize_domain, EventRecord, Telemetry};

/// Größere HTML-Seiten werden unverändert gestreamt.
const MAX_HTML_BYTES: u64 = 8 * 1024 * 1024;

pub type ProxyBody = BoxBody<Bytes, hyper::Error>;
pub type UpstreamClient = Client<HttpConnector, ProxyBody>;

pub fn full_body(bytes: Bytes) -> ProxyBody {
    Full::new(bytes).map_err(|never| match never {}).boxed()
}

pub fn build_upstream_client() -> UpstreamClient {
    let mut connector = HttpConnector::new();
    connector.enforce_http(true);
    connector.set_nodelay(true);
    connector.set_connect_timeout(Some(Duration::from_secs(15)));
    Client::builder(TokioExecutor::new()).build(connector)
}

#[derive(Clone)]
pub struct HttpPipeline {
    pub filter_engine: Arc<dyn FilterEngine>,
    pub bypass_policy: Arc<dyn BypassPolicy>,
    pub telemetry: Arc<Telemetry>,
    pub paused: Arc<AtomicBool>,
    pub listen_port: u16,
    pub client: UpstreamClient,
}

/// Ergebnis der Filterprüfung für eine Anfrage oder Verbindung.
#[derive(Debug, Clone)]
pub enum Verdict {
    Allowed {
        rule: Option<String>,
        list_id: Option<String>,
    },
    Blocked {
        rule: Option<String>,
        list_id: Option<String>,
    },
    /// Ausgenommen (App-Profil, eigene Ausnahme): weder blockieren noch verändern.
    Exempt {
        reason: String,
    },
    Paused,
}

impl HttpPipeline {
    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    pub fn is_self_loop(&self, host: &str, port: u16) -> bool {
        let norm = normalize_domain(host);
        port == self.listen_port && matches!(norm.as_str(), "127.0.0.1" | "localhost" | "::1")
    }

    /// Reihenfolge: Pause > eigene Sperre > Ausnahme > Filterlisten. Eigene Sperren gewinnen
    /// immer, Filterlisten dagegen nie gegen eine Ausnahme.
    pub fn judge(
        &self,
        client: &ClientInfo,
        host: &str,
        port: u16,
        url: &str,
        source_url: Option<String>,
        resource_type: ResourceType,
    ) -> Verdict {
        if self.is_paused() {
            return Verdict::Paused;
        }
        let decision = self.filter_engine.evaluate(&FilterRequest {
            url: url.to_string(),
            host: host.to_string(),
            source_url,
            resource_type,
        });
        let by_user = matches!(
            decision.list_id.as_deref(),
            Some("user-block" | "user-custom")
        );
        if !(decision.is_blocked() && by_user) {
            if let ClientClass::Exempt { profile } = &client.class {
                return Verdict::Exempt {
                    reason: format!("app:{profile}"),
                };
            }
            if let TlsDecision::Passthrough { reason } = self.bypass_policy.decide(host, port) {
                // Automatisch erkanntes Zertifikat-Pinning verhindert nur das Entschlüsseln. Ein
                // Tracker darf sich damit nicht selbst von den Filterlisten befreien.
                if reason != "auto_pinning_fallback" {
                    return Verdict::Exempt { reason };
                }
            }
        }
        if decision.is_blocked() {
            Verdict::Blocked {
                rule: decision.matched_rule,
                list_id: decision.list_id,
            }
        } else {
            Verdict::Allowed {
                rule: decision.matched_rule,
                list_id: decision.list_id,
            }
        }
    }

    pub async fn handle_http(
        &self,
        req: Request<Incoming>,
        client: &ClientInfo,
    ) -> Response<ProxyBody> {
        let (host, port) = match extract_host_port(&req) {
            Some(hp) => hp,
            None => {
                return text_response(StatusCode::BAD_REQUEST, "Fehlender Host-Header");
            }
        };

        if self.is_self_loop(&host, port) {
            warn!(%host, port, "Self-Loop-Request an Proxy-Port abgewiesen");
            self.telemetry.record(EventRecord {
                matched_rule: Some("self_loop_guard".to_string()),
                status_code: Some(StatusCode::BAD_REQUEST.as_u16()),
                process: client.process.clone(),
                ..EventRecord::new(
                    req.method().as_str(),
                    &host,
                    &req.uri().to_string(),
                    false,
                    TrafficDisposition::Error,
                )
            });
            return text_response(
                StatusCode::BAD_REQUEST,
                "Self-Loop auf Proxy-Adresse abgewiesen",
            );
        }

        let Some(target_uri) = build_absolute_http_uri(req.uri(), &host, port) else {
            return text_response(StatusCode::BAD_REQUEST, "Ungültige Ziel-URI");
        };
        let url = target_uri.to_string();
        let verdict = self.judge(
            client,
            &host,
            port,
            &url,
            source_url(req.headers()),
            resource_type(req.headers(), req.uri().path()),
        );

        let (parts, incoming_body) = req.into_parts();
        let method = parts.method;
        let event = |disposition, rule: Option<String>, list_id: Option<String>| EventRecord {
            matched_rule: rule,
            list_id,
            process: client.process.clone(),
            ..EventRecord::new(method.as_str(), &host, &url, false, disposition)
        };
        let mut record = match &verdict {
            Verdict::Blocked { rule, list_id } => {
                debug!(%url, ?rule, "HTTP-Request blockiert");
                self.telemetry.record(EventRecord {
                    status_code: Some(StatusCode::FORBIDDEN.as_u16()),
                    ..event(TrafficDisposition::Blocked, rule.clone(), list_id.clone())
                });
                return blocked_response();
            }
            Verdict::Allowed { rule, list_id } => {
                event(TrafficDisposition::Allowed, rule.clone(), list_id.clone())
            }
            Verdict::Exempt { reason } => {
                event(TrafficDisposition::Bypassed, Some(reason.clone()), None)
            }
            Verdict::Paused => event(TrafficDisposition::PausedAllow, None, None),
        };
        // Nur vollständige Seiten umschreiben; der Rest wird direkt durchgereicht.
        let rewrite_html = matches!(verdict, Verdict::Allowed { .. })
            && method == Method::GET
            && self.filter_engine.stats().cosmetic_enabled;

        let mut upstream_req = Request::builder().method(method.clone()).uri(target_uri);
        for (name, val) in parts.headers.iter() {
            if is_hop_by_hop_header(name) || (rewrite_html && name == ACCEPT_ENCODING) {
                continue;
            }
            upstream_req = upstream_req.header(name, val);
        }
        if rewrite_html {
            // Nur Kompressionen anbieten, die der HTML-Filter auch entpacken kann (kein zstd).
            if parts.headers.contains_key(ACCEPT_ENCODING) {
                upstream_req = upstream_req.header(ACCEPT_ENCODING, "gzip, deflate, br");
            }
        }
        // Stelle sicher, dass der Host-Header korrekt auf das Ziel zeigt.
        if !parts.headers.contains_key(HOST) {
            let host_val = if port == 80 {
                host.clone()
            } else {
                format!("{host}:{port}")
            };
            if let Ok(hv) = HeaderValue::from_str(&host_val) {
                upstream_req = upstream_req.header(HOST, hv);
            }
        }

        let upstream_req = match upstream_req.body(incoming_body.boxed()) {
            Ok(r) => r,
            Err(e) => {
                return text_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("Upstream-Request-Bau fehlgeschlagen: {e}"),
                );
            }
        };

        let fail = |message: String| {
            warn!(%url, %message, "Upstream-HTTP-Request fehlgeschlagen");
            self.telemetry.record(EventRecord {
                status_code: Some(StatusCode::BAD_GATEWAY.as_u16()),
                ..event(TrafficDisposition::Error, None, None)
            });
            text_response(StatusCode::BAD_GATEWAY, &message)
        };
        let upstream_resp = match self.client.request(upstream_req).await {
            Ok(r) => r,
            Err(e) => return fail(format!("Upstream nicht erreichbar: {e}")),
        };

        let (resp_parts, resp_body) = upstream_resp.into_parts();
        let status = resp_parts.status;
        let mut headers = resp_parts.headers;
        let content_type = header_str(&headers, CONTENT_TYPE).to_string();
        let is_html = rewrite_html
            && status == StatusCode::OK
            && content_type.to_ascii_lowercase().contains("text/html")
            && resp_body.size_hint().lower() <= MAX_HTML_BYTES;

        let body = if is_html {
            let bytes = match resp_body.collect().await {
                Ok(c) => c.to_bytes().to_vec(),
                Err(e) => return fail(format!("Upstream-Body Lesefehler: {e}")),
            };
            let encoding = headers.get(CONTENT_ENCODING).and_then(|v| v.to_str().ok());
            let html = self
                .filter_engine
                .transform_html(&url, &content_type, encoding, bytes);
            record.cosmetic_applied = html.modified;
            if html.content_encoding_stripped {
                headers.remove(CONTENT_ENCODING);
            }
            if html.modified {
                headers.insert(CONTENT_LENGTH, HeaderValue::from(html.body.len()));
            }
            full_body(Bytes::from(html.body))
        } else {
            resp_body.boxed()
        };

        record.status_code = Some(status.as_u16());
        self.telemetry.record(record);

        let mut builder = Response::builder().status(status);
        for (name, val) in headers.iter() {
            if !is_hop_by_hop_header(name) {
                builder = builder.header(name, val);
            }
        }
        builder
            .body(body)
            .unwrap_or_else(|_| text_response(StatusCode::INTERNAL_SERVER_ERROR, "Response-Fehler"))
    }
}

/// Verbindet den TLS-Handler mit Filter und Telemetrie für genau eine Client-Verbindung.
pub struct ClientBridge {
    pub pipeline: Arc<HttpPipeline>,
    pub client: Arc<ClientInfo>,
}

impl ClientBridge {
    pub(crate) fn record_connect(
        &self,
        host: &str,
        port: u16,
        disposition: TrafficDisposition,
        reason: &str,
    ) {
        self.pipeline.telemetry.record(EventRecord {
            matched_rule: Some(reason.to_string()),
            status_code: Some(StatusCode::OK.as_u16()),
            process: self.client.process.clone(),
            ..EventRecord::new("CONNECT", host, &connect_url(host, port), true, disposition)
        });
    }

    fn allowed_disposition(&self) -> TrafficDisposition {
        if self.pipeline.is_paused() {
            TrafficDisposition::PausedAllow
        } else {
            TrafficDisposition::Allowed
        }
    }
}

#[async_trait]
impl DecryptedHttpBridge for ClientBridge {
    async fn handle_decrypted_request(
        &self,
        req: BridgedHttpRequest,
    ) -> Result<BridgedHttpResponse, ContractError> {
        let mut headers = HeaderMap::new();
        for (name, value) in &req.headers {
            if let (Ok(n), Ok(v)) = (
                HeaderName::from_bytes(name.as_bytes()),
                HeaderValue::from_str(value),
            ) {
                headers.append(n, v);
            }
        }
        let uri = req.url.parse::<Uri>().ok();
        let path = uri.as_ref().map_or("/", Uri::path);
        let port = uri.as_ref().and_then(Uri::port_u16).unwrap_or(443);
        let verdict = self.pipeline.judge(
            &self.client,
            &req.host,
            port,
            &req.url,
            source_url(&headers),
            resource_type(&headers, path),
        );
        if let Verdict::Blocked { rule, list_id } = verdict {
            self.pipeline.telemetry.record(EventRecord {
                matched_rule: rule,
                list_id,
                status_code: Some(StatusCode::FORBIDDEN.as_u16()),
                process: self.client.process.clone(),
                ..EventRecord::new(
                    &req.method,
                    &req.host,
                    &req.url,
                    true,
                    TrafficDisposition::Blocked,
                )
            });
            return Ok(BridgedHttpResponse {
                status: StatusCode::FORBIDDEN.as_u16(),
                headers: vec![
                    (
                        "content-type".to_string(),
                        "text/plain; charset=utf-8".to_string(),
                    ),
                    ("x-netshield-blocked".to_string(), "1".to_string()),
                ],
                body: b"Blocked by NetShieldWin".to_vec(),
            });
        }
        // 100 = weiterleiten; protokolliert wird in `complete_request`.
        Ok(BridgedHttpResponse {
            status: StatusCode::CONTINUE.as_u16(),
            headers: Vec::new(),
            body: Vec::new(),
        })
    }

    fn complete_request(
        &self,
        method: &str,
        host: &str,
        url: &str,
        status: Option<u16>,
        cosmetic_applied: bool,
    ) {
        let disposition = match status {
            Some(_) => self.allowed_disposition(),
            None => TrafficDisposition::Error,
        };
        self.pipeline.telemetry.record(EventRecord {
            status_code: status.or(Some(StatusCode::BAD_GATEWAY.as_u16())),
            cosmetic_applied,
            process: self.client.process.clone(),
            ..EventRecord::new(method, host, url, true, disposition)
        });
    }

    fn wants_html(&self) -> bool {
        !self.pipeline.is_paused() && self.pipeline.filter_engine.stats().cosmetic_enabled
    }

    fn transform_html(
        &self,
        url: &str,
        content_type: &str,
        content_encoding: Option<&str>,
        body: Vec<u8>,
    ) -> HtmlTransformResult {
        self.pipeline
            .filter_engine
            .transform_html(url, content_type, content_encoding, body)
    }

    fn record_tunnel(&self, host: &str, port: u16, reason: &str) {
        self.record_connect(host, port, self.allowed_disposition(), reason);
    }
}

fn header_str(headers: &HeaderMap, name: HeaderName) -> &str {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
}

/// Seite, die eine Ressource angefordert hat. Damit greifen Drittanbieter-Regeln (`$third-party`).
fn source_url(headers: &HeaderMap) -> Option<String> {
    let dest = headers.get("sec-fetch-dest").and_then(|v| v.to_str().ok());
    if dest == Some("document") {
        return None;
    }
    [hyper::header::REFERER, hyper::header::ORIGIN]
        .into_iter()
        .map(|name| header_str(headers, name))
        .find(|v| v.starts_with("http"))
        .map(str::to_string)
}

pub fn extract_host_port<B>(req: &Request<B>) -> Option<(String, u16)> {
    if let Some(host) = req.uri().host() {
        let port = req.uri().port_u16().unwrap_or(80);
        return Some((normalize_domain(host), port));
    }
    let raw = req.headers().get(HOST)?.to_str().ok()?.trim();
    parse_authority_host_port(raw, 80)
}

pub fn parse_authority_host_port(authority: &str, default_port: u16) -> Option<(String, u16)> {
    let trimmed = authority.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix('[') {
        let end = rest.find(']')?;
        let host = rest[..end].to_ascii_lowercase();
        let port = rest[end + 1..]
            .strip_prefix(':')
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(default_port);
        return Some((host, port));
    }
    match trimmed.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) => {
            let port = p.parse::<u16>().ok()?;
            Some((normalize_domain(h), port))
        }
        _ => Some((normalize_domain(trimmed), default_port)),
    }
}

fn build_absolute_http_uri(uri: &Uri, host: &str, port: u16) -> Option<Uri> {
    if uri.scheme().is_some() && uri.authority().is_some() {
        return Some(uri.clone());
    }
    let path_and_query = uri.path_and_query().map(|pq| pq.as_str()).unwrap_or("/");
    let host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    let formatted = if port == 80 {
        format!("http://{host}{path_and_query}")
    } else {
        format!("http://{host}:{port}{path_and_query}")
    };
    formatted.parse::<Uri>().ok()
}

/// Browser nennen den Ressourcentyp selbst (`Sec-Fetch-Dest`); sonst entscheidet die Endung.
fn resource_type(headers: &HeaderMap, path: &str) -> ResourceType {
    match headers.get("sec-fetch-dest").and_then(|v| v.to_str().ok()) {
        Some("document") => return ResourceType::Document,
        Some("iframe" | "frame" | "fencedframe") => return ResourceType::SubDocument,
        Some("script" | "worker" | "sharedworker" | "serviceworker") => {
            return ResourceType::Script
        }
        Some("style") => return ResourceType::Stylesheet,
        Some("image") => return ResourceType::Image,
        Some("font") => return ResourceType::Font,
        Some("audio" | "video" | "track") => return ResourceType::Media,
        Some("empty") => return ResourceType::XmlHttpRequest,
        _ => {}
    }
    let path = path.to_ascii_lowercase();
    match path.rsplit('.').next().unwrap_or("") {
        "js" | "mjs" => ResourceType::Script,
        "css" => ResourceType::Stylesheet,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "avif" => ResourceType::Image,
        "woff2" | "woff" | "ttf" => ResourceType::Font,
        _ => ResourceType::Document,
    }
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

pub fn blocked_response() -> Response<ProxyBody> {
    Response::builder()
        .status(StatusCode::FORBIDDEN)
        .header(CONTENT_TYPE, "text/plain; charset=utf-8")
        .header("x-netshield-blocked", "1")
        .body(full_body(Bytes::from_static(b"Blocked by NetShieldWin")))
        .unwrap()
}

pub fn text_response(status: StatusCode, msg: &str) -> Response<ProxyBody> {
    Response::builder()
        .status(status)
        .header(CONTENT_TYPE, "text/plain; charset=utf-8")
        .body(full_body(Bytes::from(msg.to_string())))
        .unwrap()
}
