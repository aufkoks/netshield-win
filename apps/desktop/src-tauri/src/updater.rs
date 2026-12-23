use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use contracts::default_app_data_dir;
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const CURRENT_APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const UPDATER_CONFIG_FILE: &str = "updater.json";
pub const DEFAULT_GITHUB_RELEASE_URL: &str =
    "https://api.github.com/repos/aufkoks/netshield-win/releases/latest";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateSourceKind {
    #[default]
    GithubRelease,
    LocalDir,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdaterConfig {
    pub source_kind: UpdateSourceKind,
    /// GitHub Releases API URL (z. B. `https://api.github.com/repos/<owner>/<repo>/releases/latest`)
    /// oder eigene JSON-Manifest-URL.
    pub remote_url: String,
    /// Lokaler oder Netzwerk-Release-Ordner (z. B. `C:\...\dist\installers`).
    pub local_dir: String,
}

impl Default for UpdaterConfig {
    fn default() -> Self {
        Self {
            source_kind: UpdateSourceKind::GithubRelease,
            remote_url: DEFAULT_GITHUB_RELEASE_URL.to_string(),
            local_dir: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub source_configured: bool,
    pub source_kind: UpdateSourceKind,
    pub asset_name: Option<String>,
    pub asset_url_or_path: Option<String>,
    pub is_local_file: bool,
    pub expected_sha256: Option<String>,
    pub release_notes: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateInstallResult {
    pub installed_version: String,
    pub installer_path: String,
    pub sha256_verified: bool,
    pub message: String,
}

fn config_path() -> PathBuf {
    default_app_data_dir().join(UPDATER_CONFIG_FILE)
}

pub fn load_updater_config_from(path: &Path) -> UpdaterConfig {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return UpdaterConfig::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_updater_config_to(path: &Path, cfg: &UpdaterConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Updater-Konfigurationsordner nicht erstellbar: {e}"))?;
    }
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Updater-Konfiguration nicht serialisierbar: {e}"))?;
    std::fs::write(path, format!("{json}\n"))
        .map_err(|e| format!("Updater-Konfiguration nicht speicherbar: {e}"))
}

pub fn get_updater_config() -> UpdaterConfig {
    load_updater_config_from(&config_path())
}

pub fn set_updater_config(cfg: UpdaterConfig) -> Result<UpdaterConfig, String> {
    let cleaned = UpdaterConfig {
        source_kind: cfg.source_kind,
        remote_url: cfg.remote_url.trim().to_string(),
        local_dir: cfg.local_dir.trim().to_string(),
    };
    save_updater_config_to(&config_path(), &cleaned)?;
    Ok(cleaned)
}

/// Parst einen Versions-String (optional mit führendem `v`/`V`) strikt als SemVer.
pub fn parse_semver(raw: &str) -> Option<Version> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    Version::parse(trimmed).ok()
}

/// Extrahiert SemVer aus Installer-Dateinamen wie `Nopane_0.2.0_x64-setup.exe`.
pub fn parse_version_from_installer_name(file_name: &str) -> Option<Version> {
    if !is_allowed_installer_name(file_name) {
        return None;
    }
    let rest = file_name.strip_prefix("Nopane_")?;
    let ver_part = rest.split('_').next()?;
    parse_semver(ver_part)
}

/// Sicherheitsprüfung: erlaubt ausschließlich `.exe` oder `.msi` mit Präfix `Nopane`.
pub fn is_allowed_installer_name(file_name: &str) -> bool {
    let valid_prefix = file_name.starts_with("Nopane");
    let lower = file_name.to_ascii_lowercase();
    let valid_ext = lower.ends_with(".exe") || lower.ends_with(".msi");
    let no_traversal = !file_name.contains('/') && !file_name.contains('\\') && !file_name.contains("..");
    valid_prefix && valid_ext && no_traversal
}

/// Sicherheitsprüfung für Remote-Feed- und Download-URLs:
/// erlaubt ausschließlich `https://` oder Loopback (`http://127.0.0.1`, `http://localhost`) für Tests.
pub fn is_allowed_remote_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.starts_with("https://") {
        return true;
    }
    if let Some(rest) = trimmed.strip_prefix("http://") {
        let authority = rest.split('/').next().unwrap_or_default();
        let host = authority.split(':').next().unwrap_or_default();
        return host == "127.0.0.1" || host.eq_ignore_ascii_case("localhost");
    }
    false
}

/// Parst eine `SHA256SUMS.txt` (Format: `<64-hex> [*]<pfad/dateiname>`) und liefert die Prüfsumme
/// für das angegebene Asset-Dateinamen-Ende (case-insensitive).
pub fn find_sha256_in_sums(sums_text: &str, target_file_name: &str) -> Option<String> {
    let target_lower = target_file_name.to_ascii_lowercase();
    for line in sums_text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let raw_path = parts.next()?;
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let normalized = raw_path.trim_start_matches('*').replace('\\', "/");
        let base = normalized.rsplit('/').next().unwrap_or(&normalized);
        if base.to_ascii_lowercase() == target_lower {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Berechnet die SHA-256-Prüfsumme (lowercase hex) einer Datei.
pub fn compute_file_sha256(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path)
        .map_err(|e| format!("Datei '{}' konnte nicht gelesen werden: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    Ok(hex::encode(hasher.finalize()))
}

/// Vergleicht berechnete Prüfsumme mit erwarteter (bei Mismatch harter Fehler).
pub fn verify_file_sha256(path: &Path, expected_sha256: &str) -> Result<(), String> {
    let expected = expected_sha256.trim().to_ascii_lowercase();
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Ungültige erwartete SHA-256-Prüfsumme.".to_string());
    }
    let actual = compute_file_sha256(path)?;
    if actual != expected {
        return Err(format!(
            "SHA-256-Prüfsumme stimmt nicht überein! Erwartet: {expected}, erhalten: {actual}. Installation wurde aus Sicherheitsgründen abgebrochen."
        ));
    }
    Ok(())
}

/// Durchsucht einen lokalen/Netzwerk-Release-Ordner nach dem neuesten `Nopane_<ver>_x64-setup.exe`
/// (bzw. `.msi`) und liest optional `SHA256SUMS.txt` aus dem Ordner oder Elternordner.
pub fn check_local_dir_update(
    dir: &Path,
    current_version_str: &str,
) -> Result<UpdateCheckResult, String> {
    let current = parse_semver(current_version_str)
        .ok_or_else(|| format!("Ungültige aktuelle Version: {current_version_str}"))?;

    if !dir.is_dir() {
        return Err(format!(
            "Update-Ordner nicht gefunden: {}",
            dir.display()
        ));
    }

    let mut best: Option<(Version, PathBuf, String)> = None;
    let entries = std::fs::read_dir(dir)
        .map_err(|e| format!("Update-Ordner '{}' nicht lesbar: {e}", dir.display()))?;

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some(ver) = parse_version_from_installer_name(name) else {
            continue;
        };
        let is_setup_exe = name.to_ascii_lowercase().ends_with("-setup.exe");
        let replace = match &best {
            None => true,
            Some((best_ver, _, best_name)) => {
                ver > *best_ver
                    || (ver == *best_ver
                        && is_setup_exe
                        && !best_name.to_ascii_lowercase().ends_with("-setup.exe"))
            }
        };
        if replace {
            let name_owned = name.to_string();
            best = Some((ver, path, name_owned));
        }
    }

    let Some((latest_ver, asset_path, asset_name)) = best else {
        return Ok(UpdateCheckResult {
            current_version: current.to_string(),
            latest_version: None,
            update_available: false,
            source_configured: true,
            source_kind: UpdateSourceKind::LocalDir,
            asset_name: None,
            asset_url_or_path: None,
            is_local_file: true,
            expected_sha256: None,
            release_notes: None,
            message: format!(
                "Kein Nopane-Installer in '{}' gefunden.",
                dir.display()
            ),
        });
    };

    // Suche SHA256SUMS.txt im selben Ordner oder im Elternordner (z. B. dist/installers -> dist/SHA256SUMS.txt).
    let mut expected_sha256 = None;
    for candidate in [
        Some(dir.join("SHA256SUMS.txt")),
        dir.parent().map(|p| p.join("SHA256SUMS.txt")),
    ]
    .into_iter()
    .flatten()
    {
        if let Ok(sums_raw) = std::fs::read_to_string(&candidate) {
            if let Some(found) = find_sha256_in_sums(&sums_raw, &asset_name) {
                expected_sha256 = Some(found);
                break;
            }
        }
    }

    let update_available = latest_ver > current;
    let message = if update_available {
        format!(
            "Update v{latest_ver} im lokalen Ordner gefunden ({asset_name})."
        )
    } else {
        format!("Aktuell — installierte Version v{current} ist auf dem neuesten Stand.")
    };

    Ok(UpdateCheckResult {
        current_version: current.to_string(),
        latest_version: Some(latest_ver.to_string()),
        update_available,
        source_configured: true,
        source_kind: UpdateSourceKind::LocalDir,
        asset_name: Some(asset_name),
        asset_url_or_path: Some(asset_path.to_string_lossy().into_owned()),
        is_local_file: true,
        expected_sha256,
        release_notes: None,
        message,
    })
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct GithubReleasePayload {
    tag_name: Option<String>,
    version: Option<String>,
    body: Option<String>,
    notes: Option<String>,
    sha256: Option<String>,
    url: Option<String>,
    asset_name: Option<String>,
    assets: Option<Vec<GithubAsset>>,
}

fn build_http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(30))
        .user_agent(format!("Nopane/{CURRENT_APP_VERSION}"))
        .build()
        .map_err(|e| format!("HTTP-Client konnte nicht erstellt werden: {e}"))
}

/// Prüft eine GitHub-Releases-API-URL oder ein eigenes JSON-Manifest auf neuere Versionen.
pub async fn check_remote_update(
    url: &str,
    current_version_str: &str,
) -> Result<UpdateCheckResult, String> {
    let current = parse_semver(current_version_str)
        .ok_or_else(|| format!("Ungültige aktuelle Version: {current_version_str}"))?;
    let trimmed_url = url.trim();
    if !is_allowed_remote_url(trimmed_url) {
        return Err(
            "Update-URL muss mit https:// beginnen (http:// ist nur für 127.0.0.1/localhost zulässig)."
                .to_string(),
        );
    }

    let client = build_http_client()?;
    let resp = client
        .get(trimmed_url)
        .header("Accept", "application/vnd.github+json, application/json")
        .send()
        .await
        .map_err(|e| format!("Update-Server nicht erreichbar: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Update-Server meldete HTTP {}", resp.status()));
    }

    let text = resp
        .text()
        .await
        .map_err(|e| format!("Antwort konnte nicht gelesen werden: {e}"))?;
    let payload: GithubReleasePayload = serde_json::from_str(&text)
        .map_err(|e| format!("Ungültiges Release-/Manifest-JSON: {e}"))?;

    let raw_ver = payload
        .tag_name
        .as_deref()
        .or(payload.version.as_deref())
        .ok_or_else(|| "Release-JSON enthält weder 'tag_name' noch 'version'.".to_string())?;
    let latest_ver = parse_semver(raw_ver)
        .ok_or_else(|| format!("Ungültige Release-Version '{raw_ver}'"))?;

    let mut chosen_name: Option<String> = None;
    let mut chosen_url: Option<String> = None;
    let mut sums_url: Option<String> = None;

    if let Some(assets) = payload.assets {
        for asset in assets {
            if asset.name.eq_ignore_ascii_case("SHA256SUMS.txt") {
                sums_url = Some(asset.browser_download_url);
                continue;
            }
            if is_allowed_installer_name(&asset.name) {
                let is_setup = asset.name.to_ascii_lowercase().ends_with("-setup.exe");
                if chosen_name.is_none()
                    || (is_setup
                        && !chosen_name
                            .as_deref()
                            .unwrap_or_default()
                            .to_ascii_lowercase()
                            .ends_with("-setup.exe"))
                {
                    chosen_name = Some(asset.name);
                    chosen_url = Some(asset.browser_download_url);
                }
            }
        }
    }

    if chosen_url.is_none() {
        if let Some(direct_url) = payload.url {
            let inferred_name = payload
                .asset_name
                .unwrap_or_else(|| format!("Nopane_{latest_ver}_x64-setup.exe"));
            if is_allowed_installer_name(&inferred_name) {
                chosen_name = Some(inferred_name);
                chosen_url = Some(direct_url);
            }
        }
    }

    let mut expected_sha256 = payload.sha256.map(|s| s.trim().to_ascii_lowercase());
    if expected_sha256.is_none() {
        if let (Some(s_url), Some(a_name)) = (sums_url, chosen_name.as_deref()) {
            if is_allowed_remote_url(&s_url) {
                if let Ok(s_resp) = client.get(&s_url).send().await {
                    if s_resp.status().is_success() {
                        if let Ok(sums_body) = s_resp.text().await {
                            expected_sha256 = find_sha256_in_sums(&sums_body, a_name);
                        }
                    }
                }
            }
        }
    }

    let update_available = latest_ver > current && chosen_url.is_some();
    let message = if update_available {
        format!("Neues Update v{latest_ver} verfügbar.")
    } else if latest_ver > current {
        format!("Version v{latest_ver} gefunden, aber kein passender Windows-Installer im Release.")
    } else {
        format!("Aktuell — installierte Version v{current} ist auf dem neuesten Stand.")
    };

    Ok(UpdateCheckResult {
        current_version: current.to_string(),
        latest_version: Some(latest_ver.to_string()),
        update_available,
        source_configured: true,
        source_kind: UpdateSourceKind::GithubRelease,
        asset_name: chosen_name,
        asset_url_or_path: chosen_url,
        is_local_file: false,
        expected_sha256,
        release_notes: payload.body.or(payload.notes),
        message,
    })
}

pub async fn check_app_update(cfg: &UpdaterConfig) -> Result<UpdateCheckResult, String> {
    match cfg.source_kind {
        UpdateSourceKind::GithubRelease => {
            if cfg.remote_url.trim().is_empty() {
                return Ok(UpdateCheckResult {
                    current_version: CURRENT_APP_VERSION.to_string(),
                    latest_version: None,
                    update_available: false,
                    source_configured: false,
                    source_kind: UpdateSourceKind::GithubRelease,
                    asset_name: None,
                    asset_url_or_path: None,
                    is_local_file: false,
                    expected_sha256: None,
                    release_notes: None,
                    message: "Noch keine Update-Quelle konfiguriert. Trage eine GitHub-Releases-URL oder einen lokalen Release-Ordner ein.".to_string(),
                });
            }
            check_remote_update(&cfg.remote_url, CURRENT_APP_VERSION).await
        }
        UpdateSourceKind::LocalDir => {
            if cfg.local_dir.trim().is_empty() {
                return Ok(UpdateCheckResult {
                    current_version: CURRENT_APP_VERSION.to_string(),
                    latest_version: None,
                    update_available: false,
                    source_configured: false,
                    source_kind: UpdateSourceKind::LocalDir,
                    asset_name: None,
                    asset_url_or_path: None,
                    is_local_file: true,
                    expected_sha256: None,
                    release_notes: None,
                    message: "Noch kein lokaler Release-Ordner konfiguriert.".to_string(),
                });
            }
            check_local_dir_update(Path::new(&cfg.local_dir), CURRENT_APP_VERSION)
        }
    }
}

/// Lädt den Installer (falls remote) in `%LOCALAPPDATA%\NetShieldWin\updates\`,
/// validiert Dateinamen-Präfix/Erweiterung und prüft optional die SHA-256-Prüfsumme.
pub async fn prepare_verified_installer(
    candidate: &UpdateCheckResult,
) -> Result<(PathBuf, bool), String> {
    let asset_name = candidate
        .asset_name
        .as_deref()
        .ok_or_else(|| "Kein Installer-Dateiname im Update-Ergebnis.".to_string())?;
    if !is_allowed_installer_name(asset_name) {
        return Err(format!(
            "Abgelehnte Installer-Datei aus Sicherheitsgründen: {asset_name}"
        ));
    }

    let source = candidate
        .asset_url_or_path
        .as_deref()
        .ok_or_else(|| "Kein Installer-Pfad/URL im Update-Ergebnis.".to_string())?;

    let target_path = if candidate.is_local_file {
        let p = PathBuf::from(source);
        if !p.is_file() {
            return Err(format!("Lokaler Installer nicht gefunden: {}", p.display()));
        }
        p
    } else {
        if !is_allowed_remote_url(source) {
            return Err(
                "Download-URL muss mit https:// beginnen (http:// ist nur für 127.0.0.1/localhost zulässig)."
                    .to_string(),
            );
        }
        let updates_dir = default_app_data_dir().join("updates");
        std::fs::create_dir_all(&updates_dir)
            .map_err(|e| format!("Update-Zielordner nicht erstellbar: {e}"))?;
        let dest = updates_dir.join(asset_name);

        let client = build_http_client()?;
        let resp = client
            .get(source)
            .send()
            .await
            .map_err(|e| format!("Installer-Download fehlgeschlagen: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Installer-Download meldete HTTP {}", resp.status()));
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("Installer-Daten konnten nicht gelesen werden: {e}"))?;
        let tmp = dest.with_extension("download");
        std::fs::write(&tmp, &bytes)
            .map_err(|e| format!("Installer konnte nicht gespeichert werden: {e}"))?;
        std::fs::rename(&tmp, &dest)
            .map_err(|e| format!("Installer konnte nicht finalisiert werden: {e}"))?;
        dest
    };

    let sha256_verified = if let Some(ref expected) = candidate.expected_sha256 {
        verify_file_sha256(&target_path, expected)?;
        true
    } else {
        false
    };

    Ok((target_path, sha256_verified))
}

