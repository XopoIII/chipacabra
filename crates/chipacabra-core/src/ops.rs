//! Update operations shared by the CLI and the TUI.

use crate::cache;
use crate::config::Profile;
use crate::leftovers::Leftover;
use crate::model::{AppUpdate, InstalledApp};
use crate::providers::Provider;
use crate::providers::ProviderError;
#[cfg(target_os = "macos")]
use crate::providers::appstore::AppStore;
#[cfg(target_os = "macos")]
use crate::providers::brew::Brew;
#[cfg(windows)]
use crate::providers::chocolatey::Chocolatey;
#[cfg(windows)]
use crate::providers::drivers::Drivers;
use crate::providers::github::Github;
#[cfg(target_os = "macos")]
use crate::providers::macports::MacPorts;
#[cfg(windows)]
use crate::providers::msstore::MsStore;
#[cfg(windows)]
use crate::providers::roblox::Roblox;
#[cfg(windows)]
use crate::providers::scoop::Scoop;
#[cfg(target_os = "macos")]
use crate::providers::sparkle::Sparkle;
#[cfg(windows)]
use crate::providers::winget::Winget;
use crate::scan::normalize;
#[cfg(windows)]
use crate::wsl::Wsl;

mod check;
mod check_stages;
#[cfg(windows)]
mod coverage;
mod learn;
mod remove;
mod up_to_date;

pub use check::{
    check, check_host_with_progress, check_with_progress, check_wsl, check_wsl_with_progress,
};
#[cfg(test)]
use check::{split_inventory, split_skipped};
#[cfg(test)]
use check_stages::collect;
pub use learn::{
    LearnError, LearnResult, PackageCandidate, UnmanagedApp, learn_github, learn_package,
    parse_repo_ref, preview_github, search_github, search_winget, unmanaged_apps,
    unmanaged_apps_with_updates, unmanaged_details, unmanaged_reason, unmanaged_reason_message,
};
pub use remove::uninstall_update;
#[cfg(test)]
use up_to_date::up_to_date_apps;
pub use up_to_date::{UpToDateApp, managed_app_source};

/// Outcome of checking every configured provider.
#[derive(Debug, Default)]
pub struct CheckReport {
    /// Updates offered, sorted deterministically by name and package.
    pub updates: Vec<AppUpdate>,
    /// Updates withheld because their offered version is skipped in the profile.
    pub skipped: Vec<AppUpdate>,
    /// Managed applications with no active or skipped update.
    pub up_to_date: Vec<UpToDateApp>,
    /// Providers that failed while checking.
    pub errors: Vec<ProviderError>,
    /// Orphaned uninstall entries and broken shortcuts that can be cleaned up.
    pub leftovers: Vec<Leftover>,
    /// Installed applications no provider or rule knows how to update.
    pub unmanaged: Vec<InstalledApp>,
    /// Installed packages inside WSL2 distributions, including up-to-date ones.
    pub wsl_packages: Vec<AppUpdate>,
    /// Installed Linux system packages on the host, including up-to-date ones.
    pub system_packages: Vec<AppUpdate>,
    /// Policy hints keyed by [`crate::model::update_key`].
    pub hints: std::collections::BTreeMap<String, crate::policy::UpdateHints>,
    /// Advisory comparison keyed by [`crate::model::update_key`].
    pub security: std::collections::BTreeMap<String, crate::osv::SecurityInfo>,
    /// Non-fatal lookup warnings.
    pub warnings: Vec<String>,
}

/// Installs one update through the provider that offers it.
///
/// # Errors
/// Returns [`ProviderError`] when no provider knows the update or the
/// installation command fails.
pub fn install(profile: &Profile, update: &AppUpdate) -> Result<(), ProviderError> {
    let mut ignore = crate::progress::ignore;
    install_with_progress(profile, update, &mut ignore)
}

