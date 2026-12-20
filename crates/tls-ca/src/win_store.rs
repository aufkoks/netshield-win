//! Windows Certificate Store operations (`LocalMachine\ROOT` and `CurrentUser\ROOT`).
//!
//! - Read-only installation checks use Win32 CryptoAPI (`CertOpenStore` with `CERT_STORE_READONLY_FLAG`)
//!   and NEVER require administrator privileges.
//! - Installing/uninstalling into `LocalMachine\ROOT` uses on-demand UAC elevation (`ShellExecuteExW`
//!   with `runas` running `%SystemRoot%\System32\certutil.exe`) when not already elevated, or direct
//!   CryptoAPI when already elevated or targeting `CurrentUser\ROOT`.
//! - Tests use `InMemoryCertStore` and NEVER mutate the real Windows Certificate Store.

use std::collections::HashSet;
use std::path::Path;
use std::ptr;
use std::sync::RwLock;

use contracts::{CaStoreScope, ContractError};
use sha2::{Digest, Sha256};
use tracing::{debug, info};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_CANCELLED, FALSE, WAIT_OBJECT_0,
};
use windows_sys::Win32::Security::Cryptography::{
    CertAddEncodedCertificateToStore, CertCloseStore, CertDeleteCertificateFromStore,
    CertEnumCertificatesInStore, CertFreeCertificateContext, CertOpenStore,
    CERT_STORE_ADD_REPLACE_EXISTING, CERT_STORE_OPEN_EXISTING_FLAG, CERT_STORE_PROV_SYSTEM_W,
    CERT_STORE_READONLY_FLAG, CERT_SYSTEM_STORE_CURRENT_USER, CERT_SYSTEM_STORE_LOCAL_MACHINE,
    PKCS_7_ASN_ENCODING, X509_ASN_ENCODING,
};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::{
    ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

use crate::win_security::{is_process_elevated, str_to_wide_null};

/// Abstraction over certificate store operations so tests can verify install/uninstall/MITM
/// flows without ever touching the real Windows Certificate Store.
pub trait CaStoreBackend: Send + Sync {
    /// Checks (read-only, no admin required) whether a certificate matching `sha256_hex`
    /// is installed in the configured store scope.
    fn is_installed(&self, scope: CaStoreScope, sha256_hex: &str) -> Result<bool, ContractError>;

    /// Installs the public certificate (DER bytes + `.cer` path on disk) into the store.
    fn install(
        &self,
        scope: CaStoreScope,
        cert_der: &[u8],
        cert_path: &Path,
        sha256_hex: &str,
    ) -> Result<(), ContractError>;

    /// Removes the certificate matching `sha256_hex` / `sha1_hex` from the store.
    fn uninstall(
        &self,
        scope: CaStoreScope,
        sha256_hex: &str,
        sha1_hex: &str,
    ) -> Result<(), ContractError>;
}

/// Real Windows CryptoAPI + on-demand UAC `certutil.exe` backend.
#[derive(Debug, Default)]
pub struct WindowsCertStore;

impl WindowsCertStore {
    fn store_location_flag(scope: CaStoreScope) -> u32 {
        match scope {
            CaStoreScope::LocalMachineRoot => CERT_SYSTEM_STORE_LOCAL_MACHINE,
            CaStoreScope::CurrentUserRoot => CERT_SYSTEM_STORE_CURRENT_USER,
        }
    }

    fn certutil_exe_path() -> String {
        let mut buf = [0u16; 260];
        let len = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) };
        if len > 0 && (len as usize) < buf.len() {
            let sysdir = String::from_utf16_lossy(&buf[..len as usize]);
            format!("{sysdir}\\certutil.exe")
        } else {
            "C:\\Windows\\System32\\certutil.exe".to_string()
        }
    }

    fn sha256_upper_hex(der: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(der);
        hex::encode_upper(hasher.finalize())
    }

    /// Resolves `path` to an absolute Win32 path without `\\?\` extended prefix so elevated
    /// `certutil.exe` (whose CWD may be `System32`) reliably locates `root-ca.cer`.
    fn normalize_abs_path(path: &Path) -> Result<String, ContractError> {
        let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| {
            if path.is_absolute() {
                path.to_path_buf()
            } else {
                std::env::current_dir()
                    .map(|cwd| cwd.join(path))
                    .unwrap_or_else(|_| path.to_path_buf())
            }
        });
        let s = resolved.to_str().ok_or_else(|| {
            ContractError::TlsError("Ungültiger UTF-8-Pfad für root-ca.cer".to_string())
        })?;
        Ok(s.strip_prefix(r"\\?\").unwrap_or(s).to_string())
    }

    fn direct_install(scope: CaStoreScope, cert_der: &[u8]) -> Result<(), ContractError> {
        let root_wide = str_to_wide_null("ROOT");
        let flags = Self::store_location_flag(scope) | CERT_STORE_OPEN_EXISTING_FLAG;

        // SAFETY: Valid pointers and flags for CryptoAPI system store open.
        let store = unsafe {
            CertOpenStore(
                CERT_STORE_PROV_SYSTEM_W,
                0,
                0,
                flags,
                root_wide.as_ptr() as *const _,
            )
        };
        if store.is_null() {
            let err = unsafe { GetLastError() };
            return Err(ContractError::TlsError(format!(
                "CertOpenStore(ROOT, write) fehlgeschlagen: Win32-Fehler {err}"
            )));
        }

        let ok = unsafe {
            CertAddEncodedCertificateToStore(
                store,
                X509_ASN_ENCODING | PKCS_7_ASN_ENCODING,
                cert_der.as_ptr(),
                cert_der.len() as u32,
                CERT_STORE_ADD_REPLACE_EXISTING,
                ptr::null_mut(),
            )
        };
        let err = if ok == FALSE {
            unsafe { GetLastError() }
        } else {
            0
        };
        unsafe { CertCloseStore(store, 0) };

        if ok == FALSE {
            return Err(ContractError::TlsError(format!(
                "CertAddEncodedCertificateToStore fehlgeschlagen: Win32-Fehler {err}"
            )));
        }
        Ok(())
    }

    fn direct_uninstall(scope: CaStoreScope, sha256_hex: &str) -> Result<(), ContractError> {
        let target = sha256_hex.to_ascii_uppercase();
        let root_wide = str_to_wide_null("ROOT");
        let flags = Self::store_location_flag(scope) | CERT_STORE_OPEN_EXISTING_FLAG;

        let store = unsafe {
            CertOpenStore(
                CERT_STORE_PROV_SYSTEM_W,
                0,
                0,
                flags,
                root_wide.as_ptr() as *const _,
            )
        };
        if store.is_null() {
            let err = unsafe { GetLastError() };
            return Err(ContractError::TlsError(format!(
                "CertOpenStore(ROOT, write) fehlgeschlagen: Win32-Fehler {err}"
            )));
        }

        let mut prev = ptr::null();
        let mut delete_err: Option<u32> = None;

        loop {
            let ctx = unsafe { CertEnumCertificatesInStore(store, prev) };
            if ctx.is_null() {
                break;
            }
            let matches = unsafe {
                let slice =
                    std::slice::from_raw_parts((*ctx).pbCertEncoded, (*ctx).cbCertEncoded as usize);
                Self::sha256_upper_hex(slice) == target
            };

            if matches {
                // `CertDeleteCertificateFromStore` ALWAYS frees `ctx` (even on error),
                // so we restart enumeration from `null` afterwards.
                let ok = unsafe { CertDeleteCertificateFromStore(ctx) };
                if ok == FALSE {
                    delete_err = Some(unsafe { GetLastError() });
                    break;
                }
                prev = ptr::null();
            } else {
                prev = ctx;
            }
        }

        unsafe { CertCloseStore(store, 0) };

        if let Some(err) = delete_err {
            return Err(ContractError::TlsError(format!(
                "CertDeleteCertificateFromStore fehlgeschlagen: Win32-Fehler {err}"
            )));
        }
        Ok(())
    }

    /// Triggers on-demand UAC elevation via `ShellExecuteExW` (`runas`) running
    /// `%SystemRoot%\System32\certutil.exe` and waits synchronously for process completion.
    fn run_elevated_certutil(args: &str) -> Result<(), ContractError> {
        let certutil_path = Self::certutil_exe_path();
        info!(%certutil_path, %args, "Starte UAC-elevated certutil-Operation");

        let verb_wide = str_to_wide_null("runas");
        let file_wide = str_to_wide_null(&certutil_path);
        let params_wide = str_to_wide_null(args);

        let mut sei: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
        sei.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        sei.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
        sei.lpVerb = verb_wide.as_ptr();
        sei.lpFile = file_wide.as_ptr();
        sei.lpParameters = params_wide.as_ptr();
        sei.nShow = SW_HIDE;

        // SAFETY: All wide strings live beyond `ShellExecuteExW`.
        let ok = unsafe { ShellExecuteExW(&mut sei) };
        if ok == FALSE {
            let err = unsafe { GetLastError() };
            if err == ERROR_CANCELLED {
                return Err(ContractError::TlsError(
                    "UAC-Berechtigungsabfrage wurde vom Benutzer abgebrochen".to_string(),
                ));
            }
            return Err(ContractError::TlsError(format!(
                "ShellExecuteExW (runas certutil) fehlgeschlagen: Win32-Fehler {err}"
            )));
        }

        if sei.hProcess.is_null() {
            return Err(ContractError::TlsError(
                "ShellExecuteExW lieferte keinen Prozess-Handle zurück".to_string(),
            ));
        }

        // Wait up to 120 seconds for certutil to complete.
        let wait_res = unsafe { WaitForSingleObject(sei.hProcess, 120_000) };
        let mut exit_code: u32 = u32::MAX;
        if wait_res == WAIT_OBJECT_0 {
            unsafe { GetExitCodeProcess(sei.hProcess, &mut exit_code) };
        }
        unsafe { CloseHandle(sei.hProcess) };

        if wait_res != WAIT_OBJECT_0 {
            return Err(ContractError::TlsError(format!(
                "Warten auf UAC-certutil fehlgeschlagen/Timeout (WaitForSingleObject={wait_res})"
            )));
        }
        if exit_code != 0 {
            return Err(ContractError::TlsError(format!(
                "certutil wurde mit Exit-Code {exit_code} beendet"
            )));
        }

        Ok(())
    }
}

