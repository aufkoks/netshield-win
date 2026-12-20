use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use contracts::{
    BridgedHttpRequest, BridgedHttpResponse, ContractError, DecryptedHttpBridge, FilterEngine,
    FilterRequest, ResourceType, TrafficDisposition,
};
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper::header::{HeaderName, HeaderValue, CONTENT_ENCODING, CONTENT_LENGTH, CONTENT_TYPE, HOST};
use hyper::{Method, Request, Response, StatusCode, Uri};
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::client::legacy::Client;
use hyper_util::rt::TokioExecutor;
use tracing::{debug, warn};

use crate::telemetry::{normalize_domain, Telemetry};

pub type ProxyBody = Full<Bytes>;
pub type UpstreamClient = Client<HttpConnector, ProxyBody>;

pub fn build_upstream_client() -> UpstreamClient {
    let mut connector = HttpConnector::new();
    connector.enforce_http(true);
    Client::builder(TokioExecutor::new()).build(connector)
}

#[derive(Clone)]
pub struct HttpPipeline {
    pub filter_engine: Arc<dyn FilterEngine>,
    pub telemetry: Arc<Telemetry>,
    pub paused: Arc<AtomicBool>,
    pub listen_port: u16,
    pub client: UpstreamClient,
}

impl HttpPipeline {
    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    pub fn is_self_loop(&self, host: &str, port: u16) -> bool {
        let norm = normalize_domain(host);
        port == self.listen_port && matches!(norm.as_str(), "127.0.0.1" | "localhost" | "::1")
    }

    pub async fn handle_http(&self, req: Request<Incoming>) -> Response<ProxyBody> {
        let method = req.method().clone();
        let (host, port) = match extract_host_port(&req) {
            Some(hp) => hp,
            None => {
                return text_response(StatusCode::BAD_REQUEST, "Fehlender Host-Header");
            }
        };

        if self.is_self_loop(&host, port) {
            warn!(%host, port, "Self-Loop-Request an Proxy-Port abgewiesen");
            self.telemetry.record(
                method.to_string(),
                host,
                req.uri().to_string(),
                false,
                TrafficDisposition::Error,
                Some("self_loop_guard".to_string()),
                None,
                Some(StatusCode::BAD_REQUEST.as_u16()),
                false,
            );
            return text_response(
                StatusCode::BAD_REQUEST,
                "Self-Loop auf Proxy-Adresse abgewiesen",
            );
        }

        let target_uri = match build_absolute_http_uri(req.uri(), &host, port) {
            Some(uri) => uri,
            None => {
                return text_response(StatusCode::BAD_REQUEST, "Ungültige Ziel-URI");
            }
        };
        let url_string = target_uri.to_string();

        // Filterprüfung (außer im Pause-Modus)
        let paused = self.is_paused();
        let mut disposition = if paused {
            TrafficDisposition::PausedAllow
        } else {
            TrafficDisposition::Allowed
        };
        let mut matched_rule = None;
        let mut list_id = None;

        if !paused {
            let resource_type = infer_resource_type(&req);
            let decision = self.filter_engine.evaluate(&FilterRequest {
                url: url_string.clone(),
                host: host.clone(),
                source_url: None,
                resource_type,
            });
            matched_rule = decision.matched_rule.clone();
            list_id = decision.list_id.clone();

            if decision.is_blocked() {
                debug!(%url_string, rule = ?matched_rule, "HTTP-Request blockiert");
                self.telemetry.record(
                    method.to_string(),
                    host,
                    url_string,
                    false,
                    TrafficDisposition::Blocked,
                    matched_rule,
                    list_id,
                    Some(StatusCode::FORBIDDEN.as_u16()),
                    false,
                );
                return blocked_response();
            }
        }

        let (parts, incoming_body) = req.into_parts();
        let body_bytes = match incoming_body.collect().await {
            Ok(collected) => collected.to_bytes(),
            Err(e) => {
                return text_response(
                    StatusCode::BAD_REQUEST,
                    &format!("Request-Body konnte nicht gelesen werden: {e}"),
                );
            }
        };

        let mut upstream_req = Request::builder().method(method.clone()).uri(target_uri);
        for (name, val) in parts.headers.iter() {
            if is_hop_by_hop_header(name) {
                continue;
            }
            upstream_req = upstream_req.header(name, val);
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

        let upstream_req = match upstream_req.body(Full::new(body_bytes)) {
            Ok(r) => r,
            Err(e) => {
                return text_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("Upstream-Request-Bau fehlgeschlagen: {e}"),
                );
            }
        };

        let upstream_resp = match self.client.request(upstream_req).await {
            Ok(r) => r,
            Err(e) => {
                warn!(%url_string, error = %e, "Upstream-HTTP-Request fehlgeschlagen");
                disposition = TrafficDisposition::Error;
                self.telemetry.record(
                    method.to_string(),
                    host,
                    url_string,
                    false,
                    disposition,
                    matched_rule,
                    list_id,
                    Some(StatusCode::BAD_GATEWAY.as_u16()),
                    false,
                );
                return text_response(
                    StatusCode::BAD_GATEWAY,
                    &format!("Upstream nicht erreichbar: {e}"),
                );
            }
        };

        let status = upstream_resp.status();
        let (resp_parts, resp_body) = upstream_resp.into_parts();
        let mut resp_bytes = match resp_body.collect().await {
            Ok(c) => c.to_bytes().to_vec(),
            Err(e) => {
                return text_response(
                    StatusCode::BAD_GATEWAY,
                    &format!("Upstream-Body Lesefehler: {e}"),
                );
            }
        };

        let content_type = resp_parts
            .headers
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let content_encoding = resp_parts
            .headers
            .get(CONTENT_ENCODING)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());

