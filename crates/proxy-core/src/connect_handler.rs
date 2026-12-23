use std::sync::Arc;

use bytes::Bytes;
use contracts::{
    BoxedStream, DecryptedHttpBridge, ResourceType, TlsDecision, TlsStack, TrafficDisposition,
};
use hyper::body::Incoming;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use tracing::{debug, warn};

use crate::client::{ClientClass, ClientInfo};
use crate::http_handler::{
    blocked_response, full_body, parse_authority_host_port, text_response, ClientBridge,
    HttpPipeline, ProxyBody, Verdict,
};
use crate::telemetry::EventRecord;

pub async fn handle_connect(
    req: Request<Incoming>,
    pipeline: Arc<HttpPipeline>,
    client: Arc<ClientInfo>,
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
        return text_response(
            StatusCode::BAD_REQUEST,
            "Self-Loop auf Proxy-Adresse abgewiesen",
        );
    }

    let url = connect_url(&host, port);
    let verdict = pipeline.judge(&client, &host, port, &url, None, ResourceType::Other);
    if let Verdict::Blocked { rule, list_id } = verdict {
        debug!(%host, port, ?rule, "CONNECT-Request blockiert");
        pipeline.telemetry.record(EventRecord {
            process: client.process.clone(),
            matched_rule: rule,
            list_id,
            status_code: Some(StatusCode::FORBIDDEN.as_u16()),
            ..EventRecord::new("CONNECT", &host, &url, true, TrafficDisposition::Blocked)
        });
        return blocked_response();
    }

    // Entschlüsselt wird nur, wenn TLS-Policy UND Programmtyp es erlauben.
    let decision = match (&verdict, tls_stack.connect_handler.plan(&host, port)) {
        (Verdict::Exempt { reason }, _) => TlsDecision::Passthrough {
            reason: reason.clone(),
        },
        (_, TlsDecision::Inspect) if client.class != ClientClass::Browser => {
            TlsDecision::Passthrough {
                reason: "not_a_browser".to_string(),
            }
        }
        (_, decision) => decision,
    };

    let bridge = Arc::new(ClientBridge {
        pipeline: Arc::clone(&pipeline),
        client,
    });
    // Entschlüsselte Verbindungen tauchen pro Anfrage im Protokoll auf, nicht zusätzlich hier.
    if let TlsDecision::Passthrough { reason } = &decision {
        if matches!(verdict, Verdict::Exempt { .. }) {
            bridge.record_connect(&host, port, TrafficDisposition::Bypassed, reason);
        } else {
            bridge.record_tunnel(&host, port, reason);
        }
    }

    // WICHTIG (Hyper v1): Upgrade-Future VOR Rückgabe von `200 Connection Established` spawnen,
    // sonst entsteht ein Deadlock!
    let bridge: Arc<dyn DecryptedHttpBridge> = bridge;
    tokio::spawn(async move {
        match hyper::upgrade::on(req).await {
            Ok(upgraded) => {
                let stream: BoxedStream = Box::pin(TokioIo::new(upgraded));
                if let Err(err) = tls_stack
                    .connect_handler
                    .handle_connect(host.clone(), port, stream, decision, bridge)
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
        .body(full_body(Bytes::new()))
        .unwrap()
}

pub(crate) fn connect_url(host: &str, port: u16) -> String {
    let host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    if port == 443 {
        format!("https://{host}/")
    } else {
        format!("https://{host}:{port}/")
    }
}
