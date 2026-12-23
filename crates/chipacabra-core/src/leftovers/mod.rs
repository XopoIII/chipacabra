//! Leftover cleanup candidates: orphaned uninstall entries and broken shortcuts.
//!
//! Orphaned entries come from the Windows scanner when every recorded install
//! path is gone. Broken shortcuts are `.lnk` files whose target no longer
//! exists. Both can be cleaned without running an uninstaller.

#[cfg(any(target_os = "macos", windows, test))]
mod assess;
mod autostart;
#[cfg(target_os = "linux")]
mod linux;
mod orphans;
mod shortcuts;

use std::collections::BTreeSet;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::model::InstalledApp;
use crate::scan;
use crate::scan::normalize;
use crate::uninstall;

/// What kind of leftover an item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LeftoverKind {
    /// A stale uninstall registry entry whose application files are gone.
    OrphanedApp,
    /// A `.lnk` shortcut whose target file no longer exists.
    BrokenShortcut,
    /// A removed package inside a WSL distribution whose configuration remains.
    WslResidualConfig,
    /// A dependency inside a WSL distribution that nothing requires anymore.
    WslOrphanedPackage,
    /// An autostart entry (`LaunchAgent` or Windows `Run` value) pointing at a missing program.
    OrphanedAutostart,
    /// Application data whose owning application is no longer installed (review only).
    OrphanedData,
    /// A removed Linux package whose configuration files remain.
    LinuxResidualConfig,
    /// A Linux dependency that no installed package requires anymore.
    LinuxOrphanedPackage,
}

/// How risky removing a leftover is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LeftoverRisk {
    /// Strong evidence the item belongs to nothing installed.
    #[default]
    Safe,
    /// Heuristic match; review before removing.
    Review,
    /// May be shared with other applications.
    Risky,
}

/// One leftover item shown to the user for cleanup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Leftover {
    /// Stable identifier passed back when cleaning this item.
    pub id: String,
    /// Kind of leftover.
    pub kind: LeftoverKind,
    /// Human-readable name.
    pub name: String,
    /// Explanation of what was left behind.
    pub detail: String,
    /// File or directory to remove, when the item is a filesystem leftover.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,
    /// Why the scanner believes this is a leftover.
    #[serde(default)]
    pub reason: String,
    /// Approximate size in bytes, when known.
    #[serde(default)]
    pub size_bytes: u64,
    /// How safe it is to remove the item.
    #[serde(default)]
    pub risk: LeftoverRisk,
    /// Keyed description for localized GUI presentations.
    #[serde(skip)]
    pub detail_message: Option<crate::i18n::TextMessage>,
    /// Keyed reason for localized GUI presentations.
    #[serde(skip)]
    pub reason_message: Option<crate::i18n::TextMessage>,
}

/// Result of cleaning one leftover.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LeftoverOutcome {
    /// Display name of the cleaned item.
    pub name: String,
    /// Files and directories that were removed.
    pub removed_paths: Vec<PathBuf>,
    /// Registry keys that were removed.
    pub removed_registry_keys: Vec<String>,
    /// Packages removed by a package manager (for example inside WSL).
    pub removed_packages: Vec<String>,
    /// Informational follow-up for successful cleanup (for example undo hint).
    pub notes: Vec<String>,
    /// Best-effort cleanup warnings.
    pub warnings: Vec<String>,
}

/// Collects orphaned uninstall entries from `apps` and broken Windows shortcuts.
pub fn scan(apps: &[InstalledApp]) -> Vec<Leftover> {
    let orphan_names: BTreeSet<String> = apps
        .iter()
        .filter(|app| app.meta.orphaned)
        .map(|app| normalize::name(&app.name))
        .collect();
    let mut items: Vec<Leftover> = apps
        .iter()
        .filter(|app| app.meta.orphaned)
        .map(orphan_leftover)
        .collect();
    // Shortcuts named after an orphaned app are removed together with that app.
    items.extend(
        shortcuts::scan()
            .into_iter()
            .filter(|item| !orphan_names.contains(&normalize::name(&item.name))),
    );
    items.extend(autostart::scan());
    items.extend(orphans::scan(apps));
    #[cfg(target_os = "linux")]
    items.extend(linux::scan());
    items.sort_by(|left, right| {
        left.kind
            .cmp(&right.kind)
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
            .then_with(|| left.id.cmp(&right.id))
    });
    items
}

/// Cleans one leftover by id, re-checking that it still exists first.
///
/// Risky leftovers are refused; use [`clean_with`] after explicit confirmation.
///
/// # Errors
/// Returns an error message when the leftover no longer exists, requires
/// explicit confirmation or removing it fails.
pub fn clean(id: &str) -> Result<LeftoverOutcome, String> {
    clean_with(id, false)
}

