pub mod autostart;
pub mod browser_bridge;
pub mod commands;
pub mod single_instance;
pub mod state;
pub mod tray;
mod umzug;
pub mod updater;
pub mod win_session;

use std::sync::Arc;
use std::time::Duration;

use app_runtime::{ConfigStore, RuntimeController, RuntimeOptions};
use contracts::{default_app_data_dir, AppController, LoopbackAddr, ProtectionMode};
use tauri::{Emitter, Manager, RunEvent, WindowEvent};
use tokio::sync::broadcast::error::RecvError;
use tracing::{error, info, warn};
use win_sysproxy::install_process_cleanup_handlers;

use crate::single_instance::{SingleInstanceGuard, DEFAULT_SINGLE_INSTANCE_MUTEX};
use crate::state::DesktopState;
use crate::tray::{refresh_tray_menu, setup_tray};
use crate::win_session::WindowsSessionWatcher;

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    // 1. Single-Instance-Schutz per Windows Named Mutex.
    let _instance_guard = match SingleInstanceGuard::try_acquire(DEFAULT_SINGLE_INSTANCE_MUTEX) {
        Ok(Some(guard)) => guard,
        Ok(None) => {
            warn!("Nopane läuft bereits — beende doppelte Instanz sauber");
            return;
        }
        Err(err) => {
            warn!(error = %err, "Single-Instance-Mutex konnte nicht angelegt werden; fahre fort");
            return;
        }
    };

    // 2. Prozessweite Panic- & Console-Ctrl-Cleanup-Handler installieren.
    install_process_cleanup_handlers();

    umzug::run();
    // Nach einem neuen Installationsort können Autostart und Browser auf alte Dateien zeigen.
    if let Err(err) = autostart::repair_autostart() {
        warn!(error = %err, "Autostart-Eintrag konnte nicht repariert werden");
    }
    browser_bridge::repair_connections();

    let start_minimized = std::env::args().any(|a| a == "--minimized");
    let no_sysproxy = std::env::args().any(|a| a == "--no-sysproxy");

    // 3. Persistierte Einstellungen vorab lesen (Port & Systemproxy-Flag).
    let data_dir = default_app_data_dir();
    let initial_config = ConfigStore::in_dir(&data_dir)
        .load_or_default()
        .unwrap_or_default();
    let manage_system_proxy = !no_sysproxy;
    let bind_addr = LoopbackAddr::new(initial_config.settings.proxy_port);

    // 4. RuntimeController (WinInetProxyManager + Crash-Recovery) erzeugen.
    let controller = match RuntimeController::new(RuntimeOptions {
        data_dir,
        bind_addr,
        manage_system_proxy,
        enable_ipc_server: true,
        control_pipe_name: None,
        register_global_cleanup: manage_system_proxy,
    }) {
        Ok(ctrl) => ctrl,
        Err(err) => {
            error!(error = %err, "RuntimeController konnte nicht initialisiert werden");
            return;
        }
    };

    let desktop_state = Arc::new(DesktopState::new(Arc::clone(&controller)));

    // 5. Versteckter Win32-Watcher für WM_QUERYENDSESSION / WM_ENDSESSION (Windows-Shutdown/Logoff).
    let session_state = Arc::clone(&desktop_state);
    let _session_watcher = match WindowsSessionWatcher::spawn(move |reason| {
        if !session_state.is_shutdown() {
            tauri::async_runtime::block_on(session_state.shutdown_once(reason));
        }
    }) {
        Ok(watcher) => Some(watcher),
        Err(err) => {
            warn!(error = %err, "WindowsSessionWatcher konnte nicht gestartet werden");
            None
        }
    };

    let state_for_setup = Arc::clone(&desktop_state);
    let state_for_run = Arc::clone(&desktop_state);

    let app = tauri::Builder::default()
        .manage(desktop_state)
        .invoke_handler(tauri::generate_handler![
            commands::get_status,
            commands::get_config,
            commands::start_protection,
            commands::stop_protection,
            commands::pause_protection,
            commands::resume_protection,
            commands::get_recent_events,
            commands::get_domain_stats,
            commands::quick_allow_domain,
            commands::quick_block_domain,
            commands::remove_domain_rules,
            commands::set_domain_cosmetic_disabled,
            commands::set_user_rules,
            commands::add_bypass_domain,
            commands::remove_bypass_domain,
            commands::list_bypass_entries,
            commands::list_app_profiles,
            commands::set_language,
            commands::list_filter_lists,
            commands::toggle_filter_list,
            commands::add_custom_list,
            commands::remove_custom_list,
            commands::update_filter_lists,
            commands::install_ca,
            commands::uninstall_ca,
            commands::reset_system_proxy,
            commands::update_settings,
            commands::get_autostart_enabled,
            commands::set_autostart_enabled,
            commands::list_browsers,
            commands::install_extension,
            commands::get_updater_config,
            commands::set_updater_config,
            commands::check_app_update,
            commands::install_app_update,
        ])
        .on_window_event(|window, event| {
            // Hauptfenster beim Schließen in den System-Tray minimieren, statt den Proxy zu beenden.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
                info!("Dashboard-Fenster in den Windows-System-Tray ausgeblendet");
            }
        })
        .setup(move |app| {
            let app_handle = app.handle().clone();

            if start_minimized {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.hide();
                }
            }

            // Named-Pipe-IPC, Schutz & automatischen Filterlisten-Updater beim Start aktivieren.
            let initial_status = tauri::async_runtime::block_on(async {
                if let Err(err) = state_for_setup.controller.start_ipc().await {
                    warn!(error = %err, "Named-Pipe-IPC-Server konnte nicht gestartet werden");
                }
                let status = match state_for_setup.controller.start_protection().await {
                    Ok(status) => status,
                    Err(err) => {
                        warn!(error = %err, "Automatischer Schutz-Start fehlgeschlagen");
                        state_for_setup.controller.status()
                    }
                };
                let update_app = app_handle.clone();
                let update_ctrl = Arc::clone(&state_for_setup.controller);
                if let Err(err) = state_for_setup
                    .controller
                    .start_auto_list_updater(Some(Arc::new(move |report| {
                        let next_status = update_ctrl.status();
                        refresh_tray_menu(&update_app, &next_status);
                        let _ = update_app.emit("filter-lists-updated", &report);
                        let _ = update_app.emit("status-changed", &next_status);
                    })))
                    .await
                {
                    warn!(error = %err, "Automatischer Filterlisten-Updater konnte nicht gestartet werden");
                }
                status
            });

            // Natives Windows-System-Tray-Icon aufbauen.
            setup_tray(&app_handle, &initial_status)?;

            // Live-TrafficEvent-Weiterleitung an das Dashboard-Frontend (`traffic-event`).
            let mut rx = state_for_setup.controller.subscribe_events();
            let event_app = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    match rx.recv().await {
                        Ok(ev) => {
                            let _ = event_app.emit("traffic-event", &ev);
                        }
                        Err(RecvError::Lagged(skipped)) => {
                            warn!(skipped, "Traffic-Event-Stream hat Einträge übersprungen");
                        }
                        Err(RecvError::Closed) => break,
                    }
                }
            });

            // Periodischer Status-Sync (z. B. wenn der 5-Minuten-Pause-Timer automatisch abläuft).
            let sync_app = app_handle.clone();
            let sync_state = Arc::clone(&state_for_setup);
            tauri::async_runtime::spawn(async move {
                let mut last_mode: Option<ProtectionMode> = None;
                let mut last_light = None;
                let mut interval = tokio::time::interval(Duration::from_secs(2));
                loop {
                    interval.tick().await;
                    if sync_state.is_shutdown() {
                        break;
                    }
                    let light = tray::taskbar_is_light();
                    if last_light.replace(light) != Some(light) {
                        tray::refresh_tray_icon(&sync_app, light);
                    }
                    let current = sync_state.controller.status();
                    if last_mode.as_ref() != Some(&current.mode) {
                        last_mode = Some(current.mode.clone());
                        refresh_tray_menu(&sync_app, &current);
                        let _ = sync_app.emit("status-changed", &current);
                    }
                }
            });

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Nopane Tauri-Anwendung konnte nicht erstellt werden");

    app.run(move |_app_handle, event| match event {
        RunEvent::ExitRequested { .. } if !state_for_run.is_shutdown() => {
            tauri::async_runtime::block_on(state_for_run.shutdown_once("exit_requested"));
        }
        RunEvent::Exit if !state_for_run.is_shutdown() => {
            tauri::async_runtime::block_on(state_for_run.shutdown_once("run_exit"));
        }
        _ => {}
    });
}
