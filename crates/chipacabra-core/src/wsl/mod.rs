//! Updates for packages installed inside WSL2 distributions.
//!
//! WSL distributions are discovered from the per-user Lxss registry key.
//! Supported package managers are probed inside each distribution and queried
//! non-interactively through `wsl.exe`; installs run as root without a
//! password prompt.

mod distros;
mod exec;
mod leftovers;
mod managers;
mod provider;

use crate::leftovers::LeftoverOutcome;

pub use provider::Wsl;

/// Returns the preview command that uninstalls one WSL package.
///
/// # Errors
/// Returns an error when the manager is unknown or the package name is unsafe.
pub fn uninstall_plan(distro: &str, manager: &str, package: &str) -> Result<String, String> {
    let manager = managers::PackageManager::parse(manager)
        .ok_or_else(|| format!("unknown WSL package manager {manager:?}"))?;
    if !managers::valid_package_name(package) {
        return Err(format!("invalid package name {package:?}"));
    }
    Ok(format!(
        "wsl.exe -d {distro} -- {}",
        manager.uninstall_display(package)
    ))
}

/// Uninstalls one package inside a WSL2 distribution.
///
/// # Errors
/// Returns an error when the manager is unknown, the package name is unsafe or
/// the package manager command fails.
pub fn uninstall_package(distro: &str, manager: &str, package: &str) -> Result<(), String> {
    let manager = managers::PackageManager::parse(manager)
        .ok_or_else(|| format!("unknown WSL package manager {manager:?}"))?;
    manager
        .uninstall(distro, package)
        .map_err(|error| error.to_string())
}

/// Cleans one WSL leftover package by its leftover id.
///
/// # Errors
/// Returns an error when the leftover no longer exists or cleanup fails.
pub fn clean_leftover(id: &str) -> Result<LeftoverOutcome, String> {
    leftovers::clean(id)
}