impl CaStoreBackend for WindowsCertStore {
    fn is_installed(&self, scope: CaStoreScope, sha256_hex: &str) -> Result<bool, ContractError> {
        let target = sha256_hex.to_ascii_uppercase();
        let root_wide = str_to_wide_null("ROOT");
        let flags = Self::store_location_flag(scope)
            | CERT_STORE_OPEN_EXISTING_FLAG
            | CERT_STORE_READONLY_FLAG;

        // SAFETY: Read-only open of LocalMachine\ROOT or CurrentUser\ROOT (works without admin rights).
        let store = unsafe {
            CertOpenStore(
                CERT_STORE_PROV_SYSTEM_W,
                0,
                0,
                flags,
                root_wide.as_ptr() as *const _,
            )
        };
        if store.is_null() {
            let err = unsafe { GetLastError() };
            return Err(ContractError::TlsError(format!(
                "CertOpenStore(ROOT, readonly) fehlgeschlagen: Win32-Fehler {err}"
            )));
        }

        let mut prev = ptr::null();
        let mut found = false;
        loop {
            let ctx = unsafe { CertEnumCertificatesInStore(store, prev) };
            if ctx.is_null() {
                break;
            }
            let matches = unsafe {
                let slice =
                    std::slice::from_raw_parts((*ctx).pbCertEncoded, (*ctx).cbCertEncoded as usize);
                Self::sha256_upper_hex(slice) == target
            };
            if matches {
                found = true;
                unsafe { CertFreeCertificateContext(ctx) };
                break;
            }
            prev = ctx;
        }

        unsafe { CertCloseStore(store, 0) };
        debug!(?scope, %target, found, "Windows-Zertifikatsspeicher (read-only) geprüft");
        Ok(found)
    }

