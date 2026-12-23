//! Verträglichkeit mit Programmen: Spiele, Launcher und Chats müssen ihre eigene, unveränderte
//! Verbindung bekommen, Browser dagegen die volle Filterung.
//!
//! WICHTIG: Kein Test verändert die echte Windows-Registry oder `LocalMachine\ROOT`!

use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use app_runtime::{RuntimeController, RuntimeOptions};
use bytes::Bytes;
use contracts::{
    effective_bypass_entries, AppConfig, AppController, BypassPolicy, CaStoreScope, CertAuthority,
    LoopbackAddr, SystemProxyManager, TlsStack, TrafficDisposition, TrafficEvent, UserRule,
    UserRuleKind,
};
use http_body_util::{BodyExt, Full, StreamBody};
use hyper::body::{Frame, Incoming};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use proxy_core::{ClientPolicy, ProcessResolver, ProxyHandle, ProxyServer, Telemetry};
use rustls::{ClientConfig, RootCertStore, ServerConfig};
use rustls_pki_types::{CertificateDer, PrivatePkcs8KeyDer, ServerName};
use tls_ca::{DefaultBypassPolicy, InMemoryCertStore, LocalCertAuthority, MitmConnectHandler};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::{TlsAcceptor, TlsConnector};
use uuid::Uuid;
use win_sysproxy::InMemoryProxyManager;

fn make_temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nopane-apps-{label}-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

struct FixedProcess(&'static str);
impl ProcessResolver for FixedProcess {
    fn process_name(&self, _client_port: u16, _proxy_port: u16) -> Option<String> {
        Some(self.0.to_string())
    }
}

#[allow(deprecated)]
fn trusting(cert: &[u8]) -> Arc<ClientConfig> {
    let mut roots = RootCertStore::empty();
    roots.add(CertificateDer::from(cert.to_vec())).unwrap();
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    Arc::new(
        ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth(),
    )
}

/// HTTPS-Server: `GET` liefert HTML, `POST` die Anzahl empfangener Bytes.
#[allow(deprecated)]
async fn start_https_upstream() -> (u16, Vec<u8>) {
    let cert = rcgen::generate_simple_self_signed(vec!["127.0.0.1".to_string()]).unwrap();
    let cert_der = cert.cert.der().to_vec();
    let key = PrivatePkcs8KeyDer::from(cert.key_pair.serialize_der());
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![CertificateDer::from(cert_der.clone())], key.into())
        .unwrap();
    let acceptor = TlsAcceptor::from(Arc::new(config));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                let Ok(tls) = acceptor.accept(tcp).await else {
                    return;
                };
                let svc = service_fn(|req: Request<Incoming>| async move {
                    let is_post = req.method() == "POST";
                    let received = req.into_body().collect().await.unwrap().to_bytes().len();
                    let (kind, body) = if is_post {
                        ("text/plain", received.to_string())
                    } else {
                        let html =
                            "<html><head></head><body><div class=\"werbung\"></div></body></html>";
                        ("text/html; charset=utf-8", html.to_string())
                    };
                    Ok::<_, Infallible>(
                        Response::builder()
                            .header("content-type", kind)
                            .body(Full::new(Bytes::from(body)))
                            .unwrap(),
                    )
                });
                let _ = http1::Builder::new()
                    .serve_connection(TokioIo::new(tls), svc)
                    .await;
            });
        }
    });
    (port, cert_der)
}

struct TestProxy {
    handle: ProxyHandle,
    telemetry: Arc<Telemetry>,
    root_ca: Vec<u8>,
    dir: PathBuf,
}

