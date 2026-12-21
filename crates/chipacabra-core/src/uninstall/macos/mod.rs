//! macOS uninstall planning and cleanup.
//!
//! macOS has no registry, so leftovers are discovered by bundle identifier and
//! application name across the user and system `Library` folders, containers,
//! launch agents/daemons, temporary directories and installer receipts. A plan
//! is shown to the user first; only the selected items are removed.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::UninstallError;
use crate::model::{InstallSource, InstalledApp};

/// Timeout for a native uninstaller (`brew uninstall`).
const UNINSTALL_TIMEOUT: Duration = Duration::from_mins(15);

/// Timeout for helper commands.
const TOOL_TIMEOUT: Duration = Duration::from_secs(30);

/// Timeout for looking up cask metadata.
const BREW_INFO_TIMEOUT: Duration = Duration::from_secs(30);

/// Maximum number of entries walked while sizing one leftover.
const MAX_SIZE_ENTRIES: usize = 5000;

/// Category of a leftover item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeftoverKind {
    /// Caches folder.
    Cache,
    /// Preferences plist or directory.
    Preferences,
    /// Application support data.
    AppData,
    /// Sandbox container.
    Container,
    /// Group container (possibly shared).
    GroupContainer,
    /// Application scripts.
    Scripts,
    /// Saved application state.
    SavedState,
    /// HTTP storage.
    HttpStorage,
    /// `WebKit` data.
    Webkit,
    /// Logs and crash reports.
    Log,
    /// User launch agent.
    LaunchAgent,
    /// System launch agent or daemon.
    LaunchDaemon,
    /// Privileged helper tool.
    PrivilegedHelper,
    /// Temporary files.
    Temp,
    /// Installer receipt (`pkgutil`).
    Receipt,
    /// Privacy permission entries (TCC).
    Permissions,
    /// Anything else discovered through a cask zap stanza.
    Other,
}

impl LeftoverKind {
    /// Identifier used in localization keys.
    pub fn message_key(self) -> &'static str {
        match self {
            Self::Cache => "cache",
            Self::Preferences => "preferences",
            Self::AppData => "app_data",
            Self::Container => "container",
            Self::GroupContainer => "group_container",
            Self::Scripts => "scripts",
            Self::SavedState => "saved_state",
            Self::HttpStorage => "http_storage",
            Self::Webkit => "webkit",
            Self::Log => "log",
            Self::LaunchAgent => "launch_agent",
            Self::LaunchDaemon => "launch_daemon",
            Self::PrivilegedHelper => "privileged_helper",
            Self::Temp => "temp",
            Self::Receipt => "receipt",
            Self::Permissions => "permissions",
            Self::Other => "other",
        }
    }

    /// Default human-readable group title.
    pub fn label(self) -> &'static str {
        match self {
            Self::Cache => "Caches",
            Self::Preferences => "Preferences",
            Self::AppData => "Application Support",
            Self::Container => "Container",
            Self::GroupContainer => "Group Container",
            Self::Scripts => "Application Scripts",
            Self::SavedState => "Saved State",
            Self::HttpStorage => "HTTP Storage",
            Self::Webkit => "WebKit",
            Self::Log => "Logs",
            Self::LaunchAgent => "Launch Agent",
            Self::LaunchDaemon => "Launch Daemon",
            Self::PrivilegedHelper => "Privileged Helper",
            Self::Temp => "Temporary Files",
            Self::Receipt => "Installer Receipt",
            Self::Permissions => "Privacy Permissions",
            Self::Other => "Other Files",
        }
    }
}

/// One removable leftover item shown in the confirmation preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeftoverItem {
    /// Stable identifier: a filesystem path, `receipt:<pkgid>` or `tcc:<bundle>`.
    pub id: String,
    /// Filesystem path for file items.
    pub path: Option<PathBuf>,
    /// Category of the item.
    pub kind: LeftoverKind,
    /// Short title to group items by.
    pub label: String,
    /// Size in bytes (0 when unknown or not a file).
    pub size: u64,
    /// Whether deleting the item may affect other applications.
    pub risky: bool,
    /// Whether the item is checked by default.
    pub enabled: bool,
    /// Whether deleting the item requires administrator rights.
    pub requires_admin: bool,
    /// Extra warning shown next to the item.
    pub note: Option<String>,
}

impl LeftoverItem {
    /// Builds a file-system item.
    fn file(path: PathBuf, kind: LeftoverKind, risky: bool, requires_admin: bool) -> Self {
        // Only walk folders that are normally local and small; sandbox
        // containers and app data can live on cloud/special mounts where
        // readdir blocks, so their exact size is left at zero.
        let walkable = matches!(
            kind,
            LeftoverKind::Cache
                | LeftoverKind::Log
                | LeftoverKind::Temp
                | LeftoverKind::Preferences
        );
        let size = if path.is_file() || walkable {
            path_size(&path)
        } else {
            0
        };
        Self {
            id: path.to_string_lossy().into_owned(),
            path: Some(path),
            kind,
            label: kind.label().to_owned(),
            size,
            risky,
            enabled: !risky,
            requires_admin,
            note: risky.then(|| "May be shared with other apps".to_owned()),
        }
    }

