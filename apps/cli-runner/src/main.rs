use std::env;

use app_runtime::{RuntimeController, RuntimeOptions};
use contracts::{default_app_data_dir, AppController, LoopbackAddr, SystemProxyManager, DEFAULT_PROXY_PORT};
use tracing::{info, warn};
use win_sysproxy::{install_process_cleanup_handlers, ProxyBackupStore, WinInetProxyManager};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    install_process_cleanup_handlers();

    let mut port = DEFAULT_PROXY_PORT;
    let mut manage_system_proxy = true;
    let mut reset_only = false;
    let mut pipe_name: Option<String> = None;

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--port" => {
                let val = args.next().ok_or("Fehlender Wert nach --port")?;
                port = val.parse::<u16>()?;
            }
            "--no-sysproxy" => manage_system_proxy = false,
            "--reset-proxy" => reset_only = true,
            "--pipe" => {
                pipe_name = Some(args.next().ok_or("Fehlender Wert nach --pipe")?);
            }
            "--help" | "-h" => {
                println!(
                    "NetShieldWin CLI (Meilenstein 1)\n\
                     Optionen:\n  \
                     --port <port>     Lokaler Loopback-Port auf 127.0.0.1 (Standard: 8888)\n  \
                     --no-sysproxy     Windows-Systemproxy nicht automatisch umschalten\n  \
                     --reset-proxy     Systemproxy sofort zurücksetzen und beenden\n  \
                     --pipe <name>     Abweichender Named-Pipe-Name für Control-IPC"
                );
                return Ok(());
            }
            other => {
                return Err(format!("Unbekanntes Argument: {other}").into());
            }
        }
    }

    let data_dir = default_app_data_dir();
    if reset_only {
        WinInetProxyManager::new().emergency_disable()?;
        let _ = ProxyBackupStore::in_dir(&data_dir).clear();
        println!("Windows-Systemproxy wurde zurückgesetzt.");
        return Ok(());
    }

    let controller = RuntimeController::new(RuntimeOptions {
        data_dir,
        bind_addr: LoopbackAddr::new(port),
        manage_system_proxy,
        enable_ipc_server: true,
        control_pipe_name: pipe_name,
        register_global_cleanup: manage_system_proxy,
    })?;

    controller.start_ipc().await?;
    let status = controller.start_protection().await?;
    info!(
        addr = ?status.bind_addr,
        system_proxy = status.system_proxy_active,
        rules = status.filter_stats.active_rules,
        "NetShieldWin M1 läuft — mit Strg+C sauber beenden"
    );

    if let Err(err) = tokio::signal::ctrl_c().await {
        warn!(error = %err, "Fehler beim Warten auf Strg+C");
    }

    info!("Beende NetShieldWin sauber und stelle Systemproxy wieder her...");
    controller.shutdown().await?;
    Ok(())
}
