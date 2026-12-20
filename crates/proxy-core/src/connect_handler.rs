use std::sync::Arc;

use bytes::Bytes;
use contracts::{
    BoxedStream, DecryptedHttpBridge, FilterRequest, ResourceType, TlsStack, TrafficDisposition,
};
use http_body_util::Full;
use hyper::body::Incoming;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use tracing::{debug, warn};

use crate::http_handler::{blocked_response, parse_authority_host_port, text_response, HttpPipeline, ProxyBody};

pub async fn handle_connect(
    req: Request<Incoming>,
    pipeline: Arc<HttpPipeline>,
    tls_stack: TlsStack,
) -> Response<ProxyBody> {
    let authority = req
        .uri()
        .authority()
        .map(|a| a.as_str().to_string())
        .or_else(|| {
            req.headers()
                .get(hyper::header::HOST)
                .and_then(|h| h.to_str().ok())
                .map(|s| s.to_string())
        });

    let Some(authority) = authority else {
        return text_response(StatusCode::BAD_REQUEST, "Fehlende CONNECT-Authority");
    };

    let Some((host, port)) = parse_authority_host_port(&authority, 443) else {
        return text_response(StatusCode::BAD_REQUEST, "Ungültige CONNECT-Authority");
    };

    if pipeline.is_self_loop(&host, port) {
        warn!(%host, port, "Self-Loop-CONNECT an Proxy-Port abgewiesen");
        return text_response(StatusCode::BAD_REQUEST, "Self-Loop auf Proxy-Adresse abgewiesen");
    }

    let url = format!("https://{host}:{port}/");
    let paused = pipeline.is_paused();
    if !paused {
        let decision = pipeline.filter_engine.evaluate(&FilterRequest {
            url: url.clone(),
            host: host.clone(),
            source_url: None,
            resource_type: ResourceType::Other,
        });
        if decision.is_blocked() {
            debug!(%host, port, rule = ?decision.matched_rule, "CONNECT-Request blockiert");
            pipeline.telemetry.record(
                "CONNECT".to_string(),
                host,
                url,
                true,
                TrafficDisposition::Blocked,
                decision.matched_rule,
                decision.list_id,
                Some(StatusCode::FORBIDDEN.as_u16()),
                false,
            );
            return blocked_response();
        }
    }

    let bypass_decision = tls_stack.bypass_policy.decide(&host, port);
    pipeline.telemetry.record(
        "CONNECT".to_string(),
        host.clone(),
        url,
        true,
        if paused {
            TrafficDisposition::PausedAllow
        } else {
            TrafficDisposition::Bypassed
        },
        match bypass_decision {
            contracts::TlsDecision::Passthrough { ref reason } => Some(reason.clone()),
            contracts::TlsDecision::Inspect => None,
        },
        None,
        Some(StatusCode::OK.as_u16()),
        false,
    );

    // WICHTIG (Hyper v1): Upgrade-Future VOR Rückgabe von `200 Connection Established` spawnen,
    // sonst entsteht ein Deadlock!
    let bridge: Arc<dyn DecryptedHttpBridge> = pipeline.clone();
    tokio::spawn(async move {
        match hyper::upgrade::on(req).await {
            Ok(upgraded) => {
                let stream: BoxedStream = Box::pin(TokioIo::new(upgraded));
                if let Err(err) = tls_stack
                    .connect_handler
                    .handle_connect(host.clone(), port, stream, bridge)
                    .await
                {
                    warn!(%host, port, error = %err, "CONNECT-Handler fehlgeschlagen");
                }
            }
            Err(err) => {
                warn!(%host, port, error = %err, "HTTP CONNECT Upgrade fehlgeschlagen");
            }
        }
    });

    Response::builder()
        .status(StatusCode::OK)
        .body(Full::new(Bytes::new()))
        .unwrap()
}
