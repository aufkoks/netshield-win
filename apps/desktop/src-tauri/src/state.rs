use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use app_runtime::RuntimeController;
use contracts::AppController;
use tauri::menu::MenuItem;
use tauri::Wry;
use tracing::{info, warn};

use crate::tray::TrayTexts;

/// Hält Referenzen auf dynamisch aktualisierbare Tray-Menüpunkte.
pub struct TrayMenuRefs {
    pub status_item: MenuItem<Wry>,
    pub toggle_protection_item: MenuItem<Wry>,
    pub toggle_pause_item: MenuItem<Wry>,
    pub open_item: MenuItem<Wry>,
    pub quit_item: MenuItem<Wry>,
    pub texts: &'static TrayTexts,
}

/// Zentraler Tauri-App-State für Commands, System-Tray und Shutdown-Koordination.
pub struct DesktopState {
    pub controller: Arc<RuntimeController>,
    pub tray_refs: Mutex<Option<TrayMenuRefs>>,
    shutdown_done: AtomicBool,
}

impl DesktopState {
    pub fn new(controller: Arc<RuntimeController>) -> Self {
        Self {
            controller,
            tray_refs: Mutex::new(None),
            shutdown_done: AtomicBool::new(false),
        }
    }

    /// Führt das saubere Herunterfahren (Proxy-Stopp + Systemproxy-Restore + IPC-Stopp)
    /// garantiert genau einmal aus.
    pub async fn shutdown_once(&self, reason: &str) {
        if self.shutdown_done.swap(true, Ordering::SeqCst) {
            return;
        }
        info!(reason, "Beende NetShieldWin sauber und stelle Systemproxy wieder her");
        if let Err(err) = self.controller.shutdown().await {
            warn!(error = %err, "Fehler beim geordneten Shutdown — führe Notfall-Proxy-Reset aus");
            let _ = self.controller.reset_system_proxy().await;
        }
    }

    pub fn is_shutdown(&self) -> bool {
        self.shutdown_done.load(Ordering::SeqCst)
    }
}
