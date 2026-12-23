//! Windows security primitives:
//! - DPAPI encryption/decryption bound strictly to `CurrentUser` scope (private key never leaves PC/user)
//! - NTFS ACL hardening (protected DACL, inheritance disabled, ONLY current user SID granted access)
//! - Process elevation query (`TokenElevation`)

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr;

use contracts::ContractError;
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, LocalFree, ERROR_SUCCESS, FALSE, HANDLE, HLOCAL,
};
use windows_sys::Win32::Security::Authorization::{
    SetEntriesInAclW, SetNamedSecurityInfoW, EXPLICIT_ACCESS_W, SET_ACCESS, SE_FILE_OBJECT,
    TRUSTEE_IS_SID, TRUSTEE_IS_USER, TRUSTEE_W,
};
use windows_sys::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenElevation, TokenUser, ACL, DACL_SECURITY_INFORMATION,
    NO_INHERITANCE, PROTECTED_DACL_SECURITY_INFORMATION, PSID, TOKEN_ELEVATION, TOKEN_QUERY,
    TOKEN_USER,
};
use windows_sys::Win32::Storage::FileSystem::FILE_ALL_ACCESS;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// Application-specific DPAPI entropy (defense-in-depth alongside CurrentUser master key).
const DPAPI_ENTROPY: &[u8] = b"Nopane-LocalRootCA-DPAPI-v1";
/// Schlüssel aus Version 0.1.x. Ohne diesen Wert wären sie nicht mehr lesbar.
const OLD_DPAPI_ENTROPY: &[u8] = b"NetShieldWin-LocalRootCA-DPAPI-v1";