    fn install(
        &self,
        scope: CaStoreScope,
        cert_der: &[u8],
        cert_path: &Path,
        sha256_hex: &str,
    ) -> Result<(), ContractError> {
        if self.is_installed(scope, sha256_hex)? {
            debug!(?scope, %sha256_hex, "Root-CA ist bereits im Zertifikatsspeicher installiert");
            return Ok(());
        }

        match scope {
            CaStoreScope::CurrentUserRoot => Self::direct_install(scope, cert_der)?,
            CaStoreScope::LocalMachineRoot => {
                if is_process_elevated() {
                    Self::direct_install(scope, cert_der)?;
                } else {
                    let abs_path = Self::normalize_abs_path(cert_path)?;
                    if abs_path.contains('"') {
                        return Err(ContractError::TlsError(
                            "Ungültiges Zeichen '\"' im Zertifikatspfad".to_string(),
                        ));
                    }
                    let args = format!("-addstore -f ROOT \"{abs_path}\"");
                    Self::run_elevated_certutil(&args)?;
                }
            }
        }

        if !self.is_installed(scope, sha256_hex)? {
            return Err(ContractError::TlsError(
                "Root-CA-Installation abgeschlossen, Zertifikat jedoch nicht im Store gefunden"
                    .to_string(),
            ));
        }

        Ok(())
    }

