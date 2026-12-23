//! The WSL update provider.

use crate::model::{
    AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, Scope,
};
use crate::providers::{Provider, ProviderCheck, ProviderError};
use crate::version::AppVersion;

use super::distros::wsl2_distros;
use crate::system::{self, PackageManager, PackageUpdate, Target};

/// Provider for packages installed inside WSL2 distributions.
#[derive(Debug, Clone, Copy, Default)]
pub struct Wsl;

impl Provider for Wsl {
    fn id(&self) -> &'static str {
        "wsl"
    }

    fn check(&self, _apps: &[InstalledApp]) -> ProviderCheck {
        check_distros(&mut |_, _| {})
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
        let Scope::Wsl { distro } = &update.scope else {
            return Err(ProviderError::Unsupported);
        };
        let manager = update.source.as_deref().ok_or_else(|| {
            ProviderError::Unavailable(format!("wsl {}: missing package manager", update.app.name))
        })?;
        if let Some(package_manager) = PackageManager::parse(manager) {
            return package_manager.update_with_progress(
                &Target::wsl(distro),
                &update.package,
                progress,
            );
        }
        super::ecosystems::update_with_progress(distro, manager, update, progress)
    }
}

/// Checks every WSL2 distribution, reporting the current stage and percentage.
pub(crate) fn check_with_progress<F>(mut progress: F) -> ProviderCheck
where
    F: FnMut(&str, u8),
{
    check_distros(&mut progress)
}

/// Checks every WSL2 distribution, collecting partial failures.
fn check_distros<F>(progress: &mut F) -> ProviderCheck
where
    F: FnMut(&str, u8),
{
    let mut found = ProviderCheck::default();
    progress("Looking for WSL2 distributions", 2);
    let distros = wsl2_distros();
    if distros.is_empty() {
        progress("No WSL2 distributions found", 80);
    }
    let total = distros.len();
    for (index, distro) in distros.iter().enumerate() {
        let start = u8::try_from(5 + index * 74 / total).unwrap_or(5);
        let end = u8::try_from(5 + (index + 1) * 74 / total).unwrap_or(79);
        progress(&format!("Inspecting WSL2 distribution {distro}"), start);
        let target = Target::wsl(distro);
        let detected = match system::detect(&target) {
            Ok(managers) => managers,
            Err(error) => {
                found
                    .errors
                    .push(ProviderError::Unavailable(format!("wsl {distro}: {error}")));
                continue;
            }
        };
        let step_count = detected.len() + super::ecosystems::MANAGERS.len();
        let span = usize::from(end.saturating_sub(start)).max(1);
        let stage_percent = |completed: usize| -> u8 {
            let value = usize::from(start) + span * completed / step_count.max(1);
            u8::try_from(value.min(95)).unwrap_or(95)
        };
        let mut completed = 0usize;
        for manager in detected {
            progress(
                &format!("Checking {distro}: {} packages", manager.as_str()),
                stage_percent(completed),
            );
            completed += 1;
            match manager.check(&target) {
                Ok(items) => {
                    found.updates.extend(
                        items
                            .into_iter()
                            .map(|item| build_update(distro, manager, item)),
                    );
                }
                Err(error) => found
                    .errors
                    .push(system::context_error(&target, manager, error)),
            }
        }
        let ecosystems = {
            let mut stage = completed;
            super::ecosystems::check_with_progress(distro, |manager| {
                progress(
                    &format!("Checking {distro}: {manager} packages"),
                    stage_percent(stage),
                );
                stage += 1;
            })
        };
        found.updates.extend(ecosystems.updates);
        found.errors.extend(ecosystems.errors);
    }
    progress("Checking WSL2 leftovers", 84);
    let (leftovers, leftover_errors) = super::leftovers::scan();
    found.leftovers.extend(leftovers);
    found.errors.extend(leftover_errors);
    progress("Sorting WSL2 results", 90);
    found.updates.sort_by(|left, right| {
        left.scope
            .cmp(&right.scope)
            .then_with(|| left.source.cmp(&right.source))
            .then_with(|| left.package.cmp(&right.package))
            .then_with(|| left.app.entry_id.cmp(&right.app.entry_id))
    });
    found
}

/// Builds one update entry for a package inside `distro`.
fn build_update(distro: &str, manager: PackageManager, item: PackageUpdate) -> AppUpdate {
    let name = system::display_name(manager, &item.package);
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