/// Installs one update while reporting its download and installation phases.
///
/// # Errors
/// Returns [`ProviderError`] when no provider knows the update or the
/// installation command fails.
pub fn install_with_progress(
    profile: &Profile,
    update: &AppUpdate,
    progress: crate::progress::ProgressSink<'_>,
) -> Result<(), ProviderError> {
    progress(crate::progress::ProgressEvent::stage(
        crate::progress::InstallStage::Preparing,
    ));
    match update.provider.as_str() {
        #[cfg(windows)]
        "winget" => Winget::default().update_with_progress(update, progress),
        #[cfg(windows)]
        "scoop" => Scoop.update_with_progress(update, progress),
        #[cfg(windows)]
        "chocolatey" => Chocolatey.update_with_progress(update, progress),
        #[cfg(windows)]
        "msstore" => MsStore::default().update_with_progress(update, progress),
        #[cfg(windows)]
        "roblox" => Roblox::new().update_with_progress(update, progress),
        #[cfg(target_os = "macos")]
        "brew" => Brew.update_with_progress(update, progress),
        #[cfg(target_os = "macos")]
        "macports" => MacPorts.update_with_progress(update, progress),
        #[cfg(target_os = "macos")]
        "appstore" => AppStore::new(cache::cache_dir()).update_with_progress(update, progress),
        #[cfg(target_os = "macos")]
        "sparkle" => Sparkle::new(cache::cache_dir()).update_with_progress(update, progress),
        "github" => github_provider(profile).update_with_progress(update, progress),
        #[cfg(target_os = "linux")]
        "linux" => {
            crate::providers::linux_system::LinuxSystem.update_with_progress(update, progress)
        }
        #[cfg(target_os = "linux")]
        "flatpak" => crate::providers::flatpak::Flatpak.update_with_progress(update, progress),
        #[cfg(target_os = "linux")]
        "snap" => crate::providers::snap::Snap.update_with_progress(update, progress),
        #[cfg(windows)]
        "wsl" => Wsl.update_with_progress(update, progress),
        #[cfg(windows)]
        "drivers" => Drivers.update_with_progress(update, progress),
        #[cfg(windows)]
        "windows-update" => {
            crate::providers::windows_update::WindowsUpdate.update_with_progress(update, progress)
        }
        #[cfg(target_os = "macos")]
        "macos-update" => {
            crate::providers::macos_update::MacOsUpdate.update_with_progress(update, progress)
        }
        #[cfg(target_os = "linux")]
        "firmware" => crate::providers::firmware::Firmware.update_with_progress(update, progress),
        #[cfg(target_os = "linux")]
        "flatpak-runtime" => {
            crate::providers::flatpak_runtime::FlatpakRuntime.update_with_progress(update, progress)
        }
        "npm" | "nvm" | "cargo" | "pip" | "pipx" | "gem" | "go" => {
            progress(crate::progress::ProgressEvent::stage(
                crate::progress::InstallStage::Installing,
            ));
            crate::ecosystems::update_host(update)
        }
        other => Err(ProviderError::Unavailable(format!(
            "unknown provider {other}"
        ))),
    }
}

/// Builds the GitHub provider from the profile's rules and environment token.
pub fn github_provider(profile: &Profile) -> Github {
    let rules = profile
        .apps
        .iter()
        .filter(|rule| rule.provider == "github")
        .cloned()
        .collect();
    let token = crate::github_auth::resolve_token().map(|(token, _source)| token);
    Github::new(rules, cache::cache_dir(), token)
}

/// Command preview for uninstalling one provider-managed package.
pub fn uninstall_preview(update: &AppUpdate) -> Option<String> {
    #[cfg(target_os = "linux")]
    match update.provider.as_str() {
        "linux" => {
            return crate::providers::linux_system::uninstall_preview(update).ok();
        }
        "flatpak" => {
            return crate::providers::flatpak::valid_app_id(&update.package)
                .then(|| crate::providers::flatpak::uninstall_preview(&update.package));
        }
        "snap" => {
            return crate::providers::snap::valid_name(&update.package)
                .then(|| crate::providers::snap::uninstall_preview(&update.package));
        }
        _ => {}
    }
    crate::ecosystems::uninstall_preview(update)
}

/// Checks only winget and Microsoft Store rules for one application against
/// an existing scan.
pub fn check_package_app(
    profile: &Profile,
    apps: &[InstalledApp],
    name: &str,
) -> crate::providers::ProviderCheck {
    #[cfg(windows)]
    {
        let mut found = Winget::new(profile).check_for_app(apps, name);
        let store = MsStore::new(profile).check_for_app(apps, name);
        found.updates.extend(store.updates);
        found.errors.extend(store.errors);
        found.leftovers.extend(store.leftovers);
        found
    }
    #[cfg(not(windows))]
    {
        let _ = (profile, apps, name);
        crate::providers::ProviderCheck::default()
    }
}

/// Checks only the GitHub rules for one application against an existing scan.
///
/// This is used after adding a source or restoring a skipped version so other
/// providers and applications do not have to be rescanned.
pub fn check_github_app(
    profile: &Profile,
    apps: &[InstalledApp],
    name: &str,
) -> crate::providers::ProviderCheck {
    let normalized = normalize::name(name);
    let rules = profile
        .apps
        .iter()
        .filter(|rule| {
            rule.provider == "github"
                && rule.distro.is_none()
                && normalize::name(&rule.name) == normalized
        })
        .cloned()
        .collect();
    let token = crate::github_auth::resolve_token().map(|(token, _source)| token);
    Github::new(rules, cache::cache_dir(), token).check(apps)
}

#[cfg(test)]
mod tests;
