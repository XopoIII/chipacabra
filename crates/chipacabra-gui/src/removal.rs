//! Uninstall preview and cleanup commands shared with the webview.

#[cfg(windows)]
mod driver;

use std::path::PathBuf;

use chipacabra_core::leftovers;
use chipacabra_core::model::AppUpdate;
use chipacabra_core::oplog::OperationLog;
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
    /// Path of the operation log, when one was created.
    log_path: Option<String>,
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
            log_path: None,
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
            log_path: None,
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
    /// Path of the operation log, when one was created.
    log_path: Option<String>,
}

/// Cleans one orphaned uninstall entry, broken shortcut or WSL leftover.
#[tauri::command]
pub(crate) async fn clean_leftover(id: String) -> Result<LeftoverSummary, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut log = OperationLog::create().ok();
        if let Some(log) = log.as_mut() {
            log.record(&format!("cleaning leftover {id}"));
        }
        let result = leftovers::clean(&id);
        match result {
            Ok(outcome) => {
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
                removed.extend(
                    outcome
                        .removed_packages
                        .into_iter()
                        .map(|package| format!("package: {package}")),
                );
                let count = removed.len();
                if let Some(log) = log.as_mut() {
                    log.record(&format!(
                        "ok {}: removed {} item(s), {} warning(s)",
                        outcome.name,
                        removed.len(),
                        outcome.warnings.len()
                    ));
                    for warning in &outcome.warnings {
                        log.record(&format!("warning: {warning}"));
                    }
                }
                let entry = chipacabra_core::state::HistoryEntry::new(
                    "cleanup",
                    &outcome.name,
                    None,
                    true,
                    format!("removed {count} item(s)"),
                );
                let _ = chipacabra_core::state::append_history(&entry);
                Ok(LeftoverSummary {
                    name: outcome.name,
                    removed,
                    warnings: outcome.warnings,
                    log_path: log.as_ref().map(|log| log.path().display().to_string()),
                })
            }
            Err(error) => {
                if let Some(log) = log.as_mut() {
                    log.record(&format!("failed leftover {id}: {error}"));
                }
                let entry = chipacabra_core::state::HistoryEntry::new(
                    "cleanup",
                    &id,
                    None,
                    false,
                    error.clone(),
                );
                let _ = chipacabra_core::state::append_history(&entry);
                Err(error)
            }
        }
    })
    .await
    .map_err(|error| format!("cleanup task failed: {error}"))?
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
    #[cfg(windows)]
    if update.provider == "drivers" {
        return driver::driver_plan(update);
    }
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

/// Builds the preview for uninstalling a package inside a WSL distribution.
fn wsl_plan(update: &AppUpdate, distro: &str) -> Result<serde_json::Value, String> {
    #[cfg(windows)]
    {
        let manager = update
            .source
            .as_deref()
            .ok_or_else(|| "the WSL package has no package manager".to_owned())?;
        let command = chipacabra_core::wsl::uninstall_plan(distro, manager, &update.package)?;
        let plan = PortablePlanView {
            name: update.app.name.clone(),
            bundle_id: None,
            bundle_path: Some(format!("WSL {distro}")),
            method: format!("WSL package ({manager})"),
            command: Some(command),
            items: Vec::new(),
            admin_required: false,
            notes: vec![format!(
                "The package is removed inside the {distro} distribution."
            )],
            auto_cleanup: false,
        };
        serde_json::to_value(plan)
            .map_err(|error| format!("cannot serialize uninstall plan: {error}"))
    }
    #[cfg(not(windows))]
    {
        let _ = (update, distro);
        Err("WSL is only available on Windows".to_owned())
    }
}

/// Builds the uninstall preview for one offered application.
#[tauri::command]
pub(crate) async fn plan_uninstall(
    key: String,
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    let update = cached_update(&state, &key)?;
    if let Some(distro) = update.scope.wsl_distro() {
        return wsl_plan(&update, distro);
    }
    #[cfg(target_os = "macos")]
    {
        let plan = tauri::async_runtime::spawn_blocking(move || mac_uninstall::plan(&update.app))
            .await
            .map_err(|error| format!("uninstall plan task failed: {error}"))?;
        serde_json::to_value(UninstallPlanView::from(plan))
            .map_err(|error| format!("cannot serialize uninstall plan: {error}"))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let plan = portable_plan(&update)?;
        serde_json::to_value(plan)
            .map_err(|error| format!("cannot serialize uninstall plan: {error}"))
    }
}

/// Runs the platform uninstall implementation and builds its summary.
fn run_uninstall(
    update: &AppUpdate,
    selected: Option<Vec<String>>,
) -> Result<UninstallSummary, String> {
    let key = update_key(update);
    let name = update.app.name.clone();
    #[cfg(windows)]
    if update.provider == "drivers" {
        let outcome = chipacabra_core::providers::drivers::remove(update)?;
        return Ok(UninstallSummary {
            key,
            name,
            command: Some(outcome.command),
            warnings: outcome.warnings,
            ..UninstallSummary::default()
        });
    }
    if let Some(distro) = update.scope.wsl_distro() {
        #[cfg(windows)]
        {
            let manager = update
                .source
                .as_deref()
                .ok_or_else(|| "the WSL package has no package manager".to_owned())?;
            let command = chipacabra_core::wsl::uninstall_plan(distro, manager, &update.package)?;
            chipacabra_core::wsl::uninstall_package(distro, manager, &update.package)?;
            return Ok(UninstallSummary {
                key,
                name,
                command: Some(command),
                ..UninstallSummary::default()
            });
        }
        #[cfg(not(windows))]
        {
            let _ = distro;
            return Err("WSL is only available on Windows".to_owned());
        }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = selected;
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
        Ok(UninstallSummary::from_cleanup(key, &name, outcome))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = selected;
        let outcome = uninstall::uninstall(&update.app).map_err(|error| error.to_string())?;
        Ok(UninstallSummary::from_outcome(key, &name, outcome))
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
    let name = update.app.name.clone();
    let summary_key = key.clone();
    let summary = tauri::async_runtime::spawn_blocking(move || {
        let mut log = OperationLog::create().ok();
        if let Some(log) = log.as_mut() {
            log.record(&format!("uninstalling {name} ({summary_key})"));
        }
        let result = run_uninstall(&update, selected);
        match result {
            Ok(mut summary) => {
                if let Some(log) = log.as_mut() {
                    if let Some(command) = &summary.command {
                        log.record(&format!("command: {command}"));
                    }
                    for path in &summary.removed_paths {
                        log.record(&format!("removed: {path}"));
                    }
                    for key in &summary.removed_registry_keys {
                        log.record(&format!("removed registry: {key}"));
                    }
                    for warning in &summary.warnings {
                        log.record(&format!("warning: {warning}"));
                    }
                    log.record(&format!("ok {name}"));
                    summary.log_path = Some(log.path().display().to_string());
                }
                let entry = chipacabra_core::state::HistoryEntry::new(
                    "uninstall",
                    &summary.name,
                    None,
                    true,
                    format!(
                        "removed {} path(s), {} registry key(s)",
                        summary.removed_paths.len(),
                        summary.removed_registry_keys.len()
                    ),
                );
                let _ = chipacabra_core::state::append_history(&entry);
                Ok(summary)
            }
            Err(error) => {
                if let Some(log) = log.as_mut() {
                    log.record(&format!("failed {name}: {error}"));
                }
                let entry = chipacabra_core::state::HistoryEntry::new(
                    "uninstall",
                    &name,
                    None,
                    false,
                    error.clone(),
                );
                let _ = chipacabra_core::state::append_history(&entry);
                Err(error)
            }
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
