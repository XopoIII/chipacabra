//! Flatpak application updates on Linux hosts.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::model::{
    AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, Scope,
};
use crate::providers::{Provider, ProviderCheck, ProviderError};
use crate::version::AppVersion;

/// Provider identifier.
pub(crate) const PROVIDER_ID: &str = "flatpak";

/// Timeout for listing installed applications and available updates.
const LIST_TIMEOUT: Duration = Duration::from_secs(120);

/// Timeout for updating or removing one application.
const UPDATE_TIMEOUT: Duration = Duration::from_mins(15);

/// One installed Flatpak application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InstalledFlatpak {
    /// Application id, for example `org.gnome.Builder`.
    pub(crate) id: String,
    /// Display name as reported by Flatpak.
    pub(crate) name: String,
    /// Installed version, when Flatpak reports one.
    pub(crate) version: Option<String>,
}

/// One application with an available update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FlatpakUpdate {
    /// Application id.
    pub(crate) id: String,
    /// Version offered by the remote.
    pub(crate) available: String,
}

/// Provider for Flatpak applications.
#[derive(Debug, Clone, Copy, Default)]
pub struct Flatpak;

impl Provider for Flatpak {
    fn id(&self) -> &'static str {
        PROVIDER_ID
    }

    fn check(&self, apps: &[InstalledApp]) -> ProviderCheck {
        let installed = match installed() {
            Ok(items) => items,
            Err(error) => return empty_on_missing(error),
        };
        let updates = match available_updates() {
            Ok(items) => items,
            Err(error) => return empty_on_missing(error),
        };
        let by_id: BTreeMap<&str, &InstalledFlatpak> = installed
            .iter()
            .map(|item| (item.id.as_str(), item))
            .collect();
        let mut found = ProviderCheck::default();
        for item in updates {
            let Some(installed) = by_id.get(item.id.as_str()) else {
                continue;
            };
            let app = scanned_or_new(apps, installed);
            found.updates.push(AppUpdate {
                app,
                package: item.id,
                available: item.available,
                provider: PROVIDER_ID.to_owned(),
                source: None,
                current_released: None,
                available_released: None,
                release_notes: None,
                release_url: None,
                scope: Scope::Host,
            });
        }
        found
            .updates
            .sort_by(|left, right| left.package.cmp(&right.package));
        found
    }

    fn update(&self, update: &AppUpdate) -> Result<(), ProviderError> {
        update_application(&update.package)
    }
}

/// Treats a missing `flatpak` binary as "nothing to update".
fn empty_on_missing(error: ProviderError) -> ProviderCheck {
    match error {
        ProviderError::Unavailable(_) => ProviderCheck::default(),
        other => ProviderCheck::failed(other),
    }
}

/// Lists installed Flatpak applications.
pub(crate) fn installed() -> Result<Vec<InstalledFlatpak>, ProviderError> {
    let output = crate::providers::process::run_command(
        "flatpak",
        &["list", "--app", "--columns=application,name,version"],
        LIST_TIMEOUT,
    )?;
    if !output.status.success() {
        return Err(crate::system::failed("flatpak list", &output));
    }
    Ok(parse_installed(&crate::text::decode_console(
        &output.stdout,
    )))
}

/// Lists applications with updates available from their remotes.
pub(crate) fn available_updates() -> Result<Vec<FlatpakUpdate>, ProviderError> {
    let output = crate::providers::process::run_command(
        "flatpak",
        &[
            "remote-ls",
            "--app",
            "--updates",
            "--columns=application,version",
        ],
        LIST_TIMEOUT,
    )?;
    if !output.status.success() {
        return Err(crate::system::failed("flatpak remote-ls", &output));
    }
    Ok(parse_updates(&crate::text::decode_console(&output.stdout)))
}

/// Enriches scanned desktop entries with Flatpak versions and adds missing apps.
pub(crate) fn apply_installed(apps: &mut Vec<InstalledApp>) {
    let Ok(installed) = installed() else {
        return;
    };
    for item in installed {
        if let Some(existing) = apps
            .iter_mut()
            .find(|app| app.meta.flatpak_id.as_deref() == Some(item.id.as_str()))
        {
            if existing.version.is_none() {
                existing.version = item.version.as_deref().map(AppVersion::parse);
                existing.reported_versions.installer = item.version;
            }
        } else {
            apps.push(installed_row(item));
        }
    }
    apps.sort_by(|left, right| left.entry_id.cmp(&right.entry_id));
}

/// Application row for a Flatpak application without a desktop entry.
fn installed_row(item: InstalledFlatpak) -> InstalledApp {
    let row = InstalledFlatpak {
        version: item.version.clone(),
        ..item
    };
    InstalledApp {
        entry_id: EntryId::new(format!("flatpak:{}", row.id)),
        name: if row.name.is_empty() {
            row.id.clone()
        } else {
            row.name.clone()
        },
        publisher: None,
        version: row.version.as_deref().map(AppVersion::parse),
        reported_versions: ReportedVersions {
            installer: row.version,
            executable: None,
        },
        source: InstallSource::Flatpak,
        install: InstallInfo::default(),
        uninstall: None,
        meta: AppMeta {
            flatpak_id: Some(row.id),
            ..AppMeta::default()
        },
    }
}

