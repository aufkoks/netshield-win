//! Vollständige Meilenstein-2-Integrations- und End-to-End-Tests.
//!
//! Prüft das Zusammenspiel aus `app-runtime`, `proxy-core`, `filter-engine` (Brave `adblock-rust`
//! + `lol_html` Kosmetik), `tls-ca` (DPAPI/NTFS-CA + BypassPolicy) und `win-sysproxy`.
//!
//! WICHTIG: Kein Test verändert die echte Windows-Registry oder `LocalMachine\ROOT`!
//! Ausschließlich `InMemoryProxyManager`, `InMemoryCertStore` und temporäre Verzeichnisse.

use std::collections::HashMap;
use std::convert::Infallible;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use app_runtime::{RuntimeController, RuntimeOptions};
use bytes::Bytes;
use contracts::{
    AppConfig, AppController, CaStoreScope, CertAuthority, ControlCommand, LoopbackAddr, TlsDecision,
    TrafficDisposition, UserRule, UserRuleKind,
};
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use http_body_util::Full;
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use tls_ca::{build_tls_stack, InMemoryCertStore, LocalCertAuthority};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use uuid::Uuid;
use win_sysproxy::InMemoryProxyManager;

fn make_temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nopane-m2-{label}-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

struct ParsedHttpResponse {
    status_line: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

async fn send_http_and_parse(proxy_port: u16, raw_req: &str) -> ParsedHttpResponse {
    let mut stream = TcpStream::connect(("127.0.0.1", proxy_port)).await.unwrap();
    stream.write_all(raw_req.as_bytes()).await.unwrap();
    stream.flush().await.unwrap();

    let mut raw = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut raw)).await;

    let split_pos = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("Ungültige HTTP-Antwort ohne Header/Body-Trenner");
    let head_str = String::from_utf8_lossy(&raw[..split_pos]).to_string();
    let body = raw[split_pos + 4..].to_vec();

    let mut lines = head_str.split("\r\n");
    let status_line = lines.next().unwrap_or_default().to_string();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    ParsedHttpResponse {
        status_line,
        headers,
        body,
    }
}

async fn start_mock_list_server(list_body: String) -> (u16, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let body = Arc::new(list_body);

    let handle = tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let body = Arc::clone(&body);
            tokio::spawn(async move {
                let io = TokioIo::new(stream);
                let svc = service_fn(move |_req: Request<Incoming>| {
                    let body = Arc::clone(&body);
                    async move {
                        Ok::<_, Infallible>(
                            Response::builder()
                                .status(StatusCode::OK)
                                .header("content-type", "text/plain; charset=utf-8")
                                .header("etag", "\"m2-test-list-v1\"")
                                .body(Full::new(Bytes::from((*body).clone())))
                                .unwrap(),
                        )
                    }
                });
                let _ = http1::Builder::new().serve_connection(io, svc).await;
            });
        }
    });

    (port, handle)
}

async fn start_mock_content_upstream(
    sample_html: String,
) -> (u16, Arc<AtomicUsize>, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_clone = Arc::clone(&hits);
    let html_arc = Arc::new(sample_html);

    let handle = tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let hits = Arc::clone(&hits_clone);
            let html = Arc::clone(&html_arc);
            tokio::spawn(async move {
                let io = TokioIo::new(stream);
                let svc = service_fn(move |req: Request<Incoming>| {
                    let hits = Arc::clone(&hits);
                    let html = Arc::clone(&html);
                    async move {
                        hits.fetch_add(1, Ordering::SeqCst);
                        let path = req.uri().path();
                        let resp = match path {
                            "/plain" => {
                                let bytes = html.as_bytes().to_vec();
                                Response::builder()
                                    .status(StatusCode::OK)
                                    .header("content-type", "text/html; charset=utf-8")
                                    .header("content-length", bytes.len().to_string())
                                    .body(Full::new(Bytes::from(bytes)))
                                    .unwrap()
                            }
                            "/gzip" => {
                                let mut encoder =
                                    GzEncoder::new(Vec::new(), Compression::default());
                                encoder.write_all(html.as_bytes()).unwrap();
                                let compressed = encoder.finish().unwrap();
                                Response::builder()
                                    .status(StatusCode::OK)
                                    .header("content-type", "text/html; charset=utf-8")
                                    .header("content-encoding", "gzip")
                                    .header("content-length", compressed.len().to_string())
                                    .body(Full::new(Bytes::from(compressed)))
                                    .unwrap()
                            }
                            "/json" => {
                                let payload = r#"{"ok":true,"banner":".sponsored-banner"}"#;
                                Response::builder()
                                    .status(StatusCode::OK)
                                    .header("content-type", "application/json")
                                    .header("content-length", payload.len().to_string())
                                    .body(Full::new(Bytes::from(payload)))
                                    .unwrap()
                            }
                            other => {
                                let payload = format!("UPSTREAM_M2:{other}");
                                Response::builder()
                                    .status(StatusCode::OK)
                                    .header("content-type", "text/plain; charset=utf-8")
                                    .header("content-length", payload.len().to_string())
                                    .body(Full::new(Bytes::from(payload)))
                                    .unwrap()
                            }
                        };
                        Ok::<_, Infallible>(resp)
                    }
                });
                let _ = http1::Builder::new().serve_connection(io, svc).await;
            });
        }
    });

    (port, hits, handle)
}

