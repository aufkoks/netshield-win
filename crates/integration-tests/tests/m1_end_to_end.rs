//! Integrations- und End-to-End-Tests für Meilenstein 1.
//! WICHTIG: Kein Test verändert die echte Windows-Registry des Nutzers!
//! Es werden ausschließlich `InMemoryProxyManager`, temporäre Ordner und eindeutige Named Pipes genutzt.

use std::convert::Infallible;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use app_runtime::{RuntimeController, RuntimeOptions};
use bytes::Bytes;
use contracts::{
    AppController, CaStoreScope, ControlCommand, ControlPayload, ControlRequest, ControlResponse,
    FilterEngine, FilterRequest, LoopbackAddr, ProxySnapshot, ResourceType, SystemProxyManager,
    TrafficDisposition, UserRule, UserRuleKind,
};
use filter_engine::BasicFilterEngine;
use http_body_util::Full;
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::windows::named_pipe::ClientOptions;
use tokio::net::{TcpListener, TcpStream};
use uuid::Uuid;
use win_sysproxy::{InMemoryProxyManager, ProxyBackupStore, ProxyGuard};

fn make_temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("netshield-it-{label}-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn unique_pipe(label: &str) -> String {
    format!(r"\\.\pipe\NetShieldWin-Test-{label}-{}", Uuid::new_v4())
}

async fn start_mock_http_upstream() -> (u16, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_clone = Arc::clone(&hits);

    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let hits = Arc::clone(&hits_clone);
            tokio::spawn(async move {
                let io = TokioIo::new(stream);
                let svc = service_fn(move |req: Request<Incoming>| {
                    let hits = Arc::clone(&hits);
                    async move {
                        hits.fetch_add(1, Ordering::SeqCst);
                        let body = format!("UPSTREAM_OK:{}", req.uri().path());
                        Ok::<_, Infallible>(
                            Response::builder()
                                .status(StatusCode::OK)
                                .header("content-type", "text/plain")
                                .body(Full::new(Bytes::from(body)))
                                .unwrap(),
                        )
                    }
                });
                let _ = http1::Builder::new().serve_connection(io, svc).await;
            });
        }
    });

    (port, hits)
}

async fn send_raw_http(proxy_port: u16, raw_req: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", proxy_port)).await.unwrap();
    stream.write_all(raw_req.as_bytes()).await.unwrap();
    stream.flush().await.unwrap();

    let mut buf = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(3), stream.read_to_end(&mut buf)).await;
    String::from_utf8_lossy(&buf).to_string()
}

#[tokio::test]
async fn loopback_enforcement_and_self_loop_rejected() {
    assert!(LoopbackAddr::try_from_socket_addr(SocketAddr::new(
        IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        8888,
    ))
    .is_err());

    let data_dir = make_temp_dir("loopback");
    let mock = Arc::new(InMemoryProxyManager::disabled());
    let ctrl = RuntimeController::with_proxy_manager(
        RuntimeOptions {
            data_dir: data_dir.clone(),
            bind_addr: LoopbackAddr::ephemeral(),
            manage_system_proxy: true,
            enable_ipc_server: false,
            control_pipe_name: None,
            register_global_cleanup: false,
        },
        mock.clone(),
    )
    .unwrap();

    let status = ctrl.start_protection().await.unwrap();
    let addr = status.bind_addr.expect("Proxy muss gebundene LoopbackAddr melden");
    assert_eq!(addr.to_socket_addr().ip(), IpAddr::V4(Ipv4Addr::LOCALHOST));
    assert_eq!(status.ca_status.store_scope, CaStoreScope::LocalMachineRoot);
    assert!(status.ca_status.requires_uac_for_store_ops);
    assert!(status.cosmetic_filtering_enabled);

    // Self-Loop auf eigenen Port muss mit 400 abgewiesen werden.
    let raw = format!(
        "GET http://127.0.0.1:{}/test HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n",
        addr.port(),
        addr.port()
    );
    let resp = send_raw_http(addr.port(), &raw).await;
    assert!(resp.starts_with("HTTP/1.1 400"), "Erwartet 400 bei Self-Loop, erhalten: {resp}");

    ctrl.shutdown().await.unwrap();
    assert_eq!(mock.current().proxy_enable, Some(0));
    let _ = std::fs::remove_dir_all(&data_dir);
}

