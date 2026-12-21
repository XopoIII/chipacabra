//! The WSL update provider.

use crate::model::{
    AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, Scope,
};
use crate::providers::{Provider, ProviderCheck, ProviderError};
use crate::version::AppVersion;

use super::distros::wsl2_distros;
use super::managers::{self, PackageManager, PackageUpdate};

/// Provider for packages installed inside WSL2 distributions.
#[derive(Debug, Clone, Copy, Default)]
pub struct Wsl;

impl Provider for Wsl {
    fn id(&self) -> &'static str {
        "wsl"
    }

    fn check(&self, _apps: &[InstalledApp]) -> ProviderCheck {
        check_distros()
    }

    fn update(&self, update: &AppUpdate) -> Result<(), ProviderError> {
        let Scope::Wsl { distro } = &update.scope else {
            return Err(ProviderError::Unsupported);
        };
        let manager = update.source.as_deref().ok_or_else(|| {
            ProviderError::Unavailable(format!("wsl {}: missing package manager", update.app.name))
        })?;
        if let Some(package_manager) = PackageManager::parse(manager) {
            return package_manager.update(distro, &update.package);
        }
        super::ecosystems::update(distro, manager, update)
    }
}

/// Checks every WSL2 distribution, collecting partial failures.
fn check_distros() -> ProviderCheck {
    let mut found = ProviderCheck::default();
    for distro in wsl2_distros() {
        let detected = match managers::detect(&distro) {
            Ok(managers) => managers,
            Err(error) => {
                found
                    .errors
                    .push(ProviderError::Unavailable(format!("wsl {distro}: {error}")));
                continue;
            }
        };
        for manager in detected {
            match manager.check(&distro) {
                Ok(items) => {
                    found.updates.extend(
                        items
                            .into_iter()
                            .map(|item| build_update(&distro, manager, item)),
                    );
                }
                Err(error) => found
                    .errors
                    .push(managers::context_error(&distro, manager, error)),
            }
        }
        let ecosystems = super::ecosystems::check(&distro);
        found.updates.extend(ecosystems.updates);
        found.errors.extend(ecosystems.errors);
    }
    found.updates.sort_by(|left, right| {
        left.scope
            .cmp(&right.scope)
            .then_with(|| left.source.cmp(&right.source))
            .then_with(|| left.package.cmp(&right.package))
            .then_with(|| left.app.entry_id.cmp(&right.app.entry_id))
    });
    let (leftovers, leftover_errors) = super::leftovers::scan();
    found.leftovers.extend(leftovers);
    found.errors.extend(leftover_errors);
    found
}

/// Builds one update entry for a package inside `distro`.
fn build_update(distro: &str, manager: PackageManager, item: PackageUpdate) -> AppUpdate {
    let name = managers::display_name(manager, &item.package);
    let app = InstalledApp {
        entry_id: EntryId::new(format!(
            "wsl:{distro}:{}:{}",
            manager.as_str(),
            item.package
        )),
        name,
        publisher: None,
        version: item.installed.as_deref().map(AppVersion::parse),
        reported_versions: ReportedVersions {
            installer: item.installed.clone(),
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
        available: item.available,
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

#[cfg(test)]
mod tests {
    use super::{PackageManager, PackageUpdate, build_update};
    use crate::model::{InstallSource, Scope};

    #[test]
    fn builds_distro_scoped_updates() {
        let update = build_update(
            "Ubuntu",
            PackageManager::Apt,
            PackageUpdate {
                package: "curl".to_owned(),
                installed: Some("8.5.0".to_owned()),
                available: "8.5.1".to_owned(),
            },
        );
        assert_eq!(update.app.entry_id.as_str(), "wsl:Ubuntu:apt:curl");
        assert_eq!(update.provider, "wsl");
        assert_eq!(update.source.as_deref(), Some("apt"));
        assert_eq!(update.app.source, InstallSource::WslPackage);
        assert_eq!(
            update.scope,
            Scope::Wsl {
                distro: "Ubuntu".to_owned()
            }
        );
    }
}