pub fn to_wide_null(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

pub fn str_to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Encrypts sensitive bytes using Windows DPAPI (`CryptProtectData`) scoped strictly to CurrentUser.
///
/// NOTE: `CRYPTPROTECT_LOCAL_MACHINE` is intentionally NOT set so only the current Windows user
/// account can decrypt the private key on this machine.
pub fn dpapi_protect_current_user(plaintext: &[u8], description: &str) -> Result<Vec<u8>, ContractError> {
    protect(plaintext, description, DPAPI_ENTROPY)
}

#[cfg(test)]
pub(crate) fn protect_like_old_version(plaintext: &[u8]) -> Result<Vec<u8>, ContractError> {
    protect(plaintext, "NetShieldWin", OLD_DPAPI_ENTROPY)
}

fn protect(plaintext: &[u8], description: &str, entropy: &[u8]) -> Result<Vec<u8>, ContractError> {
    if plaintext.is_empty() {
        return Err(ContractError::TlsError(
            "DPAPI: Klartext darf nicht leer sein".to_string(),
        ));
    }

    let mut in_buf = plaintext.to_vec();
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(in_buf.len())
            .map_err(|_| ContractError::TlsError("DPAPI: Eingabe zu groß".to_string()))?,
        pbData: in_buf.as_mut_ptr(),
    };

    let mut entropy_buf = entropy.to_vec();
    let entropy_blob = CRYPT_INTEGER_BLOB {
        cbData: entropy_buf.len() as u32,
        pbData: entropy_buf.as_mut_ptr(),
    };

    let descr_wide = str_to_wide_null(description);
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };

    // SAFETY: All pointers are valid for the duration of the Win32 call.
    // Flags = CRYPTPROTECT_UI_FORBIDDEN ONLY (CurrentUser scope, never LocalMachine).
    let ok = unsafe {
        CryptProtectData(
            &in_blob,
            descr_wide.as_ptr(),
            &entropy_blob,
            ptr::null_mut(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };

    // Clear temporary plaintext copy before returning.
    in_buf.fill(0);

    if ok == FALSE {
        let err = unsafe { GetLastError() };
        return Err(ContractError::TlsError(format!(
            "CryptProtectData (CurrentUser DPAPI) fehlgeschlagen: Win32-Fehler {err}"
        )));
    }

    let ciphertext = unsafe {
        let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
        let vec = slice.to_vec();
        LocalFree(out_blob.pbData as HLOCAL);
        vec
    };

    Ok(ciphertext)
}

/// Decrypts bytes previously protected with `dpapi_protect_current_user`.
pub fn dpapi_unprotect_current_user(ciphertext: &[u8]) -> Result<Vec<u8>, ContractError> {
    unprotect(ciphertext, DPAPI_ENTROPY)
        .or_else(|err| unprotect(ciphertext, OLD_DPAPI_ENTROPY).map_err(|_| err))
}

fn unprotect(ciphertext: &[u8], entropy: &[u8]) -> Result<Vec<u8>, ContractError> {
    if ciphertext.is_empty() {
        return Err(ContractError::TlsError(
            "DPAPI: Ciphertext darf nicht leer sein".to_string(),
        ));
    }

    let mut in_buf = ciphertext.to_vec();
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(in_buf.len())
            .map_err(|_| ContractError::TlsError("DPAPI: Ciphertext zu groß".to_string()))?,
        pbData: in_buf.as_mut_ptr(),
    };

    let mut entropy_buf = entropy.to_vec();
    let entropy_blob = CRYPT_INTEGER_BLOB {
        cbData: entropy_buf.len() as u32,
        pbData: entropy_buf.as_mut_ptr(),
    };

    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };

    // SAFETY: All pointers are valid for the duration of the Win32 call.
    let ok = unsafe {
        CryptUnprotectData(
            &in_blob,
            ptr::null_mut(),
            &entropy_blob,
            ptr::null_mut(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };

    if ok == FALSE {
        let err = unsafe { GetLastError() };
        return Err(ContractError::TlsError(format!(
            "CryptUnprotectData (CurrentUser DPAPI) fehlgeschlagen: Win32-Fehler {err}"
        )));
    }

    let plaintext = unsafe {
        let slice = std::slice::from_raw_parts_mut(out_blob.pbData, out_blob.cbData as usize);
        let vec = slice.to_vec();
        for b in slice.iter_mut() {
            *b = 0;
        }
        LocalFree(out_blob.pbData as HLOCAL);
        vec
    };

    Ok(plaintext)
}

/// Helper owning the raw buffer for `TOKEN_USER` so the inner `PSID` stays valid while borrowed.
pub(crate) struct CurrentUserSidBuffer {
    buf: Vec<u8>,
}

impl CurrentUserSidBuffer {
    pub fn fetch() -> Result<Self, ContractError> {
        let mut token: HANDLE = ptr::null_mut();
        // SAFETY: Opening current process token for query.
        let ok = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) };
        if ok == FALSE {
            let err = unsafe { GetLastError() };
            return Err(ContractError::TlsError(format!(
                "OpenProcessToken fehlgeschlagen: Win32-Fehler {err}"
            )));
        }

        let mut needed: u32 = 0;
        unsafe {
            GetTokenInformation(token, TokenUser, ptr::null_mut(), 0, &mut needed);
        }
        if needed == 0 {
            let err = unsafe { GetLastError() };
            unsafe { CloseHandle(token) };
            return Err(ContractError::TlsError(format!(
                "GetTokenInformation(TokenUser) Größenabfrage fehlgeschlagen: Win32-Fehler {err}"
            )));
        }

        let mut buf = vec![0u8; needed as usize];
        let ok = unsafe {
            GetTokenInformation(
                token,
                TokenUser,
                buf.as_mut_ptr() as *mut _,
                needed,
                &mut needed,
            )
        };
        unsafe { CloseHandle(token) };

        if ok == FALSE {
            let err = unsafe { GetLastError() };
            return Err(ContractError::TlsError(format!(
                "GetTokenInformation(TokenUser) fehlgeschlagen: Win32-Fehler {err}"
            )));
        }

        Ok(Self { buf })
    }

    pub fn psid(&self) -> PSID {
        // SAFETY: `buf` was populated by `GetTokenInformation(TokenUser)` with valid `TOKEN_USER`.
        unsafe { (*(self.buf.as_ptr() as *const TOKEN_USER)).User.Sid }
    }
}