#[test]
fn filter_engine_hosts_adblock_exceptions_and_user_rules() {
    let rules = r#"
        0.0.0.0 hosts-ad.example.test
        ||adblock-ad.example.test^
        @@||allowed.adblock-ad.example.test^
    "#;
    let engine = BasicFilterEngine::from_rules_text(rules, true);

    let check = |host: &str| {
        engine
            .evaluate(&FilterRequest {
                url: format!("http://{host}/script.js"),
                host: host.to_string(),
                source_url: None,
                resource_type: ResourceType::Script,
            })
            .is_blocked()
    };

    assert!(check("hosts-ad.example.test"));
    assert!(check("adblock-ad.example.test"));
    assert!(check("cdn.adblock-ad.example.test"));
    assert!(!check("allowed.adblock-ad.example.test"));
    assert!(!check("clean.example.test"));

    engine
        .set_user_rules(vec![
            UserRule {
                id: "allow-1".into(),
                kind: UserRuleKind::AllowDomain,
                value: "hosts-ad.example.test".into(),
                enabled: true,
                note: None,
            },
            UserRule {
                id: "block-1".into(),
                kind: UserRuleKind::BlockDomain,
                value: "clean.example.test".into(),
                enabled: true,
                note: None,
            },
        ])
        .unwrap();

    assert!(!check("hosts-ad.example.test"));
    assert!(check("clean.example.test"));
}

#[tokio::test]
async fn http_proxy_e2e_allow_block_whitelist_and_pause() {
    let (upstream_port, upstream_hits) = start_mock_http_upstream().await;
    let data_dir = make_temp_dir("http-e2e");
    let mock = Arc::new(InMemoryProxyManager::disabled());

    let ctrl = RuntimeController::with_proxy_manager(
        RuntimeOptions {
            data_dir: data_dir.clone(),
            bind_addr: LoopbackAddr::ephemeral(),
            manage_system_proxy: true,
            enable_ipc_server: false,
            control_pipe_name: None,
            register_global_cleanup: false,
        },
        mock.clone(),
    )
    .unwrap();

    let status = ctrl.start_protection().await.unwrap();
    let proxy_port = status.bind_addr.unwrap().port();
    assert_eq!(mock.current().proxy_enable, Some(1));

    // 1. Erlaubter Request erreicht Upstream
    let allow_req = format!(
        "GET http://127.0.0.1:{upstream_port}/hello HTTP/1.1\r\nHost: 127.0.0.1:{upstream_port}\r\nConnection: close\r\n\r\n"
    );
    let resp = send_raw_http(proxy_port, &allow_req).await;
    assert!(resp.starts_with("HTTP/1.1 200"), "Antwort war: {resp}");
    assert!(resp.contains("UPSTREAM_OK:/hello"));
    assert_eq!(upstream_hits.load(Ordering::SeqCst), 1);

    // 2. Geblockte Domain (aus Starter-Regelset) wird abgefangen — Upstream wird NICHT kontaktiert
    let blocked_req = "GET http://ads.example.test/banner.js HTTP/1.1\r\nHost: ads.example.test\r\nConnection: close\r\n\r\n";
    let resp = send_raw_http(proxy_port, blocked_req).await;
    assert!(resp.starts_with("HTTP/1.1 403"), "Antwort war: {resp}");
    assert!(resp.to_ascii_lowercase().contains("x-netshield-blocked: 1"));
    assert_eq!(upstream_hits.load(Ordering::SeqCst), 1);

    let events = ctrl.recent_events(5, None);
    assert_eq!(events[0].disposition, TrafficDisposition::Blocked);
    assert_eq!(events[0].host, "ads.example.test");

    // 3. 1-Klick-Block auf lokale Upstream-Adresse -> wird sofort geblockt
    ctrl.quick_block_domain("127.0.0.1").await.unwrap();
    let resp = send_raw_http(proxy_port, &allow_req).await;
    assert!(resp.starts_with("HTTP/1.1 403"), "Erwartet 403 nach Block: {resp}");
    assert_eq!(upstream_hits.load(Ordering::SeqCst), 1);

    // 4. Pause-Modus lässt temporär wieder durch
    ctrl.pause_for(Duration::from_secs(60)).await.unwrap();
    let resp = send_raw_http(proxy_port, &allow_req).await;
    assert!(resp.starts_with("HTTP/1.1 200"), "Erwartet 200 im Pause-Modus: {resp}");
    assert_eq!(upstream_hits.load(Ordering::SeqCst), 2);
    assert_eq!(ctrl.recent_events(1, None)[0].disposition, TrafficDisposition::PausedAllow);

    // 5. Resume blockt erneut; Quick-Allow lässt dauerhaft durch
    ctrl.resume().await.unwrap();
    let resp = send_raw_http(proxy_port, &allow_req).await;
    assert!(resp.starts_with("HTTP/1.1 403"), "Erwartet 403 nach Resume: {resp}");

    ctrl.quick_allow_domain("127.0.0.1").await.unwrap();
    let resp = send_raw_http(proxy_port, &allow_req).await;
    assert!(resp.starts_with("HTTP/1.1 200"), "Erwartet 200 nach Whitelist: {resp}");
    assert_eq!(upstream_hits.load(Ordering::SeqCst), 3);

    ctrl.shutdown().await.unwrap();
    assert_eq!(mock.current().proxy_enable, Some(0));
    let _ = std::fs::remove_dir_all(&data_dir);
}

