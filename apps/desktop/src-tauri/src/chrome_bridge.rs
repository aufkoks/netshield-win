use std::path::{Path, PathBuf};
use std::process::Command;

use contracts::default_app_data_dir;
use serde::{Deserialize, Serialize};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

pub const NATIVE_HOST_NAME: &str = "com.netshield.win";

/// Deterministische Chrome/Edge/Brave Extension-ID aus dem RSA-2048 Public Key
/// in `apps/chrome-extension/manifest.json` (Option 1).
pub const DEFAULT_CHROME_EXTENSION_ID: &str = "fkhmbdcapnjahcnmigkbljfconapjbeb";

const BROWSER_REG_PATHS: &[(&str, &str)] = &[
    (
        "Google Chrome",
        r"Software\Google\Chrome\NativeMessagingHosts\com.netshield.win",
    ),
    (
        "Microsoft Edge",
        r"Software\Microsoft\Edge\NativeMessagingHosts\com.netshield.win",
    ),
    (
        "Brave",
        r"Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\com.netshield.win",
    ),
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChromeIntegrationStatus {
    pub registered: bool,
    pub registered_browsers: Vec<String>,
    pub manifest_path: Option<String>,
    pub host_binary_path: Option<String>,
    pub helper_script_path: Option<String>,
    pub extension_dir_path: Option<String>,
    pub extension_id: Option<String>,
    pub default_extension_id: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChromeInstallLaunchResult {
    pub extension_id: String,
    pub extension_dir_path: Option<String>,
    pub explorer_opened: bool,
    pub chrome_opened: bool,
    pub status: ChromeIntegrationStatus,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NativeMessagingManifest {
    pub name: String,
    pub description: String,
    pub path: String,
    #[serde(rename = "type")]
    pub host_type: String,
    pub allowed_origins: Vec<String>,
}

/// Validiert eine 32-stellige Chrome/Chromium Extension-ID (`a`-`p`).
pub fn validate_extension_id(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.len() != 32 || !trimmed.bytes().all(|b| (b'a'..=b'p').contains(&b)) {
        return Err(
            "Ungültige Chrome Extension-ID: Bitte genau 32 Kleinbuchstaben (a-p) aus chrome://extensions angeben."
                .to_string(),
        );
    }
    Ok(trimmed)
}

/// Löst eine optionale Extension-ID auf: leer/`None` nutzt `DEFAULT_CHROME_EXTENSION_ID`,
/// eine angegebene ID wird strikt validiert (z. B. für spätere Web-Store-IDs).
pub fn resolve_extension_id(extension_id: Option<&str>) -> Result<String, String> {
    match extension_id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(custom) => validate_extension_id(custom),
        None => Ok(DEFAULT_CHROME_EXTENSION_ID.to_string()),
    }
}

pub fn build_native_manifest(host_exe_path: &Path, extension_id: &str) -> NativeMessagingManifest {
    NativeMessagingManifest {
        name: NATIVE_HOST_NAME.to_string(),
        description: "NetShieldWin Native Messaging Host (lokale Named-Pipe-Steuerung)".to_string(),
        path: host_exe_path.to_string_lossy().into_owned(),
        host_type: "stdio".to_string(),
        allowed_origins: vec![format!("chrome-extension://{extension_id}/")],
    }
}

/// Prüft eine Kandidatenliste und liefert den ersten Ordner, der eine gültige `manifest.json` enthält.
pub fn find_chrome_extension_dir_in(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates
        .iter()
        .find(|dir| dir.join("manifest.json").is_file())
        .cloned()
}

/// Sucht den lokalen `chrome-extension`-Ordner neben der Exe, im Elternverzeichnis
/// sowie im Dev-Workspace (`apps/chrome-extension/`).
pub fn find_chrome_extension_dir() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("chrome-extension"));
            if let Some(parent) = dir.parent() {
                candidates.push(parent.join("chrome-extension"));
            }
            for ancestor in dir.ancestors().take(6) {
                candidates.push(ancestor.join("apps").join("chrome-extension"));
                candidates.push(ancestor.join("chrome-extension"));
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        for ancestor in cwd.ancestors().take(4) {
            candidates.push(ancestor.join("apps").join("chrome-extension"));
            candidates.push(ancestor.join("chrome-extension"));
        }
    }
    find_chrome_extension_dir_in(&candidates)
}