        let mut cosmetic_applied = false;
        let mut strip_encoding = false;
        if !paused && content_type.to_ascii_lowercase().contains("text/html") {
            let transformed = self.filter_engine.transform_html(
                &url_string,
                &content_type,
                content_encoding.as_deref(),
                resp_bytes,
            );
            cosmetic_applied = transformed.modified;
            strip_encoding = transformed.content_encoding_stripped;
            resp_bytes = transformed.body;
        }

        self.telemetry.record(
            method.to_string(),
            host,
            url_string,
            false,
            disposition,
            matched_rule,
            list_id,
            Some(status.as_u16()),
            cosmetic_applied,
        );

        let mut builder = Response::builder().status(status);
        for (name, val) in resp_parts.headers.iter() {
            if is_hop_by_hop_header(name) {
                continue;
            }
            if cosmetic_applied && name == CONTENT_LENGTH {
                continue;
            }
            if strip_encoding && name == CONTENT_ENCODING {
                continue;
            }
            builder = builder.header(name, val);
        }
        if cosmetic_applied {
            builder = builder.header(CONTENT_LENGTH, resp_bytes.len().to_string());
        }

        builder
            .body(Full::new(Bytes::from(resp_bytes)))
            .unwrap_or_else(|_| text_response(StatusCode::INTERNAL_SERVER_ERROR, "Response-Fehler"))
    }
}

#[async_trait]
impl DecryptedHttpBridge for HttpPipeline {
    async fn handle_decrypted_request(
        &self,
        req: BridgedHttpRequest,
    ) -> Result<BridgedHttpResponse, ContractError> {
        let paused = self.is_paused();
        if !paused {
            let decision = self.filter_engine.evaluate(&FilterRequest {
                url: req.url.clone(),
                host: req.host.clone(),
                source_url: None,
                resource_type: ResourceType::Other,
            });
            if decision.is_blocked() {
                self.telemetry.record(
                    req.method,
                    req.host,
                    req.url,
                    true,
                    TrafficDisposition::Blocked,
                    decision.matched_rule,
                    decision.list_id,
                    Some(StatusCode::FORBIDDEN.as_u16()),
                    false,
                );
                return Ok(BridgedHttpResponse {
                    status: StatusCode::FORBIDDEN.as_u16(),
                    headers: vec![
                        ("content-type".to_string(), "text/plain; charset=utf-8".to_string()),
                        ("x-netshield-blocked".to_string(), "1".to_string()),
                    ],
                    body: b"Blocked by NetShieldWin".to_vec(),
                });
            }
        }

        // Der eigentliche entschlüsselte Upstream-Roundtrip wird von Worker 1 via rustls durchgeführt;
        // diese Brücke übernimmt Filterentscheidung & Telemetrie für entschlüsselte HTTPS-Requests.
        let method = Method::from_bytes(req.method.as_bytes()).unwrap_or(Method::GET);
        self.telemetry.record(
            method.to_string(),
            req.host,
            req.url,
            true,
            if paused {
                TrafficDisposition::PausedAllow
            } else {
                TrafficDisposition::Allowed
            },
            None,
            None,
            None,
            false,
        );
        Ok(BridgedHttpResponse {
            status: StatusCode::CONTINUE.as_u16(),
            headers: Vec::new(),
            body: Vec::new(),
        })
    }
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
    let path_and_query = uri
        .path_and_query()
        .map(|pq| pq.as_str())
        .unwrap_or("/");
    let formatted = if port == 80 {
        format!("http://{host}{path_and_query}")
    } else {
        format!("http://{host}:{port}{path_and_query}")
    };
    formatted.parse::<Uri>().ok()
}

fn infer_resource_type<B>(req: &Request<B>) -> ResourceType {
    let path = req.uri().path().to_ascii_lowercase();
    if path.ends_with(".js") || path.ends_with(".mjs") {
        ResourceType::Script
    } else if path.ends_with(".css") {
        ResourceType::Stylesheet
    } else if path.ends_with(".png")
        || path.ends_with(".jpg")
        || path.ends_with(".jpeg")
        || path.ends_with(".gif")
        || path.ends_with(".webp")
        || path.ends_with(".svg")
    {
        ResourceType::Image
    } else if path.ends_with(".woff2") || path.ends_with(".woff") || path.ends_with(".ttf") {
        ResourceType::Font
    } else {
        ResourceType::Document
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
        .body(Full::new(Bytes::from_static(b"Blocked by NetShieldWin")))
        .unwrap()
}

pub fn text_response(status: StatusCode, msg: &str) -> Response<ProxyBody> {
    Response::builder()
        .status(status)
        .header(CONTENT_TYPE, "text/plain; charset=utf-8")
        .body(Full::new(Bytes::from(msg.to_string())))
        .unwrap()
}
