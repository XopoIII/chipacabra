//! Uninstall preview and cleanup commands shared with the webview.

use std::path::PathBuf;

use chipacabra_core::leftovers;
use chipacabra_core::model::AppUpdate;
#[cfg(not(target_os = "macos"))]
use chipacabra_core::uninstall;
#[cfg(any(not(target_os = "macos"), test))]
use chipacabra_core::uninstall::UninstallOutcome;
#[cfg(target_os = "macos")]
use chipacabra_core::uninstall::macos::{
    self as mac_uninstall, CleanupOutcome, LeftoverItem, LeftoverKind, UninstallPlan,
};
use serde::Serialize;
use tauri::State;

use crate::{AppState, update_key};

/// Summary of one uninstall run.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UninstallSummary {
    /// Update key of the application that was removed.
    key: String,
    /// Display name of the removed application.
    name: String,
    /// Uninstaller command line, when one was run.
    command: Option<String>,
    /// Files and directories that were deleted.
    removed_paths: Vec<String>,
    /// Registry keys that were deleted.
    removed_registry_keys: Vec<String>,
    /// Installer receipts forgotten with `pkgutil --forget`.
    forgotten_receipts: Vec<String>,
    /// Launchd services stopped before removing their plists.
    stopped_services: Vec<String>,
    /// Whether privacy permissions were reset with `tccutil`.
    reset_permissions: bool,
    /// Paths left in place because they were outside safe install roots.
    kept_paths: Vec<String>,
    /// Best-effort cleanup warnings.
    warnings: Vec<String>,
}

impl UninstallSummary {
    /// Builds the summary from a core uninstall outcome.
    #[cfg(any(not(target_os = "macos"), test))]
    pub(crate) fn from_outcome(key: String, name: &str, outcome: UninstallOutcome) -> Self {
        let list = |paths: Vec<PathBuf>| {
            paths
                .iter()
                .map(|path| path.display().to_string())
                .collect()
        };
        Self {
            key,
            name: name.to_owned(),
            command: outcome.command,
            removed_paths: list(outcome.removed_paths),
            removed_registry_keys: outcome.removed_registry_keys,
            forgotten_receipts: Vec::new(),
            stopped_services: Vec::new(),
            reset_permissions: false,
            kept_paths: list(outcome.kept_paths),
            warnings: outcome.warnings,
        }
    }

    /// Builds the summary from a macOS cleanup outcome.
    #[cfg(target_os = "macos")]
    fn from_cleanup(key: String, name: &str, outcome: CleanupOutcome) -> Self {
        let list = |paths: Vec<PathBuf>| {
            paths
                .iter()
                .map(|path| path.display().to_string())
                .collect()
        };
        Self {
            key,
            name: name.to_owned(),
            command: outcome.command,
            removed_paths: list(outcome.removed_paths),
            removed_registry_keys: Vec::new(),
            forgotten_receipts: outcome.forgotten_receipts,
            stopped_services: outcome.stopped_services,
            reset_permissions: outcome.reset_permissions,
            kept_paths: list(outcome.kept_paths),
            warnings: outcome.warnings,
        }
    }
}

/// One cleanup option shown in the uninstall preview.
#[cfg(target_os = "macos")]
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LeftoverView {
    /// Stable item id passed back when confirming.
    id: String,
    /// Filesystem path for file items.
    path: Option<String>,
    /// Item category.
    kind: LeftoverKind,
    /// Group title.
    label: String,
    /// Size in bytes.
    size: u64,
    /// Whether deleting may affect other apps.
    risky: bool,
    /// Checked by default.
    enabled: bool,
    /// Needs administrator authorization.
    requires_admin: bool,
    /// Optional warning.
    note: Option<String>,
}

#[cfg(target_os = "macos")]
impl From<LeftoverItem> for LeftoverView {
    fn from(item: LeftoverItem) -> Self {
        Self {
            id: item.id,
            path: item.path.map(|path| path.display().to_string()),
            kind: item.kind,
            label: item.label,
            size: item.size,
            risky: item.risky,
            enabled: item.enabled,
            requires_admin: item.requires_admin,
            note: item.note,
        }
    }
}

/// Preview of a macOS uninstall.
#[cfg(target_os = "macos")]
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UninstallPlanView {
    /// Display name.
    name: String,
    /// Bundle identifier.
    bundle_id: Option<String>,
    /// Application bundle path.
    bundle_path: Option<String>,
    /// Uninstall method.
    method: String,
    /// Native command preview.
    command: Option<String>,
    /// Optional leftovers.
    items: Vec<LeftoverView>,
    /// Whether any enabled item needs admin rights.
    admin_required: bool,
    /// General notes.
    notes: Vec<String>,
}

#[cfg(target_os = "macos")]
impl From<UninstallPlan> for UninstallPlanView {
    fn from(plan: UninstallPlan) -> Self {
        Self {
            name: plan.name,
            bundle_id: plan.bundle_id,
            bundle_path: plan.bundle_path.map(|path| path.display().to_string()),
            method: plan.method,
            command: plan.command,
            items: plan.items.into_iter().map(LeftoverView::from).collect(),
            admin_required: plan.admin_required,
            notes: plan.notes,
        }
    }
}

/// Finds a cached update by its key.
fn cached_update(state: &State<'_, AppState>, key: &str) -> Result<AppUpdate, String> {
    let cached = state
        .updates
        .lock()
        .map_err(|_| "update cache is poisoned".to_owned())?;
    cached
        .iter()
        .find(|update| update_key(update) == key)
        .cloned()
        .ok_or_else(|| "unknown application; run a check first".to_owned())
}

