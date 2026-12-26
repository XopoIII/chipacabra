//! Flatpak runtime updates on Linux hosts.
//!
//! Runtimes such as `org.freedesktop.Platform` are operating-system
//! components, so they are offered in the System section rather than the
//! application update list.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::model::{
    AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, Scope,
};
use crate::providers::{Provider, ProviderCheck, ProviderError};
use crate::version::AppVersion;

/// Provider identifier stored in [`AppUpdate::provider`].
pub(crate) const PROVIDER_ID: &str = "flatpak-runtime";

/// Timeout for listing installed runtimes and available updates.
const LIST_TIMEOUT: Duration = Duration::from_secs(120);

/// Timeout for updating one runtime.
const UPDATE_TIMEOUT: Duration = Duration::from_mins(15);

/// One installed runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
struct InstalledRuntime {
    /// Full runtime reference (`application/arch/branch`).
    reference: String,
    /// Application id (`org.freedesktop.Platform`).
    application: String,
    /// Display name as reported by Flatpak.
    name: String,
    /// Installed version, when Flatpak reports one.
    version: Option<String>,
}

/// One runtime with an available update.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RuntimeUpdate {
    /// Full runtime reference.
    reference: String,
    /// Application id.
    application: String,
    /// Version offered by the remote.
    available: String,
}

/// Provider for Flatpak runtime updates.
#[derive(Debug, Clone, Copy, Default)]
pub struct FlatpakRuntime;

impl Provider for FlatpakRuntime {
    fn id(&self) -> &'static str {
        PROVIDER_ID
    }

    fn check(&self, _apps: &[InstalledApp]) -> ProviderCheck {
        let installed = match installed_runtimes() {
            Ok(items) => items,
            Err(error) => return missing_is_empty(error),
        };
        let updates = match available_runtime_updates() {
            Ok(items) => items,
            Err(error) => return missing_is_empty(error),
        };
        let by_ref: BTreeMap<&str, &InstalledRuntime> = installed
            .iter()
            .map(|item| (item.reference.as_str(), item))
            .collect();
        let mut found = ProviderCheck::default();
        for item in updates {
            let Some(installed) = by_ref.get(item.reference.as_str()) else {
                continue;
            };
            found.updates.push(build_update(installed, item));
        }
        found
            .updates
            .sort_by(|left, right| left.package.cmp(&right.package));
        found
    }

    fn update(&self, update: &AppUpdate) -> Result<(), ProviderError> {
        if !valid_reference(&update.package) {
            return Err(ProviderError::Unavailable(format!(
                "flatpak: invalid runtime reference {:?}",
                update.package
            )));
        }
        let output = crate::providers::process::run_command(
            "flatpak",
            &["update", "--noninteractive", "-y", &update.package],
            UPDATE_TIMEOUT,
        )?;
        if output.status.success() {
            Ok(())
        } else {
            Err(command_failed("flatpak update", &output))
        }
    }
}

/// Builds a provider error from a failed Flatpak command.
fn command_failed(program: &str, output: &std::process::Output) -> ProviderError {
    ProviderError::CommandFailed {
        program: program.to_owned(),
        status: output.status.to_string(),
        stderr: crate::text::decode_console(&output.stderr)
            .trim()
            .to_owned(),
    }
}

/// Treats a missing `flatpak` binary as "nothing to update".
fn missing_is_empty(error: ProviderError) -> ProviderCheck {
    match error {
        ProviderError::Unavailable(_) => ProviderCheck::default(),
        other => ProviderCheck::failed(other),
    }
}

/// Lists installed Flatpak runtimes.
fn installed_runtimes() -> Result<Vec<InstalledRuntime>, ProviderError> {
    let output = crate::providers::process::run_command(
        "flatpak",
        &[
            "list",
            "--runtime",
            "--columns=ref,application,name,version",
        ],
        LIST_TIMEOUT,
    )?;
    if !output.status.success() {
        return Err(command_failed("flatpak list", &output));
    }
    Ok(parse_installed(&crate::text::decode_console(
        &output.stdout,
    )))
}

/// Lists runtimes with updates available from their remotes.
fn available_runtime_updates() -> Result<Vec<RuntimeUpdate>, ProviderError> {
    let output = crate::providers::process::run_command(
        "flatpak",
        &[
            "remote-ls",
            "--runtime",
            "--updates",
            "--columns=ref,application,version",
        ],
        LIST_TIMEOUT,
    )?;
    if !output.status.success() {
        return Err(command_failed("flatpak remote-ls", &output));
    }
    Ok(parse_updates(&crate::text::decode_console(&output.stdout)))
}