impl TestProxy {
    /// Proxy mit installierter Test-CA, dessen Clients alle als `process` erkannt werden.
    async fn start(process: &'static str, upstream_cert: &[u8]) -> Self {
        let dir = make_temp_dir("proxy");
        let config = AppConfig {
            user_rules: vec![UserRule {
                id: "kosmetik".to_string(),
                kind: UserRuleKind::CustomAdblock,
                value: "##.werbung".to_string(),
                enabled: true,
                note: None,
            }],
            ..Default::default()
        };
        let ca = Arc::new(LocalCertAuthority::with_store_backend(
            CaStoreScope::LocalMachineRoot,
            dir.clone(),
            Arc::new(InMemoryCertStore::new()),
        ));
        ca.install_to_windows_store().await.unwrap();
        let root_ca = ca.root_cert_der().unwrap();
        let bypass: Arc<dyn BypassPolicy> =
            Arc::new(DefaultBypassPolicy::new(effective_bypass_entries(&config)));
        let handler = MitmConnectHandler::with_upstream_tls_config(
            Arc::clone(&ca),
            Arc::clone(&bypass),
            true,
            trusting(upstream_cert),
        );
        let telemetry = Arc::new(Telemetry::new());
        let handle = ProxyServer::start(
            LoopbackAddr::ephemeral(),
            filter_engine::build_filter_engine(&config, &dir).unwrap(),
            TlsStack {
                cert_authority: ca,
                connect_handler: Arc::new(handler),
                bypass_policy: bypass,
            },
            Arc::new(AtomicBool::new(false)),
            Arc::clone(&telemetry),
            Arc::new(ClientPolicy::new(Arc::new(FixedProcess(process)), &config)),
        )
        .await
        .unwrap();
        Self {
            handle,
            telemetry,
            root_ca,
            dir,
        }
    }

