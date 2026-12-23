//! Verbindet die Browser-Erweiterung mit Nopane: meldet den Native-Messaging-Host im
//! Benutzerprofil an (HKCU, ohne Admin-Rechte) und öffnet Browser und Erweiterungsordner.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use contracts::default_app_data_dir;
use serde::Serialize;
use serde_json::{json, Value};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

pub const NATIVE_HOST_NAME: &str = "com.nopane.win";

/// Folgt fest aus dem öffentlichen Schlüssel (`key`) in `apps/chrome-extension/manifest.json`.
pub const CHROMIUM_EXTENSION_ID: &str = "fkhmbdcapnjahcnmigkbljfconapjbeb";
/// `browser_specific_settings.gecko.id` aus demselben Manifest.
pub const FIREFOX_EXTENSION_ID: &str = "erweiterung@nopane.local";

/// Von Mozilla signiertes Paket; liegt nur bei, wenn es beim Release-Build vorhanden war.
const FIREFOX_PACKAGE: &str = "nopane-firefox.xpi";

struct Browser {
    id: &'static str,
    name: &'static str,
    exe: &'static str,
    /// Ort der Exe unterhalb von `ProgramFiles`, `ProgramFiles(x86)` oder `LOCALAPPDATA`.
    folder: &'static str,
    /// Registry-Zweig, in dem der Browser nach Native-Messaging-Hosts sucht.
    vendor_key: &'static str,
    extensions_page: &'static str,
}

/// Opera und Vivaldi haben keinen eigenen Zweig, sie lesen den von Chrome.
const CHROME_KEY: &str = r"Software\Google\Chrome";

const BROWSERS: &[Browser] = &[
    Browser {
        id: "chrome",
        name: "Google Chrome",
        exe: "chrome.exe",
        folder: r"Google\Chrome\Application",
        vendor_key: CHROME_KEY,
        extensions_page: "chrome://extensions",
    },
    Browser {
        id: "edge",
        name: "Microsoft Edge",
        exe: "msedge.exe",
        folder: r"Microsoft\Edge\Application",
        vendor_key: r"Software\Microsoft\Edge",
        extensions_page: "edge://extensions",
    },
    Browser {
        id: "firefox",
        name: "Firefox",
        exe: "firefox.exe",
        folder: "Mozilla Firefox",
        vendor_key: r"Software\Mozilla",
        extensions_page: "about:debugging#/runtime/this-firefox",
    },
    Browser {
        id: "brave",
        name: "Brave",
        exe: "brave.exe",
        folder: r"BraveSoftware\Brave-Browser\Application",
        vendor_key: r"Software\BraveSoftware\Brave-Browser",
        extensions_page: "brave://extensions",
    },
    Browser {
        id: "opera",
        name: "Opera",
        exe: "opera.exe",
        folder: r"Programs\Opera",
        vendor_key: CHROME_KEY,
        extensions_page: "opera://extensions",
    },
    Browser {
        id: "opera-gx",
        name: "Opera GX",
        exe: "opera.exe",
        folder: r"Programs\Opera GX",
        vendor_key: CHROME_KEY,
        extensions_page: "opera://extensions",
    },
    Browser {
        id: "vivaldi",
        name: "Vivaldi",
        exe: "vivaldi.exe",
        folder: r"Vivaldi\Application",
        vendor_key: CHROME_KEY,
        extensions_page: "vivaldi://extensions",
    },
];

impl Browser {
    fn is_firefox(&self) -> bool {
        self.id == "firefox"
    }

    fn host_key(&self) -> String {
        format!(r"{}\NativeMessagingHosts\{NATIVE_HOST_NAME}", self.vendor_key)
    }

