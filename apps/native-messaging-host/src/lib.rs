//! Chrome Native Messaging Host für NetShieldWin.
//!
//! Übersetzt das Chrome-Native-Messaging-Protokoll (4-Byte Little-Endian Länge + UTF-8 JSON über
//! `stdin`/`stdout`) auf die lokale Windows Named Pipe (`\\.\pipe\NetShieldWin-Control`,
//! zeilenbegrenztes UTF-8 JSON gemäß `contracts::ipc`).

use std::io;
use std::time::Duration;

use contracts::ipc::{ControlRequest, ControlResponse, MAX_IPC_FRAME_BYTES};
use contracts::DEFAULT_CONTROL_PIPE_NAME;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient};
use tokio::time::{sleep, timeout};

/// Umgebungsvariable zum Überschreiben des Named-Pipe-Namens (z. B. für isolierte Tests).
pub const PIPE_ENV_VAR: &str = "NETSHIELD_PIPE";

/// Deterministische 32-stellige Chromium-Extension-ID, abgeleitet aus dem RSA-2048-Public-Key
/// (`"key"`) in `apps/chrome-extension/manifest.json`.
pub const DEFAULT_EXTENSION_ID: &str = "fkhmbdcapnjahcnmigkbljfconapjbeb";

/// Maschinenlesbares Fehlerpräfix für die Chrome-Extension, wenn NetShieldWin nicht läuft.
pub const OFFLINE_ERROR_PREFIX: &str = "NETSHIELD_OFFLINE:";

/// Standard-Timeout für eine einzelne Anfrage über die Named Pipe.
const PIPE_IO_TIMEOUT: Duration = Duration::from_secs(10);

/// Windows-Fehlercodes für Named-Pipe-Verbindungen.
const WIN32_ERROR_FILE_NOT_FOUND: i32 = 2;
const WIN32_ERROR_PIPE_BUSY: i32 = 231;

/// Fehler beim Lesen oder Schreiben von 4-Byte-LE-Native-Messaging-Frames.
#[derive(Debug)]
pub enum FramingError {
    Io(io::Error),
    UnexpectedEof,
    EmptyFrame,
    FrameTooLarge { len: usize, max_bytes: usize },
}

impl std::fmt::Display for FramingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(err) => write!(f, "I/O-Fehler beim Framing: {err}"),
            Self::UnexpectedEof => write!(f, "Unerwartetes EOF mitten im Native-Messaging-Frame"),
            Self::EmptyFrame => write!(f, "Leerer Native-Messaging-Frame (Länge 0)"),
            Self::FrameTooLarge { len, max_bytes } => write!(
                f,
                "Native-Messaging-Frame ({len} Bytes) überschreitet das Limit ({max_bytes} Bytes)"
            ),
        }
    }
}

impl std::error::Error for FramingError {}

impl From<io::Error> for FramingError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

/// Bestimmt den Ziel-Pipe-Namen aus `NETSHIELD_PIPE` oder fällt auf `DEFAULT_CONTROL_PIPE_NAME` zurück.
pub fn resolve_pipe_name() -> String {
    match std::env::var(PIPE_ENV_VAR) {
        Ok(val) if !val.trim().is_empty() => val.trim().to_string(),
        _ => DEFAULT_CONTROL_PIPE_NAME.to_string(),
    }
}

/// Liest genau eine Chrome-Native-Messaging-Nachricht (4-Byte Little-Endian `u32` + Payload).
///
/// Gibt `Ok(None)` bei sauberem EOF an einer Frame-Grenze zurück.
pub async fn read_native_message<R: AsyncRead + Unpin>(
    reader: &mut R,
    max_bytes: usize,
) -> Result<Option<Vec<u8>>, FramingError> {
    let mut header = [0u8; 4];
    let mut read_so_far = 0usize;

    while read_so_far < header.len() {
        let n = reader.read(&mut header[read_so_far..]).await?;
        if n == 0 {
            if read_so_far == 0 {
                return Ok(None);
            }
            return Err(FramingError::UnexpectedEof);
        }
        read_so_far += n;
    }

    let len = u32::from_le_bytes(header) as usize;
    if len == 0 {
        return Err(FramingError::EmptyFrame);
    }
    if len > max_bytes {
        return Err(FramingError::FrameTooLarge { len, max_bytes });
    }

    let mut payload = vec![0u8; len];
    match reader.read_exact(&mut payload).await {
        Ok(_) => Ok(Some(payload)),
        Err(err) if err.kind() == io::ErrorKind::UnexpectedEof => Err(FramingError::UnexpectedEof),
        Err(err) => Err(FramingError::Io(err)),
    }
}