/// Hardens the NTFS DACL on `path` so that:
/// 1. ACL inheritance from parent directories is DISABLED (`PROTECTED_DACL_SECURITY_INFORMATION`).
/// 2. ONLY the current Windows user SID is granted `FILE_ALL_ACCESS`.
///
/// All other accounts (Users, Everyone, other local accounts) are stripped from the DACL.
pub fn harden_file_acl_current_user_only(path: &Path) -> Result<(), ContractError> {
    let user_sid = CurrentUserSidBuffer::fetch()?;
    let psid = user_sid.psid();

    let ea = EXPLICIT_ACCESS_W {
        grfAccessPermissions: FILE_ALL_ACCESS,
        grfAccessMode: SET_ACCESS,
        grfInheritance: NO_INHERITANCE,
        Trustee: TRUSTEE_W {
            pMultipleTrustee: ptr::null_mut(),
            MultipleTrusteeOperation: 0,
            TrusteeForm: TRUSTEE_IS_SID,
            TrusteeType: TRUSTEE_IS_USER,
            ptstrName: psid as *mut u16,
        },
    };

    let mut new_dacl: *mut ACL = ptr::null_mut();
    // SAFETY: `ea` points to a valid `EXPLICIT_ACCESS_W` containing a valid `PSID`.
    let acl_status = unsafe { SetEntriesInAclW(1, &ea, ptr::null_mut(), &mut new_dacl) };
    if acl_status != ERROR_SUCCESS {
        return Err(ContractError::TlsError(format!(
            "SetEntriesInAclW fehlgeschlagen: Win32-Fehler {acl_status}"
        )));
    }

    let mut wide_path = to_wide_null(path.as_os_str());
    // SAFETY: `wide_path` is NUL-terminated UTF-16 and `new_dacl` is a valid ACL from `SetEntriesInAclW`.
    let sec_status = unsafe {
        SetNamedSecurityInfoW(
            wide_path.as_mut_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            ptr::null_mut(),
            ptr::null_mut(),
            new_dacl,
            ptr::null_mut(),
        )
    };

    unsafe {
        if !new_dacl.is_null() {
            LocalFree(new_dacl as HLOCAL);
        }
    }

    if sec_status != ERROR_SUCCESS {
        return Err(ContractError::TlsError(format!(
            "SetNamedSecurityInfoW für '{}' fehlgeschlagen: Win32-Fehler {sec_status}",
            path.display()
        )));
    }

    Ok(())
}

/// Returns `true` if the current process is already running with elevated (Administrator) privileges.
pub fn is_process_elevated() -> bool {
    let mut token: HANDLE = ptr::null_mut();
    let ok = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) };
    if ok == FALSE {
        return false;
    }

    let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let mut ret_len: u32 = 0;
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut _ as *mut _,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
    };
    unsafe { CloseHandle(token) };

    ok != FALSE && elevation.TokenIsElevated != 0
}

#[cfg(test)]
pub(crate) mod test_helpers {
    use super::*;
    use windows_sys::Win32::Security::Authorization::GetNamedSecurityInfoW;
    use windows_sys::Win32::Security::{
        EqualSid, GetAce, GetSecurityDescriptorControl, ACCESS_ALLOWED_ACE,
        PSECURITY_DESCRIPTOR, SE_DACL_PROTECTED,
    };

    /// Verifies on Windows that `path` has `SE_DACL_PROTECTED` (inheritance disabled)
    /// and contains exactly one ACE whose SID equals the current user SID.
    pub fn verify_acl_is_current_user_only(path: &Path) -> Result<(bool, usize, bool), String> {
        let user_sid = CurrentUserSidBuffer::fetch().map_err(|e| e.to_string())?;
        let expected_sid = user_sid.psid();

        let wide_path = to_wide_null(path.as_os_str());
        let mut dacl: *mut ACL = ptr::null_mut();
        let mut sd: PSECURITY_DESCRIPTOR = ptr::null_mut();

        let status = unsafe {
            GetNamedSecurityInfoW(
                wide_path.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                ptr::null_mut(),
                ptr::null_mut(),
                &mut dacl,
                ptr::null_mut(),
                &mut sd,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(format!("GetNamedSecurityInfoW error {status}"));
        }

        let mut control: u16 = 0;
        let mut revision: u32 = 0;
        let ctrl_ok = unsafe { GetSecurityDescriptorControl(sd, &mut control, &mut revision) };
        let dacl_protected = ctrl_ok != FALSE && (control & SE_DACL_PROTECTED) != 0;

        let ace_count = if dacl.is_null() {
            0
        } else {
            unsafe { (*dacl).AceCount as usize }
        };

        let mut all_match_current_user = ace_count > 0;
        for i in 0..ace_count {
            let mut ace_ptr: *mut core::ffi::c_void = ptr::null_mut();
            let got = unsafe { GetAce(dacl, i as u32, &mut ace_ptr) };
            if got == FALSE || ace_ptr.is_null() {
                all_match_current_user = false;
                break;
            }
            let ace = ace_ptr as *const ACCESS_ALLOWED_ACE;
            let ace_sid = unsafe { ptr::addr_of!((*ace).SidStart) as PSID };
            let eq = unsafe { EqualSid(ace_sid, expected_sid) };
            if eq == FALSE {
                all_match_current_user = false;
            }
        }

        unsafe {
            if !sd.is_null() {
                LocalFree(sd as HLOCAL);
            }
        }

        Ok((dacl_protected, ace_count, all_match_current_user))
    }
}