    async fn connect(&self, upstream_port: u16) -> TcpStream {
        let mut tcp = TcpStream::connect(("127.0.0.1", self.handle.bound_addr.port()))
            .await
            .unwrap();
        let req = format!(
            "CONNECT 127.0.0.1:{upstream_port} HTTP/1.1\r\nHost: 127.0.0.1:{upstream_port}\r\n\r\n"
        );
        tcp.write_all(req.as_bytes()).await.unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            head.push(tcp.read_u8().await.unwrap());
        }
        assert!(
            head.starts_with(b"HTTP/1.1 200"),
            "{}",
            String::from_utf8_lossy(&head)
        );
        tcp
    }

    async fn https<B>(&self, port: u16, trusted: &[u8], req: Request<B>) -> std::io::Result<String>
    where
        B: hyper::body::Body<Data = Bytes, Error = Infallible> + Send + Unpin + 'static,
    {
        let tcp = self.connect(port).await;
        let tls = TlsConnector::from(trusting(trusted))
            .connect(ServerName::try_from("127.0.0.1").unwrap(), tcp)
            .await?;
        let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(tls))
            .await
            .unwrap();
        tokio::spawn(conn);
        let resp = sender.send_request(req).await.unwrap();
        let body = resp.into_body().collect().await.unwrap().to_bytes();
        Ok(String::from_utf8(body.to_vec()).unwrap())
    }

    fn events(&self) -> Vec<TrafficEvent> {
        self.telemetry.recent_events(10, None)
    }

    async fn stop(self) {
        self.handle.shutdown().await;
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn get(port: u16) -> Request<Full<Bytes>> {
    Request::builder()
        .uri("/")
        .header("host", format!("127.0.0.1:{port}"))
        .body(Full::default())
        .unwrap()
}

#[tokio::test]
async fn browser_https_pages_are_filtered_and_logged_once() {
    let (port, upstream_cert) = start_https_upstream().await;
    let proxy = TestProxy::start("chrome.exe", &upstream_cert).await;

    let html = proxy.https(port, &proxy.root_ca, get(port)).await.unwrap();
    assert!(
        html.contains("data-nopane-cosmetic"),
        "Kosmetik fehlt über HTTPS: {html}"
    );
    let events = proxy.events();
    assert_eq!(events.len(), 1, "eine Anfrage, ein Eintrag: {events:?}");
    assert_eq!(events[0].disposition, TrafficDisposition::Allowed);
    assert_eq!(events[0].status_code, Some(200));
    assert_eq!(events[0].process.as_deref(), Some("chrome.exe"));
    assert!(events[0].cosmetic_applied);

    // Über einen Service Worker geladene Seiten sind für den Browser kein `document` mehr.
    let mut via_worker = get(port);
    let headers = via_worker.headers_mut();
    headers.insert("sec-fetch-dest", "empty".parse().unwrap());
    headers.insert("sec-fetch-mode", "navigate".parse().unwrap());
    let html = proxy.https(port, &proxy.root_ca, via_worker).await.unwrap();
    assert!(html.contains("data-nopane-cosmetic"), "{html}");

    // Großer Upload ohne Content-Length: wird durchgestreamt und kommt vollständig an.
    let chunks = (0..64).map(|_| Ok(Frame::data(Bytes::from(vec![7u8; 32 * 1024]))));
    let upload = Request::builder()
        .method("POST")
        .uri("/upload")
        .header("host", format!("127.0.0.1:{port}"))
        .body(StreamBody::new(Chunks(chunks)))
        .unwrap();
    let received = proxy.https(port, &proxy.root_ca, upload).await.unwrap();
    assert_eq!(received, (64 * 32 * 1024).to_string());
    proxy.stop().await;
}

struct Chunks<I>(I);
impl<I: Iterator + Unpin> futures_core::Stream for Chunks<I> {
    type Item = I::Item;
    fn poll_next(
        mut self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<I::Item>> {
        std::task::Poll::Ready(self.0.next())
    }
}

#[tokio::test]
async fn games_and_unknown_programs_keep_their_original_certificate() {
    let (port, upstream_cert) = start_https_upstream().await;
    for (process, expected) in [
        ("escapefromtarkov.exe", TrafficDisposition::Bypassed),
        ("beservice.exe", TrafficDisposition::Bypassed),
        ("unbekanntes-programm.exe", TrafficDisposition::Allowed),
    ] {
        let proxy = TestProxy::start(process, &upstream_cert).await;
        // Das Programm sieht das echte Server-Zertifikat, nicht das von Nopane.
        let html = proxy.https(port, &upstream_cert, get(port)).await.unwrap();
        assert!(!html.contains("data-nopane-cosmetic"), "{process}");
        assert!(
            proxy.https(port, &proxy.root_ca, get(port)).await.is_err(),
            "{process}"
        );
        assert_eq!(proxy.events()[0].disposition, expected, "{process}");
        proxy.stop().await;
    }
}

#[tokio::test]
async fn chat_protocols_where_the_server_speaks_first_work_even_in_browsers() {
    // Wie IRC (Twitch-Chat): kein TLS, der Server begrüßt zuerst.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (mut tcp, _) = listener.accept().await.unwrap();
        tcp.write_all(b":server 001 willkommen\r\n").await.unwrap();
        let mut buf = [0u8; 10];
        tcp.read_exact(&mut buf).await.unwrap();
        tcp.write_all(&buf).await.unwrap();
    });
    let proxy = TestProxy::start("firefox.exe", &start_https_upstream().await.1).await;
    let mut chat = proxy.connect(port).await;
    let mut greeting = [0u8; 24];
    tokio::time::timeout(Duration::from_secs(8), chat.read_exact(&mut greeting))
        .await
        .expect("Server-Begrüßung muss ankommen")
        .unwrap();
    assert_eq!(&greeting, b":server 001 willkommen\r\n");
    chat.write_all(b"NICK abc\r\n").await.unwrap();
    let mut echo = [0u8; 10];
    chat.read_exact(&mut echo).await.unwrap();
    assert_eq!(&echo, b"NICK abc\r\n");
    proxy.stop().await;
}

fn controller(dir: &std::path::Path, mock: &Arc<InMemoryProxyManager>) -> Arc<RuntimeController> {
    RuntimeController::with_proxy_manager(
        RuntimeOptions {
            data_dir: dir.to_path_buf(),
            bind_addr: LoopbackAddr::ephemeral(),
            manage_system_proxy: true,
            enable_ipc_server: false,
            control_pipe_name: None,
            register_global_cleanup: false,
        },
        Arc::clone(mock) as Arc<dyn SystemProxyManager>,
    )
    .unwrap()
}