    fn uninstall(
        &self,
        scope: CaStoreScope,
        sha256_hex: &str,
        sha1_hex: &str,
    ) -> Result<(), ContractError> {
        if !self.is_installed(scope, sha256_hex)? {
            debug!(?scope, %sha256_hex, "Root-CA ist bereits nicht im Zertifikatsspeicher");
            return Ok(());
        }

        match scope {
            CaStoreScope::CurrentUserRoot => Self::direct_uninstall(scope, sha256_hex)?,
            CaStoreScope::LocalMachineRoot => {
                if is_process_elevated() {
                    Self::direct_uninstall(scope, sha256_hex)?;
                } else {
                    // Validate hex-only SHA-1 thumbprint before passing to certutil.
                    if sha1_hex.len() != 40 || !sha1_hex.chars().all(|c| c.is_ascii_hexdigit()) {
                        return Err(ContractError::TlsError(
                            "Ungültiger SHA-1-Thumbprint für certutil -delstore".to_string(),
                        ));
                    }
                    let args = format!("-delstore ROOT {sha1_hex}");
                    Self::run_elevated_certutil(&args)?;
                }
            }
        }

        if self.is_installed(scope, sha256_hex)? {
            return Err(ContractError::TlsError(
                "Root-CA konnte nicht vollständig aus dem Windows-Zertifikatsspeicher entfernt werden"
                    .to_string(),
            ));
        }

        Ok(())
    }
}

/// Side-effect-free in-memory certificate store backend for unit & integration tests.
/// NEVER touches real Windows Certificate Stores or Registry.
#[derive(Debug, Default)]
pub struct InMemoryCertStore {
    installed: RwLock<HashSet<(u8, String)>>,
}

impl InMemoryCertStore {
    pub fn new() -> Self {
        Self::default()
    }

    fn scope_key(scope: CaStoreScope) -> u8 {
        match scope {
            CaStoreScope::LocalMachineRoot => 1,
            CaStoreScope::CurrentUserRoot => 2,
        }
    }
}

impl CaStoreBackend for InMemoryCertStore {
    fn is_installed(&self, scope: CaStoreScope, sha256_hex: &str) -> Result<bool, ContractError> {
        Ok(self
            .installed
            .read()
            .unwrap()
            .contains(&(Self::scope_key(scope), sha256_hex.to_ascii_uppercase())))
    }

    fn install(
        &self,
        scope: CaStoreScope,
        _cert_der: &[u8],
        _cert_path: &Path,
        sha256_hex: &str,
    ) -> Result<(), ContractError> {
        self.installed
            .write()
            .unwrap()
            .insert((Self::scope_key(scope), sha256_hex.to_ascii_uppercase()));
        Ok(())
    }

    fn uninstall(
        &self,
        scope: CaStoreScope,
        sha256_hex: &str,
        _sha1_hex: &str,
    ) -> Result<(), ContractError> {
        self.installed
            .write()
            .unwrap()
            .remove(&(Self::scope_key(scope), sha256_hex.to_ascii_uppercase()));
        Ok(())
    }
}
