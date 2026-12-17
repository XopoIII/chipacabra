//! Authenticode verification through `WinVerifyTrust`.
//!
//! Like `scan/windows/version_winapi.rs`, this is a thin wrapper over an unsafe
//! Win32 API and the only other place in the crate where `unsafe` is allowed;
//! every block carries a `// SAFETY:` comment.

#![expect(unsafe_code, reason = "WinVerifyTrust is an unsafe Win32 API")]

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows_sys::Win32::Security::WinTrust::{
    WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO,
    WTD_CACHE_ONLY_URL_RETRIEVAL, WTD_CHOICE_FILE, WTD_REVOCATION_CHECK_NONE, WTD_REVOKE_NONE,
    WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE, WinVerifyTrust,
};

/// Verifies the Authenticode signature of the file at `path`.
///
/// Only the offline cached trust state is consulted: a certificate that cannot
/// be checked without the network is reported as untrusted, never accepted.
pub(super) fn verify(path: &Path) -> Result<(), String> {
    let file: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut file_info = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: file.as_ptr(),
        hFile: std::ptr::null_mut(),
        pgKnownSubject: std::ptr::null_mut(),
    };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        pPolicyCallbackData: std::ptr::null_mut(),
        pSIPClientData: std::ptr::null_mut(),
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 {
            pFile: &raw mut file_info,
        },
        dwStateAction: WTD_STATEACTION_VERIFY,
        hWVTStateData: std::ptr::null_mut(),
        pwszURLReference: std::ptr::null_mut(),
        dwProvFlags: WTD_REVOCATION_CHECK_NONE | WTD_CACHE_ONLY_URL_RETRIEVAL,
        dwUIContext: 0,
        pSignatureSettings: std::ptr::null_mut(),
    };
    // `WinVerifyTrust` takes a mutable pointer to the action GUID but only
    // reads it; a local copy keeps the pointer valid and unique.
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;

    // SAFETY: `file` is a NUL-terminated wide string that outlives the call,
    // `file_info` stays complete and alive until the state is closed below, and
    // `data` is a fully initialized `WINTRUST_DATA` of the declared size with
    // `pFile` pointing at `file_info`. No window handle is used (`WTD_UI_NONE`),
    // and `action` is a valid GUID that the API does not modify.
    let status = unsafe {
        WinVerifyTrust(
            std::ptr::null_mut(),
            &raw mut action,
            (&raw mut data).cast::<core::ffi::c_void>(),
        )
    };

    data.dwStateAction = WTD_STATEACTION_CLOSE;
    // SAFETY: same pointers as above; the close call releases the state handle
    // that the verify call may have stored in `data`, and its result is not
    // relevant once the status is known.
    let _ = unsafe {
        WinVerifyTrust(
            std::ptr::null_mut(),
            &raw mut action,
            (&raw mut data).cast::<core::ffi::c_void>(),
        )
    };

    if status == 0 {
        Ok(())
    } else {
        Err(describe(status))
    }
}

/// Maps a failed `WinVerifyTrust` status to a readable reason.
fn describe(status: i32) -> String {
    let code = status as u32;
    let reason = match code {
        0x800B_0100 => "file is not digitally signed",
        0x8009_6010 => "signature hash does not match the file (tampered or corrupted)",
        0x800B_0101 => "signing certificate has expired",
        0x800B_0109 => "signing certificate chains to an untrusted root",
        0x800B_010A => "signing certificate chain could not be built",
        0x800B_010C => "signing certificate has been revoked",
        0x800B_010E => "revocation status of the signing certificate is unknown",
        0x800B_0111 => "publisher is explicitly distrusted",
        0x800B_0004 => "subject is not trusted for this action",
        _ => return format!("trust check failed with status 0x{code:08x}"),
    };
    format!("{reason} (0x{code:08x})")
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{describe, verify};

    #[test]
    fn describes_common_failures() {
        assert!(describe(0x800B_0100_u32 as i32).contains("not digitally signed"));
        assert!(describe(0x8009_6010_u32 as i32).contains("does not match"));
        assert!(describe(0x1234_i32).contains("0x00001234"));
    }

    #[test]
    fn accepts_an_authenticode_signed_binary() {
        // System binaries such as notepad.exe are catalog-signed, not embedded,
        // so only a binary with an embedded Authenticode signature proves the
        // verification path that downloaded installers go through.
        let candidates = [
            r"C:\Program Files\PowerShell\7\pwsh.exe",
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        ];
        let Some(path) = candidates.iter().map(Path::new).find(|path| path.is_file()) else {
            return;
        };
        verify(path).expect("the first embedded-signed test binary should verify");
    }

    #[test]
    fn rejects_an_unsigned_file() {
        let dir = std::env::temp_dir().join(format!("chipacabra-verify-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir creates");
        let path = dir.join("unsigned.exe");
        std::fs::write(&path, b"MZ not a signed executable").expect("temp file writes");

        let result = verify(&path);
        std::fs::remove_dir_all(dir).expect("temp dir cleans up");

        assert!(result.is_err(), "an unsigned file must not be trusted");
    }
}
