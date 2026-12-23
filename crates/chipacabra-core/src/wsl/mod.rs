//! Updates for packages installed inside WSL2 distributions.
//!
//! WSL distributions are discovered from the per-user Lxss registry key.
//! Supported package managers are probed inside each distribution and queried
//! non-interactively through `wsl.exe`; installs run as root without a
//! password prompt.

mod distros;
mod ecosystems;
pub(crate) mod exec;
mod github;
mod inventory;
mod leftovers;
pub(crate) mod maintenance;
mod progress;
mod provider;

use crate::config::AppRule;
use crate::leftovers::LeftoverOutcome;
use crate::model::{AppUpdate, InstalledApp};
use crate::providers::ProviderError;
use crate::system::{PackageManager, Target};

pub(crate) use exec::{run_observed_script, run_wsl_command, run_wsl_script};
pub(crate) use inventory::installed_packages;
pub use provider::Wsl;
pub(crate) use provider::check_with_progress;

/// Returns the preview command that uninstalls one WSL package.
///
/// # Errors
/// Returns an error when the manager is unknown or the package name is unsafe.
pub fn uninstall_plan(distro: &str, manager: &str, package: &str) -> Result<String, String> {
    let manager = PackageManager::parse(manager)
        .ok_or_else(|| format!("unknown WSL package manager {manager:?}"))?;
    if !crate::system::valid_package_name(package) {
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
    let manager = PackageManager::parse(manager)
        .ok_or_else(|| format!("unknown WSL package manager {manager:?}"))?;
    manager
        .uninstall(&Target::wsl(distro), package)
        .map_err(|error| error.to_string())
}

/// Builds the uninstall preview for one full WSL update row.
///
/// Handles both OS package managers and language ecosystems.
///
/// # Errors
/// Returns an error when the manager is unknown or the package cannot be removed.
pub fn uninstall_plan_for(distro: &str, update: &AppUpdate) -> Result<String, String> {
    let manager = update
        .source
        .as_deref()
        .ok_or_else(|| "the WSL package has no package manager".to_owned())?;
    if PackageManager::parse(manager).is_some() {
        return uninstall_plan(distro, manager, &update.package);
    }
    if manager == "github" {
        return Err(format!(
            "GitHub-installed packages in {distro} are not removed automatically"
        ));
    }
    ecosystems::uninstall_preview(distro, manager, update)
        .ok_or_else(|| format!("unknown WSL package manager {manager:?}"))
}

/// Uninstalls one full WSL update row through its OS manager or ecosystem.
///
/// # Errors
/// Returns an error when the manager is unknown, the package is unsafe or the
/// removal command fails.
pub fn uninstall_update_for(distro: &str, update: &AppUpdate) -> Result<(), String> {
    let manager = update
        .source
        .as_deref()
        .ok_or_else(|| "the WSL package has no package manager".to_owned())?;
    if let Some(package_manager) = PackageManager::parse(manager) {
        if !crate::system::valid_package_name(&update.package) {
            return Err(format!("invalid package name {:?}", update.package));
        }
        return package_manager
            .uninstall(&Target::wsl(distro), &update.package)
            .map_err(|error| error.to_string());
    }
    ecosystems::uninstall(distro, manager, update).map_err(|error| error.to_string())
}

/// Installed ecosystem packages inside one distribution, for GitHub rules.
pub(crate) fn installed_apps_in(distro: &str) -> Vec<InstalledApp> {
    ecosystems::installed_apps(distro)
}

/// Installs a verified GitHub release asset inside one WSL distribution.
pub(crate) fn install_github_asset(
    distro: &str,
    asset_name: &str,
    bytes: &[u8],
    rule: &AppRule,
) -> Result<(), ProviderError> {
    github::install(distro, asset_name, bytes, rule)
}

/// Cleans one WSL leftover package by its leftover id.
///
/// # Errors
/// Returns an error when the leftover no longer exists or cleanup fails.
pub fn clean_leftover(id: &str) -> Result<LeftoverOutcome, String> {
    leftovers::clean(id)
}
