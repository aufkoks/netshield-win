use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr;

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows_sys::Win32::System::Threading::CreateMutexW;

pub const DEFAULT_SINGLE_INSTANCE_MUTEX: &str = r"Local\NetShieldWin-Desktop-SingleInstance";

/// RAII-Guard für einen Windows Named Mutex zur Single-Instance-Absicherung.
pub struct SingleInstanceGuard {
    handle: HANDLE,
}

unsafe impl Send for SingleInstanceGuard {}
unsafe impl Sync for SingleInstanceGuard {}

impl SingleInstanceGuard {
    /// Versucht, den benannten Mutex exklusiv zu übernehmen.
    /// Gibt `Ok(Some(guard))` zurück, wenn dies die erste Instanz ist,
    /// oder `Ok(None)`, wenn bereits eine Instanz läuft.
    pub fn try_acquire(mutex_name: &str) -> Result<Option<Self>, String> {
        let wide: Vec<u16> = OsStr::new(mutex_name)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        // SAFETY: `wide` ist null-terminiertes UTF-16; Rückgabewert wird gegen null geprüft.
        let handle = unsafe { CreateMutexW(ptr::null(), 1, wide.as_ptr()) };
        if handle.is_null() {
            return Err("Windows Named Mutex konnte nicht erstellt werden".to_string());
        }

        let last_err = unsafe { GetLastError() };
        if last_err == ERROR_ALREADY_EXISTS {
            unsafe {
                CloseHandle(handle);
            }
            return Ok(None);
        }

        Ok(Some(Self { handle }))
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                CloseHandle(self.handle);
            }
            self.handle = ptr::null_mut();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn single_instance_mutex_blocks_second_acquire_until_dropped() {
        let name = format!(r"Local\NetShieldWin-Test-Mutex-{}", Uuid::new_v4());
        let first = SingleInstanceGuard::try_acquire(&name)
            .expect("first acquire ok")
            .expect("first instance acquired");

        let second = SingleInstanceGuard::try_acquire(&name).expect("second acquire ok");
        assert!(
            second.is_none(),
            "zweite Instanz muss erkannt und blockiert werden"
        );

        drop(first);

        let third = SingleInstanceGuard::try_acquire(&name).expect("third acquire ok");
        assert!(
            third.is_some(),
            "nach Drop der ersten Instanz muss Mutex wieder frei sein"
        );
    }
}
