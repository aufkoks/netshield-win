//! Automatisierte Sicherheits-, Konfigurations-, Crash-Recovery- und Multi-Client-IPC-Tests.
//! WICHTIG: Kein Test verändert die echte Windows-Registry oder `LocalMachine\ROOT`!
//! Es werden ausschließlich `InMemoryProxyManager`, temporäre Ordner und eindeutige Named Pipes genutzt.

use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use app_runtime::{ConfigStore, RuntimeController, RuntimeOptions};
use contracts::{
    effective_bypass_entries, AppConfig, AppController, BypassCategory, CaStoreScope,
    ControlCommand, ControlPayload, ControlRequest, ControlResponse, LoopbackAddr, ProxySnapshot,
    SystemProxyManager, DEFAULT_CONTROL_PIPE_NAME,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient};
use uuid::Uuid;
use win_sysproxy::{InMemoryProxyManager, ProxyBackupStore};

fn make_temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("netshield-sec-{label}-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn unique_pipe(label: &str) -> String {
    format!(r"\\.\pipe\NetShieldWin-Test-{label}-{}", Uuid::new_v4())
}

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("workspace root")
        .to_path_buf()
}

fn collect_rs_files(root: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if path.is_dir() {
            if matches!(
                name_str.as_ref(),
                "target" | "node_modules" | ".git" | "dist"
            ) {
                continue;
            }
            // Test-Crate selbst überspringen (enthält bewusste Negativ-Testwerte)
            if path
                .components()
                .any(|c| c.as_os_str() == "integration-tests")
            {
                continue;
            }
            collect_rs_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

/// Schneidet `#[cfg(test)]`-Blöcke am Dateiende ab, sodass nur Produktionscode geprüft wird.
fn strip_cfg_test_tail(src: &str) -> &str {
    src.find("#[cfg(test)]")
        .map(|idx| &src[..idx])
        .unwrap_or(src)
}

#[test]
fn static_source_audit_no_wildcard_bind_and_ipc_hardening() {
    let root = workspace_root();
    let mut rs_files = Vec::new();
    collect_rs_files(&root.join("crates"), &mut rs_files);
    collect_rs_files(&root.join("apps"), &mut rs_files);

    assert!(
        !rs_files.is_empty(),
        "Es müssen Rust-Quelldateien im Workspace gefunden werden"
    );

    let mut violations = Vec::new();
    for file in &rs_files {
        let content = std::fs::read_to_string(file).unwrap();
        let prod_code = strip_cfg_test_tail(&content);

        for (line_idx, raw_line) in prod_code.lines().enumerate() {
            let line = raw_line.trim();
            if line.starts_with("//") || line.starts_with("/*") || line.starts_with('*') {
                continue;
            }

            // Direkte Wildcard-Bind-Literale (z. B. "0.0.0.0:8888", "[::]:8888") sind strikt verboten.
            if line.contains("\"0.0.0.0:") || line.contains("\"[::]:") {
                violations.push(format!(
                    "{}:{} enthält verbotenes Wildcard-Bind-Literal: {}",
                    file.display(),
                    line_idx + 1,
                    line
                ));
            }

            // Netzwerk-Bind- oder SocketAddr-Konstruktion mit UNSPECIFIED / 0.0.0.0 ist verboten.
            let is_net_bind_line = line.contains("TcpListener::bind")
                || line.contains("UdpSocket::bind")
                || line.contains("SocketAddr")
                || line.contains(".bind(");
            if is_net_bind_line
                && (line.contains("0.0.0.0")
                    || line.contains("UNSPECIFIED")
                    || line.contains("[0, 0, 0, 0]")
                    || line.contains("(0, 0, 0, 0)"))
            {
                violations.push(format!(
                    "{}:{} bindet an unspezifizierte Adresse: {}",
                    file.display(),
                    line_idx + 1,
                    line
                ));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "Sicherheitsverstöße beim statischen Bind-Audit gefunden:\n{}",
        violations.join("\n")
    );

    // Doppelte Loopback-Absicherung im Proxy-Server verifizieren
    let proxy_server_rs =
        std::fs::read_to_string(root.join("crates/proxy-core/src/server.rs")).unwrap();
    assert!(
        proxy_server_rs.contains("LoopbackAddr::try_from_socket_addr"),
        "proxy-core/src/server.rs muss LoopbackAddr::try_from_socket_addr prüfen"
    );
    assert!(
        proxy_server_rs.contains("is_loopback()"),
        "proxy-core/src/server.rs muss peer_addr.ip().is_loopback() prüfen"
    );

    // Named-Pipe-Server muss reject_remote_clients(true) für erste UND Folge-Instanzen erzwingen
    let ipc_server_rs =
        std::fs::read_to_string(root.join("crates/app-runtime/src/ipc_server.rs")).unwrap();
    let reject_count = ipc_server_rs.matches("reject_remote_clients(true)").count();
    assert!(
        reject_count >= 2,
        "app-runtime/src/ipc_server.rs muss reject_remote_clients(true) für initiale und nachfolgende Pipe-Instanzen setzen (gefunden: {reject_count})"
    );
}

#[test]
fn runtime_loopback_and_security_defaults() {
    // 1. LoopbackAddr akzeptiert ausschließlich 127.0.0.1:<port>
    let ok_ephemeral =
        LoopbackAddr::try_from_socket_addr(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0))
            .expect("127.0.0.1:0 muss erlaubt sein");
    assert_eq!(ok_ephemeral.to_host_port(), "127.0.0.1:0");

    let ok_default =
        LoopbackAddr::try_from_socket_addr(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 8888))
            .expect("127.0.0.1:8888 muss erlaubt sein");
    assert_eq!(ok_default.port(), 8888);

    let forbidden_addrs = [
        SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 8888),
        SocketAddr::new(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 42)), 8888),
        SocketAddr::new(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 8888),
        SocketAddr::new(IpAddr::V4(Ipv4Addr::new(172, 16, 0, 1)), 8888),
        SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), 8888),
        SocketAddr::new(IpAddr::V6(Ipv6Addr::UNSPECIFIED), 8888),
    ];
    for addr in forbidden_addrs {
        assert!(
            LoopbackAddr::try_from_socket_addr(addr).is_err(),
            "Nicht-127.0.0.1-Adresse {addr} hätte abgelehnt werden müssen"
        );
    }

    // 2. Verbindliche AppConfig-Sicherheitsdefaults
    let cfg = AppConfig::default();
    assert_eq!(cfg.settings.ca_store_scope, CaStoreScope::LocalMachineRoot);
    assert!(cfg.settings.ca_store_scope.requires_uac());
    assert!(cfg.settings.cosmetic_filtering_enabled);
    assert!(cfg.settings.https_inspection_enabled);
    assert!(
        cfg.settings.control_pipe_name.starts_with(r"\\.\pipe\"),
        "Control-Pipe muss lokale Named Pipe sein: {}",
        cfg.settings.control_pipe_name
    );
    assert_eq!(cfg.settings.control_pipe_name, DEFAULT_CONTROL_PIPE_NAME);

    // 3. Pflicht-Bypass-Kategorien müssen ab Werk aktiv sein
    let categories: Vec<BypassCategory> = effective_bypass_entries(&cfg)
        .iter()
        .filter(|e| e.enabled && e.builtin)
        .map(|e| e.category)
        .collect();
    for required in [
        BypassCategory::Banking,
        BypassCategory::Payment,
        BypassCategory::WindowsUpdate,
        BypassCategory::Auth,
        BypassCategory::GamingAntiCheat,
    ] {
        assert!(
            categories.contains(&required),
            "Standard-Bypass-Liste muss Kategorie {required:?} enthalten"
        );
    }
}