#[tokio::test]
async fn connect_tunnel_passthrough_and_blocked_domain() {
    // Lokaler TCP-Echo-Server
    let echo = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let echo_port = echo.local_addr().unwrap().port();
    tokio::spawn(async move {
        if let Ok((mut s, _)) = echo.accept().await {
            let mut buf = [0u8; 64];
            if let Ok(n) = s.read(&mut buf).await {
                let _ = s.write_all(&buf[..n]).await;
            }
        }
    });

    let data_dir = make_temp_dir("connect");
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
    let proxy_port = ctrl.start_protection().await.unwrap().bind_addr.unwrap().port();

    // Erlaubter CONNECT-Tunnel überträgt Daten bidirektional
    let mut stream = TcpStream::connect(("127.0.0.1", proxy_port)).await.unwrap();
    let req = format!(
        "CONNECT 127.0.0.1:{echo_port} HTTP/1.1\r\nHost: 127.0.0.1:{echo_port}\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).await.unwrap();

    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    reader.read_line(&mut status_line).await.unwrap();
    assert!(status_line.starts_with("HTTP/1.1 200"), "Status war: {status_line}");
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).await.unwrap();
        if line == "\r\n" || line.is_empty() {
            break;
        }
    }

    let mut tunnel = reader.into_inner();
    tunnel.write_all(b"ping-tunnel").await.unwrap();
    let mut echo_buf = [0u8; 11];
    tokio::time::timeout(Duration::from_secs(3), tunnel.read_exact(&mut echo_buf))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&echo_buf, b"ping-tunnel");

    // Geblockte Domain wird auch bei CONNECT mit 403 abgelehnt
    let resp = send_raw_http(
        proxy_port,
        "CONNECT ads.example.test:443 HTTP/1.1\r\nHost: ads.example.test:443\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(resp.starts_with("HTTP/1.1 403"), "Erwartet 403 für geblocktes CONNECT: {resp}");

    ctrl.shutdown().await.unwrap();
    let _ = std::fs::remove_dir_all(&data_dir);
}

#[tokio::test]
async fn proxy_guard_drop_restore_and_stale_crash_recovery() {
    let data_dir = make_temp_dir("crash-recovery");
    let backup = ProxyBackupStore::in_dir(&data_dir);

    let initial = ProxySnapshot {
        proxy_enable: Some(0),
        proxy_server: None,
        proxy_override: Some("localhost;<local>".to_string()),
        captured_at: chrono::Utc::now(),
    };
    let mock = Arc::new(InMemoryProxyManager::new(initial.clone()));

    // 1. ProxyGuard-Drop stellt Snapshot zuverlässig wieder her
    {
        let _guard = ProxyGuard::activate(
            mock.clone(),
            backup.clone(),
            LoopbackAddr::new(8899),
            "localhost",
            false,
        )
        .unwrap();
        assert_eq!(mock.current().proxy_enable, Some(1));
    }
    assert_eq!(mock.current().proxy_enable, Some(0));
    assert_eq!(mock.current().proxy_override.as_deref(), Some("localhost;<local>"));

    // 2. Simuliertes verwaistes Backup nach Absturz (`taskkill /F`)
    backup.save_active(&initial).unwrap();
    mock.enable_proxy(LoopbackAddr::new(9123), "localhost").unwrap();
    assert_eq!(mock.current().proxy_enable, Some(1));

    let ctrl = RuntimeController::with_proxy_manager(
        RuntimeOptions {
            data_dir: data_dir.clone(),
            bind_addr: LoopbackAddr::ephemeral(),
            manage_system_proxy: false,
            enable_ipc_server: false,
            control_pipe_name: None,
            register_global_cleanup: false,
        },
        mock.clone(),
    )
    .unwrap();

    assert!(ctrl.status().recovered_stale_proxy);
    assert_eq!(mock.current().proxy_enable, Some(0));
    assert_eq!(mock.current().proxy_server, None);
    assert!(!backup.path().exists());

    ctrl.shutdown().await.unwrap();
    let _ = std::fs::remove_dir_all(&data_dir);
}

