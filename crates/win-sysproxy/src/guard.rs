use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Once};

use contracts::{ContractError, LoopbackAddr, ProxySnapshot, SystemProxyManager};
use tracing::{info, warn};

use crate::ProxyBackupStore;

struct ActiveGuardEntry {
    manager: Arc<dyn SystemProxyManager>,
    snapshot: ProxySnapshot,
    backup: ProxyBackupStore,
    restored: Arc<AtomicBool>,
}

static CLEANUP_SLOT: Mutex<Option<ActiveGuardEntry>> = Mutex::new(None);
static HANDLERS_INSTALLED: Once = Once::new();

/// Installiert prozessweite Notfall-Cleanup-Handler (Panic-Hook + Win32 `SetConsoleCtrlHandler`).
/// Idempotent — kann mehrfach sicher aufgerufen werden.
pub fn install_process_cleanup_handlers() {
    HANDLERS_INSTALLED.call_once(|| {
        let prev_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            emergency_restore_from_global_slot("panic");
            prev_hook(info);
        }));

        use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
        unsafe {
            let _ = SetConsoleCtrlHandler(Some(console_ctrl_handler), 1);
        }
    });
}

unsafe extern "system" fn console_ctrl_handler(ctrl_type: u32) -> i32 {
    use windows_sys::Win32::System::Console::{
        CTRL_BREAK_EVENT, CTRL_CLOSE_EVENT, CTRL_C_EVENT, CTRL_LOGOFF_EVENT, CTRL_SHUTDOWN_EVENT,
    };
    match ctrl_type {
        CTRL_C_EVENT | CTRL_BREAK_EVENT | CTRL_CLOSE_EVENT | CTRL_LOGOFF_EVENT
        | CTRL_SHUTDOWN_EVENT => {
            emergency_restore_from_global_slot("console_ctrl");
            0
        }
        _ => 0,
    }
}

fn emergency_restore_from_global_slot(reason: &str) {
    let entry = CLEANUP_SLOT.lock().ok().and_then(|mut g| g.take());
    if let Some(entry) = entry {
        if !entry.restored.swap(true, Ordering::SeqCst) {
            let _ = entry.manager.restore_snapshot(&entry.snapshot);
            let _ = entry.backup.clear();
            let _ = reason;
        }
    }
}

/// Erkennt nach einem harten Absturz (`taskkill /F`, Stromausfall) ein verwaistes
/// `proxy-backup.json` mit `active: true` und stellt den ursprünglichen Systemproxy wieder her.
pub fn recover_stale_backup(
    manager: &dyn SystemProxyManager,
    backup: &ProxyBackupStore,
) -> Result<bool, ContractError> {
    let record = match backup.load() {
        Ok(Some(record)) => record,
        Ok(None) => return Ok(false),
        Err(err) => {
            // Unlesbares Backup: Der alte Zustand ist verloren, ein toter Proxy wäre schlimmer.
            warn!(error = %err, "Proxy-Backup unlesbar — schalte lokalen Systemproxy ab");
            if points_to_loopback(&manager.capture_snapshot()?) {
                manager.emergency_disable()?;
            }
            backup.clear()?;
            return Ok(true);
        }
    };

    if record.active {
        warn!(
            pid = record.pid,
            path = %backup.path().display(),
            "Verwaistes Proxy-Backup gefunden — stelle ursprünglichen Systemproxy wieder her"
        );
        manager.restore_snapshot(&record.snapshot)?;
        backup.clear()?;
        info!("Crash-Recovery für Windows-Systemproxy abgeschlossen");
        return Ok(true);
    }

    backup.clear()?;
    Ok(false)
}

fn points_to_loopback(snapshot: &ProxySnapshot) -> bool {
    snapshot
        .proxy_server
        .as_deref()
        .is_some_and(|s| s.starts_with("127.0.0.1:") || s.contains("=127.0.0.1:"))
}

/// RAII-Guard für den Windows-Systemproxy.
/// Sichert den ursprünglichen Zustand in `proxy-backup.json`, aktiviert den lokalen Proxy
/// und stellt beim `restore_now()` oder `Drop` zuverlässig wieder her.
pub struct ProxyGuard {
    manager: Arc<dyn SystemProxyManager>,
    snapshot: ProxySnapshot,
    backup: ProxyBackupStore,
    restored: Arc<AtomicBool>,
    register_global: bool,
}

impl ProxyGuard {
    pub fn activate(
        manager: Arc<dyn SystemProxyManager>,
        backup: ProxyBackupStore,
        addr: LoopbackAddr,
        bypass_list: &str,
        register_global: bool,
    ) -> Result<Self, ContractError> {
        let mut snapshot = manager.capture_snapshot()?;
        if snapshot.proxy_server.as_deref() == Some(addr.to_host_port().as_str()) {
            // Rest eines früheren Laufs: Unsere eigene Adresse ist kein „ursprünglicher“ Proxy.
            // Sie wiederherzustellen würde das Internet nach dem Beenden lahmlegen.
            snapshot.proxy_enable = Some(0);
            snapshot.proxy_server = None;
            snapshot.proxy_override = None;
        }
        backup.save_active(&snapshot)?;

        if let Err(err) = manager.enable_proxy(addr, bypass_list) {
            let _ = manager.restore_snapshot(&snapshot);
            let _ = backup.clear();
            return Err(err);
        }

        let restored = Arc::new(AtomicBool::new(false));
        if register_global {
            if let Ok(mut slot) = CLEANUP_SLOT.lock() {
                *slot = Some(ActiveGuardEntry {
                    manager: Arc::clone(&manager),
                    snapshot: snapshot.clone(),
                    backup: backup.clone(),
                    restored: Arc::clone(&restored),
                });
            }
        }

        info!(%addr, "Systemproxy aktiviert und durch ProxyGuard abgesichert");
        Ok(Self {
            manager,
            snapshot,
            backup,
            restored,
            register_global,
        })
    }

    /// Tauscht die Ausnahmeliste bei laufendem Schutz aus.
    pub fn update_bypass_list(
        &self,
        addr: LoopbackAddr,
        bypass_list: &str,
    ) -> Result<(), ContractError> {
        if self.restored.load(Ordering::SeqCst) {
            return Ok(());
        }
        self.manager.enable_proxy(addr, bypass_list)
    }

    pub fn snapshot(&self) -> &ProxySnapshot {
        &self.snapshot
    }

    pub fn restore_now(&self) -> Result<(), ContractError> {
        if self.restored.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        if self.register_global {
            if let Ok(mut slot) = CLEANUP_SLOT.lock() {
                *slot = None;
            }
        }
        let res = self.manager.restore_snapshot(&self.snapshot);
        let clear_res = self.backup.clear();
        res?;
        clear_res?;
        info!("Systemproxy sauber auf ursprünglichen Zustand zurückgesetzt");
        Ok(())
    }
}

impl Drop for ProxyGuard {
    fn drop(&mut self) {
        if let Err(err) = self.restore_now() {
            warn!(error = %err, "Fehler beim automatischen ProxyGuard-Restore im Drop");
        }
    }
}
