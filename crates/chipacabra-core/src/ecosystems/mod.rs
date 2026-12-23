//! Language package ecosystems checked on the host and inside WSL distributions.

#![cfg_attr(
    not(any(windows, target_os = "macos", target_os = "linux")),
    expect(
        dead_code,
        reason = "host ecosystem checks run only on Windows, macOS and Linux"
    )
)]

pub(crate) mod cargo;
pub(crate) mod command;
pub(crate) mod gem;
pub(crate) mod go;
pub(crate) mod npm;
pub(crate) mod nvm;
pub(crate) mod pip;
pub(crate) mod pipx;

use std::path::PathBuf;

use crate::model::{
    AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, Scope,
};
use crate::providers::{ProviderCheck, ProviderError};
use crate::version::AppVersion;

/// Host ecosystems in deterministic check order.
pub(crate) const HOST_ECOSYSTEMS: [&str; 7] = ["npm", "nvm", "cargo", "pip", "pipx", "gem", "go"];

/// One installed ecosystem package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InstalledPackage {
    /// Display name.
    pub(crate) name: String,
    /// Stable entry id including the ecosystem target.
    pub(crate) entry_id: String,
    /// Package identifier passed to update and uninstall commands.
    pub(crate) package: String,
    /// Installed version, when known.
    pub(crate) version: Option<String>,
    /// Variant such as an nvm Node version directory.
    pub(crate) target: Option<String>,
    /// Install directory, when known.
    pub(crate) location: Option<PathBuf>,
    /// Executable path, when known.
    pub(crate) executable: Option<PathBuf>,
}

/// One outdated ecosystem package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OutdatedPackage {
    /// Display name.
    pub(crate) name: String,
    /// Stable entry id including the ecosystem target.
    pub(crate) entry_id: String,
    /// Package identifier passed to update and uninstall commands.
    pub(crate) package: String,
    /// Installed version, when known.
    pub(crate) installed: Option<String>,
    /// Version the ecosystem offers.
    pub(crate) available: String,
    /// Variant such as an nvm Node version directory.
    pub(crate) target: Option<String>,
    /// Install directory, when known.
    pub(crate) location: Option<PathBuf>,
    /// Executable path, when known.
    pub(crate) executable: Option<PathBuf>,
}

/// Result of checking one ecosystem: partial updates and errors.
#[derive(Debug, Default)]
pub(crate) struct EcosystemCheck {
    /// Outdated packages found.
    pub(crate) updates: Vec<OutdatedPackage>,
    /// Non-fatal errors from the check.
    pub(crate) errors: Vec<ProviderError>,
}

/// Stable entry id for one package inside an ecosystem target.
pub(crate) fn package_entry_id(ecosystem: &str, target: Option<&str>, package: &str) -> String {
    match target {
        Some(target) => format!("{ecosystem}:{target}:{}", package.to_lowercase()),
        None => format!("{ecosystem}:{}", package.to_lowercase()),
    }
}

/// Installed packages for one ecosystem on the host.
fn installed_for(ecosystem: &str) -> Vec<InstalledPackage> {
    match ecosystem {
        "npm" => npm::installed(),
        "nvm" => nvm::installed(),
        "cargo" => cargo::installed(),
        "pip" => pip::installed(),
        "pipx" => pipx::installed(),
        "gem" => gem::installed(),
        "go" => go::installed(),
        _ => Vec::new(),
    }
}

/// Host applications discovered from all ecosystems.
pub(crate) fn installed_host_apps() -> Vec<InstalledApp> {
    let mut apps: Vec<InstalledApp> = HOST_ECOSYSTEMS
        .iter()
        .flat_map(|ecosystem| {
            installed_for(ecosystem)
                .into_iter()
                .map(|item| installed_app(ecosystem, item))
        })
        .collect();
    apps.sort_by(|left, right| left.entry_id.cmp(&right.entry_id));
    apps
}