/// Startet einen bereits geprüften Installer detached (`.exe` direkt, `.msi` via `msiexec.exe /i`).
pub fn spawn_installer_detached(installer_path: &Path) -> Result<(), String> {
    let ext = installer_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    let status = match ext.as_str() {
        "msi" => Command::new("msiexec.exe")
            .arg("/i")
            .arg(installer_path)
            .spawn(),
        // Mit `/UPDATE` lässt der Installer Browser-Anmeldung und Zertifikat stehen.
        "exe" => Command::new(installer_path).arg("/UPDATE").spawn(),
        other => {
            return Err(format!("Nicht unterstütztes Installer-Format: .{other}"));
        }
    };

    status
        .map(|_| ())
        .map_err(|e| format!("Installer konnte nicht gestartet werden: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn parses_semver_and_installer_names() {
        assert_eq!(parse_semver("v0.2.0").unwrap(), Version::new(0, 2, 0));
        assert_eq!(parse_semver("1.3.4").unwrap(), Version::new(1, 3, 4));
        assert_eq!(
            parse_version_from_installer_name("Nopane_0.2.0_x64-setup.exe").unwrap(),
            Version::new(0, 2, 0)
        );
        assert_eq!(
            parse_version_from_installer_name("Nopane_0.3.1_x64_en-US.msi").unwrap(),
            Version::new(0, 3, 1)
        );
        assert!(parse_version_from_installer_name("evil.exe").is_none());
        // Die Kopie für NetShieldWin 0.1.x im selben Release überspringt Nopane.
        assert!(!is_allowed_installer_name("NetShieldWin_0.2.0_x64-setup.exe"));
        assert!(!is_allowed_installer_name("Nopane_0.2.0.bat"));
        assert!(!is_allowed_installer_name("../Nopane_0.2.0.exe"));
    }

    #[test]
    fn parses_sha256sums_and_verifies_hash() {
        let dir = std::env::temp_dir().join(format!("netshield-updater-sha-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("Nopane_0.2.0_x64-setup.exe");
        std::fs::write(&file, b"fake-installer-bytes").unwrap();
        let hash = compute_file_sha256(&file).unwrap();

        let sums = format!(
            "# comment\n{hash}  installers/Nopane_0.2.0_x64-setup.exe\n"
        );
        let parsed = find_sha256_in_sums(&sums, "Nopane_0.2.0_x64-setup.exe").unwrap();
        assert_eq!(parsed, hash);
        assert!(verify_file_sha256(&file, &parsed).is_ok());
        assert!(verify_file_sha256(&file, &"0".repeat(64)).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scans_local_release_dir_and_picks_highest_version_with_sha256() {
        let root = std::env::temp_dir().join(format!("netshield-updater-dir-{}", Uuid::new_v4()));
        let installers = root.join("installers");
        std::fs::create_dir_all(&installers).unwrap();

        let old_exe = installers.join("Nopane_0.1.0_x64-setup.exe");
        let new_exe = installers.join("Nopane_0.2.5_x64-setup.exe");
        let new_msi = installers.join("Nopane_0.2.5_x64_en-US.msi");
        std::fs::write(&old_exe, b"old").unwrap();
        std::fs::write(&new_exe, b"new-setup").unwrap();
        std::fs::write(&new_msi, b"new-msi").unwrap();

        let new_hash = compute_file_sha256(&new_exe).unwrap();
        std::fs::write(
            root.join("SHA256SUMS.txt"),
            format!("{new_hash}  installers\\Nopane_0.2.5_x64-setup.exe\n"),
        )
        .unwrap();

        let res = check_local_dir_update(&installers, "0.1.0").unwrap();
        assert!(res.update_available);
        assert_eq!(res.latest_version.as_deref(), Some("0.2.5"));
        assert_eq!(
            res.asset_name.as_deref(),
            Some("Nopane_0.2.5_x64-setup.exe")
        );
        assert_eq!(res.expected_sha256.as_deref(), Some(new_hash.as_str()));

        let same = check_local_dir_update(&installers, "0.2.5").unwrap();
        assert!(!same.update_available);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn defaults_to_github_repo_and_enforces_https_remote_urls() {
        let def = UpdaterConfig::default();
        assert_eq!(def.source_kind, UpdateSourceKind::GithubRelease);
        assert_eq!(
            def.remote_url,
            "https://api.github.com/repos/aufkoks/netshield-win/releases/latest"
        );

        assert!(is_allowed_remote_url(
            "https://api.github.com/repos/aufkoks/netshield-win/releases/latest"
        ));
        assert!(is_allowed_remote_url("http://127.0.0.1:8080/release.json"));
        assert!(is_allowed_remote_url("http://localhost:3000/release.json"));
        assert!(!is_allowed_remote_url("http://example.com/setup.exe"));
        assert!(!is_allowed_remote_url("http://127.0.0.1.evil.com/setup.exe"));
        assert!(!is_allowed_remote_url("file:///C:/temp/setup.exe"));
    }
}
