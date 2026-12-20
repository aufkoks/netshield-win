use std::ffi::c_void;

use chrono::Utc;
use contracts::{ContractError, LoopbackAddr, ProxySnapshot, SystemProxyManager};
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
use winreg::RegKey;

const INTERNET_SETTINGS_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Internet Settings";

/// Windows-Systemproxy-Steuerung über `HKCU\...\Internet Settings` + WinINet-Refresh.
/// Erfordert keine Admin-Rechte.
#[derive(Debug, Default, Clone)]
pub struct WinInetProxyManager;

impl WinInetProxyManager {
    pub fn new() -> Self {
        Self
    }

    fn open_read(&self) -> Result<RegKey, ContractError> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        hkcu.open_subkey_with_flags(INTERNET_SETTINGS_PATH, KEY_READ)
            .map_err(|e| ContractError::SystemProxyError(format!("Registry lesen fehlgeschlagen: {e}")))
    }

    fn open_write(&self) -> Result<RegKey, ContractError> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        hkcu.open_subkey_with_flags(INTERNET_SETTINGS_PATH, KEY_READ | KEY_WRITE)
            .map_err(|e| ContractError::SystemProxyError(format!("Registry schreiben fehlgeschlagen: {e}")))
    }

    fn notify_wininet(&self) -> Result<(), ContractError> {
        use windows_sys::Win32::Networking::WinInet::{
            InternetSetOptionW, INTERNET_OPTION_REFRESH, INTERNET_OPTION_SETTINGS_CHANGED,
        };

        unsafe {
            let changed = InternetSetOptionW(
                std::ptr::null_mut::<c_void>(),
                INTERNET_OPTION_SETTINGS_CHANGED,
                std::ptr::null_mut::<c_void>(),
                0,
            );
            let refreshed = InternetSetOptionW(
                std::ptr::null_mut::<c_void>(),
                INTERNET_OPTION_REFRESH,
                std::ptr::null_mut::<c_void>(),
                0,
            );
            if changed == 0 || refreshed == 0 {
                return Err(ContractError::SystemProxyError(format!(
                    "InternetSetOptionW fehlgeschlagen (changed={changed}, refreshed={refreshed})"
                )));
            }
        }
        Ok(())
    }
}

impl SystemProxyManager for WinInetProxyManager {
    fn capture_snapshot(&self) -> Result<ProxySnapshot, ContractError> {
        let key = self.open_read()?;
        let proxy_enable: Option<u32> = key.get_value("ProxyEnable").ok();
        let proxy_server: Option<String> = key.get_value("ProxyServer").ok();
        let proxy_override: Option<String> = key.get_value("ProxyOverride").ok();
        Ok(ProxySnapshot {
            proxy_enable,
            proxy_server,
            proxy_override,
            captured_at: Utc::now(),
        })
    }

    fn enable_proxy(&self, addr: LoopbackAddr, bypass_list: &str) -> Result<(), ContractError> {
        let key = self.open_write()?;
        let host_port = addr.to_host_port();
        key.set_value("ProxyServer", &host_port)
            .map_err(|e| ContractError::SystemProxyError(format!("ProxyServer setzen: {e}")))?;
        key.set_value("ProxyOverride", &bypass_list.to_string())
            .map_err(|e| ContractError::SystemProxyError(format!("ProxyOverride setzen: {e}")))?;
        key.set_value("ProxyEnable", &1u32)
            .map_err(|e| ContractError::SystemProxyError(format!("ProxyEnable setzen: {e}")))?;
        self.notify_wininet()
    }

    fn restore_snapshot(&self, snapshot: &ProxySnapshot) -> Result<(), ContractError> {
        let key = self.open_write()?;

        match snapshot.proxy_enable {
            Some(val) => {
                key.set_value("ProxyEnable", &val)
                    .map_err(|e| ContractError::SystemProxyError(format!("ProxyEnable restore: {e}")))?;
            }
            None => {
                key.set_value("ProxyEnable", &0u32)
                    .map_err(|e| ContractError::SystemProxyError(format!("ProxyEnable reset: {e}")))?;
            }
        }

        match &snapshot.proxy_server {
            Some(val) => {
                key.set_value("ProxyServer", val)
                    .map_err(|e| ContractError::SystemProxyError(format!("ProxyServer restore: {e}")))?;
            }
            None => {
                let _ = key.delete_value("ProxyServer");
            }
        }

        match &snapshot.proxy_override {
            Some(val) => {
                key.set_value("ProxyOverride", val)
                    .map_err(|e| ContractError::SystemProxyError(format!("ProxyOverride restore: {e}")))?;
            }
            None => {
                let _ = key.delete_value("ProxyOverride");
            }
        }

        self.notify_wininet()
    }

    fn emergency_disable(&self) -> Result<(), ContractError> {
        let key = self.open_write()?;
        key.set_value("ProxyEnable", &0u32)
            .map_err(|e| ContractError::SystemProxyError(format!("Emergency ProxyEnable=0: {e}")))?;
        if let Ok(server) = key.get_value::<String, _>("ProxyServer") {
            if server.starts_with("127.0.0.1:") || server.contains("=127.0.0.1:") {
                let _ = key.delete_value("ProxyServer");
            }
        }
        self.notify_wininet()
    }
}
