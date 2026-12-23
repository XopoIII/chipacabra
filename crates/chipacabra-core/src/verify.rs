//! Verification of downloaded installers before they are executed.
//!
//! `SECURITY.md` promises that chipacabra refuses to run anything it cannot
//! verify. On Windows that means an Authenticode signature trusted by
//! `WinVerifyTrust`; on macOS a code signature accepted by Gatekeeper. Linux
//! has no platform signature check for downloads: GitHub assets run through
//! the mandatory SHA-256 check in the Linux installer instead, and direct
//! installer execution is refused on other platforms.
//!
//! Verification also extracts a stable publisher identity and enforces that
//! the new artifact matches the installed application or the last verified
//! update for the same package (see [`crate::trust`]).

use std::path::Path;

#[cfg(any(target_os = "macos", windows))]
use crate::model::AppUpdate;
use crate::providers::ProviderError;
use crate::trust::{EvidenceSet, SignerIdentity};

#[cfg(target_os = "macos")]
mod codesign;
#[cfg(windows)]
mod wintrust;

/// Result of verifying one downloaded artifact.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Verification {
    /// Stable publisher identity extracted from the signature, when readable.
    pub signer: Option<SignerIdentity>,
    /// macOS bundle identifier (`Identifier`), when readable.
    pub bundle_id: Option<String>,
    /// Cryptographic evidence that passed verification.
    pub evidence: EvidenceSet,
}

/// Verifies the installer and returns its publisher identity and evidence.
///
/// # Errors
/// Returns [`ProviderError::Unverified`] when the signature is missing, invalid
/// or untrusted, or when this platform cannot verify signatures yet.
pub fn verify_installer_detailed(path: &Path) -> Result<Verification, ProviderError> {
    #[cfg(windows)]
    {
        wintrust::verify(path).map_err(|reason| ProviderError::Unverified {
            file: path.display().to_string(),
            reason,
        })
    }
    #[cfg(target_os = "macos")]
    {
        codesign::verify(path).map_err(|reason| ProviderError::Unverified {
            file: path.display().to_string(),
            reason,
        })
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Err(ProviderError::Unverified {
            file: path.display().to_string(),
            reason: "installer signature verification is not implemented on this platform"
                .to_owned(),
        })
    }
}

/// Verifies that the installer at `path` carries a trusted signature.
///
/// # Errors
/// Returns [`ProviderError::Unverified`] when the signature is missing, invalid
/// or untrusted, or when this platform cannot verify signatures yet.
pub fn verify_installer(path: &Path) -> Result<(), ProviderError> {
    verify_installer_detailed(path).map(|_| ())
}

/// Verifies one update for `update`, checks publisher/evidence continuity
/// against the installed application and trust ledger, and records the
/// verified baseline before the installer is run.
///
/// # Errors
/// Returns [`ProviderError::Unverified`] for signature failures,
/// [`ProviderError::PublisherChanged`] or [`ProviderError::WeakerEvidence`]
/// when continuity is violated without an explicit override, or
/// [`ProviderError::Unavailable`] when the trust ledger cannot be written.
#[cfg(any(target_os = "macos", windows))]
pub(crate) fn verify_for_update(
    update: &AppUpdate,
    path: &Path,
    extra: EvidenceSet,
) -> Result<Verification, ProviderError> {
    let mut verification = verify_installer_detailed(path)?;
    verification.evidence = EvidenceSet {
        platform_signature: true,
        ..verification.evidence
    }
    .merged(extra);
    let (existing_signer, existing_bundle) = installed_identity(update);
    crate::trust::enforce_and_record(
        update,
        &verification,
        existing_signer.as_ref(),
        existing_bundle.as_deref(),
    )?;
    Ok(verification)
}

/// Reads the publisher identity of the currently installed application, when
/// the platform can extract it from the installed bundle or executable.
#[cfg(any(target_os = "macos", windows))]
fn installed_identity(update: &AppUpdate) -> (Option<SignerIdentity>, Option<String>) {
    #[cfg(target_os = "macos")]
    {
        let path = update.app.meta.bundle_path.as_deref().or(update
            .app
            .install
            .location
            .as_deref());
        if let Some(path) = path.filter(|path| path.exists()) {
            codesign::inspect_identity(path)
        } else {
            (None, None)
        }
    }
    #[cfg(windows)]
    {
        if let Some(path) = update
            .app
            .install
            .executable
            .as_deref()
            .filter(|path| path.exists())
        {
            (wintrust::inspect_identity(path), None)
        } else {
            (None, None)
        }
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = update;
        (None, None)
    }
}

#[cfg(test)]
mod tests {
    use super::verify_installer;

    #[test]
    fn refuses_signed_binaries_where_verification_is_missing() {
        let path = std::path::Path::new("installer.exe");
        let result = verify_installer(path);
        if cfg!(any(windows, target_os = "macos")) {
            // The file does not exist, so there is nothing to trust.
            assert!(result.is_err());
        } else {
            let error = result.expect_err("non-Windows platforms refuse unverified files");
            assert!(error.to_string().contains("not implemented"));
        }
    }
}