async fn connect_pipe_with_retry(pipe_name: &str) -> NamedPipeClient {
    for _ in 0..80 {
        match ClientOptions::new().open(pipe_name) {
            Ok(client) => return client,
            Err(err) if err.raw_os_error() == Some(231) || err.raw_os_error() == Some(2) => {
                // ERROR_PIPE_BUSY (231) oder kurzfristig noch nicht bereit (2)
                tokio::time::sleep(Duration::from_millis(15)).await;
            }
            Err(err) => panic!("Named Pipe {pipe_name} öffnen fehlgeschlagen: {err}"),
        }
    }
    panic!("Timeout beim Verbinden mit Named Pipe {pipe_name}");
}

async fn send_ipc_cmd(
    write_half: &mut tokio::io::WriteHalf<NamedPipeClient>,
    reader: &mut BufReader<tokio::io::ReadHalf<NamedPipeClient>>,
    id: &str,
    command: ControlCommand,
) -> ControlResponse {
    let mut encoded = serde_json::to_vec(&ControlRequest {
        id: id.to_string(),
        command,
    })
    .unwrap();
    encoded.push(b'\n');
    write_half.write_all(&encoded).await.unwrap();
    write_half.flush().await.unwrap();

    let mut line = String::new();
    tokio::time::timeout(Duration::from_secs(5), reader.read_line(&mut line))
        .await
        .expect("IPC-Antwort Timeout")
        .expect("IPC-Antwort Lesefehler");
    serde_json::from_str(&line).expect("Ungültige JSON-Antwort vom IPC-Server")
}