    fn find_exe(&self) -> Option<PathBuf> {
        let standard = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
            .iter()
            .filter_map(std::env::var_os)
            .map(|base| PathBuf::from(base).join(self.folder).join(self.exe))
            .find(|path| path.is_file());
        // Opera und Opera GX teilen sich den Dateinamen, „App Paths“ wäre dort nicht eindeutig.
        if standard.is_some() || self.exe == "opera.exe" {
            return standard;
        }
        let subkey = format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{}", self.exe);
        [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
            .into_iter()
            .filter_map(|root| RegKey::predef(root).open_subkey(&subkey).ok())
            .filter_map(|key| key.get_value::<String, _>("").ok())
            .map(|value| PathBuf::from(value.trim().trim_matches('"')))
            .find(|path| path.is_file())
    }

    /// Ist der Host für diesen Browser angemeldet und das Manifest noch da?
    fn is_connected(&self) -> bool {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(self.host_key())
            .and_then(|key| key.get_value::<String, _>(""))
            .is_ok_and(|path| Path::new(path.trim()).is_file())
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct BrowserStatus {
    pub id: &'static str,
    pub name: &'static str,
    pub connected: bool,
    pub extensions_page: &'static str,
    /// Die Erweiterung kommt als signiertes Paket: ein Klick auf „Hinzufügen“ genügt.
    pub one_click: bool,
}

/// Alle auf diesem PC gefundenen Browser.
pub fn installed_browsers() -> Vec<BrowserStatus> {
    let firefox_package = find_beside_app(&[FIREFOX_PACKAGE]).is_some();
    BROWSERS
        .iter()
        .filter(|browser| browser.find_exe().is_some())
        .map(|browser| BrowserStatus {
            id: browser.id,
            name: browser.name,
            connected: browser.is_connected(),
            extensions_page: browser.extensions_page,
            one_click: browser.is_firefox() && firefox_package,
        })
        .collect()
}

/// Sucht neben der Exe (installiert) und in den Ordnern darüber (Entwicklung).
fn find_beside_app(relative: &[&str]) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    find_in_ancestors(exe.parent()?, relative)
}

fn find_in_ancestors(start: &Path, relative: &[&str]) -> Option<PathBuf> {
    start
        .ancestors()
        .take(7)
        .flat_map(|dir| relative.iter().map(move |path| dir.join(path)))
        .find(|path| path.exists())
}

fn find_extension_dir() -> Option<PathBuf> {
    find_beside_app(&[
        r"chrome-extension\manifest.json",
        r"apps\chrome-extension\manifest.json",
    ])
    .and_then(|manifest| manifest.parent().map(Path::to_path_buf))
}

fn find_native_host() -> Option<PathBuf> {
    find_beside_app(&[
        "nopane-native-host.exe",
        r"native-messaging\nopane-native-host.exe",
        r"apps\native-messaging-host\target\release\nopane-native-host.exe",
        r"apps\native-messaging-host\target\debug\nopane-native-host.exe",
    ])
}

/// Chromium und Firefox erwarten dasselbe Format, nennen die erlaubte Erweiterung aber anders.
fn native_manifest(host_exe: &Path, firefox: bool) -> Value {
    let mut manifest = json!({
        "name": NATIVE_HOST_NAME,
        "description": "Nopane",
        "path": host_exe,
        "type": "stdio",
    });
    if firefox {
        manifest["allowed_extensions"] = json!([FIREFOX_EXTENSION_ID]);
    } else {
        manifest["allowed_origins"] = json!([format!("chrome-extension://{CHROMIUM_EXTENSION_ID}/")]);
    }
    manifest
}

fn connect(browser: &Browser) -> Result<(), String> {
    let host_exe = find_native_host()
        .ok_or("nopane-native-host.exe fehlt. Bitte Nopane neu installieren.")?;
    let dir = default_app_data_dir().join("native-messaging");
    let suffix = if browser.is_firefox() { ".firefox" } else { "" };
    let path = dir.join(format!("{NATIVE_HOST_NAME}{suffix}.json"));
    let manifest = native_manifest(&host_exe, browser.is_firefox());

    std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(&path, format!("{manifest:#}\n")))
        .map_err(|e| format!("{} konnte nicht geschrieben werden: {e}", path.display()))?;
    RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(browser.host_key())
        .and_then(|(key, _)| key.set_value("", &path.as_os_str()))
        .map_err(|e| format!("Anmeldung bei {} fehlgeschlagen: {e}", browser.name))
}

/// Erneuert Anmeldungen, deren Verbindungsprogramm nicht mehr da ist, etwa weil die App in
/// einem anderen Ordner liegt.
pub fn repair_connections() {
    for browser in BROWSERS.iter() {
        let manifest: Result<String, _> = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(browser.host_key())
            .and_then(|key| key.get_value(""));
        if manifest.is_ok_and(|path| host_is_missing(Path::new(&path))) {
            if let Err(err) = connect(browser) {
                tracing::warn!(error = %err, browser = browser.name, "Browser-Anmeldung nicht erneuert");
            }
        }
    }
}

fn host_is_missing(manifest: &Path) -> bool {
    std::fs::read(manifest)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|manifest| manifest["path"].as_str().map(|path| !Path::new(path).exists()))
        .unwrap_or(false)
}

/// Firefox kennt `background.service_worker` nicht und braucht `scripts`, Chromium zeigt bei
/// `scripts` eine Warnung. Deshalb bekommt Firefox eine eigene Kopie mit angepasstem Manifest.
fn write_firefox_extension(source: &Path, target: &Path) -> std::io::Result<()> {
    copy_dir(source, target)?;
    let mut manifest: Value =
        serde_json::from_slice(&std::fs::read(source.join("manifest.json"))?)?;
    let script = manifest["background"]["service_worker"].take();
    manifest["background"] = json!({ "scripts": [script] });
    std::fs::write(target.join("manifest.json"), format!("{manifest:#}\n"))
}

