use std::sync::Arc;
use std::time::Duration;

use contracts::{AppController, AppStatus, ProtectionMode};
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};
use tracing::{info, warn};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

use crate::state::{DesktopState, TrayMenuRefs};

const TRAY_ID: &str = "netshield-tray";
const MENU_STATUS: &str = "tray_status";
const MENU_TOGGLE_PROTECTION: &str = "tray_toggle_protection";
const MENU_TOGGLE_PAUSE: &str = "tray_toggle_pause";
const MENU_OPEN_DASHBOARD: &str = "tray_open_dashboard";
const MENU_QUIT: &str = "tray_quit";

/// Texte des Tray-Menüs in einer Sprache.
#[derive(Debug)]
pub struct TrayTexts {
    code: &'static str,
    on: &'static str,
    paused: &'static str,
    off: &'static str,
    turn_off: &'static str,
    turn_on: &'static str,
    pause: &'static str,
    resume: &'static str,
    open: &'static str,
    quit: &'static str,
}

/// Dieselben Sprachen wie im Dashboard (`ui/src/i18n`). Die erste gilt, bis es sich meldet.
static LANGUAGES: [TrayTexts; 6] = [
    TrayTexts {
        code: "de",
        on: "Schutz ist an",
        paused: "Schutz ist pausiert",
        off: "Schutz ist aus",
        turn_off: "Schutz ausschalten",
        turn_on: "Schutz einschalten",
        pause: "5 Minuten pausieren",
        resume: "Schutz fortsetzen",
        open: "Nopane öffnen",
        quit: "Beenden",
    },
    TrayTexts {
        code: "en",
        on: "Protection is on",
        paused: "Protection is paused",
        off: "Protection is off",
        turn_off: "Turn protection off",
        turn_on: "Turn protection on",
        pause: "Pause for 5 minutes",
        resume: "Resume protection",
        open: "Open Nopane",
        quit: "Quit",
    },
    TrayTexts {
        code: "fr",
        on: "Protection activée",
        paused: "Protection en pause",
        off: "Protection désactivée",
        turn_off: "Désactiver la protection",
        turn_on: "Activer la protection",
        pause: "Pause de 5 minutes",
        resume: "Reprendre la protection",
        open: "Ouvrir Nopane",
        quit: "Quitter",
    },
    TrayTexts {
        code: "es",
        on: "Protección activada",
        paused: "Protección en pausa",
        off: "Protección desactivada",
        turn_off: "Desactivar la protección",
        turn_on: "Activar la protección",
        pause: "Pausar 5 minutos",
        resume: "Reanudar la protección",
        open: "Abrir Nopane",
        quit: "Salir",
    },
    TrayTexts {
        code: "pl",
        on: "Ochrona jest włączona",
        paused: "Ochrona jest wstrzymana",
        off: "Ochrona jest wyłączona",
        turn_off: "Wyłącz ochronę",
        turn_on: "Włącz ochronę",
        pause: "Wstrzymaj na 5 minut",
        resume: "Wznów ochronę",
        open: "Otwórz Nopane",
        quit: "Zakończ",
    },
    TrayTexts {
        code: "tr",
        on: "Koruma açık",
        paused: "Koruma duraklatıldı",
        off: "Koruma kapalı",
        turn_off: "Korumayı kapat",
        turn_on: "Korumayı aç",
        pause: "5 dakika duraklat",
        resume: "Korumayı sürdür",
        open: "Nopane uygulamasını aç",
        quit: "Çıkış",
    },
];

/// Beschriftungen für Statuszeile, Schutz-Schalter und Pause-Punkt.
fn labels(texts: &TrayTexts, mode: &ProtectionMode) -> [&'static str; 3] {
    match mode {
        ProtectionMode::Running => [texts.on, texts.turn_off, texts.pause],
        ProtectionMode::Paused { .. } => [texts.paused, texts.turn_off, texts.resume],
        ProtectionMode::Stopped => [texts.off, texts.turn_on, texts.pause],
    }
}

pub fn set_language(app: &AppHandle<Wry>, code: &str, status: &AppStatus) {
    let Some(texts) = LANGUAGES.iter().find(|t| t.code == code) else {
        return;
    };
    if let Ok(mut guard) = app.state::<Arc<DesktopState>>().tray_refs.lock() {
        if let Some(refs) = guard.as_mut() {
            refs.texts = texts;
            let _ = refs.open_item.set_text(texts.open);
            let _ = refs.quit_item.set_text(texts.quit);
        }
    }
    refresh_tray_menu(app, status);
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
            let [state, toggle, pause] = labels(refs.texts, &status.mode);
            let _ = refs.status_item.set_text(state);
            let _ = refs.toggle_protection_item.set_text(toggle);
            let _ = refs.toggle_pause_item.set_text(pause);
            let _ = refs
                .toggle_pause_item
                .set_enabled(!matches!(status.mode, ProtectionMode::Stopped));
        }
    };
}

/// Die Taskleiste hat ein eigenes Farbschema, unabhängig vom Design der Apps.
pub fn taskbar_is_light() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|key| key.get_value::<u32, _>("SystemUsesLightTheme"))
        .is_ok_and(|value| value == 1)
}

fn tray_icon(light: bool) -> tauri::Result<Image<'static>> {
    if light {
        Image::from_bytes(include_bytes!("../icons/tray-schwarz.png"))
    } else {
        Image::from_bytes(include_bytes!("../icons/tray-weiss.png"))
    }
}

/// Passt das Symbol an, wenn die Taskleiste zwischen hell und dunkel wechselt.
pub fn refresh_tray_icon(app: &AppHandle<Wry>, light: bool) {
    if let (Some(tray), Ok(icon)) = (app.tray_by_id(TRAY_ID), tray_icon(light)) {
        let _ = tray.set_icon(Some(icon));
    }
}

/// Initialisiert das native Windows-System-Tray-Icon samt Kontextmenü.
pub fn setup_tray(app: &AppHandle<Wry>, initial_status: &AppStatus) -> tauri::Result<()> {
    let texts = &LANGUAGES[0];
    let [state, toggle, pause] = labels(texts, &initial_status.mode);
    let status_item = MenuItem::with_id(app, MENU_STATUS, state, false, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let toggle_protection_item = MenuItem::with_id(
        app,
        MENU_TOGGLE_PROTECTION,
        toggle,
        true,
        None::<&str>,
    )?;
    let toggle_pause_item = MenuItem::with_id(
        app,
        MENU_TOGGLE_PAUSE,
        pause,
        !matches!(initial_status.mode, ProtectionMode::Stopped),
        None::<&str>,
    )?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let open_dashboard_item = MenuItem::with_id(
        app,
        MENU_OPEN_DASHBOARD,
        texts.open,
        true,
        None::<&str>,
    )?;
    let quit_item = MenuItem::with_id(app, MENU_QUIT, texts.quit, true, None::<&str>)?;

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
                open_item: open_dashboard_item,
                quit_item,
                texts,
            });
        };
    }

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(tray_icon(taskbar_is_light())?)
        .tooltip("Nopane")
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

    #[test]
    fn labels_match_mode_and_language() {
        let german = &LANGUAGES[0];
        assert_eq!(
            labels(german, &ProtectionMode::Running),
            ["Schutz ist an", "Schutz ausschalten", "5 Minuten pausieren"]
        );
        assert_eq!(
            labels(&LANGUAGES[1], &ProtectionMode::Stopped)[1],
            "Turn protection on"
        );
    }
}
