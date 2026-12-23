//! Installed package inventory inside WSL2 distributions.
//!
//! The inventory feeds the WSL2 section of the desktop **Apps** tab. Every
//! installed OS package and global ecosystem package is represented as an
//! [`AppUpdate`] with its installed version as `available`, so the GUI can
//! reuse the existing uninstall planning and batch execution paths.

use crate::model::{
    AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, Scope,
};
use crate::version::AppVersion;

use super::distros::wsl2_distros;
use super::ecosystems;
use crate::system::{self, InstalledSystemPackage, PackageManager, Target};

/// Lists all installed OS and ecosystem packages inside every WSL2 distribution.
pub(crate) fn installed_packages() -> Vec<AppUpdate> {
    let mut packages = Vec::new();
    for distro in wsl2_distros() {
        let target = Target::wsl(&distro);
        let Ok(managers) = system::detect(&target) else {
            continue;
        };
        for manager in managers {
            let Ok(items) = manager.installed(&target) else {
                continue;
            };
            packages.extend(
                items
                    .into_iter()
                    .map(|item| system_package(&distro, manager, item)),
            );
        }
        for app in ecosystems::installed_apps(&distro) {
            if let Some(package) = ecosystem_package(&distro, app) {
                packages.push(package);
            }
        }
    }
    packages.sort_by(|left, right| {
        left.scope
            .cmp(&right.scope)
            .then_with(|| left.source.cmp(&right.source))
            .then_with(|| left.package.cmp(&right.package))
            .then_with(|| left.app.entry_id.cmp(&right.app.entry_id))
    });
    packages
}

/// Builds an inventory entry for one OS package manager package.
fn system_package(
    distro: &str,
    manager: PackageManager,
    item: InstalledSystemPackage,
) -> AppUpdate {
    let name = system::display_name(manager, &item.package);
    let app = InstalledApp {
        entry_id: EntryId::new(format!(
            "wsl:{distro}:{}:{}",
            manager.as_str(),
            item.package
        )),
        name,
        publisher: None,
        version: Some(AppVersion::parse(&item.version)),
        reported_versions: ReportedVersions {
            installer: Some(item.version.clone()),
            executable: None,
        },
        source: InstallSource::WslPackage,
        install: InstallInfo::default(),
        uninstall: None,
        meta: AppMeta::default(),
    };
    AppUpdate {
        app,
        package: item.package,
        available: item.version,
        provider: "wsl".to_owned(),
        source: Some(manager.as_str().to_owned()),
        current_released: None,
        available_released: None,
        release_notes: None,
        release_url: None,
        scope: Scope::Wsl {
            distro: distro.to_owned(),
        },
    }
}

/// Builds an inventory entry for one installed ecosystem package.
fn ecosystem_package(distro: &str, app: InstalledApp) -> Option<AppUpdate> {
    let manager = app.meta.ecosystem.clone()?;
    let package = app
        .meta
        .ecosystem_package
        .clone()
        .unwrap_or_else(|| app.name.clone());
    let available = app.version.as_ref().map_or_default(ToString::to_string);
    Some(AppUpdate {
        app,
        package,
        available,
        provider: "wsl".to_owned(),
        source: Some(manager),
        current_released: None,
        available_released: None,
        release_notes: None,
        release_url: None,
        scope: Scope::Wsl {
            distro: distro.to_owned(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::system_package;
    use crate::model::Scope;
    use crate::system::{InstalledSystemPackage, PackageManager};

    #[test]
    fn builds_os_package_inventory_entries() {
        let item = system_package(
            "Ubuntu",
            PackageManager::Apt,
            InstalledSystemPackage {
                package: "curl".to_owned(),
                version: "8.5.0".to_owned(),
            },
        );
        assert_eq!(item.provider, "wsl");
        assert_eq!(item.source.as_deref(), Some("apt"));
        assert_eq!(item.package, "curl");
        assert_eq!(item.available, "8.5.0");
        assert_eq!(
            item.app.version.as_ref().map(ToString::to_string),
            Some("8.5.0".to_owned())
        );
        assert_eq!(
            item.scope,
            Scope::Wsl {
                distro: "Ubuntu".to_owned()
            }
        );
    }
}
