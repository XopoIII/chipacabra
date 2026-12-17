//! Sources of updates.

pub mod github;
mod process;
#[cfg(windows)]
pub mod winget;

use crate::model::{AppUpdate, InstalledApp};

/// A source that can check for and install updates.
pub trait Provider {
    /// Stable identifier used in profiles, for example `winget`.
    fn id(&self) -> &'static str;

    /// Finds updates for the given applications.
    ///
    /// # Errors
    /// Returns [`ProviderError`] when the backend cannot be queried.
    fn check(&self, apps: &[InstalledApp]) -> Result<Vec<AppUpdate>, ProviderError>;

    /// Installs one update.
    ///
    /// # Errors
    /// Returns [`ProviderError`] when the provider cannot install updates or
    /// the installation command fails.
    fn update(&self, _update: &AppUpdate) -> Result<(), ProviderError> {
        Err(ProviderError::Unsupported)
    }
}

/// Error returned by an update provider.
#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    /// The provider backend is not available on this machine.
    #[error("provider backend is not available: {0}")]
    Unavailable(String),
    /// The provider command did not finish in time and was killed.
    #[error("provider command timed out")]
    Timeout,
    /// The provider command failed.
    #[error("provider command failed: {program} {status}: {stderr}")]
    CommandFailed {
        /// Program that was run.
        program: String,
        /// Exit status as reported by the OS.
        status: String,
        /// Captured standard error, trimmed.
        stderr: String,
    },
    /// A downloaded file does not match its expected hash.
    #[error("checksum mismatch: expected {expected}, got {actual}")]
    ChecksumMismatch {
        /// Hash the file should have had.
        expected: String,
        /// Hash the file actually has.
        actual: String,
    },
    /// An installer could not be verified before execution.
    #[error("refusing to run unverified installer {file}: {reason}")]
    Unverified {
        /// Installer that failed verification.
        file: String,
        /// Why it was not trusted.
        reason: String,
    },
    /// The provider does not know how to install updates.
    #[error("the provider cannot install updates")]
    Unsupported,
}
