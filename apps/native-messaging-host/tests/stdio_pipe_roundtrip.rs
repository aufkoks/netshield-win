use std::process::Stdio;

use contracts::ipc::{
    ControlCommand, ControlPayload, ControlRequest, ControlResponse, MAX_IPC_FRAME_BYTES,
};
use netshield_native_host::{
    read_native_message, write_native_message, OFFLINE_ERROR_PREFIX, PIPE_ENV_VAR,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::windows::named_pipe::ServerOptions;
use tokio::process::Command;
use uuid::Uuid;

fn unique_pipe() -> String {
    format!(r"\\.\pipe\NetShieldWin-Test-{}", Uuid::new_v4())
}

#[tokio::test]
async fn real_binary_stdio_roundtrip_and_offline_handling() {
    let bin_path = env!("CARGO_BIN_EXE_netshield-native-host");
    let pipe_name = unique_pipe();

    // 1. Offline-Fall: Pipe existiert noch nicht -> strukturierte Offline-Antwort, kein Absturz
    let mut offline_child = Command::new(bin_path)
        .env(PIPE_ENV_VAR, &pipe_name)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("netshield-native-host starten (offline)");

    let mut offline_in = offline_child.stdin.take().unwrap();
    let mut offline_out = offline_child.stdout.take().unwrap();

    let ping = ControlRequest {
        id: "offline-1".to_string(),
        command: ControlCommand::Ping,
    };
    write_native_message(
        &mut offline_in,
        &serde_json::to_vec(&ping).unwrap(),
        MAX_IPC_FRAME_BYTES,
    )
    .await
    .unwrap();

    let raw_offline = read_native_message(&mut offline_out, MAX_IPC_FRAME_BYTES)
        .await
        .unwrap()
        .expect("Offline-Antwort erwartet");
    let offline_resp: ControlResponse = serde_json::from_slice(&raw_offline).unwrap();
    assert_eq!(offline_resp.id, "offline-1");
    assert!(!offline_resp.ok);
    assert!(offline_resp
        .error
        .as_deref()
        .unwrap_or_default()
        .starts_with(OFFLINE_ERROR_PREFIX));

    drop(offline_in);
    let offline_status = offline_child.wait().await.unwrap();
    assert!(
        offline_status.success(),
        "Host soll nach EOF sauber beenden, Status: {offline_status}"
    );

    // 2. Online-Fall: Mock Named Pipe starten und echte 4-Byte-LE-Anfragen über Child-stdio senden
    let server = ServerOptions::new()
        .first_pipe_instance(true)
        .reject_remote_clients(true)
        .create(&pipe_name)
        .expect("Mock Named Pipe erstellen");

    let server_handle = tokio::spawn(async move {
        server.connect().await.expect("Client-Verbindung");
        let (r, mut w) = tokio::io::split(server);
        let mut reader = BufReader::new(r);
        let mut line = String::new();
        loop {
            line.clear();
            if reader.read_line(&mut line).await.unwrap_or(0) == 0 {
                break;
            }
            let req: ControlRequest = serde_json::from_str(line.trim()).unwrap();
            let resp = match req.command {
                ControlCommand::Ping => ControlResponse::ok(
                    req.id,
                    ControlPayload::Pong {
                        version: "0.1.0-e2e".to_string(),
                    },
                ),
                ControlCommand::QuickAllowDomain { domain } => {
                    assert_eq!(domain, "example.org");
                    ControlResponse::ok(req.id, ControlPayload::Ack)
                }
                _ => ControlResponse::ok(req.id, ControlPayload::Ack),
            };
            let mut out = serde_json::to_vec(&resp).unwrap();
            out.push(b'\n');
            w.write_all(&out).await.unwrap();
            w.flush().await.unwrap();
        }
    });

    let mut online_child = Command::new(bin_path)
        .env(PIPE_ENV_VAR, &pipe_name)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("netshield-native-host starten (online)");

    let mut online_in = online_child.stdin.take().unwrap();
    let mut online_out = online_child.stdout.take().unwrap();

    // Anfrage A: Ping
    let ping_online = ControlRequest {
        id: "online-ping".to_string(),
        command: ControlCommand::Ping,
    };
    write_native_message(
        &mut online_in,
        &serde_json::to_vec(&ping_online).unwrap(),
        MAX_IPC_FRAME_BYTES,
    )
    .await
    .unwrap();

    let raw_pong = read_native_message(&mut online_out, MAX_IPC_FRAME_BYTES)
        .await
        .unwrap()
        .expect("Pong erwartet");
    let pong: ControlResponse = serde_json::from_slice(&raw_pong).unwrap();
    assert_eq!(pong.id, "online-ping");
    assert!(pong.ok);
    assert!(matches!(
        pong.payload,
        Some(ControlPayload::Pong { ref version }) if version == "0.1.0-e2e"
    ));

    // Anfrage B: QuickAllowDomain
    let allow_req = ControlRequest {
        id: "online-allow".to_string(),
        command: ControlCommand::QuickAllowDomain {
            domain: "example.org".to_string(),
        },
    };
    write_native_message(
        &mut online_in,
        &serde_json::to_vec(&allow_req).unwrap(),
        MAX_IPC_FRAME_BYTES,
    )
    .await
    .unwrap();

    let raw_ack = read_native_message(&mut online_out, MAX_IPC_FRAME_BYTES)
        .await
        .unwrap()
        .expect("Ack erwartet");
    let ack: ControlResponse = serde_json::from_slice(&raw_ack).unwrap();
    assert_eq!(ack.id, "online-allow");
    assert!(ack.ok);
    assert!(matches!(ack.payload, Some(ControlPayload::Ack)));

    drop(online_in);
    let online_status = online_child.wait().await.unwrap();
    assert!(online_status.success());
    let _ = server_handle.await;
}
