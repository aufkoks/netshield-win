use std::sync::Arc;
use std::time::Duration;

use contracts::{AppController, AppStatus, ProtectionMode};
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};
use tracing::{info, warn};

use crate::state::{DesktopState, TrayMenuRefs};

const TRAY_ID: &str = "netshield-tray";
const MENU_STATUS: &str = "tray_status";
const MENU_TOGGLE_PROTECTION: &str = "tray_toggle_protection";
const MENU_TOGGLE_PAUSE: &str = "tray_toggle_pause";
const MENU_OPEN_DASHBOARD: &str = "tray_open_dashboard";
const MENU_QUIT: &str = "tray_quit";

pub fn status_label_for(status: &AppStatus) -> String {
    match &status.mode {
        ProtectionMode::Running => match status.bind_addr {
            Some(addr) => format!("Status: Schutz aktiv ({addr})"),
            None => "Status: Schutz aktiv".to_string(),
        },
        ProtectionMode::Paused { .. } => "Status: Für 5 Min pausiert".to_string(),
        ProtectionMode::Stopped => "Status: Schutz gestoppt".to_string(),
    }
}

pub fn show_and_focus_main_window(app: &AppHandle<Wry>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Aktualisiert dynamisch Status-Text, Schutz-Toggle und Pause-Menüpunkt im System-Tray.
pub fn refresh_tray_menu(app: &AppHandle<Wry>, status: &AppStatus) {
    let state = app.state::<Arc<DesktopState>>();
    if let Ok(guard) = state.tray_refs.lock() {
        if let Some(refs) = guard.as_ref() {
            let _ = refs.status_item.set_text(status_label_for(status));
            match &status.mode {
                ProtectionMode::Running => {
                    let _ = refs.toggle_protection_item.set_text("Schutz ausschalten");
                    let _ = refs.toggle_pause_item.set_text("Für 5 Min pausieren");
                    let _ = refs.toggle_pause_item.set_enabled(true);
                }
                ProtectionMode::Paused { .. } => {
                    let _ = refs.toggle_protection_item.set_text("Schutz ausschalten");
                    let _ = refs.toggle_pause_item.set_text("Schutz fortsetzen");
                    let _ = refs.toggle_pause_item.set_enabled(true);
                }
                ProtectionMode::Stopped => {
                    let _ = refs.toggle_protection_item.set_text("Schutz einschalten");
                    let _ = refs.toggle_pause_item.set_text("Für 5 Min pausieren");
                    let _ = refs.toggle_pause_item.set_enabled(false);
                }
            }
        }
    };
}

/// Initialisiert das native Windows-System-Tray-Icon samt Kontextmenü.
pub fn setup_tray(app: &AppHandle<Wry>, initial_status: &AppStatus) -> tauri::Result<()> {
    let status_item = MenuItem::with_id(
        app,
        MENU_STATUS,
        status_label_for(initial_status),
        false,
        None::<&str>,
    )?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let toggle_protection_item = MenuItem::with_id(
        app,
        MENU_TOGGLE_PROTECTION,
        match initial_status.mode {
            ProtectionMode::Stopped => "Schutz einschalten",
            _ => "Schutz ausschalten",
        },
        true,
        None::<&str>,
    )?;
    let toggle_pause_item = MenuItem::with_id(
        app,
        MENU_TOGGLE_PAUSE,
        match initial_status.mode {
            ProtectionMode::Paused { .. } => "Schutz fortsetzen",
            _ => "Für 5 Min pausieren",
        },
        !matches!(initial_status.mode, ProtectionMode::Stopped),
        None::<&str>,
    )?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let open_dashboard_item = MenuItem::with_id(
        app,
        MENU_OPEN_DASHBOARD,
        "Dashboard öffnen",
        true,
        None::<&str>,
    )?;
    let quit_item = MenuItem::with_id(app, MENU_QUIT, "Beenden", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &status_item,
            &sep1,
            &toggle_protection_item,
            &toggle_pause_item,
            &sep2,
            &open_dashboard_item,
            &quit_item,
        ],
    )?;

    {
        let state = app.state::<Arc<DesktopState>>();
        if let Ok(mut guard) = state.tray_refs.lock() {
            *guard = Some(TrayMenuRefs {
                status_item,
                toggle_protection_item,
                toggle_pause_item,
            });
        };
    }

    let icon = Image::from_bytes(include_bytes!("../icons/32x32.png"))?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip("NetShieldWin — Werbe- & Tracker-Schutz")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_and_focus_main_window(tray.app_handle());
            }
        })
        .on_menu_event(|app, event| {
            let id = event.id().as_ref().to_string();
            let app_handle = app.clone();
            match id.as_str() {
                MENU_OPEN_DASHBOARD => {
                    show_and_focus_main_window(&app_handle);
                }
                MENU_TOGGLE_PROTECTION => {
                    tauri::async_runtime::spawn(async move {
                        let state = app_handle.state::<Arc<DesktopState>>();
                        let current = state.controller.status();
                        let res = match current.mode {
                            ProtectionMode::Stopped => state.controller.start_protection().await,
                            _ => state.controller.stop_protection().await,
                        };
                        match res {
                            Ok(next) => {
                                refresh_tray_menu(&app_handle, &next);
                                let _ = app_handle.emit("status-changed", &next);
                            }
                            Err(err) => {
                                warn!(error = %err, "Tray-Schutz-Umschaltung fehlgeschlagen");
                            }
                        }
                    });
                }
                MENU_TOGGLE_PAUSE => {
                    tauri::async_runtime::spawn(async move {
                        let state = app_handle.state::<Arc<DesktopState>>();
                        let current = state.controller.status();
                        let res = match current.mode {
                            ProtectionMode::Paused { .. } => state.controller.resume().await,
                            ProtectionMode::Running => {
                                state.controller.pause_for(Duration::from_secs(300)).await
                            }
                            ProtectionMode::Stopped => Ok(current),
                        };
                        match res {
                            Ok(next) => {
                                refresh_tray_menu(&app_handle, &next);
                                let _ = app_handle.emit("status-changed", &next);
                            }
                            Err(err) => {
                                warn!(error = %err, "Tray-Pause/Fortsetzen fehlgeschlagen");
                            }
                        }
                    });
                }
                MENU_QUIT => {
                    info!("Tray-Befehl 'Beenden' ausgelöst");
                    tauri::async_runtime::spawn(async move {
                        let state = app_handle.state::<Arc<DesktopState>>();
                        state.shutdown_once("tray_quit").await;
                        app_handle.exit(0);
                    });
                }
                _ => {}
            }
        })
        .build(app)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use contracts::{CaStatus, CaStoreScope, FilterStats, LoopbackAddr, ProxyStats};

    fn dummy_status(mode: ProtectionMode, bind_addr: Option<LoopbackAddr>) -> AppStatus {
        AppStatus {
            mode,
            bind_addr,
            system_proxy_active: true,
            cosmetic_filtering_enabled: true,
            https_inspection_enabled: true,
            recovered_stale_proxy: false,
            proxy_stats: ProxyStats::default(),
            filter_stats: FilterStats::default(),
            ca_status: CaStatus {
                initialized: false,
                installed_in_store: false,
                store_scope: CaStoreScope::LocalMachineRoot,
                subject: "CN=NetShieldWin".to_string(),
                thumbprint_sha256: None,
                cert_path: None,
                not_after: None,
                requires_uac_for_store_ops: true,
            },
        }
    }

    #[test]
    fn tray_status_label_matches_mode() {
        let running = dummy_status(ProtectionMode::Running, Some(LoopbackAddr::new(8888)));
        assert_eq!(status_label_for(&running), "Status: Schutz aktiv (127.0.0.1:8888)");

        let stopped = dummy_status(ProtectionMode::Stopped, None);
        assert_eq!(status_label_for(&stopped), "Status: Schutz gestoppt");
    }
}
