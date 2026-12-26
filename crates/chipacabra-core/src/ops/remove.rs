//! Provider dispatch for uninstalling provider-managed packages.

use crate::model::AppUpdate;
use crate::providers::ProviderError;

/// Uninstalls one update through the package manager that owns it.
///
/// # Errors
/// Returns [`ProviderError`] when the provider has no uninstall command or it
/// fails.
pub fn uninstall_update(update: &AppUpdate) -> Result<(), ProviderError> {
    match update.provider.as_str() {
        "scoop" => crate::providers::scoop::uninstall(&update.package),
        "chocolatey" => crate::providers::chocolatey::uninstall(&update.package),
        "macports" => crate::providers::macports::uninstall(&update.package),
        #[cfg(target_os = "linux")]
        "linux" => crate::providers::linux_system::uninstall(update),
        #[cfg(target_os = "linux")]
        "flatpak" => crate::providers::flatpak::uninstall(&update.package),
        #[cfg(target_os = "linux")]
        "snap" => crate::providers::snap::uninstall(&update.package),
        "npm" | "nvm" | "cargo" | "pip" | "pipx" | "gem" | "go" => {
            crate::ecosystems::uninstall_host(update)
        }
        _ => Err(ProviderError::Unsupported),
    }
}

/// Lower number wins when several providers offer an update for one app.
pub(super) fn provider_priority(provider: &str) -> u8 {
    match provider {
        "roblox" | "brew" | "winget" => 0,
        "scoop" | "chocolatey" | "macports" | "msstore" | "appstore" | "linux" | "flatpak"
        | "snap" => 1,
        "sparkle" => 2,
        "github" => 3,
        "wsl" => 4,
        "drivers" | "windows-update" | "macos-update" | "firmware" | "flatpak-runtime" => 5,
        "npm" | "nvm" | "cargo" | "pip" | "pipx" | "gem" | "go" => 6,
        _ => 9,
    }
}