#[tokio::test]
async fn multi_client_concurrent_named_pipe_ipc() {
    let data_dir = make_temp_dir("multi-ipc");
    let pipe = unique_pipe("multi-ipc");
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

    // 6 parallele Clients, die gleichzeitig unterschiedliche Kommandos senden
    let mut handles = Vec::new();
    for worker_idx in 0..6usize {
        let pipe_name = pipe.clone();
        handles.push(tokio::spawn(async move {
            let client = connect_pipe_with_retry(&pipe_name).await;
            let (read_half, mut write_half) = tokio::io::split(client);
            let mut reader = BufReader::new(read_half);

            let ping_id = format!("c{worker_idx}-ping");
            let pong =
                send_ipc_cmd(&mut write_half, &mut reader, &ping_id, ControlCommand::Ping).await;
            assert!(pong.ok, "Ping fehlgeschlagen: {pong:?}");
            assert_eq!(pong.id, ping_id);
            assert!(matches!(pong.payload, Some(ControlPayload::Pong { .. })));

            let status_id = format!("c{worker_idx}-status");
            let status = send_ipc_cmd(
                &mut write_half,
                &mut reader,
                &status_id,
                ControlCommand::GetStatus,
            )
            .await;
            assert!(status.ok);
            assert_eq!(status.id, status_id);
            assert!(matches!(status.payload, Some(ControlPayload::Status(_))));

            // Worker-spezifische Domains vermeiden wechselseitiges Überschreiben
            let bypass_domain = format!("concurrent-bypass-{worker_idx}.example");
            let cosmetic_domain = format!("concurrent-cosmetic-{worker_idx}.example");

            let add_bypass = send_ipc_cmd(
                &mut write_half,
                &mut reader,
                &format!("c{worker_idx}-bypass"),
                ControlCommand::AddBypassDomain {
                    domain: bypass_domain.clone(),
                },
            )
            .await;
            assert!(
                add_bypass.ok,
                "AddBypassDomain fehlgeschlagen: {add_bypass:?}"
            );

            let cosmetic_off = send_ipc_cmd(
                &mut write_half,
                &mut reader,
                &format!("c{worker_idx}-cosmetic"),
                ControlCommand::SetDomainCosmeticDisabled {
                    domain: cosmetic_domain.clone(),
                    disabled: true,
                },
            )
            .await;
            assert!(
                cosmetic_off.ok,
                "SetDomainCosmeticDisabled fehlgeschlagen: {cosmetic_off:?}"
            );

            // Pause / Resume abwechselnd testen
            if worker_idx % 2 == 0 {
                let p = send_ipc_cmd(
                    &mut write_half,
                    &mut reader,
                    &format!("c{worker_idx}-pause"),
                    ControlCommand::Pause { duration_secs: 30 },
                )
                .await;
                assert!(p.ok);
            } else {
                let r = send_ipc_cmd(
                    &mut write_half,
                    &mut reader,
                    &format!("c{worker_idx}-resume"),
                    ControlCommand::Resume,
                )
                .await;
                assert!(r.ok);
            }

            let dstats = send_ipc_cmd(
                &mut write_half,
                &mut reader,
                &format!("c{worker_idx}-stats"),
                ControlCommand::GetDomainStats {
                    domain: cosmetic_domain,
                },
            )
            .await;
            assert!(dstats.ok);
            match dstats.payload {
                Some(ControlPayload::DomainStats(stats)) => {
                    assert!(stats.cosmetic_disabled, "cosmetic_disabled muss true sein");
                }
                other => panic!("Unerwartete DomainStats-Payload: {other:?}"),
            }
        }));
    }

    for h in handles {
        h.await.expect("Concurrent IPC Client Task panic");
    }

    // Sicherstellen, dass alle 6 Bypass-Domains & Cosmetic-Regeln konsistent angekommen sind
    let bypass_patterns: HashSet<String> = ctrl
        .list_bypass_entries()
        .into_iter()
        .map(|e| e.pattern)
        .collect();
    for worker_idx in 0..6usize {
        assert!(
            bypass_patterns.contains(&format!("concurrent-bypass-{worker_idx}.example")),
            "Bypass-Domain {worker_idx} fehlt nach parallelem IPC-Zugriff"
        );
        assert!(
            ctrl.domain_stats(&format!("concurrent-cosmetic-{worker_idx}.example"))
                .cosmetic_disabled
        );
    }

    // Fehlerhaftes JSON darf Server nicht abstürzen lassen
    let client = connect_pipe_with_retry(&pipe).await;
    let (read_half, mut write_half) = tokio::io::split(client);
    let mut reader = BufReader::new(read_half);

    write_half.write_all(b"{invalid-json}\n").await.unwrap();
    write_half.flush().await.unwrap();
    let mut err_line = String::new();
    tokio::time::timeout(Duration::from_secs(3), reader.read_line(&mut err_line))
        .await
        .unwrap()
        .unwrap();
    let err_resp: ControlResponse = serde_json::from_str(&err_line).unwrap();
    assert!(!err_resp.ok);
    assert!(err_resp.error.is_some());

    // Danach funktioniert Resume + Ping auf derselben Verbindung weiter
    let resume = send_ipc_cmd(
        &mut write_half,
        &mut reader,
        "final-resume",
        ControlCommand::Resume,
    )
    .await;
    assert!(resume.ok);
    let pong = send_ipc_cmd(
        &mut write_half,
        &mut reader,
        "final-ping",
        ControlCommand::Ping,
    )
    .await;
    assert!(pong.ok);

    drop(write_half);
    drop(reader);
    ctrl.shutdown().await.unwrap();
    let _ = std::fs::remove_dir_all(&data_dir);
}

