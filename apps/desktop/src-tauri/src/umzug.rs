//! Einmaliger Umzug von Version 0.1.x, die noch anders hieß. Übernimmt Einstellungen, Zertifikat,
//! Autostart und Fensterdaten. Außer hier stehen die alten Namen nur noch im Installer
//! (`hooks.nsh`), in `contracts::OLD_CONTROL_PIPE_NAME` und beim Lesen alter CA-Schlüssel.

use std::path::Path;
use std::time::Duration;
use std::{fs, io};

use contracts::default_app_data_dir;
use tracing::{info, warn};
use winreg::enums::{HKEY_CURRENT_USER, KEY_ALL_ACCESS};
use winreg::RegKey;

use crate::autostart;

const OLD_NAME: &str = "NetShieldWin";
const OLD_ID: &str = "com.netshield.win";
const NEW_ID: &str = "com.nopane.win";
/// Merkt sich, ob der Autostart im Task-Manager abgeschaltet wurde.
const APPROVED_SUBKEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

/// Muss laufen, bevor irgendetwas den Datenordner oder das Fenster öffnet.
pub fn run() {
    if let Some(base) = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from) {
        let old = base.join(OLD_NAME);
        if old.join(app_runtime::CONFIG_FILE_NAME).is_file() {
            report("Einstellungen", move_dir(&old, &default_app_data_dir()));
        }
        report("Fensterdaten", move_dir(&base.join(OLD_ID), &base.join(NEW_ID)));
    }
    report("Autostart", move_autostart());
}

fn report(what: &str, result: io::Result<bool>) {
    match result {
        Ok(true) => info!("{what} aus der alten Version übernommen"),
        Ok(false) => {}
        Err(err) => warn!(error = %err, "{what} aus der alten Version nicht übernommen"),
    }
}

/// Verschiebt den Ordner, wenn es am neuen Ort noch nichts gibt. Ist er gesperrt, wird kopiert.
fn move_dir(old: &Path, new: &Path) -> io::Result<bool> {
    if !old.is_dir() || new.exists() {
        return Ok(false);
    }
    if let Some(parent) = new.parent() {
        fs::create_dir_all(parent)?;
    }
    for _ in 0..5 {
        if fs::rename(old, new).is_ok() {
            return Ok(true);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    // Erst vollständig daneben kopieren, damit nie ein halber Ordner als fertig gilt.
    let partial = new.with_extension("kopie");
    let _ = fs::remove_dir_all(&partial);
    copy_dir(old, &partial)?;
    fs::rename(&partial, new)?;
    Ok(true)
}

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn move_autostart() -> io::Result<bool> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(run) = hkcu.open_subkey_with_flags(autostart::RUN_SUBKEY, KEY_ALL_ACCESS) else {
        return Ok(false);
    };
    if run.get_raw_value(OLD_NAME).is_err() {
        return Ok(false);
    }
    autostart::set_autostart_enabled(true).map_err(io::Error::other)?;
    if let Ok(approved) = hkcu.open_subkey_with_flags(APPROVED_SUBKEY, KEY_ALL_ACCESS) {
        if let Ok(state) = approved.get_raw_value(OLD_NAME) {
            approved.set_raw_value(autostart::VALUE_NAME, &state)?;
            approved.delete_value(OLD_NAME)?;
        }
    }
    run.delete_value(OLD_NAME)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_moves_once_and_never_overwrites() {
        let root = std::env::temp_dir().join(format!("nopane-umzug-{}", uuid::Uuid::new_v4()));
        let (old, new) = (root.join("alt"), root.join("neu").join("data"));
        fs::create_dir_all(old.join("ca")).unwrap();
        fs::write(old.join("ca").join("key"), "k").unwrap();
        assert!(move_dir(&old, &new).unwrap());
        assert_eq!(fs::read_to_string(new.join("ca").join("key")).unwrap(), "k");
        assert!(!old.exists());

        fs::create_dir_all(&old).unwrap();
        assert!(!move_dir(&old, &new).unwrap());
        assert!(new.join("ca").join("key").exists());

        let copy = root.join("kopie");
        copy_dir(&new, &copy).unwrap();
        assert!(copy.join("ca").join("key").exists());
        fs::remove_dir_all(&root).unwrap();
    }
}
