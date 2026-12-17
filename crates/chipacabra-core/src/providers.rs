//! Sources of updates.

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
}

/// Error returned by an update provider.
#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    /// The provider backend is not available on this machine.
    #[error("provider backend is not available: {0}")]
    Unavailable(String),
}
