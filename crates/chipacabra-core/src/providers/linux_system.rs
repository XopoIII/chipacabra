//! Updates for packages installed by the Linux distribution's package manager.

use crate::model::{
    AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, Scope,
};
use crate::providers::{Provider, ProviderCheck, ProviderError};
use crate::system::{self, InstalledSystemPackage, PackageManager, PackageUpdate, Target};
use crate::version::AppVersion;

/// Provider identifier for host system packages.
pub(crate) const PROVIDER_ID: &str = "linux";

/// Provider for `apt`, `dnf`, `pacman` and `zypper` packages on the host.
#[derive(Debug, Clone, Copy, Default)]
pub struct LinuxSystem;

impl Provider for LinuxSystem {
    fn id(&self) -> &'static str {
        PROVIDER_ID
    }

    fn check(&self, _apps: &[InstalledApp]) -> ProviderCheck {
        check_system()
    }

    fn update(&self, update: &AppUpdate) -> Result<(), ProviderError> {
        let mut ignore = crate::progress::ignore;
        self.update_with_progress(update, &mut ignore)
    }

    fn update_with_progress(
        &self,
        update: &AppUpdate,
        progress: crate::progress::ProgressSink<'_>,
    ) -> Result<(), ProviderError> {
        if !update.scope.is_host() {
            return Err(ProviderError::Unsupported);
        }
        let manager = update
            .source
            .as_deref()
            .and_then(PackageManager::parse)
            .ok_or_else(|| {
                ProviderError::Unavailable(format!(
                    "linux: missing package manager for {}",
                    update.app.name
                ))
            })?;
        manager.update_with_progress(&Target::Host, &update.package, progress)
    }
}

/// Detects the package managers available on this host.
pub(crate) fn managers() -> Result<Vec<PackageManager>, ProviderError> {
    system::detect(&Target::Host)
}

/// Checks every detected manager for upgradable packages.
pub(crate) fn check_system() -> ProviderCheck {
    let mut found = ProviderCheck::default();
    let detected = match managers() {
        Ok(detected) => detected,
        Err(error) => return ProviderCheck::failed(error),
    };
    for manager in detected {
        match manager.check(&Target::Host) {
            Ok(items) => found
                .updates
                .extend(items.into_iter().map(|item| build_update(manager, item))),
            Err(error) => found
                .errors
                .push(system::context_error(&Target::Host, manager, error)),
        }
    }
    sort_updates(&mut found.updates);
    found
}

/// Lists every installed system package as an inventory row.
pub(crate) fn installed_packages() -> Vec<AppUpdate> {
    let mut packages = Vec::new();
    let Ok(detected) = managers() else {
        return packages;
    };
    for manager in detected {
        let Ok(items) = manager.installed(&Target::Host) else {
            continue;
        };
        packages.extend(items.into_iter().map(|item| system_package(manager, item)));
    }
    sort_updates(&mut packages);
    packages
}

/// Sorts updates deterministically by manager, package and entry id.
fn sort_updates(updates: &mut [AppUpdate]) {
    updates.sort_by(|left, right| {
        left.source
            .cmp(&right.source)
            .then_with(|| left.package.cmp(&right.package))
            .then_with(|| left.app.entry_id.cmp(&right.app.entry_id))
    });
}

/// Builds one update entry for an upgradable system package.
fn build_update(manager: PackageManager, item: PackageUpdate) -> AppUpdate {
    let name = system::display_name(manager, &item.package);
    let app = app_row(
        manager,
        &item.package,
        &name,
        item.installed.as_deref(),
        item.installed.as_deref(),
    );
    AppUpdate {
        app,
        package: item.package,
        available: item.available,
        provider: PROVIDER_ID.to_owned(),
        source: Some(manager.as_str().to_owned()),
        current_released: None,
        available_released: None,
        release_notes: None,
        release_url: None,
        scope: Scope::Host,
    }
}

/// Builds one inventory entry for an installed system package.
fn system_package(manager: PackageManager, item: InstalledSystemPackage) -> AppUpdate {
    let name = system::display_name(manager, &item.package);
    let app = app_row(
        manager,
        &item.package,
        &name,
        Some(&item.version),
        Some(&item.version),
    );
    AppUpdate {
        app,
        package: item.package,
        available: item.version,
        provider: PROVIDER_ID.to_owned(),
        source: Some(manager.as_str().to_owned()),
        current_released: None,
        available_released: None,
        release_notes: None,
        release_url: None,
        scope: Scope::Host,
    }
}

/// Builds the shared application row for a system package.
fn app_row(
    manager: PackageManager,
    package: &str,
    name: &str,
    version: Option<&str>,
    installer: Option<&str>,
) -> InstalledApp {
    InstalledApp {
        entry_id: EntryId::new(format!("linux:{}:{package}", manager.as_str())),
        name: name.to_owned(),
        publisher: None,
        version: version.map(AppVersion::parse),
        reported_versions: ReportedVersions {
            installer: installer.map(str::to_owned),
            executable: None,
        },
        source: InstallSource::SystemPackage,
        install: InstallInfo::default(),
        uninstall: None,
        meta: AppMeta {
            linux_package: Some(package.to_owned()),
            ..AppMeta::default()
        },
    }
}

/// Uninstalls one host system package update row.
pub(crate) fn uninstall(update: &AppUpdate) -> Result<(), ProviderError> {
    let manager = update
        .source
        .as_deref()
        .and_then(PackageManager::parse)
        .ok_or_else(|| {
            ProviderError::Unavailable(format!(
                "linux: missing package manager for {}",
                update.app.name
            ))
        })?;
    manager.uninstall(&Target::Host, &update.package)
}

/// Command preview for uninstalling one host system package.
pub(crate) fn uninstall_preview(update: &AppUpdate) -> Result<String, String> {
    let manager = update
        .source
        .as_deref()
        .and_then(PackageManager::parse)
        .ok_or_else(|| "the system package has no package manager".to_owned())?;
    if !system::valid_package_name(&update.package) {
        return Err(format!("invalid package name {:?}", update.package));
    }
    Ok(format!(
        "sudo {}",
        manager.uninstall_display(&update.package)
    ))
}

#[cfg(test)]
mod tests {
    use super::{PROVIDER_ID, build_update, system_package};
    use crate::model::{InstallSource, Scope};
    use crate::system::{InstalledSystemPackage, PackageManager, PackageUpdate};

    #[test]
    fn builds_host_update_rows() {
        let update = build_update(
            PackageManager::Apt,
            PackageUpdate {
                package: "curl".to_owned(),
                installed: Some("8.5.0".to_owned()),
                available: "8.5.1".to_owned(),
            },
        );
        assert_eq!(update.provider, PROVIDER_ID);
        assert_eq!(update.source.as_deref(), Some("apt"));
        assert_eq!(update.package, "curl");
        assert_eq!(update.scope, Scope::Host);
        assert_eq!(update.app.source, InstallSource::SystemPackage);
        assert_eq!(update.app.entry_id.as_str(), "linux:apt:curl");
    }

    #[test]
    fn builds_inventory_rows_with_installed_version() {
        let item = system_package(
            PackageManager::Pacman,
            InstalledSystemPackage {
                package: "bash".to_owned(),
                version: "5.2.037-1".to_owned(),
            },
        );
        assert_eq!(item.available, "5.2.037-1");
        assert_eq!(item.scope, Scope::Host);
        assert_eq!(item.source.as_deref(), Some("pacman"));
    }
}