#[tokio::test]
async fn config_persistence_roundtrip_and_crash_recovery_stress() {
    let data_dir = make_temp_dir("persist-recovery");
    let mock = Arc::new(InMemoryProxyManager::disabled());

    // --- Teil A: Konfigurations-Persistenz über Neustart ---
    {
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

        let mut settings = ctrl.config().settings;
        settings.cosmetic_filtering_enabled = false;
        settings.list_update_interval_hours = 12;
        settings.proxy_port = 8891;
        ctrl.update_settings(settings).await.unwrap();

        ctrl.quick_allow_domain("allow-persist.example")
            .await
            .unwrap();
        ctrl.quick_block_domain("block-persist.example")
            .await
            .unwrap();
        ctrl.set_domain_cosmetic_disabled("cosmetic-off.example", true)
            .await
            .unwrap();
        ctrl.add_bypass_domain("custom-bank.example").await.unwrap();
        ctrl.add_custom_list("Persisted List", "https://example.test/custom.txt")
            .await
            .unwrap();

        ctrl.shutdown().await.unwrap();
    }

    // Datei existiert sauber ohne verwaiste .tmp-Datei
    let config_store = ConfigStore::in_dir(&data_dir);
    assert!(config_store.path().exists());
    assert!(!config_store.path().with_extension("json.tmp").exists());

    // Zweiter Controller liest exakt denselben Zustand von Disk
    {
        let ctrl2 = RuntimeController::with_proxy_manager(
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

        let loaded = ctrl2.config();
        assert!(!loaded.settings.cosmetic_filtering_enabled);
        assert_eq!(loaded.settings.list_update_interval_hours, 12);
        assert_eq!(loaded.settings.proxy_port, 8891);
        assert!(ctrl2.domain_stats("allow-persist.example").is_whitelisted);
        assert!(
            ctrl2
                .domain_stats("block-persist.example")
                .is_blocked_by_user
        );
        assert!(ctrl2.domain_stats("cosmetic-off.example").cosmetic_disabled);
        assert!(loaded
            .bypass_entries
            .iter()
            .any(|e| e.pattern == "custom-bank.example"));
        assert!(loaded
            .filter_lists
            .iter()
            .any(|l| l.name == "Persisted List" && !l.builtin));

        ctrl2.shutdown().await.unwrap();
    }

    // --- Teil B: Crash-Recovery-Stresstest über mehrere Szenarien ---
    let backup = ProxyBackupStore::in_dir(&data_dir);
    let scenarios = [
        ProxySnapshot {
            proxy_enable: Some(0),
            proxy_server: None,
            proxy_override: Some("localhost;<local>".to_string()),
            captured_at: chrono::Utc::now(),
        },
        ProxySnapshot {
            proxy_enable: Some(1),
            proxy_server: Some("corp-proxy.internal:8080".to_string()),
            proxy_override: Some("*.corp.local;<local>".to_string()),
            captured_at: chrono::Utc::now(),
        },
        ProxySnapshot {
            proxy_enable: None,
            proxy_server: None,
            proxy_override: None,
            captured_at: chrono::Utc::now(),
        },
        ProxySnapshot {
            proxy_enable: Some(0),
            proxy_server: Some("old-proxy:3128".to_string()),
            proxy_override: Some("localhost;127.0.0.1".to_string()),
            captured_at: chrono::Utc::now(),
        },
        ProxySnapshot {
            proxy_enable: Some(1),
            proxy_server: Some("http=10.1.2.3:8080;https=10.1.2.3:8443".to_string()),
            proxy_override: Some("<local>".to_string()),
            captured_at: chrono::Utc::now(),
        },
    ];

    for (idx, original) in scenarios.iter().enumerate() {
        let scenario_mock = Arc::new(InMemoryProxyManager::new(original.clone()));

        // Harten Absturz simulieren: aktives Backup liegt auf Disk, Systemproxy zeigt auf 127.0.0.1
        backup.save_active(original).unwrap();
        scenario_mock
            .enable_proxy(LoopbackAddr::new(9100 + idx as u16), "localhost")
            .unwrap();
        assert_eq!(scenario_mock.current().proxy_enable, Some(1));

        let ctrl = RuntimeController::with_proxy_manager(
            RuntimeOptions {
                data_dir: data_dir.clone(),
                bind_addr: LoopbackAddr::ephemeral(),
                manage_system_proxy: true,
                enable_ipc_server: false,
                control_pipe_name: None,
                register_global_cleanup: false,
            },
            scenario_mock.clone(),
        )
        .unwrap();

        assert!(
            ctrl.status().recovered_stale_proxy,
            "Szenario {idx}: Crash-Recovery hätte auslösen müssen"
        );
        let restored = scenario_mock.current();
        assert_eq!(restored.proxy_enable, original.proxy_enable);
        assert_eq!(restored.proxy_server, original.proxy_server);
        assert_eq!(restored.proxy_override, original.proxy_override);
        assert!(
            !backup.path().exists(),
            "Szenario {idx}: Backup muss gelöscht sein"
        );

        // Anschließend regulärer Start + Stop-Zyklus darf Originalzustand nicht beschädigen
        let running_status = ctrl.start_protection().await.unwrap();
        assert!(running_status.system_proxy_active);
        assert_eq!(scenario_mock.current().proxy_enable, Some(1));

        ctrl.stop_protection().await.unwrap();
        let after_stop = scenario_mock.current();
        assert_eq!(after_stop.proxy_enable, original.proxy_enable);
        assert_eq!(after_stop.proxy_server, original.proxy_server);
        assert_eq!(after_stop.proxy_override, original.proxy_override);

        ctrl.shutdown().await.unwrap();
    }

    // Nach sauberem Shutdown darf kein Stale-Recovery mehr ausgelöst werden
    let clean_mock = Arc::new(InMemoryProxyManager::disabled());
    let clean_ctrl = RuntimeController::with_proxy_manager(
        RuntimeOptions {
            data_dir: data_dir.clone(),
            bind_addr: LoopbackAddr::ephemeral(),
            manage_system_proxy: false,
            enable_ipc_server: false,
            control_pipe_name: None,
            register_global_cleanup: false,
        },
        clean_mock,
    )
    .unwrap();
    assert!(!clean_ctrl.status().recovered_stale_proxy);
    clean_ctrl.shutdown().await.unwrap();

    let _ = std::fs::remove_dir_all(&data_dir);
}