/// Cleans one leftover, optionally allowing an explicitly confirmed risky item.
///
/// # Errors
/// Returns an error message when the leftover no longer exists, requires
/// explicit confirmation or removing it fails.
pub fn clean_with(id: &str, allow_risky: bool) -> Result<LeftoverOutcome, String> {
    if id.starts_with("wsl:") {
        #[cfg(windows)]
        {
            return crate::wsl::clean_leftover(id);
        }
        #[cfg(not(windows))]
        {
            return Err("WSL is only available on Windows".to_owned());
        }
    }
    if id.starts_with("linux:") {
        #[cfg(target_os = "linux")]
        {
            return linux::clean(id);
        }
        #[cfg(not(target_os = "linux"))]
        {
            return Err("Linux package leftovers are only available on Linux".to_owned());
        }
    }
    if id.starts_with("registry:") {
        let apps = scan::installed_apps();
        let app = apps
            .into_iter()
            .find(|app| app.meta.orphaned && format!("registry:{}", app.entry_id) == id)
            .ok_or_else(|| "leftover was not found; refresh the list".to_owned())?;
        let name = app.name.clone();
        let outcome = uninstall::cleanup_orphan(&app).map_err(|error| error.to_string())?;
        return Ok(LeftoverOutcome {
            name,
            removed_paths: outcome.removed_paths,
            removed_registry_keys: outcome.removed_registry_keys,
            removed_packages: Vec::new(),
            notes: Vec::new(),
            warnings: outcome.warnings,
        });
    }
    if id.starts_with("shortcut:") {
        return shortcuts::clean(id);
    }
    if id.starts_with("autostart:") {
        return autostart::clean(id);
    }
    if id.starts_with("orphandata:") {
        return orphans::clean(id, allow_risky);
    }
    Err("unknown leftover".to_owned())
}

/// Moves one file or directory into quarantine; never deletes it directly.
pub(super) fn quarantine_remove(name: &str, path: &std::path::Path) -> Result<(), String> {
    let mut session = crate::quarantine::Session::new(name).map_err(|error| error.to_string())?;
    session
        .quarantine_path(path)
        .map_err(|error| error.to_string())?;
    session.finish().map_err(|error| error.to_string())?;
    Ok(())
}

/// Builds the leftover row for one orphaned uninstall entry.
fn orphan_leftover(app: &InstalledApp) -> Leftover {
    let missing = app
        .install
        .location
        .clone()
        .or_else(|| app.install.executable.clone());
    let reason_text = "The uninstall entry remains but its recorded files no longer exist";
    let reason_message = crate::i18n::TextMessage::new("leftover.reason.orphanedApp", reason_text);
    let (detail, detail_message) = missing.map_or_else(
        || {
            (
                "Uninstall entry left behind; its files are gone".to_owned(),
                crate::i18n::TextMessage::new(
                    "leftover.detail.uninstallEntry",
                    "Uninstall entry left behind; its files are gone",
                ),
            )
        },
        |path| {
            let path_text = path.display().to_string();
            let detail = format!("Uninstall entry left behind; {path_text} is gone");
            let message =
                crate::i18n::TextMessage::new("leftover.detail.uninstallEntryPath", detail.clone())
                    .with_param("path", path_text);
            (detail, message)
        },
    );
    Leftover {
        id: format!("registry:{}", app.entry_id),
        kind: LeftoverKind::OrphanedApp,
        name: app.name.clone(),
        detail,
        path: app.install.location.clone(),
        reason: reason_text.to_owned(),
        size_bytes: 0,
        risk: LeftoverRisk::Safe,
        detail_message: Some(detail_message),
        reason_message: Some(reason_message),
    }
}

#[cfg(test)]
mod tests {
    use super::{LeftoverKind, clean, orphan_leftover};
    use crate::model::{
        AppMeta, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions,
    };
    use std::path::PathBuf;

    fn orphan_app(name: &str, location: Option<&str>) -> InstalledApp {
        let meta = AppMeta {
            orphaned: true,
            ..AppMeta::default()
        };
        InstalledApp {
            entry_id: EntryId::new("windows-registry:hklm\\uninstall\\gone"),
            name: name.to_owned(),
            publisher: None,
            version: None,
            reported_versions: ReportedVersions::default(),
            source: InstallSource::WindowsRegistry,
            install: InstallInfo {
                location: location.map(PathBuf::from),
                executable: None,
                exe: None,
            },
            uninstall: None,
            meta,
        }
    }

    #[test]
    fn builds_orphan_rows_with_a_missing_path() {
        let item = orphan_leftover(&orphan_app("Gone App", Some(r"C:\Gone")));
        assert_eq!(item.kind, LeftoverKind::OrphanedApp);
        assert_eq!(item.id, "registry:windows-registry:hklm\\uninstall\\gone");
        assert_eq!(item.name, "Gone App");
        assert!(item.detail.contains(r"C:\Gone"));
        let plain = orphan_leftover(&orphan_app("Plain", None));
        assert_eq!(
            plain.detail,
            "Uninstall entry left behind; its files are gone"
        );
    }

    #[test]
    fn rejects_unknown_leftover_ids() {
        assert!(clean("weird:thing").is_err());
    }
}