/// Builds one system update row for a runtime.
fn build_update(installed: &InstalledRuntime, item: RuntimeUpdate) -> AppUpdate {
    let app = InstalledApp {
        entry_id: EntryId::new(format!("flatpak-runtime:{}", installed.reference)),
        name: if installed.name.is_empty() {
            installed.application.clone()
        } else {
            installed.name.clone()
        },
        publisher: Some("Flatpak".to_owned()),
        version: installed.version.as_deref().map(AppVersion::parse),
        reported_versions: ReportedVersions {
            installer: installed.version.clone(),
            executable: None,
        },
        source: InstallSource::Flatpak,
        install: InstallInfo::default(),
        uninstall: None,
        meta: AppMeta {
            flatpak_id: Some(installed.application.clone()),
            ..AppMeta::default()
        },
    };
    AppUpdate {
        app,
        package: item.reference,
        available: item.available,
        provider: PROVIDER_ID.to_owned(),
        source: None,
        current_released: None,
        available_released: None,
        release_notes: None,
        release_url: None,
        scope: Scope::Host,
    }
}

/// Parses `ref<TAB>application<TAB>name<TAB>version` rows.
fn parse_installed(text: &str) -> Vec<InstalledRuntime> {
    let mut items: Vec<InstalledRuntime> = text
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let reference = fields.next()?.trim();
            let application = fields.next().unwrap_or_default().trim();
            if !valid_reference(reference) || !valid_application(application) {
                return None;
            }
            let name = fields.next().unwrap_or_default().trim().to_owned();
            let version = fields
                .next()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned);
            Some(InstalledRuntime {
                reference: reference.to_owned(),
                application: application.to_owned(),
                name,
                version,
            })
        })
        .collect();
    items.sort_by(|left, right| left.reference.cmp(&right.reference));
    items.dedup_by(|later, earlier| later.reference == earlier.reference);
    items
}

/// Parses `ref<TAB>application<TAB>version` rows.
fn parse_updates(text: &str) -> Vec<RuntimeUpdate> {
    let mut items: Vec<RuntimeUpdate> = text
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let reference = fields.next()?.trim();
            let application = fields.next().unwrap_or_default().trim();
            let version = fields.next().unwrap_or_default().trim();
            (valid_reference(reference) && valid_application(application) && !version.is_empty())
                .then(|| RuntimeUpdate {
                    reference: reference.to_owned(),
                    application: application.to_owned(),
                    available: version.to_owned(),
                })
        })
        .collect();
    items.sort_by(|left, right| left.reference.cmp(&right.reference));
    items.dedup_by(|later, earlier| later.reference == earlier.reference);
    items
}

/// Whether `reference` is a safe Flatpak runtime reference (`id/arch/branch`).
fn valid_reference(reference: &str) -> bool {
    !reference.is_empty()
        && reference.len() <= 255
        && !reference.starts_with('-')
        && !reference.contains("..")
        && reference.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-' | '/')
        })
}

/// Whether `application` is a safe Flatpak application id.
fn valid_application(application: &str) -> bool {
    !application.is_empty()
        && application.len() <= 255
        && !application.starts_with('-')
        && application.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-')
        })
}

#[cfg(test)]
mod tests {
    use super::{PROVIDER_ID, build_update, parse_installed, parse_updates, valid_reference};
    use crate::model::UpdateOrigin;

    #[test]
    fn parses_runtime_rows_and_builds_system_updates() {
        let installed = parse_installed(
            "org.freedesktop.Platform/x86_64/24.08\torg.freedesktop.Platform\tFreedesktop Platform\t24.08.1\n\
             org.freedesktop.Platform.GL.default/x86_64/24.08\torg.freedesktop.Platform.GL.default\tGL Default\t24.08\n",
        );
        let updates = parse_updates(
            "org.freedesktop.Platform/x86_64/24.08\torg.freedesktop.Platform\t24.08.2\n",
        );
        assert_eq!(installed.len(), 2);
        assert_eq!(updates.len(), 1);
        let platform = installed
            .iter()
            .find(|item| item.reference == "org.freedesktop.Platform/x86_64/24.08")
            .expect("platform runtime");
        let row = build_update(platform, updates.into_iter().next().expect("update"));
        assert_eq!(row.provider, PROVIDER_ID);
        assert_eq!(row.package, "org.freedesktop.Platform/x86_64/24.08");
        assert_eq!(row.available, "24.08.2");
        assert_eq!(row.app.name, "Freedesktop Platform");
        assert_eq!(row.origin(), UpdateOrigin::System);
    }

    #[test]
    fn validates_runtime_references() {
        assert!(valid_reference("org.freedesktop.Platform/x86_64/24.08"));
        assert!(!valid_reference("-rf"));
        assert!(!valid_reference("org/../etc"));
        assert!(!valid_reference("bad ref"));
    }
}