/// Schreibt eine Chrome-Native-Messaging-Nachricht (4-Byte Little-Endian `u32` + Payload) und flusht.
pub async fn write_native_message<W: AsyncWrite + Unpin>(
    writer: &mut W,
    payload: &[u8],
    max_bytes: usize,
) -> Result<(), FramingError> {
    if payload.len() > max_bytes {
        return Err(FramingError::FrameTooLarge {
            len: payload.len(),
            max_bytes,
        });
    }
    let len_u32 = u32::try_from(payload.len()).map_err(|_| FramingError::FrameTooLarge {
        len: payload.len(),
        max_bytes,
    })?;

    writer.write_all(&len_u32.to_le_bytes()).await?;
    writer.write_all(payload).await?;
    writer.flush().await?;
    Ok(())
}

/// Schreibt eine `ControlResponse` als Chrome-Native-Messaging-Frame.
pub async fn write_native_response<W: AsyncWrite + Unpin>(
    writer: &mut W,
    response: &ControlResponse,
) -> Result<(), FramingError> {
    let encoded = serde_json::to_vec(response).map_err(|err| {
        FramingError::Io(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("Antwort konnte nicht als JSON serialisiert werden: {err}"),
        ))
    })?;
    write_native_message(writer, &encoded, MAX_IPC_FRAME_BYTES).await
}

/// Client-Verbindung zur lokalen NetShieldWin-Control-Named-Pipe mit automatischer Wiederverbindung.
pub struct PipeForwarder {
    pipe_name: String,
    connection: Option<BufReader<NamedPipeClient>>,
}

impl PipeForwarder {
    pub fn new(pipe_name: impl Into<String>) -> Self {
        Self {
            pipe_name: pipe_name.into(),
            connection: None,
        }
    }

    /// Leitet eine validierte `ControlRequest` an die Named Pipe weiter und liefert eine
    /// `ControlResponse`. Ist die Desktop-App nicht gestartet, wird eine strukturierte
    /// Fehlerantwort mit `OFFLINE_ERROR_PREFIX` zurückgegeben (kein Absturz).
    pub async fn forward_request(&mut self, request: &ControlRequest) -> ControlResponse {
        let mut encoded = match serde_json::to_vec(request) {
            Ok(bytes) => bytes,
            Err(err) => {
                return ControlResponse::err(
                    request.id.clone(),
                    format!("Anfrage konnte nicht serialisiert werden: {err}"),
                );
            }
        };
        encoded.push(b'\n');
        if encoded.len() > MAX_IPC_FRAME_BYTES {
            return ControlResponse::err(
                request.id.clone(),
                format!(
                    "Anfrage überschreitet das IPC-Limit von {} Bytes",
                    MAX_IPC_FRAME_BYTES
                ),
            );
        }

        // Bis zu 2 Versuche: falls eine bestehende Verbindung zwischenzeitlich getrennt wurde
        // (z. B. Neustart der Desktop-App), wird einmal sauber neu verbunden.
        for attempt in 0..2 {
            if self.connection.is_none() {
                match connect_named_pipe(&self.pipe_name).await {
                    Ok(client) => self.connection = Some(BufReader::new(client)),
                    Err(err) => {
                        return map_connect_error(&request.id, &err);
                    }
                }
            }

            let io_result = {
                let conn = self.connection.as_mut().expect("Verbindung gerade hergestellt");
                timeout(PIPE_IO_TIMEOUT, send_and_receive_line(conn, &encoded)).await
            };

            match io_result {
                Ok(Ok(line)) => {
                    return match serde_json::from_slice::<ControlResponse>(&line) {
                        Ok(resp) => resp,
                        Err(err) => {
                            self.connection = None;
                            ControlResponse::err(
                                request.id.clone(),
                                format!("Ungültige Antwort von NetShieldWin: {err}"),
                            )
                        }
                    };
                }
                Ok(Err(err)) => {
                    self.connection = None;
                    if attempt == 0 && is_recoverable_disconnect(&err) {
                        continue;
                    }
                    return map_io_error(&request.id, &err);
                }
                Err(_) => {
                    self.connection = None;
                    return ControlResponse::err(
                        request.id.clone(),
                        "Zeitüberschreitung bei der Kommunikation mit NetShieldWin.",
                    );
                }
            }
        }

        offline_response(&request.id)
    }
}