    /// Builds a non-file action item (receipt or permission reset).
    fn action(id: String, kind: LeftoverKind, requires_admin: bool, note: &str) -> Self {
        Self {
            id,
            path: None,
            kind,
            label: kind.label().to_owned(),
            size: 0,
            risky: false,
            enabled: true,
            requires_admin,
            note: Some(note.to_owned()),
        }
    }
}

/// Preview of what uninstalling one application will remove.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UninstallPlan {
    /// Display name.
    pub name: String,
    /// Bundle identifier when the app is a macOS bundle.
    pub bundle_id: Option<String>,
    /// Application bundle path that will be removed.
    pub bundle_path: Option<PathBuf>,
    /// Uninstall method: `brew`, `cask`, `appstore`, `pkg` or `manual`.
    pub method: String,
    /// Human-readable native uninstall command, when one runs.
    pub command: Option<String>,
    /// Optional leftovers with default selection.
    pub items: Vec<LeftoverItem>,
    /// Whether any enabled item requires administrator rights.
    pub admin_required: bool,
    /// General notes and warnings.
    pub notes: Vec<String>,
}

/// Result of executing a macOS uninstall.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CleanupOutcome {
    /// Native uninstall command that was run.
    pub command: Option<String>,
    /// Files and directories removed.
    pub removed_paths: Vec<PathBuf>,
    /// Installer receipts forgotten.
    pub forgotten_receipts: Vec<String>,
    /// Launchd services stopped.
    pub stopped_services: Vec<String>,
    /// Whether privacy permissions were reset.
    pub reset_permissions: bool,
    /// Paths that could not be removed.
    pub kept_paths: Vec<PathBuf>,
    /// Best-effort cleanup warnings.
    pub warnings: Vec<String>,
}

mod cleanup;
mod helpers;
mod scan;

#[cfg(test)]
use cleanup::execute_in;
use helpers::{bundle_identifier, collect_cask_zap};
use scan::{
    MacEnv, collect_launch_items, collect_library_leftovers, collect_receipts_and_permissions,
    collect_temp_leftovers, path_size,
};

/// Plans cleanup for one application.
pub fn plan(app: &InstalledApp) -> UninstallPlan {
    plan_in(app, &MacEnv::current())
}

/// Executes cleanup for the selected item ids.
///
/// # Errors
/// Returns [`UninstallError`] when the native uninstaller fails.
pub fn execute(
    app: &InstalledApp,
    selected_ids: &[String],
) -> Result<CleanupOutcome, UninstallError> {
    let mut session = crate::quarantine::Session::new(&app.name).ok();
    let result = cleanup::execute_in_with(app, &MacEnv::current(), selected_ids, &mut session);
    if let Some(session) = session
        && let Err(error) = session.finish()
    {
        let _ = error;
    }
    result
}

/// Builds the uninstall plan against a specific environment.
fn plan_in(app: &InstalledApp, env: &MacEnv) -> UninstallPlan {
    let bundle_path = app
        .meta
        .bundle_path
        .clone()
        .or_else(|| {
            app.install.location.clone().filter(|path| {
                path.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
            })
        })
        .filter(|path| path.is_dir());
    let bundle_id = app
        .meta
        .bundle_id
        .clone()
        .or_else(|| bundle_path.as_deref().and_then(bundle_identifier));
    let mut items = Vec::new();
    let mut seen = BTreeSet::new();
    let mut notes = Vec::new();

    collect_cask_zap(app, env, &mut items, &mut seen, &mut notes);
    if let Some(bundle_id) = bundle_id.as_deref() {
        collect_library_leftovers(app, env, bundle_id, &mut items, &mut seen);
    }
    collect_launch_items(app, env, bundle_id.as_deref(), &mut items, &mut seen);
    collect_temp_leftovers(app, env, bundle_id.as_deref(), &mut items, &mut seen);
    collect_receipts_and_permissions(app, bundle_id.as_deref(), &mut items, &mut seen);

    if bundle_path.is_none() && app.meta.formula.is_none() && app.meta.cask_token.is_none() {
        notes.push("No application bundle was found on disk".to_owned());
    }

    let (method, command) = if let Some(formula) = app.meta.formula.as_deref() {
        ("brew".to_owned(), Some(format!("brew uninstall {formula}")))
    } else if let Some(token) = app.meta.cask_token.as_deref() {
        (
            "cask".to_owned(),
            Some(format!("brew uninstall --cask {token}")),
        )
    } else if app.source == InstallSource::MacAppStore {
        ("appstore".to_owned(), None)
    } else if app.source == InstallSource::PkgInstaller || !app.meta.receipts.is_empty() {
        ("pkg".to_owned(), None)
    } else {
        ("manual".to_owned(), None)
    };
    items.sort_by(|left, right| {
        left.kind
            .label()
            .cmp(right.kind.label())
            .then_with(|| left.id.cmp(&right.id))
    });
    let admin_required = items.iter().any(|item| item.enabled && item.requires_admin);
    UninstallPlan {
        name: app.name.clone(),
        bundle_id,
        bundle_path,
        method,
        command,
        items,
        admin_required,
        notes,
    }
}

/// Adds an item unless its id was already collected.
pub(super) fn push_item(
    items: &mut Vec<LeftoverItem>,
    seen: &mut BTreeSet<String>,
    item: LeftoverItem,
) {
    if seen.insert(item.id.clone()) {
        items.push(item);
    }
}

#[cfg(test)]
mod tests;