/// Rejects host uninstall requests for packages inside WSL.
pub(crate) fn ensure_host(update: &AppUpdate) -> Result<(), String> {
    if update.scope.is_host() {
        Ok(())
    } else {
        Err("uninstalling packages inside WSL is not supported".to_owned())
    }
}

/// Summary of cleaning one leftover item.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LeftoverSummary {
    /// Display name of the cleaned item.
    name: String,
    /// Files, directories and registry keys that were removed.
    removed: Vec<String>,
    /// Best-effort cleanup warnings.
    warnings: Vec<String>,
}

/// Cleans one orphaned uninstall entry or broken shortcut.
#[tauri::command]
pub(crate) async fn clean_leftover(id: String) -> Result<LeftoverSummary, String> {
    let outcome = tauri::async_runtime::spawn_blocking(move || leftovers::clean(&id))
        .await
        .map_err(|error| format!("cleanup task failed: {error}"))??;
    let mut removed: Vec<String> = outcome
        .removed_paths
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    removed.extend(
        outcome
            .removed_registry_keys
            .into_iter()
            .map(|key| format!("registry: {key}")),
    );
    Ok(LeftoverSummary {
        name: outcome.name,
        removed,
        warnings: outcome.warnings,
    })
}

/// Preview of a non-macOS uninstall.
#[cfg(not(target_os = "macos"))]
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PortablePlanView {
    /// Display name.
    name: String,
    /// Bundle identifier, always absent outside macOS.
    bundle_id: Option<String>,
    /// Install location, when known.
    bundle_path: Option<String>,
    /// Uninstall method.
    method: String,
    /// Native command preview.
    command: Option<String>,
    /// There is no selectable leftover checklist outside macOS.
    items: Vec<serde_json::Value>,
    /// Whether administrator authorisation is requested in the preview.
    admin_required: bool,
    /// General notes.
    notes: Vec<String>,
    /// Whether leftovers are cleaned up automatically after uninstalling.
    auto_cleanup: bool,
}

/// Builds the uninstall preview for a host application outside macOS.
#[cfg(not(target_os = "macos"))]
pub(crate) fn portable_plan(update: &AppUpdate) -> Result<PortablePlanView, String> {
    let command = uninstall::plan::plan_command(&update.app)
        .map_err(|error| error.to_string())?
        .map(|plan| plan.display());
    let method = if command.is_some() {
        "Windows uninstaller"
    } else {
        "Install directory cleanup"
    };
    Ok(PortablePlanView {
        name: update.app.name.clone(),
        bundle_id: None,
        bundle_path: update
            .app
            .install
            .location
            .as_ref()
            .map(|path| path.display().to_string()),
        method: method.to_owned(),
        command,
        items: Vec::new(),
        admin_required: false,
        notes: vec![
            "The uninstaller runs and leftover files and shortcuts are cleaned up automatically."
                .to_owned(),
        ],
        auto_cleanup: true,
    })
}

/// Builds the uninstall preview for one offered application.
#[tauri::command]
pub(crate) async fn plan_uninstall(
    key: String,
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    #[cfg(target_os = "macos")]
    {
        let update = cached_update(&state, &key)?;
        ensure_host(&update)?;
        let plan = tauri::async_runtime::spawn_blocking(move || mac_uninstall::plan(&update.app))
            .await
            .map_err(|error| format!("uninstall plan task failed: {error}"))?;
        serde_json::to_value(UninstallPlanView::from(plan))
            .map_err(|error| format!("cannot serialize uninstall plan: {error}"))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let update = cached_update(&state, &key)?;
        ensure_host(&update)?;
        let plan = portable_plan(&update)?;
        serde_json::to_value(plan)
            .map_err(|error| format!("cannot serialize uninstall plan: {error}"))
    }
}

/// Uninstalls one offered application and cleans up the selected leftovers.
#[tauri::command]
pub(crate) async fn uninstall_app(
    key: String,
    selected: Option<Vec<String>>,
    state: State<'_, AppState>,
) -> Result<UninstallSummary, String> {
    let update = cached_update(&state, &key)?;
    ensure_host(&update)?;
    let name = update.app.name.clone();
    let summary_key = key.clone();
    let summary = tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "macos")]
        {
            let plan = mac_uninstall::plan(&update.app);
            let allowed: std::collections::BTreeSet<String> =
                plan.items.iter().map(|item| item.id.clone()).collect();
            let ids: Vec<String> = selected.map_or_else(
                || {
                    plan.items
                        .iter()
                        .filter(|item| item.enabled)
                        .map(|item| item.id.clone())
                        .collect()
                },
                |list| list.into_iter().filter(|id| allowed.contains(id)).collect(),
            );
            let outcome =
                mac_uninstall::execute(&update.app, &ids).map_err(|error| error.to_string())?;
            Ok::<UninstallSummary, String>(UninstallSummary::from_cleanup(
                summary_key,
                &name,
                outcome,
            ))
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = selected;
            let outcome = uninstall::uninstall(&update.app).map_err(|error| error.to_string())?;
            Ok::<UninstallSummary, String>(UninstallSummary::from_outcome(
                summary_key,
                &name,
                outcome,
            ))
        }
    })
    .await
    .map_err(|error| format!("uninstall task failed: {error}"))??;
    state
        .updates
        .lock()
        .map_err(|_| "update cache is poisoned".to_owned())?
        .retain(|update| update_key(update) != key);
    Ok(summary)
}