#[tokio::test]
async fn brave_adblock_engine_easylist_hosts_exceptions_and_user_rules_e2e() {
    let list_text = [
        "! Title: Nopane M2 Integration Test List",
        "0.0.0.0 hosts-ad-m2.example.test",
        "||easylist-ad-m2.example.test^",
        "/blocked-path/*",
        "@@/blocked-path/allowed.js",
    ]
    .join("\n");

    let (list_port, list_task) = start_mock_list_server(list_text).await;
    let (upstream_port, upstream_hits, upstream_task) =
        start_mock_content_upstream("<html><head></head><body>ok</body></html>".to_string()).await;

    let data_dir = make_temp_dir("adblock-e2e");
    let mock = Arc::new(InMemoryProxyManager::disabled());

    let ctrl = RuntimeController::with_proxy_manager(
        RuntimeOptions {
            data_dir: data_dir.clone(),
            bind_addr: LoopbackAddr::ephemeral(),
            manage_system_proxy: false,
            enable_ipc_server: false,
            control_pipe_name: None,
            register_global_cleanup: false,
        },
        mock,
    )
    .unwrap();

    // Builtin-Remote-Listen deaktivieren, damit der Test strikt offline/lokal läuft
    for list in ctrl.list_filter_lists() {
        if list.enabled {
            ctrl.toggle_filter_list(&list.id, false).await.unwrap();
        }
    }

    let list_url = format!("http://127.0.0.1:{list_port}/m2-list.txt");
    ctrl.add_custom_list("M2 Local List", &list_url)
        .await
        .unwrap();
    let report = ctrl.update_filter_lists().await.unwrap();
    assert!(
        report.total_active_rules > 0,
        "Aktualisierte lokale Liste muss aktive Regeln enthalten"
    );

    let status = ctrl.start_protection().await.unwrap();
    assert_eq!(status.filter_stats.engine_name, "adblock-rust");
    let proxy_port = status.bind_addr.unwrap().port();

    // 1. Hosts-Regel blockt sofort (ohne Upstream-Kontakt)
    let resp = send_http_and_parse(
        proxy_port,
        "GET http://hosts-ad-m2.example.test/pixel.png HTTP/1.1\r\nHost: hosts-ad-m2.example.test\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(
        resp.status_line.starts_with("HTTP/1.1 403"),
        "Hosts-Regel muss blocken: {}",
        resp.status_line
    );
    assert_eq!(
        resp.headers.get("x-nopane-blocked").map(String::as_str),
        Some("1")
    );

    // 2. EasyList-Domain-Regel blockt auch Subdomains
    let resp = send_http_and_parse(
        proxy_port,
        "GET http://cdn.easylist-ad-m2.example.test/ad.js HTTP/1.1\r\nHost: cdn.easylist-ad-m2.example.test\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(resp.status_line.starts_with("HTTP/1.1 403"));
    assert_eq!(upstream_hits.load(Ordering::SeqCst), 0);

    // 3. Pfad-Regel blockt /blocked-path/ad.js, aber @@-Ausnahme erlaubt /blocked-path/allowed.js
    let blocked_path_req = format!(
        "GET http://127.0.0.1:{upstream_port}/blocked-path/ad.js HTTP/1.1\r\nHost: 127.0.0.1:{upstream_port}\r\nConnection: close\r\n\r\n"
    );
    let resp = send_http_and_parse(proxy_port, &blocked_path_req).await;
    assert!(
        resp.status_line.starts_with("HTTP/1.1 403"),
        "Pfad-Regel muss /blocked-path/ad.js blocken: {}",
        resp.status_line
    );
    assert_eq!(upstream_hits.load(Ordering::SeqCst), 0);

    let exception_req = format!(
        "GET http://127.0.0.1:{upstream_port}/blocked-path/allowed.js HTTP/1.1\r\nHost: 127.0.0.1:{upstream_port}\r\nConnection: close\r\n\r\n"
    );
    let resp = send_http_and_parse(proxy_port, &exception_req).await;
    assert!(
        resp.status_line.starts_with("HTTP/1.1 200"),
        "Ausnahmeregel @@ muss durchlassen: {}",
        resp.status_line
    );
    assert_eq!(
        String::from_utf8_lossy(&resp.body),
        "UPSTREAM_M2:/blocked-path/allowed.js"
    );
    assert_eq!(upstream_hits.load(Ordering::SeqCst), 1);

    // 4. CustomAdblock UserRule blockt /user-custom-ad/banner.js
    ctrl.set_user_rules(vec![UserRule {
        id: "custom-path-block".to_string(),
        kind: UserRuleKind::CustomAdblock,
        value: "/user-custom-ad/*".to_string(),
        enabled: true,
        note: Some("M2 CustomAdblock Test".to_string()),
    }])
    .await
    .unwrap();

    let custom_blocked_req = format!(
        "GET http://127.0.0.1:{upstream_port}/user-custom-ad/banner.js HTTP/1.1\r\nHost: 127.0.0.1:{upstream_port}\r\nConnection: close\r\n\r\n"
    );
    let resp = send_http_and_parse(proxy_port, &custom_blocked_req).await;
    assert!(resp.status_line.starts_with("HTTP/1.1 403"));
    assert_eq!(upstream_hits.load(Ordering::SeqCst), 1);

    // 5. QuickAllowDomain hat höchste Priorität und überstimmt Filterlisten & Custom-Blocks
    ctrl.quick_allow_domain("127.0.0.1").await.unwrap();
    let resp = send_http_and_parse(proxy_port, &blocked_path_req).await;
    assert!(
        resp.status_line.starts_with("HTTP/1.1 200"),
        "QuickAllowDomain muss Listenblock überstimmen: {}",
        resp.status_line
    );
    assert_eq!(upstream_hits.load(Ordering::SeqCst), 2);

    // 6. RemoveDomainRules stellt ursprüngliches Listenverhalten wieder her
    ctrl.remove_domain_rules("127.0.0.1").await.unwrap();
    let resp = send_http_and_parse(proxy_port, &blocked_path_req).await;
    assert!(resp.status_line.starts_with("HTTP/1.1 403"));
    assert_eq!(upstream_hits.load(Ordering::SeqCst), 2);

    let recent = ctrl.recent_events(1, None);
    assert_eq!(recent[0].disposition, TrafficDisposition::Blocked);

    ctrl.shutdown().await.unwrap();
    list_task.abort();
    upstream_task.abort();
    let _ = std::fs::remove_dir_all(&data_dir);
}

#[tokio::test]
async fn cosmetic_html_injection_plain_gzip_content_length_and_domain_disable_e2e() {
    let original_html = r#"<!doctype html><html><head><title>Nopane M2</title></head><body><div class="sponsored-banner">AD</div><div id="ad-overlay">POPUP</div><p>Clean Content</p></body></html>"#;

    let (upstream_port, _hits, upstream_task) =
        start_mock_content_upstream(original_html.to_string()).await;
    let data_dir = make_temp_dir("cosmetic-e2e");
    let mock = Arc::new(InMemoryProxyManager::disabled());

    let ctrl = RuntimeController::with_proxy_manager(
        RuntimeOptions {
            data_dir: data_dir.clone(),
            bind_addr: LoopbackAddr::ephemeral(),
            manage_system_proxy: false,
            enable_ipc_server: false,
            control_pipe_name: None,
            register_global_cleanup: false,
        },
        mock,
    )
    .unwrap();

    // Kosmetische Regeln über CustomAdblock hinterlegen (sofort aktiv ohne externe Listen)
    ctrl.set_user_rules(vec![
        UserRule {
            id: "cos-1".to_string(),
            kind: UserRuleKind::CustomAdblock,
            value: "##.sponsored-banner".to_string(),
            enabled: true,
            note: None,
        },
        UserRule {
            id: "cos-2".to_string(),
            kind: UserRuleKind::CustomAdblock,
            value: "###ad-overlay".to_string(),
            enabled: true,
            note: None,
        },
    ])
    .await
    .unwrap();

    let status = ctrl.start_protection().await.unwrap();
    assert!(status.cosmetic_filtering_enabled);
    let proxy_port = status.bind_addr.unwrap().port();

    // 1. Plain text/html -> <style data-nopane-cosmetic="1"> injiziert & Content-Length exakt aktualisiert
    let plain_req = format!(
        "GET http://127.0.0.1:{upstream_port}/plain HTTP/1.1\r\nHost: 127.0.0.1:{upstream_port}\r\nConnection: close\r\n\r\n"
    );
    let plain_resp = send_http_and_parse(proxy_port, &plain_req).await;
    assert!(plain_resp.status_line.starts_with("HTTP/1.1 200"));
    let plain_cl: usize = plain_resp
        .headers
        .get("content-length")
        .expect("Content-Length muss gesetzt sein")
        .parse()
        .unwrap();
    assert_eq!(
        plain_cl,
        plain_resp.body.len(),
        "Content-Length muss exakt der neuen HTML-Größe entsprechen"
    );
    let plain_body = String::from_utf8(plain_resp.body).unwrap();
    assert!(
        plain_body.contains(r#"<style data-nopane-cosmetic="1">"#),
        "Kosmetischer Style-Tag fehlt in Plain-HTML: {plain_body}"
    );
    assert!(plain_body.contains(".sponsored-banner"));
    assert!(plain_body.contains("#ad-overlay"));
    assert!(plain_body.contains("display:none!important;"));
    assert!(plain_body.contains("<p>Clean Content</p>"));

    let last_event = &ctrl.recent_events(1, None)[0];
    assert!(
        last_event.cosmetic_applied,
        "Telemetrie muss cosmetic_applied=true melden"
    );

    // 2. Gzip-komprimiertes text/html -> dekomprimiert, Style injiziert, Content-Encoding entfernt & Content-Length korrekt
    let gzip_req = format!(
        "GET http://127.0.0.1:{upstream_port}/gzip HTTP/1.1\r\nHost: 127.0.0.1:{upstream_port}\r\nAccept-Encoding: gzip\r\nConnection: close\r\n\r\n"
    );
    let gzip_resp = send_http_and_parse(proxy_port, &gzip_req).await;
    assert!(gzip_resp.status_line.starts_with("HTTP/1.1 200"));
    assert!(
        !gzip_resp.headers.contains_key("content-encoding"),
        "Content-Encoding muss nach Gzip-Dekomprimierung entfernt werden, war: {:?}",
        gzip_resp.headers.get("content-encoding")
    );
    let gzip_cl: usize = gzip_resp
        .headers
        .get("content-length")
        .expect("Content-Length muss nach Gzip-Transform gesetzt sein")
        .parse()
        .unwrap();
    assert_eq!(gzip_cl, gzip_resp.body.len());
    let gzip_body = String::from_utf8(gzip_resp.body).unwrap();
    assert!(
        gzip_body.contains(r#"<style data-nopane-cosmetic="1">"#),
        "Kosmetischer Style-Tag fehlt nach Gzip-Dekomprimierung: {gzip_body}"
    );
    assert!(gzip_body.contains(".sponsored-banner"));
    assert!(gzip_body.contains("#ad-overlay"));
    assert!(gzip_body.contains("<p>Clean Content</p>"));

    // 3. Non-HTML (application/json) bleibt unberührt
    let json_req = format!(
        "GET http://127.0.0.1:{upstream_port}/json HTTP/1.1\r\nHost: 127.0.0.1:{upstream_port}\r\nConnection: close\r\n\r\n"
    );
    let json_resp = send_http_and_parse(proxy_port, &json_req).await;
    assert!(json_resp.status_line.starts_with("HTTP/1.1 200"));
    let json_body = String::from_utf8(json_resp.body).unwrap();
    assert!(!json_body.contains("<style"));
    assert_eq!(json_body, r#"{"ok":true,"banner":".sponsored-banner"}"#);

    // 4. Pro-Domain-Deaktivierung (`SetDomainCosmeticDisabled`) überspringt Injektion (Plain & Gzip)
    ctrl.set_domain_cosmetic_disabled("127.0.0.1", true)
        .await
        .unwrap();
    assert!(ctrl.domain_stats("127.0.0.1").cosmetic_disabled);

    let plain_disabled = send_http_and_parse(proxy_port, &plain_req).await;
    let plain_disabled_body = String::from_utf8(plain_disabled.body).unwrap();
    assert!(
        !plain_disabled_body.contains("<style"),
        "Bei SetDomainCosmeticDisabled darf kein <style> injiziert werden"
    );
    assert_eq!(plain_disabled_body, original_html);

    let gzip_disabled = send_http_and_parse(proxy_port, &gzip_req).await;
    assert_eq!(
        gzip_disabled
            .headers
            .get("content-encoding")
            .map(String::as_str),
        Some("gzip"),
        "Unmodifizierte Gzip-Antwort muss Content-Encoding behalten"
    );
    let mut decoder = GzDecoder::new(&gzip_disabled.body[..]);
    let mut decoded_disabled = String::new();
    decoder.read_to_string(&mut decoded_disabled).unwrap();
    assert_eq!(decoded_disabled, original_html);

    // 5. Pro-Domain wieder aktivieren -> Injektion greift sofort wieder
    ctrl.set_domain_cosmetic_disabled("127.0.0.1", false)
        .await
        .unwrap();
    let plain_reenabled = send_http_and_parse(proxy_port, &plain_req).await;
    let plain_reenabled_body = String::from_utf8(plain_reenabled.body).unwrap();
    assert!(plain_reenabled_body.contains(r#"<style data-nopane-cosmetic="1">"#));

    // 6. Globale Deaktivierung via update_settings -> Injektion aus
    let mut settings = ctrl.config().settings;
    settings.cosmetic_filtering_enabled = false;
    ctrl.update_settings(settings).await.unwrap();
    let plain_global_off = send_http_and_parse(proxy_port, &plain_req).await;
    let plain_global_off_body = String::from_utf8(plain_global_off.body).unwrap();
    assert!(!plain_global_off_body.contains("<style"));
    assert_eq!(plain_global_off_body, original_html);

    ctrl.shutdown().await.unwrap();
    upstream_task.abort();
    let _ = std::fs::remove_dir_all(&data_dir);
}

#[tokio::test]
async fn tls_bypass_policy_and_ca_init_status_in_temp_dir() {
    let data_dir = make_temp_dir("tls-ca-e2e");
    let mock = Arc::new(InMemoryProxyManager::disabled());

    // 1. RuntimeController-Integration: Defaults & dynamischer Bypass ohne echte Store-Mutation
    let ctrl = RuntimeController::with_proxy_manager(
        RuntimeOptions {
            data_dir: data_dir.clone(),
            bind_addr: LoopbackAddr::ephemeral(),
            manage_system_proxy: false,
            enable_ipc_server: false,
            control_pipe_name: None,
            register_global_cleanup: false,
        },
        mock,
    )
    .unwrap();

    let status = ctrl.status();
    assert_eq!(status.ca_status.store_scope, CaStoreScope::LocalMachineRoot);
    assert!(status.ca_status.requires_uac_for_store_ops);
    assert!(!status.ca_status.initialized);
    assert!(!status.ca_status.installed_in_store);

    // Pflicht-Bypass-Domains müssen bereits ab Werk als bypassed gemeldet werden
    for domain in [
        "login.sparkasse.de",
        "www.paypal.com",
        "fe2.update.microsoft.com",
        "login.microsoftonline.com",
        "store.steampowered.com",
    ] {
        assert!(
            ctrl.domain_stats(domain).is_bypassed,
            "Standard-Bypass-Domain {domain} muss is_bypassed=true melden"
        );
    }
    assert!(!ctrl.domain_stats("news.example.com").is_bypassed);

    // Dynamisches Hinzufügen & Entfernen einer benutzerdefinierten Bypass-Domain
    ctrl.add_bypass_domain("my-pinned-app.example")
        .await
        .unwrap();
    assert!(ctrl.domain_stats("my-pinned-app.example").is_bypassed);
    ctrl.remove_bypass_domain("my-pinned-app.example")
        .await
        .unwrap();
    assert!(!ctrl.domain_stats("my-pinned-app.example").is_bypassed);

    // Der Schalter in der Erweiterung kennt nur die geöffnete Seite. Er muss auch Ausnahmen
    // aufheben, die von einer übergeordneten Domain kommen, eigene wie mitgelieferte.
    ctrl.add_bypass_domain("*.twitch.tv").await.unwrap();
    for site in ["www.twitch.tv", "www.paypal.com"] {
        assert!(ctrl.domain_stats(site).is_bypassed, "{site}");
        ctrl.handle_control_command(ControlCommand::RemoveBypassDomain {
            domain: site.to_string(),
        })
        .await
        .unwrap();
        assert!(!ctrl.domain_stats(site).is_bypassed, "{site} bleibt ausgenommen");
    }
    assert!(ctrl.domain_stats("irc.chat.twitch.tv").is_bypassed);

    // Die Liste in der App entfernt dagegen genau den gewählten Eintrag.
    ctrl.add_bypass_domain("firma.example").await.unwrap();
    ctrl.add_bypass_domain("www.firma.example").await.unwrap();
    ctrl.remove_bypass_domain("www.firma.example").await.unwrap();
    assert!(ctrl.domain_stats("firma.example").is_bypassed);

    ctrl.shutdown().await.unwrap();

    // 2. Direkte `tls-ca` Stack- & CA-Initialisierungsprüfung im Temp-Dir mit InMemoryCertStore
    //    (berührt NIEMALS das echte LocalMachine\ROOT!)
    let cfg = AppConfig::default();
    let stack = build_tls_stack(&cfg, &data_dir).unwrap();
    assert_eq!(
        stack.bypass_policy.decide("pinned-client.example", 443),
        TlsDecision::Inspect
    );
    stack
        .bypass_policy
        .record_pinning_failure("pinned-client.example");
    assert!(matches!(
        stack.bypass_policy.decide("pinned-client.example", 443),
        TlsDecision::Passthrough { .. }
    ));

    let ca_temp_dir = make_temp_dir("ca-isolated");
    let mem_store = Arc::new(InMemoryCertStore::new());
    let ca = LocalCertAuthority::with_store_backend(
        CaStoreScope::LocalMachineRoot,
        ca_temp_dir.clone(),
        mem_store,
    );

    let before = ca.status();
    assert!(!before.initialized);
    assert!(!before.installed_in_store);
    assert_eq!(before.store_scope, CaStoreScope::LocalMachineRoot);
    assert!(before.requires_uac_for_store_ops);

    let after_init = ca.ensure_initialized().await.unwrap();
    assert!(after_init.initialized);
    assert!(!after_init.installed_in_store);
    assert_eq!(
        after_init.thumbprint_sha256.as_deref().map(str::len),
        Some(64)
    );
    assert!(after_init.not_after.unwrap() > chrono::Utc::now());

    // Privater Schlüssel muss DPAPI-verschlüsselt sein (kein Klartext-PEM auf Disk)
    assert!(ca.cer_path().exists());
    assert!(ca.pem_path().exists());
    assert!(ca.key_path().exists());
    let raw_key_bytes = std::fs::read(ca.key_path()).unwrap();
    assert!(
        !String::from_utf8_lossy(&raw_key_bytes).contains("BEGIN PRIVATE KEY"),
        "CA-Private-Key darf niemals im Klartext auf der Festplatte liegen"
    );

    // Mock-Store Install/Uninstall-Lebenszyklus verifizieren
    let installed = ca.install_to_windows_store().await.unwrap();
    assert!(installed.installed_in_store);
    let uninstalled = ca.uninstall_from_windows_store().await.unwrap();
    assert!(!uninstalled.installed_in_store);

    let _ = std::fs::remove_dir_all(&data_dir);
    let _ = std::fs::remove_dir_all(&ca_temp_dir);
}
