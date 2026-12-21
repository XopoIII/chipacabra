//! Provider adapter for the language package ecosystems.

use crate::ecosystems;
use crate::model::{AppUpdate, InstalledApp};
use crate::providers::{Provider, ProviderCheck, ProviderError};

/// Host provider for one language ecosystem.
#[derive(Debug, Clone, Copy)]
pub(crate) struct EcosystemProvider {
    /// Provider identifier, matching one of [`ecosystems::HOST_ECOSYSTEMS`].
    id: &'static str,
}

impl EcosystemProvider {
    /// Creates the provider for one ecosystem identifier.
    pub(crate) fn new(id: &'static str) -> Self {
        Self { id }
    }
}

impl Provider for EcosystemProvider {
    fn id(&self) -> &'static str {
        self.id
    }

    fn check(&self, _apps: &[InstalledApp]) -> ProviderCheck {
        ecosystems::check(self.id)
    }

    fn update(&self, update: &AppUpdate) -> Result<(), ProviderError> {
        ecosystems::update_host(update)
    }
}
