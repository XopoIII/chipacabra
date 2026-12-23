//! Installing a GitHub release asset inside a WSL2 distribution.

use crate::config::AppRule;
use crate::providers::ProviderError;
use crate::system::{Target, install_asset};

/// Installs a downloaded Linux asset inside `distro` as root.
pub(crate) fn install(
    distro: &str,
    asset_name: &str,
    bytes: &[u8],
    rule: &AppRule,
) -> Result<(), ProviderError> {
    install_asset(&Target::wsl(distro), asset_name, bytes, rule)
}