/// Builds an inventory row for one installed ecosystem package.
fn installed_app(ecosystem: &str, item: InstalledPackage) -> InstalledApp {
    InstalledApp {
        entry_id: EntryId::new(item.entry_id),
        name: item.name,
        publisher: None,
        version: item.version.as_deref().map(AppVersion::parse),
        reported_versions: ReportedVersions {
            installer: item.version,
            executable: None,
        },
        source: InstallSource::PackageManager,
        install: InstallInfo {
            location: item.location,
            executable: item.executable,
            exe: None,
        },
        uninstall: None,
        meta: AppMeta {
            ecosystem: Some(ecosystem.to_owned()),
            ecosystem_package: Some(item.package),
            ecosystem_target: item.target,
            ..AppMeta::default()
        },
    }
}

/// Builds an update row for one outdated ecosystem package.
fn ecosystem_update(ecosystem: &str, item: OutdatedPackage) -> AppUpdate {
    let app = InstalledApp {
        entry_id: EntryId::new(item.entry_id),
        name: item.name,
        publisher: None,
        version: item.installed.as_deref().map(AppVersion::parse),
        reported_versions: ReportedVersions {
            installer: item.installed,
            executable: None,
        },
        source: InstallSource::PackageManager,
        install: InstallInfo {
            location: item.location,
            executable: item.executable,
            exe: None,
        },
        uninstall: None,
        meta: AppMeta {
            ecosystem: Some(ecosystem.to_owned()),
            ecosystem_package: Some(item.package.clone()),
            ecosystem_target: item.target,
            ..AppMeta::default()
        },
    };
    AppUpdate {
        app,
        package: item.package,
        available: item.available,
        provider: ecosystem.to_owned(),
        source: None,
        current_released: None,
        available_released: None,
        release_notes: None,
        release_url: None,
        scope: Scope::Host,
    }
}

/// Checks one host ecosystem for outdated packages.
pub(crate) fn check(ecosystem: &str) -> ProviderCheck {
    let checked = match ecosystem {
        "npm" => npm::check(),
        "nvm" => nvm::check(),
        "cargo" => cargo::check(),
        "pip" => pip::check(),
        "pipx" => pipx::check(),
        "gem" => gem::check(),
        "go" => go::check(),
        _ => EcosystemCheck::default(),
    };
    ProviderCheck {
        updates: checked
            .updates
            .into_iter()
            .map(|item| ecosystem_update(ecosystem, item))
            .collect(),
        errors: checked.errors,
        leftovers: Vec::new(),
        hints: std::collections::BTreeMap::new(),
    }
}

/// Updates one host ecosystem package.
pub(crate) fn update_host(update: &AppUpdate) -> Result<(), ProviderError> {
    match update.provider.as_str() {
        "npm" => npm::update(update),
        "nvm" => nvm::update(update),
        "cargo" => cargo::update(update),
        "pip" => pip::update(update),
        "pipx" => pipx::update(update),
        "gem" => gem::update(update),
        "go" => go::update(update),
        other => Err(ProviderError::Unavailable(format!(
            "unknown ecosystem {other}"
        ))),
    }
}

/// Uninstalls one host ecosystem package.
pub(crate) fn uninstall_host(update: &AppUpdate) -> Result<(), ProviderError> {
    match update.provider.as_str() {
        "npm" => npm::uninstall(update),
        "nvm" => nvm::uninstall(update),
        "cargo" => cargo::uninstall(update),
        "pip" => pip::uninstall(update),
        "pipx" => pipx::uninstall(update),
        "gem" => gem::uninstall(update),
        "go" => go::uninstall(update),
        other => Err(ProviderError::Unavailable(format!(
            "unknown ecosystem {other}"
        ))),
    }
}

/// Command preview for uninstalling one host ecosystem package.
pub(crate) fn uninstall_preview(update: &AppUpdate) -> Option<String> {
    match update.provider.as_str() {
        "npm" => npm::uninstall_preview(update),
        "nvm" => nvm::uninstall_preview(update),
        "cargo" => cargo::uninstall_preview(update),
        "pip" => pip::uninstall_preview(update),
        "pipx" => pipx::uninstall_preview(update),
        "gem" => gem::uninstall_preview(update),
        "go" => go::uninstall_preview(update),
        _ => None,
    }
}