#[tokio::test]
async fn named_pipe_control_ipc_roundtrip() {
    let data_dir = make_temp_dir("ipc");
    let pipe = unique_pipe("ipc");
    let mock = Arc::new(InMemoryProxyManager::disabled());

    let ctrl = RuntimeController::with_proxy_manager(
        RuntimeOptions {
            data_dir: data_dir.clone(),
            bind_addr: LoopbackAddr::ephemeral(),
            manage_system_proxy: false,
            enable_ipc_server: true,
            control_pipe_name: Some(pipe.clone()),
            register_global_cleanup: false,
        },
        mock,
    )
    .unwrap();
    ctrl.start_ipc().await.unwrap();
    ctrl.start_protection().await.unwrap();

    let client = ClientOptions::new().open(&pipe).unwrap();
    let (read_half, mut write_half) = tokio::io::split(client);
    let mut reader = BufReader::new(read_half);

    async fn call_ipc(
        write_half: &mut tokio::io::WriteHalf<tokio::net::windows::named_pipe::NamedPipeClient>,
        reader: &mut BufReader<tokio::io::ReadHalf<tokio::net::windows::named_pipe::NamedPipeClient>>,
        id: &str,
        command: ControlCommand,
    ) -> ControlResponse {
        let mut line = serde_json::to_vec(&ControlRequest {
            id: id.to_string(),
            command,
        })
        .unwrap();
        line.push(b'\n');
        write_half.write_all(&line).await.unwrap();
        write_half.flush().await.unwrap();

        let mut resp_line = String::new();
        tokio::time::timeout(Duration::from_secs(3), reader.read_line(&mut resp_line))
            .await
            .unwrap()
            .unwrap();
        serde_json::from_str(&resp_line).unwrap()
    }

    let pong = call_ipc(&mut write_half, &mut reader, "1", ControlCommand::Ping).await;
    assert!(pong.ok);
    assert!(matches!(pong.payload, Some(ControlPayload::Pong { .. })));

    let status = call_ipc(&mut write_half, &mut reader, "2", ControlCommand::GetStatus).await;
    assert!(status.ok);
    assert!(matches!(status.payload, Some(ControlPayload::Status(_))));

    let block = call_ipc(
        &mut write_half,
        &mut reader,
        "3",
        ControlCommand::QuickBlockDomain {
            domain: "ext-test.example".into(),
        },
    )
    .await;
    assert!(block.ok);

    let dstats = call_ipc(
        &mut write_half,
        &mut reader,
        "4",
        ControlCommand::GetDomainStats {
            domain: "ext-test.example".into(),
        },
    )
    .await;
    match dstats.payload {
        Some(ControlPayload::DomainStats(s)) => assert!(s.is_blocked_by_user),
        other => panic!("Unerwartete Payload: {other:?}"),
    }

    let allow = call_ipc(
        &mut write_half,
        &mut reader,
        "5",
        ControlCommand::QuickAllowDomain {
            domain: "ext-test.example".into(),
        },
    )
    .await;
    assert!(allow.ok);

    let dstats2 = call_ipc(
        &mut write_half,
        &mut reader,
        "6",
        ControlCommand::GetDomainStats {
            domain: "ext-test.example".into(),
        },
    )
    .await;
    match dstats2.payload {
        Some(ControlPayload::DomainStats(s)) => {
            assert!(s.is_whitelisted);
            assert!(!s.is_blocked_by_user);
        }
        other => panic!("Unerwartete Payload: {other:?}"),
    }

    let events = call_ipc(
        &mut write_half,
        &mut reader,
        "7",
        ControlCommand::RecentEvents {
            limit: 10,
            domain_filter: None,
        },
    )
    .await;
    assert!(events.ok);
    assert!(matches!(events.payload, Some(ControlPayload::Events(_))));

    drop(write_half);
    drop(reader);
    ctrl.shutdown().await.unwrap();
    let _ = std::fs::remove_dir_all(&data_dir);
}
