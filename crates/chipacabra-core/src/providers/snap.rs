//! Snap package updates on Linux hosts.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::model::{
    AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, Scope,
};
use crate::providers::{Provider, ProviderCheck, ProviderError};
use crate::version::AppVersion;

/// Provider identifier.
pub(crate) const PROVIDER_ID: &str = "snap";

/// Timeout for listing installed snaps and available updates.
const LIST_TIMEOUT: Duration = Duration::from_secs(120);

/// Timeout for refreshing or removing one snap.
const UPDATE_TIMEOUT: Duration = Duration::from_mins(15);

/// One installed snap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InstalledSnap {
    /// Snap name.
    pub(crate) name: String,
    /// Installed version.
    pub(crate) version: Option<String>,
}

/// One snap with an available refresh.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SnapUpdate {
    /// Snap name.
    pub(crate) name: String,
    /// Version offered by the store.
    pub(crate) available: String,
}

/// Provider for Snap packages.
#[derive(Debug, Clone, Copy, Default)]
pub struct Snap;

impl Provider for Snap {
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
        let by_name: BTreeMap<&str, &InstalledSnap> = installed
            .iter()
            .map(|item| (item.name.as_str(), item))
            .collect();
        let mut found = ProviderCheck::default();
        for item in updates {
            let Some(installed) = by_name.get(item.name.as_str()) else {
                continue;
            };
            let app = scanned_or_new(apps, installed);
            found.updates.push(AppUpdate {
                app,
                package: item.name,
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
        refresh(&update.package)
    }
}

/// Treats a missing `snap` binary as "nothing to update".
fn empty_on_missing(error: ProviderError) -> ProviderCheck {
    match error {
        ProviderError::Unavailable(_) => ProviderCheck::default(),
        other => ProviderCheck::failed(other),
    }
}

/// Lists installed snaps.
pub(crate) fn installed() -> Result<Vec<InstalledSnap>, ProviderError> {
    let output = crate::providers::process::run_command("snap", &["list"], LIST_TIMEOUT)?;
    if !output.status.success() {
        return Err(crate::system::failed("snap list", &output));
    }
    Ok(parse_installed(&crate::text::decode_console(
        &output.stdout,
    )))
}

/// Lists snaps with available updates.
pub(crate) fn available_updates() -> Result<Vec<SnapUpdate>, ProviderError> {
    let output =
        crate::providers::process::run_command("snap", &["refresh", "--list"], LIST_TIMEOUT)?;
    if !output.status.success() {
        return Err(crate::system::failed("snap refresh --list", &output));
    }
    Ok(parse_updates(&crate::text::decode_console(&output.stdout)))
}

/// Enriches scanned desktop entries with snap versions and adds missing snaps.
pub(crate) fn apply_installed(apps: &mut Vec<InstalledApp>) {
    let Ok(installed) = installed() else {
        return;
    };
    for item in installed {
        if let Some(existing) = apps
            .iter_mut()
            .find(|app| app.meta.snap_name.as_deref() == Some(item.name.as_str()))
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

/// Application row for a snap without a desktop entry.
fn installed_row(item: InstalledSnap) -> InstalledApp {
    InstalledApp {
        entry_id: EntryId::new(format!("snap:{}", item.name)),
        name: item.name.clone(),
        publisher: None,
        version: item.version.as_deref().map(AppVersion::parse),
        reported_versions: ReportedVersions {
            installer: item.version,
            executable: None,
        },
        source: InstallSource::Snap,
        install: InstallInfo::default(),
        uninstall: None,
        meta: AppMeta {
            snap_name: Some(item.name),
            ..AppMeta::default()
        },
    }
}

/// Reuses the scanned application row when one already represents the snap.
fn scanned_or_new(apps: &[InstalledApp], installed: &InstalledSnap) -> InstalledApp {
    let entry_id = format!("snap:{}", installed.name);
    apps.iter()
        .find(|app| app.entry_id.as_str() == entry_id)
        .cloned()
        .unwrap_or_else(|| installed_row(installed.clone()))
}

/// Refreshes one snap as root, non-interactively.
pub(crate) fn refresh(name: &str) -> Result<(), ProviderError> {
    check_name(name)?;
    let output = crate::linux_privilege::run_root("snap", &["refresh", name], &[], UPDATE_TIMEOUT)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(crate::system::failed("snap refresh", &output))
    }
}

/// Removes one snap as root.
pub(crate) fn uninstall(name: &str) -> Result<(), ProviderError> {
    check_name(name)?;
    let output = crate::linux_privilege::run_root("snap", &["remove", name], &[], UPDATE_TIMEOUT)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(crate::system::failed("snap remove", &output))
    }
}

/// Command preview for removing one snap.
pub(crate) fn uninstall_preview(name: &str) -> String {
    format!("sudo snap remove {name}")
}

/// Rejects unsafe snap names.
fn check_name(name: &str) -> Result<(), ProviderError> {
    if valid_name(name) {
        Ok(())
    } else {
        Err(ProviderError::Unavailable(format!(
            "snap: invalid package name {name:?}"
        )))
    }
}

/// Whether a snap name is safe to pass as an argument.
pub(crate) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && !name.starts_with('-')
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.')
        })
}

/// Parses `snap list` rows, skipping the header.
fn parse_installed(text: &str) -> Vec<InstalledSnap> {
    let mut items: Vec<InstalledSnap> = text
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let name = fields.next()?;
            let version = fields.next()?;
            valid_name(name).then(|| InstalledSnap {
                name: name.to_owned(),
                version: (!version.is_empty()).then(|| version.to_owned()),
            })
        })
        .collect();
    items.sort_by(|left, right| left.name.cmp(&right.name));
    items.dedup_by(|later, earlier| later.name == earlier.name);
    items
}

/// Parses `snap refresh --list` rows, skipping the header.
fn parse_updates(text: &str) -> Vec<SnapUpdate> {
    let mut items: Vec<SnapUpdate> = text
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let name = fields.next()?;
            let version = fields.next()?;
            (valid_name(name) && !version.is_empty()).then(|| SnapUpdate {
                name: name.to_owned(),
                available: version.to_owned(),
            })
        })
        .collect();
    items.sort_by(|left, right| left.name.cmp(&right.name));
    items.dedup_by(|later, earlier| later.name == earlier.name);
    items
}

#[cfg(test)]
mod tests {
    use super::{InstalledSnap, SnapUpdate, parse_installed, parse_updates, valid_name};

    #[test]
    fn parses_snap_lists() {
        let installed = parse_installed(
            "Name     Version   Rev   Tracking  Publisher  Notes\n\
             firefox  127.0     4455  latest/stable  mozilla  -\n\
             core22   20240510  1500  latest/stable  canonical  base\n",
        );
        assert_eq!(
            installed,
            vec![
                InstalledSnap {
                    name: "core22".to_owned(),
                    version: Some("20240510".to_owned()),
                },
                InstalledSnap {
                    name: "firefox".to_owned(),
                    version: Some("127.0".to_owned()),
                },
            ]
        );
        let updates = parse_updates(
            "Name     Version  Rev   Channel  Publisher  Size  Notes\n\
             firefox  128.0    4600  latest/stable  mozilla  250MB  -\n\
             bad! 1.0\n",
        );
        assert_eq!(
            updates,
            vec![SnapUpdate {
                name: "firefox".to_owned(),
                available: "128.0".to_owned(),
            }]
        );
    }

    #[test]
    fn validates_snap_names() {
        assert!(valid_name("firefox"));
        assert!(valid_name("core22"));
        assert!(!valid_name("--classic"));
        assert!(!valid_name("bad name"));
    }
}