async fn connect_named_pipe(pipe_name: &str) -> io::Result<NamedPipeClient> {
    const MAX_BUSY_RETRIES: usize = 15;
    for attempt in 0..MAX_BUSY_RETRIES {
        match ClientOptions::new().open(pipe_name) {
            Ok(client) => return Ok(client),
            Err(err) if err.raw_os_error() == Some(WIN32_ERROR_PIPE_BUSY) => {
                if attempt + 1 == MAX_BUSY_RETRIES {
                    return Err(err);
                }
                sleep(Duration::from_millis(20)).await;
            }
            Err(err) => return Err(err),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::TimedOut,
        "Named Pipe ist dauerhaft belegt",
    ))
}

async fn send_and_receive_line(
    conn: &mut BufReader<NamedPipeClient>,
    encoded_line: &[u8],
) -> io::Result<Vec<u8>> {
    conn.get_mut().write_all(encoded_line).await?;
    conn.get_mut().flush().await?;

    let mut response_buf = Vec::with_capacity(4096);
    let bytes_read = read_line_bounded(conn, &mut response_buf, MAX_IPC_FRAME_BYTES).await?;
    if bytes_read == 0 {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "Named-Pipe-Verbindung wurde von NetShieldWin geschlossen",
        ));
    }
    Ok(response_buf)
}

async fn read_line_bounded<R: AsyncBufReadExt + Unpin>(
    reader: &mut R,
    out: &mut Vec<u8>,
    max_bytes: usize,
) -> io::Result<usize> {
    let mut total = 0usize;
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            return Ok(total);
        }
        if let Some(pos) = available.iter().position(|&b| b == b'\n') {
            let take = pos + 1;
            if total + take > max_bytes {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "IPC-Antwort überschreitet das Größenlimit",
                ));
            }
            out.extend_from_slice(&available[..take]);
            reader.consume(take);
            total += take;
            return Ok(total);
        }
        let len = available.len();
        if total + len > max_bytes {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "IPC-Antwort überschreitet das Größenlimit",
            ));
        }
        out.extend_from_slice(available);
        reader.consume(len);
        total += len;
    }
}

fn is_pipe_not_found(err: &io::Error) -> bool {
    err.kind() == io::ErrorKind::NotFound
        || err.kind() == io::ErrorKind::ConnectionRefused
        || err.raw_os_error() == Some(WIN32_ERROR_FILE_NOT_FOUND)
}

fn is_recoverable_disconnect(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::BrokenPipe
            | io::ErrorKind::UnexpectedEof
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::ConnectionAborted
    )
}

fn offline_response(id: &str) -> ControlResponse {
    ControlResponse::err(
        id.to_string(),
        format!(
            "{OFFLINE_ERROR_PREFIX} NetShieldWin ist nicht gestartet (Steuerungs-Pipe nicht erreichbar)."
        ),
    )
}

fn map_connect_error(id: &str, err: &io::Error) -> ControlResponse {
    if is_pipe_not_found(err) {
        offline_response(id)
    } else {
        ControlResponse::err(
            id.to_string(),
            format!("Verbindung zu NetShieldWin fehlgeschlagen: {err}"),
        )
    }
}

fn map_io_error(id: &str, err: &io::Error) -> ControlResponse {
    if is_pipe_not_found(err) || is_recoverable_disconnect(err) {
        offline_response(id)
    } else {
        ControlResponse::err(
            id.to_string(),
            format!("IPC-Fehler bei der Kommunikation mit NetShieldWin: {err}"),
        )
    }
}

fn extract_best_effort_id(raw: &[u8]) -> String {
    serde_json::from_slice::<serde_json::Value>(raw)
        .ok()
        .and_then(|v| v.get("id").and_then(|id| id.as_str()).map(ToOwned::to_owned))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "invalid".to_string())
}