/// Sucht `chrome.exe` in Standard-Windows-Pfaden und den App-Paths-Registry-Einträgen (rein lesend).
pub fn find_chrome_executable() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    for env_key in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Ok(base) = std::env::var(env_key) {
            candidates.push(
                PathBuf::from(base)
                    .join("Google")
                    .join("Chrome")
                    .join("Application")
                    .join("chrome.exe"),
            );
        }
    }

    if let Some(found) = candidates.into_iter().find(|p| p.is_file()) {
        return Some(found);
    }

    let app_path_subkey = r"Software\Microsoft\Windows\CurrentVersion\App Paths\chrome.exe";
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let hive = RegKey::predef(root);
        if let Ok(key) = hive.open_subkey(app_path_subkey) {
            if let Ok(val) = key.get_value::<String, _>("") {
                let candidate = PathBuf::from(val.trim().trim_matches('"'));
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }

    None
}

fn find_helper_script() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("register-native-host.ps1"));
            candidates.push(dir.join("native-messaging-host").join("register-native-host.ps1"));
            // Dev-Layout: apps/desktop/src-tauri/target/{debug,release}/netshield-desktop.exe
            for ancestor in dir.ancestors().take(6) {
                candidates.push(
                    ancestor
                        .join("apps")
                        .join("native-messaging-host")
                        .join("register-native-host.ps1"),
                );
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        for ancestor in cwd.ancestors().take(4) {
            candidates.push(
                ancestor
                    .join("apps")
                    .join("native-messaging-host")
                    .join("register-native-host.ps1"),
            );
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

fn find_native_host_binary() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("netshield-native-host.exe"));
            candidates.push(dir.join("native-messaging-host").join("netshield-native-host.exe"));
            for ancestor in dir.ancestors().take(6) {
                let base = ancestor.join("apps").join("native-messaging-host");
                candidates.push(base.join("target").join("release").join("netshield-native-host.exe"));
                candidates.push(base.join("target").join("debug").join("netshield-native-host.exe"));
                candidates.push(base.join("netshield-native-host.exe"));
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        for ancestor in cwd.ancestors().take(4) {
            let base = ancestor.join("apps").join("native-messaging-host");
            candidates.push(base.join("target").join("release").join("netshield-native-host.exe"));
            candidates.push(base.join("target").join("debug").join("netshield-native-host.exe"));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

fn extract_extension_id_from_manifest(manifest_path: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(manifest_path).ok()?;
    let parsed: NativeMessagingManifest = serde_json::from_str(&raw).ok()?;
    let origin = parsed.allowed_origins.first()?;
    let stripped = origin.strip_prefix("chrome-extension://")?;
    Some(stripped.trim_end_matches('/').to_string())
}

/// Liest den aktuellen HKCU-Registrierungsstatus (rein lesend).
pub fn get_chrome_integration_status() -> ChromeIntegrationStatus {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let mut registered_browsers = Vec::new();
    let mut manifest_path: Option<PathBuf> = None;

    for (browser_name, subkey) in BROWSER_REG_PATHS {
        if let Ok(key) = hkcu.open_subkey(subkey) {
            if let Ok(val) = key.get_value::<String, _>("") {
                let trimmed = val.trim();
                if !trimmed.is_empty() {
                    registered_browsers.push((*browser_name).to_string());
                    if manifest_path.is_none() {
                        manifest_path = Some(PathBuf::from(trimmed));
                    }
                }
            }
        }
    }

    let helper_script = find_helper_script();
    let host_binary = find_native_host_binary();
    let extension_dir = find_chrome_extension_dir();
    let extension_id = manifest_path
        .as_deref()
        .and_then(extract_extension_id_from_manifest);
    let registered = !registered_browsers.is_empty()
        && manifest_path.as_ref().map(|p| p.is_file()).unwrap_or(false);

    let message = if registered {
        "Native Messaging Host ist im HKCU-Benutzerprofil registriert.".to_string()
    } else if host_binary.is_none() {
        "Noch nicht registriert (netshield-native-host.exe wurde lokal noch nicht gefunden)."
            .to_string()
    } else {
        "Bereit zur 1-Klick-Installation (HKCU, ohne Admin-Rechte).".to_string()
    };

    ChromeIntegrationStatus {
        registered,
        registered_browsers,
        manifest_path: manifest_path.map(|p| p.to_string_lossy().into_owned()),
        host_binary_path: host_binary.map(|p| p.to_string_lossy().into_owned()),
        helper_script_path: helper_script.map(|p| p.to_string_lossy().into_owned()),
        extension_dir_path: extension_dir.map(|p| p.to_string_lossy().into_owned()),
        extension_id,
        default_extension_id: DEFAULT_CHROME_EXTENSION_ID.to_string(),
        message,
    }
}

/// Registriert die Chrome/Edge/Brave-Extension im HKCU-Benutzerprofil.
/// Bevorzugt `apps/native-messaging-host/register-native-host.ps1` falls vorhanden
/// und schreibt andernfalls das UTF-8-Manifest + HKCU-Einträge direkt nativ.
pub fn register_chrome_extension(
    extension_id: Option<&str>,
) -> Result<ChromeIntegrationStatus, String> {
    let ext_id = resolve_extension_id(extension_id)?;

    if let (Some(script), Some(host_exe)) = (find_helper_script(), find_native_host_binary()) {
        let output = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(&script)
            .args(["-ExtensionId", &ext_id, "-HostExePath"])
            .arg(&host_exe)
            .output();

        if let Ok(out) = output {
            if out.status.success() {
                let mut status = get_chrome_integration_status();
                status.message =
                    "Native Messaging Host erfolgreich per register-native-host.ps1 registriert."
                        .to_string();
                return Ok(status);
            }
        }
    }

    // Fallback / Standalone-Installation: Manifest direkt (UTF-8 ohne BOM) + HKCU schreiben.
    let host_exe = find_native_host_binary().unwrap_or_else(|| {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("netshield-native-host.exe")))
            .unwrap_or_else(|| PathBuf::from("netshield-native-host.exe"))
    });

    let manifest_dir = default_app_data_dir().join("native-messaging");
    std::fs::create_dir_all(&manifest_dir)
        .map_err(|e| format!("Manifest-Ordner konnte nicht erstellt werden: {e}"))?;

    let manifest_path = manifest_dir.join(format!("{NATIVE_HOST_NAME}.json"));
    let manifest = build_native_manifest(&host_exe, &ext_id);
    let json = serde_json::to_string_pretty(&manifest)
        .map_err(|e| format!("Manifest-JSON-Fehler: {e}"))?;
    std::fs::write(&manifest_path, format!("{json}\n"))
        .map_err(|e| format!("Manifest konnte nicht geschrieben werden: {e}"))?;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let manifest_str = manifest_path.to_string_lossy().into_owned();
    for (_, subkey) in BROWSER_REG_PATHS {
        let (key, _) = hkcu
            .create_subkey(subkey)
            .map_err(|e| format!("HKCU-Schlüssel {subkey} konnte nicht erstellt werden: {e}"))?;
        key.set_value("", &manifest_str)
            .map_err(|e| format!("HKCU-Wert für {subkey} konnte nicht geschrieben werden: {e}"))?;
    }

    let mut status = get_chrome_integration_status();
    status.message =
        "Native Messaging Host direkt im HKCU-Benutzerprofil registriert (Chrome, Edge, Brave)."
            .to_string();
    Ok(status)
}

/// 1-Klick-Installations-Flow (Option 1):
/// 1. Registriert den Native Messaging Host im HKCU-Benutzerprofil (mit fester Default-ID oder Override).
/// 2. Öffnet den lokalen `chrome-extension`-Ordner im Windows Explorer.
/// 3. Öffnet Google Chrome direkt auf `chrome://extensions` (falls gefunden; sonst kein Fehler).
pub fn install_chrome_extension(
    extension_id: Option<&str>,
) -> Result<ChromeInstallLaunchResult, String> {
    let ext_id = resolve_extension_id(extension_id)?;
    let status = register_chrome_extension(Some(&ext_id))?;

    let extension_dir = find_chrome_extension_dir();
    let explorer_opened = match &extension_dir {
        Some(dir) => Command::new("explorer.exe").arg(dir).spawn().is_ok(),
        None => false,
    };

    let chrome_opened = match find_chrome_executable() {
        Some(chrome_exe) => Command::new(chrome_exe)
            .arg("chrome://extensions")
            .spawn()
            .is_ok(),
        None => false,
    };

    let message = match (explorer_opened, chrome_opened) {
        (true, true) => {
            "HKCU-Host registriert, Extension-Ordner im Explorer und chrome://extensions in Chrome geöffnet."
                .to_string()
        }
        (true, false) => {
            "HKCU-Host registriert und Extension-Ordner geöffnet. Bitte chrome://extensions manuell in deinem Browser öffnen."
                .to_string()
        }
        (false, true) => {
            "HKCU-Host registriert und chrome://extensions geöffnet (Extension-Ordner wurde lokal nicht gefunden)."
                .to_string()
        }
        (false, false) => {
            "HKCU-Host registriert. Bitte Extension-Ordner per Drag & Drop auf chrome://extensions ziehen."
                .to_string()
        }
    };

    Ok(ChromeInstallLaunchResult {
        extension_id: ext_id,
        extension_dir_path: extension_dir.map(|p| p.to_string_lossy().into_owned()),
        explorer_opened,
        chrome_opened,
        status,
        message,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn default_extension_id_is_valid_and_used_when_omitted() {
        assert_eq!(DEFAULT_CHROME_EXTENSION_ID, "fkhmbdcapnjahcnmigkbljfconapjbeb");
        assert_eq!(
            resolve_extension_id(None).unwrap(),
            DEFAULT_CHROME_EXTENSION_ID
        );
        assert_eq!(
            resolve_extension_id(Some("   ")).unwrap(),
            DEFAULT_CHROME_EXTENSION_ID
        );
    }

    #[test]
    fn validates_chrome_extension_ids_strictly_and_supports_override() {
        let custom = "abcdefghijklmnopabcdefghijklmnop";
        assert_eq!(validate_extension_id(custom).unwrap(), custom);
        assert_eq!(resolve_extension_id(Some(custom)).unwrap(), custom);
        assert_eq!(
            resolve_extension_id(Some("  ABCDEFGHIJKLMNOPABCDEFGHIJKLMNOP  ")).unwrap(),
            custom
        );
        assert!(validate_extension_id("short").is_err());
        assert!(validate_extension_id("zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz").is_err());
        assert!(resolve_extension_id(Some("invalid-id")).is_err());
    }

    #[test]
    fn finds_chrome_extension_dir_containing_manifest_json() {
        let temp_root =
            std::env::temp_dir().join(format!("netshield-ext-locator-{}", Uuid::new_v4()));
        let empty_dir = temp_root.join("empty");
        let valid_dir = temp_root.join("chrome-extension");
        std::fs::create_dir_all(&empty_dir).unwrap();
        std::fs::create_dir_all(&valid_dir).unwrap();
        std::fs::write(valid_dir.join("manifest.json"), r#"{"manifest_version":3}"#).unwrap();

        let found = find_chrome_extension_dir_in(&[empty_dir.clone(), valid_dir.clone()]);
        assert_eq!(found.as_deref(), Some(valid_dir.as_path()));

        let not_found = find_chrome_extension_dir_in(&[empty_dir]);
        assert!(not_found.is_none());

        let _ = std::fs::remove_dir_all(&temp_root);
    }

    #[test]
    fn builds_valid_chrome_native_messaging_manifest() {
        let manifest = build_native_manifest(
            Path::new(r"C:\NetShieldWin\netshield-native-host.exe"),
            DEFAULT_CHROME_EXTENSION_ID,
        );
        assert_eq!(manifest.name, "com.netshield.win");
        assert_eq!(manifest.host_type, "stdio");
        assert_eq!(
            manifest.allowed_origins,
            vec!["chrome-extension://fkhmbdcapnjahcnmigkbljfconapjbeb/"]
        );
        let json = serde_json::to_string(&manifest).unwrap();
        assert!(json.contains("\"type\":\"stdio\""));
    }
}