/// Reuses the scanned application row when one already represents the app.
fn scanned_or_new(apps: &[InstalledApp], installed: &InstalledFlatpak) -> InstalledApp {
    let entry_id = format!("flatpak:{}", installed.id);
    apps.iter()
        .find(|app| app.entry_id.as_str() == entry_id)
        .cloned()
        .unwrap_or_else(|| installed_row(installed.clone()))
}

/// Updates one application non-interactively.
pub(crate) fn update_application(app_id: &str) -> Result<(), ProviderError> {
    if !valid_app_id(app_id) {
        return Err(ProviderError::Unavailable(format!(
            "flatpak: invalid application id {app_id:?}"
        )));
    }
    let output = crate::providers::process::run_command(
        "flatpak",
        &["update", "--noninteractive", "-y", app_id],
        UPDATE_TIMEOUT,
    )?;
    if output.status.success() {
        Ok(())
    } else {
        Err(crate::system::failed("flatpak update", &output))
    }
}

/// Removes one application non-interactively.
pub(crate) fn uninstall(app_id: &str) -> Result<(), ProviderError> {
    if !valid_app_id(app_id) {
        return Err(ProviderError::Unavailable(format!(
            "flatpak: invalid application id {app_id:?}"
        )));
    }
    let output = crate::providers::process::run_command(
        "flatpak",
        &["uninstall", "--noninteractive", "-y", app_id],
        UPDATE_TIMEOUT,
    )?;
    if output.status.success() {
        Ok(())
    } else {
        Err(crate::system::failed("flatpak uninstall", &output))
    }
}

/// Command preview for removing one application.
pub(crate) fn uninstall_preview(app_id: &str) -> String {
    format!("flatpak uninstall -y {app_id}")
}

/// Whether an application id is safe to pass as an argument.
pub(crate) fn valid_app_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 255
        && !id.starts_with('-')
        && id.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-')
        })
}

/// Parses `id<TAB>name<TAB>version` rows.
fn parse_installed(text: &str) -> Vec<InstalledFlatpak> {
    let mut items: Vec<InstalledFlatpak> = text
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let id = fields.next()?.trim();
            if !valid_app_id(id) {
                return None;
            }
            let name = fields.next().unwrap_or_default().trim().to_owned();
            let version = fields
                .next()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned);
            Some(InstalledFlatpak {
                id: id.to_owned(),
                name,
                version,
            })
        })
        .collect();
    items.sort_by(|left, right| left.id.cmp(&right.id));
    items.dedup_by(|later, earlier| later.id == earlier.id);
    items
}

/// Parses `id<TAB>version` rows.
fn parse_updates(text: &str) -> Vec<FlatpakUpdate> {
    let mut items: Vec<FlatpakUpdate> = text
        .lines()
        .filter_map(|line| {
            let (id, version) = line.split_once('\t')?;
            let id = id.trim();
            let version = version.trim();
            (valid_app_id(id) && !version.is_empty()).then(|| FlatpakUpdate {
                id: id.to_owned(),
                available: version.to_owned(),
            })
        })
        .collect();
    items.sort_by(|left, right| left.id.cmp(&right.id));
    items.dedup_by(|later, earlier| later.id == earlier.id);
    items
}

#[cfg(test)]
mod tests {
    use super::{FlatpakUpdate, InstalledFlatpak, parse_installed, parse_updates, valid_app_id};

    #[test]
    fn parses_flatpak_rows() {
        let installed = parse_installed(
            "org.gnome.Builder\tBuilder\t46.1\n\
             org.mozilla.firefox\tFirefox\t\n\
             -bad\tBad\t1\n",
        );
        assert_eq!(
            installed,
            vec![
                InstalledFlatpak {
                    id: "org.gnome.Builder".to_owned(),
                    name: "Builder".to_owned(),
                    version: Some("46.1".to_owned()),
                },
                InstalledFlatpak {
                    id: "org.mozilla.firefox".to_owned(),
                    name: "Firefox".to_owned(),
                    version: None,
                },
            ]
        );
        assert_eq!(
            parse_updates(
                "org.mozilla.firefox\t128.1\norg.gnome.Builder\t46.2\norg.gnome.Builder\n-bad\t1\n"
            ),
            vec![
                FlatpakUpdate {
                    id: "org.gnome.Builder".to_owned(),
                    available: "46.2".to_owned(),
                },
                FlatpakUpdate {
                    id: "org.mozilla.firefox".to_owned(),
                    available: "128.1".to_owned(),
                },
            ]
        );
    }

    #[test]
    fn validates_application_ids() {
        assert!(valid_app_id("org.gnome.Builder"));
        assert!(valid_app_id("com.example_app-2"));
        assert!(!valid_app_id(""));
        assert!(!valid_app_id("--user"));
        assert!(!valid_app_id("org.foo;rm"));
    }
}