/// Führt die komplette Native-Messaging-Brücke zwischen einem Eingabe-/Ausgabe-Strom
/// (`stdin`/`stdout`) und der Ziel-Named-Pipe aus, bis EOF auf `input` erreicht wird.
pub async fn run_bridge<R, W>(
    mut input: R,
    mut output: W,
    pipe_name: String,
) -> Result<(), FramingError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut forwarder = PipeForwarder::new(pipe_name);

    loop {
        let raw_message = match read_native_message(&mut input, MAX_IPC_FRAME_BYTES).await {
            Ok(Some(msg)) => msg,
            Ok(None) => break, // Sauberes EOF durch Browser-Disconnect
            Err(FramingError::FrameTooLarge { len, max_bytes }) => {
                let resp = ControlResponse::err(
                    "invalid",
                    format!(
                        "Nachricht ({len} Bytes) überschreitet das Limit ({max_bytes} Bytes)."
                    ),
                );
                let _ = write_native_response(&mut output, &resp).await;
                return Err(FramingError::FrameTooLarge { len, max_bytes });
            }
            Err(err) => return Err(err),
        };

        let response = match serde_json::from_slice::<ControlRequest>(&raw_message) {
            Ok(request) => forwarder.forward_request(&request).await,
            Err(err) => {
                let id = extract_best_effort_id(&raw_message);
                ControlResponse::err(id, format!("Ungültige JSON-Steueranfrage: {err}"))
            }
        };

        write_native_response(&mut output, &response).await?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use contracts::ipc::{ControlCommand, ControlPayload};
    use contracts::DomainStats;
    use tokio::net::windows::named_pipe::ServerOptions;
    use uuid::Uuid;

    fn unique_test_pipe() -> String {
        format!(r"\\.\pipe\NetShieldWin-Test-{}", Uuid::new_v4())
    }

    async fn spawn_mock_pipe_server(pipe_name: String) -> tokio::task::JoinHandle<()> {
        let first_server = ServerOptions::new()
            .first_pipe_instance(true)
            .reject_remote_clients(true)
            .create(&pipe_name)
            .expect("Mock Named Pipe erstellen");

        tokio::spawn(async move {
            let mut server = first_server;
            for _ in 0..4 {
                if server.connect().await.is_err() {
                    break;
                }
                let next_server = ServerOptions::new()
                    .reject_remote_clients(true)
                    .create(&pipe_name);

                let connected = match next_server {
                    Ok(next) => std::mem::replace(&mut server, next),
                    Err(_) => break,
                };

                tokio::spawn(async move {
                    let (read_half, mut write_half) = tokio::io::split(connected);
                    let mut reader = BufReader::new(read_half);
                    let mut line = String::new();
                    loop {
                        line.clear();
                        match reader.read_line(&mut line).await {
                            Ok(0) | Err(_) => break,
                            Ok(_) => {
                                let trimmed = line.trim();
                                if trimmed.is_empty() {
                                    continue;
                                }
                                let resp = match serde_json::from_str::<ControlRequest>(trimmed) {
                                    Ok(req) => match req.command {
                                        ControlCommand::Ping => ControlResponse::ok(
                                            req.id,
                                            ControlPayload::Pong {
                                                version: "0.1.0-test".to_string(),
                                            },
                                        ),
                                        ControlCommand::GetDomainStats { domain } => {
                                            ControlResponse::ok(
                                                req.id,
                                                ControlPayload::DomainStats(DomainStats {
                                                    domain,
                                                    total_requests: 15,
                                                    blocked_requests: 7,
                                                    allowed_requests: 8,
                                                    bypassed_connections: 0,
                                                    is_whitelisted: false,
                                                    is_blocked_by_user: false,
                                                    is_bypassed: false,
                                                    cosmetic_disabled: false,
                                                }),
                                            )
                                        }
                                        _ => ControlResponse::ok(req.id, ControlPayload::Ack),
                                    },
                                    Err(err) => {
                                        ControlResponse::err("invalid", format!("Bad JSON: {err}"))
                                    }
                                };
                                let mut out = serde_json::to_vec(&resp).unwrap();
                                out.push(b'\n');
                                if write_half.write_all(&out).await.is_err() {
                                    break;
                                }
                                let _ = write_half.flush().await;
                            }
                        }
                    }
                });
            }
        })
    }

    #[tokio::test]
    async fn framing_roundtrip_and_bounds_check() {
        let (mut writer, mut reader) = tokio::io::duplex(2048);

        let payload = br#"{"id":"1","command":{"type":"ping"}}"#;
        write_native_message(&mut writer, payload, MAX_IPC_FRAME_BYTES)
            .await
            .unwrap();

        let decoded = read_native_message(&mut reader, MAX_IPC_FRAME_BYTES)
            .await
            .unwrap()
            .expect("Frame erwartet");
        assert_eq!(decoded, payload);

        // Prüfen, dass ein Frame oberhalb des Limits abgewiesen wird.
        let oversized_header = ((MAX_IPC_FRAME_BYTES as u32) + 1).to_le_bytes();
        writer.write_all(&oversized_header).await.unwrap();
        writer.flush().await.unwrap();

        let err = read_native_message(&mut reader, MAX_IPC_FRAME_BYTES)
            .await
            .expect_err("Übergröße muss abgelehnt werden");
        assert!(matches!(err, FramingError::FrameTooLarge { .. }));
    }

    #[tokio::test]
    async fn bridge_roundtrip_against_mock_named_pipe() {
        let pipe_name = unique_test_pipe();
        let server_task = spawn_mock_pipe_server(pipe_name.clone()).await;

        let (mut chrome_tx, host_rx) = tokio::io::duplex(8192);
        let (host_tx, mut chrome_rx) = tokio::io::duplex(8192);

        let bridge_task = tokio::spawn(run_bridge(host_rx, host_tx, pipe_name));

        // 1. Ping senden
        let ping_req = ControlRequest {
            id: "req-ping".to_string(),
            command: ControlCommand::Ping,
        };
        let ping_bytes = serde_json::to_vec(&ping_req).unwrap();
        write_native_message(&mut chrome_tx, &ping_bytes, MAX_IPC_FRAME_BYTES)
            .await
            .unwrap();

        let resp_bytes = read_native_message(&mut chrome_rx, MAX_IPC_FRAME_BYTES)
            .await
            .unwrap()
            .expect("Ping-Antwort erwartet");
        let resp: ControlResponse = serde_json::from_slice(&resp_bytes).unwrap();
        assert_eq!(resp.id, "req-ping");
        assert!(resp.ok);
        match resp.payload {
            Some(ControlPayload::Pong { version }) => assert_eq!(version, "0.1.0-test"),
            other => panic!("Unerwartete Ping-Antwort: {other:?}"),
        }

        // 2. GetDomainStats auf derselben Verbindung senden
        let stats_req = ControlRequest {
            id: "req-stats".to_string(),
            command: ControlCommand::GetDomainStats {
                domain: "example.com".to_string(),
            },
        };
        write_native_message(
            &mut chrome_tx,
            &serde_json::to_vec(&stats_req).unwrap(),
            MAX_IPC_FRAME_BYTES,
        )
        .await
        .unwrap();

        let stats_resp_bytes = read_native_message(&mut chrome_rx, MAX_IPC_FRAME_BYTES)
            .await
            .unwrap()
            .expect("DomainStats-Antwort erwartet");
        let stats_resp: ControlResponse = serde_json::from_slice(&stats_resp_bytes).unwrap();
        assert_eq!(stats_resp.id, "req-stats");
        assert!(stats_resp.ok);
        match stats_resp.payload {
            Some(ControlPayload::DomainStats(stats)) => {
                assert_eq!(stats.domain, "example.com");
                assert_eq!(stats.blocked_requests, 7);
                assert_eq!(stats.allowed_requests, 8);
            }
            other => panic!("Unerwartete DomainStats-Antwort: {other:?}"),
        }

        // 3. Ungültiges JSON liefert sauberen Fehler ohne Host-Absturz
        write_native_message(
            &mut chrome_tx,
            br#"{"id":"req-bad","command":{"type":"does_not_exist"}}"#,
            MAX_IPC_FRAME_BYTES,
        )
        .await
        .unwrap();
        let bad_resp_bytes = read_native_message(&mut chrome_rx, MAX_IPC_FRAME_BYTES)
            .await
            .unwrap()
            .expect("Fehlerantwort erwartet");
        let bad_resp: ControlResponse = serde_json::from_slice(&bad_resp_bytes).unwrap();
        assert_eq!(bad_resp.id, "req-bad");
        assert!(!bad_resp.ok);
        assert!(bad_resp.error.is_some());

        // Chrome trennt stdin -> Bridge beendet sich sauber
        drop(chrome_tx);
        bridge_task.await.unwrap().expect("Sauberes Bridge-Ende");
        server_task.abort();
    }

    #[tokio::test]
    async fn bridge_returns_friendly_offline_error_when_app_not_running() {
        let missing_pipe = unique_test_pipe();
        let (mut chrome_tx, host_rx) = tokio::io::duplex(4096);
        let (host_tx, mut chrome_rx) = tokio::io::duplex(4096);

        let bridge_task = tokio::spawn(run_bridge(host_rx, host_tx, missing_pipe));

        let req = ControlRequest {
            id: "req-offline".to_string(),
            command: ControlCommand::GetStatus,
        };
        write_native_message(
            &mut chrome_tx,
            &serde_json::to_vec(&req).unwrap(),
            MAX_IPC_FRAME_BYTES,
        )
        .await
        .unwrap();

        let resp_bytes = read_native_message(&mut chrome_rx, MAX_IPC_FRAME_BYTES)
            .await
            .unwrap()
            .expect("Offline-Antwort erwartet");
        let resp: ControlResponse = serde_json::from_slice(&resp_bytes).unwrap();
        assert_eq!(resp.id, "req-offline");
        assert!(!resp.ok);
        let err_msg = resp.error.expect("Fehlermeldung erwartet");
        assert!(
            err_msg.starts_with(OFFLINE_ERROR_PREFIX),
            "Erwartetes Offline-Präfix, erhalten: {err_msg}"
        );

        drop(chrome_tx);
        bridge_task.await.unwrap().expect("Sauberes Bridge-Ende");
    }

    #[test]
    fn manifest_key_matches_deterministic_extension_id() {
        use base64::Engine as _;
        use sha2::{Digest, Sha256};
        use std::path::PathBuf;

        let manifest_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("chrome-extension")
            .join("manifest.json");
        let manifest_raw =
            std::fs::read_to_string(&manifest_path).expect("apps/chrome-extension/manifest.json lesen");
        let manifest: serde_json::Value =
            serde_json::from_str(&manifest_raw).expect("manifest.json muss gültiges JSON sein");

        let key_b64 = manifest
            .get("key")
            .and_then(|v| v.as_str())
            .expect("manifest.json muss einen RSA-2048 Public Key in \"key\" enthalten");

        let spki_der = base64::engine::general_purpose::STANDARD
            .decode(key_b64.trim())
            .expect("\"key\" muss gültiges Base64 sein");
        // Standard-RSA-2048 SubjectPublicKeyInfo DER umfasst 294 Bytes und beginnt mit SEQUENCE (0x30).
        assert_eq!(spki_der.len(), 294, "Erwartete RSA-2048 SPKI DER-Länge (294 Bytes)");
        assert_eq!(spki_der[0], 0x30, "Erwartetes ASN.1 SEQUENCE-Tag");

        let digest = Sha256::digest(&spki_der);
        let mut computed_id = String::with_capacity(32);
        for &byte in &digest[..16] {
            computed_id.push((b'a' + ((byte >> 4) & 0x0f)) as char);
            computed_id.push((b'a' + (byte & 0x0f)) as char);
        }

        assert_eq!(computed_id.len(), 32);
        assert!(computed_id.bytes().all(|b| (b'a'..=b'p').contains(&b)));
        assert_eq!(
            computed_id, DEFAULT_EXTENSION_ID,
            "Berechnete Chromium-Extension-ID muss DEFAULT_EXTENSION_ID entsprechen"
        );

        // Sicherstellen, dass register-native-host.ps1 exakt dieselbe Standard-ID nutzt.
        let script_path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("register-native-host.ps1");
        let script_raw =
            std::fs::read_to_string(&script_path).expect("register-native-host.ps1 lesen");
        assert!(
            script_raw.contains(&format!("'{DEFAULT_EXTENSION_ID}'")),
            "register-native-host.ps1 muss DEFAULT_EXTENSION_ID als Standardwert enthalten"
        );
    }
}