fn copy_dir(source: &Path, target: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(target)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let to = target.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &to)?;
        } else {
            std::fs::copy(entry.path(), to)?;
        }
    }
    Ok(())
}

/// Meldet den Host bei einem Browser an und öffnet alles, was für die Installation nötig ist.
pub fn install_extension(browser_id: &str) -> Result<(), String> {
    let browser = BROWSERS
        .iter()
        .find(|browser| browser.id == browser_id)
        .ok_or_else(|| format!("Unbekannter Browser: {browser_id}"))?;
    let exe = browser
        .find_exe()
        .ok_or_else(|| format!("{} wurde nicht gefunden.", browser.name))?;
    connect(browser)?;

    let package = browser
        .is_firefox()
        .then(|| find_beside_app(&[FIREFOX_PACKAGE]))
        .flatten();
    let mut command = Command::new(exe);
    if let Some(package) = package {
        command.arg(package);
    } else {
        let dir = find_extension_dir()
            .ok_or("Der Ordner mit der Erweiterung fehlt. Bitte Nopane neu installieren.")?;
        let dir = if browser.is_firefox() {
            let copy = default_app_data_dir().join("firefox-extension");
            write_firefox_extension(&dir, &copy)
                .map_err(|e| format!("{} konnte nicht geschrieben werden: {e}", copy.display()))?;
            copy
        } else {
            dir
        };
        // `/select` zeigt den Ordner selbst an, damit man ihn in den Browser ziehen kann.
        Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", dir.display()))
            .spawn()
            .map_err(|e| format!("Der Ordner konnte nicht geöffnet werden: {e}"))?;
        // Manche Browser öffnen interne Seiten nicht per Befehlszeile und zeigen stattdessen
        // einen leeren Tab. Deshalb nennt die Oberfläche die Adresse zusätzlich zum Kopieren.
        command.arg(browser.extensions_page);
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("{} konnte nicht gestartet werden: {e}", browser.name))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: &str = r"C:\Nopane\nopane-native-host.exe";

    #[test]
    fn manifests_allow_exactly_our_extension() {
        let chromium = native_manifest(Path::new(HOST), false);
        assert_eq!(chromium["name"], NATIVE_HOST_NAME);
        assert_eq!(chromium["path"], HOST);
        assert_eq!(
            chromium["allowed_origins"],
            json!(["chrome-extension://fkhmbdcapnjahcnmigkbljfconapjbeb/"])
        );
        assert!(chromium.get("allowed_extensions").is_none());

        let firefox = native_manifest(Path::new(HOST), true);
        assert_eq!(firefox["allowed_extensions"], json!([FIREFOX_EXTENSION_ID]));
        assert!(firefox.get("allowed_origins").is_none());
    }

    #[test]
    fn firefox_id_matches_the_extension() {
        let manifest: Value =
            serde_json::from_str(include_str!("../../../chrome-extension/manifest.json")).unwrap();
        assert_eq!(
            manifest["browser_specific_settings"]["gecko"]["id"],
            FIREFOX_EXTENSION_ID
        );
    }

    #[test]
    fn firefox_gets_its_own_copy_of_the_extension() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../chrome-extension");
        let target = std::env::temp_dir().join(format!("nopane-firefox-{}", std::process::id()));
        // Zweimal, weil „Einrichten“ mehrfach geklickt werden kann.
        for _ in 0..2 {
            write_firefox_extension(&source, &target).unwrap();
        }
        let read = |dir: &Path| -> Value {
            serde_json::from_slice(&std::fs::read(dir.join("manifest.json")).unwrap()).unwrap()
        };
        assert_eq!(read(&source)["background"], json!({ "service_worker": "background.js" }));
        assert_eq!(read(&target)["background"], json!({ "scripts": ["background.js"] }));
        assert!(target.join("background.js").is_file());
        assert!(target.join("_locales/de/messages.json").is_file());
        std::fs::remove_dir_all(&target).unwrap();
    }

    #[test]
    fn finds_files_beside_the_app_and_above() {
        let root = std::env::temp_dir().join(format!("nopane-find-{}", std::process::id()));
        let deep = root.join("a").join("b");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(root.join("x.exe"), "").unwrap();
        assert_eq!(find_in_ancestors(&deep, &["x.exe"]), Some(root.join("x.exe")));
        assert_eq!(find_in_ancestors(&deep, &["fehlt.exe"]), None);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn detects_manifests_that_point_to_a_moved_host() {
        let dir = std::env::temp_dir().join(format!("nopane-host-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let manifest = dir.join("manifest.json");
        let host = dir.join("host.exe");
        std::fs::write(&manifest, native_manifest(&host, false).to_string()).unwrap();
        assert!(host_is_missing(&manifest));
        std::fs::write(&host, "").unwrap();
        assert!(!host_is_missing(&manifest));
        assert!(!host_is_missing(&dir.join("fehlt.json")));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
