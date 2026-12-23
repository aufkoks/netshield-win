use std::path::Path;

use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Alter Name der App. Er bleibt, damit ein eingeschalteter Autostart (auch der im Task-Manager
/// gemerkte Zustand) die Umbenennung übersteht.
const VALUE_NAME: &str = "NetShieldWin";

/// Formatiert den HKCU-Run-Eintrag so, dass Leerzeichen im Pfad sicher gequotet sind
/// und Nopane beim Windows-Start minimiert im System-Tray startet.
pub fn format_autostart_command(exe_path: &Path) -> String {
    format!("\"{}\" --minimized", exe_path.display())
}

/// Liest den Programm-Pfad aus einem von [`format_autostart_command`] geschriebenen Eintrag.
fn exe_from_command(command: &str) -> Option<&Path> {
    command.strip_prefix('"')?.split_once('"').map(|(exe, _)| Path::new(exe))
}

/// Zeigt der Autostart auf eine nicht mehr vorhandene Datei (Umbenennung, neuer Installationsort),
/// wird er auf die laufende App umgestellt.
pub fn repair_autostart() -> Result<(), String> {
    let command: Result<String, _> = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(RUN_SUBKEY)
        .and_then(|key| key.get_value(VALUE_NAME));
    if let Ok(command) = command {
        if exe_from_command(&command).is_some_and(|exe| !exe.exists()) {
            set_autostart_enabled(true)?;
        }
    }
    Ok(())
}

/// Prüft lesend, ob der HKCU-Autostart-Eintrag für Nopane gesetzt ist.
pub fn is_autostart_enabled() -> Result<bool, String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(run_key) = hkcu.open_subkey(RUN_SUBKEY) else {
        return Ok(false);
    };
    let value: Result<String, _> = run_key.get_value(VALUE_NAME);
    Ok(value.map(|v| !v.trim().is_empty()).unwrap_or(false))
}

/// Schaltet den HKCU-Autostart ohne Administratorrechte ein oder aus.
pub fn set_autostart_enabled(enabled: bool) -> Result<bool, String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (run_key, _) = hkcu
        .create_subkey(RUN_SUBKEY)
        .map_err(|e| format!("HKCU Run-Schlüssel konnte nicht geöffnet werden: {e}"))?;

    if enabled {
        let exe = std::env::current_exe()
            .map_err(|e| format!("Aktueller Programm-Pfad nicht ermittelbar: {e}"))?;
        let command = format_autostart_command(&exe);
        run_key
            .set_value(VALUE_NAME, &command)
            .map_err(|e| format!("Autostart-Eintrag konnte nicht geschrieben werden: {e}"))?;
        Ok(true)
    } else {
        match run_key.delete_value(VALUE_NAME) {
            Ok(()) => Ok(false),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(err) => Err(format!(
                "Autostart-Eintrag konnte nicht entfernt werden: {err}"
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn autostart_command_quotes_spaces_and_passes_minimized_flag() {
        let path = PathBuf::from(r"C:\Program Files\Nopane\netshield-desktop.exe");
        let cmd = format_autostart_command(&path);
        assert_eq!(
            cmd,
            r#""C:\Program Files\Nopane\netshield-desktop.exe" --minimized"#
        );
        assert_eq!(exe_from_command(&cmd), Some(path.as_path()));
        assert_eq!(exe_from_command("calc.exe"), None);
    }
}
