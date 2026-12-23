//! Authenticode verification through `WinVerifyTrust`.
//!
//! Like `scan/windows/version_winapi.rs`, this is a thin wrapper over an unsafe
//! Win32 API and the only other place in the crate where `unsafe` is allowed;
//! every block carries a `// SAFETY:` comment.

#![expect(unsafe_code, reason = "WinVerifyTrust is an unsafe Win32 API")]

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use super::Verification;
use crate::trust::{EvidenceSet, SignerIdentity};
use windows_sys::Win32::Security::WinTrust::{
    WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO,
    WTD_CACHE_ONLY_URL_RETRIEVAL, WTD_CHOICE_FILE, WTD_REVOCATION_CHECK_NONE, WTD_REVOKE_NONE,
    WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE, WinVerifyTrust,
};

/// Verifies the Authenticode signature of the file at `path`.
///
/// Only the offline cached trust state is consulted: a certificate that cannot
/// be checked without the network is reported as untrusted, never accepted.
pub(super) fn verify(path: &Path) -> Result<Verification, String> {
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
        Ok(Verification {
            signer: inspect_identity(path),
            bundle_id: None,
            evidence: EvidenceSet {
                platform_signature: true,
                ..EvidenceSet::default()
            },
        })
    } else {
        Err(describe(status))
    }
}

/// Reads the signer certificate of a file through the Windows PowerShell
/// Authenticode provider. `WinVerifyTrust` stays the trust decision; this only
/// extracts the publisher identity used for continuity checks.
#[cfg(windows)]
pub(super) fn inspect_identity(path: &Path) -> Option<SignerIdentity> {
    const SCRIPT: &str = "$s = Get-AuthenticodeSignature -LiteralPath $env:CHIPACABRA_VERIFY_PATH; if ($null -ne $s.SignerCertificate) { [pscustomobject]@{ Subject = $s.SignerCertificate.Subject; Issuer = $s.SignerCertificate.Issuer; Thumbprint = $s.SignerCertificate.Thumbprint } | ConvertTo-Json -Compress }";
    let output = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            SCRIPT,
        ])
        .env("CHIPACABRA_VERIFY_PATH", path)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_powershell_signature(&crate::text::decode_console(&output.stdout))
}

/// Parses the JSON printed by the PowerShell certificate inspection.
#[cfg(any(windows, test))]
pub(super) fn parse_powershell_signature(text: &str) -> Option<SignerIdentity> {
    let value: serde_json::Value = serde_json::from_str(text.trim()).ok()?;
    let subject = value
        .get("Subject")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())?;
    let thumbprint = value
        .get("Thumbprint")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_ascii_uppercase);
    Some(SignerIdentity {
        kind: "windows-publisher".to_owned(),
        key: subject_key(subject),
        display: subject.to_owned(),
        thumbprint,
    })
}

/// Builds a stable key from certificate subject attributes.
#[cfg(any(windows, test))]
fn subject_key(subject: &str) -> String {
    let mut organization = None;
    let mut common_name = None;
    for part in subject.split(',') {
        let part = part.trim();
        if let Some(value) = part.strip_prefix("O=").or_else(|| part.strip_prefix("o=")) {
            organization = Some(value.trim().to_ascii_lowercase());
        } else if let Some(value) = part
            .strip_prefix("CN=")
            .or_else(|| part.strip_prefix("cn="))
        {
            common_name = Some(value.trim().to_ascii_lowercase());
        }
    }
    if let Some(organization) = organization.filter(|value| !value.is_empty()) {
        format!("o:{organization}")
    } else if let Some(common_name) = common_name.filter(|value| !value.is_empty()) {
        format!("cn:{common_name}")
    } else {
        subject.trim().to_ascii_lowercase()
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

    use super::{describe, parse_powershell_signature, verify};

    #[test]
    fn describes_common_failures() {
        assert!(describe(0x800B_0100_u32 as i32).contains("not digitally signed"));
        assert!(describe(0x8009_6010_u32 as i32).contains("does not match"));
        assert!(describe(0x1234_i32).contains("0x00001234"));
    }

    #[test]
    fn parses_publisher_identity_from_subject() {
        let json = r#"{"Subject":"CN=Example App, O=Example OU, C=US","Thumbprint":"aabbcc"}"#;
        let signer = parse_powershell_signature(json).expect("publisher");
        assert_eq!(signer.kind, "windows-publisher");
        assert_eq!(signer.key, "o:example ou");
        assert_eq!(signer.thumbprint.as_deref(), Some("AABBCC"));
        let cn_only = r#"{"Subject":"CN=Example Publisher"}"#;
        assert_eq!(
            parse_powershell_signature(cn_only).expect("publisher").key,
            "cn:example publisher"
        );
        assert!(parse_powershell_signature("not json").is_none());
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
