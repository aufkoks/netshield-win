use std::convert::Infallible;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use contracts::{ContractError, FilterEngine, LoopbackAddr, TlsStack};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request};
use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tracing::{debug, info, warn};

use crate::client::ClientPolicy;
use crate::connect_handler::handle_connect;
use crate::http_handler::{build_upstream_client, HttpPipeline};
use crate::telemetry::Telemetry;

pub struct ProxyHandle {
    pub bound_addr: LoopbackAddr,
    pub telemetry: Arc<Telemetry>,
    shutdown_tx: watch::Sender<bool>,
    task: JoinHandle<()>,
}

impl ProxyHandle {
    pub async fn shutdown(self) {
        let _ = self.shutdown_tx.send(true);
        let _ = self.task.await;
    }
}

pub struct ProxyServer;

impl ProxyServer {
    /// Startet den HTTP/1.1-Filter-Proxy **strikt** auf `127.0.0.1:<port>`.
    pub async fn start(
        addr: LoopbackAddr,
        filter_engine: Arc<dyn FilterEngine>,
        tls_stack: TlsStack,
        paused: Arc<AtomicBool>,
        telemetry: Arc<Telemetry>,
        client_policy: Arc<ClientPolicy>,
    ) -> Result<ProxyHandle, ContractError> {
        let socket_addr = addr.to_socket_addr();
        let listener = TcpListener::bind(socket_addr).await.map_err(|e| {
            ContractError::ProxyError(format!("Bind an {socket_addr} fehlgeschlagen: {e}"))
        })?;
        let local_addr = listener.local_addr()?;
        let bound_addr = LoopbackAddr::try_from_socket_addr(local_addr)?;

        let pipeline = Arc::new(HttpPipeline {
            filter_engine,
            bypass_policy: Arc::clone(&tls_stack.bypass_policy),
            telemetry: Arc::clone(&telemetry),
            paused,
            listen_port: bound_addr.port(),
            client: build_upstream_client(),
        });

        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
        info!(%bound_addr, "NetShieldWin HTTP-Proxy gestartet (strikt nur 127.0.0.1)");

        let task = tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            debug!("Proxy-Accept-Loop wird sauber beendet");
                            break;
                        }
                    }
                    accept_res = listener.accept() => {
                        let (stream, peer_addr) = match accept_res {
                            Ok(pair) => pair,
                            Err(err) => {
                                warn!(error = %err, "Accept-Fehler im Proxy-Server");
                                // Ohne Pause würde z. B. „zu viele offene Sockets“ einen Kern auslasten.
                                tokio::time::sleep(Duration::from_millis(50)).await;
                                continue;
                            }
                        };

                        // Doppelte Absicherung: nur Loopback-Clients akzeptieren.
                        if !peer_addr.ip().is_loopback() {
                            warn!(%peer_addr, "Nicht-Loopback-Verbindung abgelehnt");
                            drop(stream);
                            continue;
                        }

                        let pipeline = Arc::clone(&pipeline);
                        let tls_stack = tls_stack.clone();
                        let client_policy = Arc::clone(&client_policy);
                        tokio::spawn(async move {
                            let _ = stream.set_nodelay(true);
                            let (client_port, proxy_port) = (peer_addr.port(), bound_addr.port());
                            let Ok(client) = tokio::task::spawn_blocking(move || {
                                Arc::new(client_policy.classify(client_port, proxy_port))
                            })
                            .await
                            else {
                                return;
                            };
                            let io = TokioIo::new(stream);
                            let svc = service_fn(move |req: Request<Incoming>| {
                                let pipeline = Arc::clone(&pipeline);
                                let tls_stack = tls_stack.clone();
                                let client = Arc::clone(&client);
                                async move {
                                    let resp = if req.method() == Method::CONNECT {
                                        handle_connect(req, pipeline, client, tls_stack).await
                                    } else {
                                        pipeline.handle_http(req, &client).await
                                    };
                                    Ok::<_, Infallible>(resp)
                                }
                            });

                            if let Err(err) = http1::Builder::new()
                                .preserve_header_case(true)
                                .title_case_headers(true)
                                .serve_connection(io, svc)
                                .with_upgrades()
                                .await
                            {
                                debug!(error = %err, "Client-Verbindung beendet");
                            }
                        });
                    }
                }
            }
        });

        Ok(ProxyHandle {
            bound_addr,
            telemetry,
            shutdown_tx,
            task,
        })
    }
}