#[tokio::test]
async fn exemptions_apply_live_and_survive_restart() {
    let dir = make_temp_dir("schalter");
    let mock = Arc::new(InMemoryProxyManager::disabled());
    let ctrl = controller(&dir, &mock);
    let overrides = || {
        mock.capture_snapshot()
            .unwrap()
            .proxy_override
            .unwrap_or_default()
    };
    let has = |ctrl: &RuntimeController, domain: &str| {
        ctrl.list_bypass_entries()
            .iter()
            .any(|e| e.pattern == domain && e.enabled)
    };

    ctrl.start_protection().await.unwrap();
    assert!(overrides().contains("*.escapefromtarkov.com"));
    assert!(has(&ctrl, "escapefromtarkov.com"));

    // Eigene Ausnahmen lassen alle Standard-Ausnahmen unangetastet.
    ctrl.add_bypass_domain("Meine-Firma.example").await.unwrap();
    assert!(has(&ctrl, "meine-firma.example") && has(&ctrl, "discord.com"));

    // Eine einzelne Standard-Ausnahme lässt sich abschalten und wiederherstellen.
    ctrl.remove_bypass_domain("discord.com").await.unwrap();
    assert!(!has(&ctrl, "discord.com"));
    drop(ctrl);

    let ctrl = controller(&dir, &mock);
    assert!(!has(&ctrl, "discord.com") && has(&ctrl, "escapefromtarkov.com"));
    assert!(has(&ctrl, "meine-firma.example"));
    ctrl.add_bypass_domain("discord.com").await.unwrap();
    ctrl.remove_bypass_domain("meine-firma.example")
        .await
        .unwrap();
    assert!(has(&ctrl, "discord.com") && !has(&ctrl, "meine-firma.example"));
    assert!(ctrl.config().bypass_entries.is_empty());

    ctrl.shutdown().await.unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn status_always_matches_reality() {
    let dir = make_temp_dir("status");
    let mock = Arc::new(InMemoryProxyManager::disabled());
    let ctrl = controller(&dir, &mock);
    let enabled = || mock.capture_snapshot().unwrap().proxy_enable == Some(1);

    // Pause ohne laufenden Schutz darf später nicht „aktiv“ vortäuschen.
    assert!(ctrl.pause_for(Duration::from_secs(60)).await.is_err());

    ctrl.start_protection().await.unwrap();
    assert!(enabled());
    ctrl.reset_system_proxy().await.unwrap();
    assert!(!enabled());
    assert!(
        ctrl.status().bind_addr.is_none(),
        "nach dem Zurücksetzen ist der Schutz aus"
    );

    // Neuer Port gilt sofort, ungültige Ports werden abgelehnt.
    ctrl.start_protection().await.unwrap();
    let free = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = free.local_addr().unwrap().port();
    let mut settings = ctrl.config().settings;
    let old_port = settings.proxy_port;
    settings.proxy_port = port;
    assert!(
        ctrl.update_settings(settings.clone()).await.is_err(),
        "Port ist noch belegt"
    );
    assert_eq!(ctrl.config().settings.proxy_port, old_port);
    assert!(
        ctrl.status().bind_addr.is_some() && enabled(),
        "alter Zustand läuft weiter"
    );
    drop(free);
    ctrl.update_settings(settings.clone()).await.unwrap();
    assert_eq!(ctrl.status().bind_addr.unwrap().port(), port);
    settings.proxy_port = 80;
    assert!(ctrl.update_settings(settings).await.is_err());

    ctrl.shutdown().await.unwrap();
    assert!(!enabled());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn custom_lists_can_be_removed_but_builtin_ones_cannot() {
    let dir = make_temp_dir("listen");
    let ctrl = controller(&dir, &Arc::new(InMemoryProxyManager::disabled()));
    assert!(ctrl.add_custom_list("Kaputt", "ftp://x").await.is_err());
    // Port 9 lehnt ab: Die Liste bleibt mit Fehlermeldung bestehen.
    ctrl.add_custom_list("Eigene", "http://127.0.0.1:9/liste.txt")
        .await
        .unwrap();
    let list = ctrl
        .list_filter_lists()
        .into_iter()
        .find(|l| !l.builtin)
        .unwrap();
    assert!(list.last_error.is_some());
    assert!(ctrl.add_custom_list("Doppelt", &list.url).await.is_err());
    ctrl.remove_custom_list(&list.id).await.unwrap();
    assert!(ctrl.list_filter_lists().iter().all(|l| l.builtin));
    let builtin = ctrl.list_filter_lists()[0].id.clone();
    assert!(ctrl.remove_custom_list(&builtin).await.is_err());
    let _ = std::fs::remove_dir_all(&dir);
}
