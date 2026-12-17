//! Verification of downloaded installers before they are executed.
//!
//! `SECURITY.md` promises that chipacabra refuses to run anything it cannot
//! verify. On Windows that means an Authenticode signature trusted by
//! `WinVerifyTrust`; on other platforms verification is not implemented yet and
//! downloads are refused rather than run unchecked.

use std::path::Path;

use crate::providers::ProviderError;

#[cfg(windows)]
mod wintrust;

/// Verifies that the installer at `path` carries a trusted signature.
///
/// # Errors
/// Returns [`ProviderError::Unverified`] when the signature is missing, invalid
/// or untrusted, or when this platform cannot verify signatures yet.
pub fn verify_installer(path: &Path) -> Result<(), ProviderError> {
    #[cfg(windows)]
    {
        wintrust::verify(path).map_err(|reason| ProviderError::Unverified {
            file: path.display().to_string(),
            reason,
        })
    }
    #[cfg(not(windows))]
    {
        Err(ProviderError::Unverified {
            file: path.display().to_string(),
            reason: "installer signature verification is not implemented on this platform"
                .to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::verify_installer;

    #[test]
    fn refuses_signed_binaries_where_verification_is_missing() {
        let path = std::path::Path::new("installer.exe");
        let result = verify_installer(path);
        if cfg!(windows) {
            // The file does not exist, so there is nothing to trust.
            assert!(result.is_err());
        } else {
            let error = result.expect_err("non-Windows platforms refuse unverified files");
            assert!(error.to_string().contains("not implemented"));
        }
    }
}
