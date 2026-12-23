use std::sync::Arc;

use contracts::{
    AppController, ContractError, ControlRequest, ControlResponse, MAX_IPC_FRAME_BYTES,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tracing::{debug, info, warn};

pub struct IpcServerHandle {
    pub pipe_name: String,
    shutdown_tx: watch::Sender<bool>,
    task: JoinHandle<()>,
}

impl IpcServerHandle {
    pub async fn shutdown(self) {
        let _ = self.shutdown_tx.send(true);
        let _ = self.task.await;
    }
}

/// Startet den lokalen Windows-Named-Pipe-Server für Chrome Native Messaging
/// (`apps/native-messaging-host`) und lokale Control-Clients.
/// Nutzt `reject_remote_clients(true)` — ausschließlich lokal erreichbar.
pub fn start_ipc_server(
    pipe_name: String,
    controller: Arc<dyn AppController>,
) -> Result<IpcServerHandle, ContractError> {
    let first_server = ServerOptions::new()
        .first_pipe_instance(true)
        .reject_remote_clients(true)
        .create(&pipe_name)
        .map_err(|e| ContractError::IpcError(format!("Named Pipe {pipe_name} erstellen: {e}")))?;

    let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
    let pipe_name_log = pipe_name.clone();
    info!(pipe = %pipe_name_log, "Named-Pipe-Control-Server gestartet");

    let task = tokio::spawn(async move {
        let mut server = first_server;
        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        debug!(pipe = %pipe_name_log, "IPC-Server wird beendet");
                        break;
                    }
                }
                connect_res = server.connect() => {
                    if let Err(err) = connect_res {
                        warn!(pipe = %pipe_name_log, error = %err, "Named-Pipe connect() fehlgeschlagen");
                        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                        continue;
                    }

                    // WICHTIG: Unmittelbar nach connect() die nächste Pipe-Instanz anlegen,
                    // bevor der verbundene Client bedient wird.
                    let next_server = match ServerOptions::new()
                        .reject_remote_clients(true)
                        .create(&pipe_name_log)
                    {
                        Ok(s) => s,
                        Err(err) => {
                            warn!(pipe = %pipe_name_log, error = %err, "Nächste Pipe-Instanz fehlgeschlagen");
                            break;
                        }
                    };
                    let connected = std::mem::replace(&mut server, next_server);
                    let controller = Arc::clone(&controller);
                    tokio::spawn(async move {
                        if let Err(err) = handle_client(connected, controller).await {
                            debug!(error = %err, "IPC-Client getrennt");
                        }
                    });
                }
            }
        }
    });

    Ok(IpcServerHandle {
        pipe_name,
        shutdown_tx,
        task,
    })
}

async fn handle_client(
    pipe: NamedPipeServer,
    controller: Arc<dyn AppController>,
) -> Result<(), ContractError> {
    let (read_half, mut write_half) = tokio::io::split(pipe);
    let mut reader = BufReader::new(read_half);
    let mut buf = Vec::with_capacity(4096);

    loop {
        buf.clear();
        let bytes_read = read_line_bounded(&mut reader, &mut buf, MAX_IPC_FRAME_BYTES).await?;
        if bytes_read == 0 {
            break;
        }
        let line = std::str::from_utf8(&buf)
            .map_err(|e| ContractError::IpcError(format!("Ungültiges UTF-8: {e}")))?
            .trim();
        if line.is_empty() {
            continue;
        }

        let response = match serde_json::from_str::<ControlRequest>(line) {
            Ok(req) => match controller.handle_control_command(req.command).await {
                Ok(payload) => ControlResponse::ok(req.id, payload),
                Err(err) => ControlResponse::err(req.id, err.to_string()),
            },
            Err(err) => ControlResponse::err("invalid", format!("Ungültiges JSON-Kommando: {err}")),
        };

        let mut encoded = serde_json::to_vec(&response)
            .map_err(|e| ContractError::IpcError(format!("JSON-Antwort serialisieren: {e}")))?;
        encoded.push(b'\n');
        write_half.write_all(&encoded).await?;
        write_half.flush().await?;
    }

    Ok(())
}

async fn read_line_bounded<R: AsyncBufReadExt + Unpin>(
    reader: &mut R,
    out: &mut Vec<u8>,
    max_bytes: usize,
) -> Result<usize, ContractError> {
    let mut total = 0usize;
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            return Ok(total);
        }
        if let Some(pos) = available.iter().position(|&b| b == b'\n') {
            let take = pos + 1;
            if total + take > max_bytes {
                return Err(ContractError::IpcError(
                    "IPC-Nachricht überschreitet Limit".to_string(),
                ));
            }
            out.extend_from_slice(&available[..take]);
            reader.consume(take);
            total += take;
            return Ok(total);
        }
        let len = available.len();
        if total + len > max_bytes {
            return Err(ContractError::IpcError(
                "IPC-Nachricht überschreitet Limit".to_string(),
            ));
        }
        out.extend_from_slice(available);
        reader.consume(len);
        total += len;
    }
}
