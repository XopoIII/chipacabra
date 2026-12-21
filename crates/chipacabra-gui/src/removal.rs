//! Uninstall preview and cleanup commands shared with the webview.

#[cfg(windows)]
mod driver;
mod providers;
#[cfg(target_os = "macos")]
mod views;

use providers::{provider_command, provider_uninstall_plan};

use std::path::PathBuf;

#[cfg(not(target_os = "macos"))]
use chipacabra_core::uninstall;
#[cfg(any(not(target_os = "macos"), test))]
use chipacabra_core::uninstall::UninstallOutcome;
#[cfg(target_os = "macos")]
use chipacabra_core::uninstall::macos::{self as mac_uninstall, CleanupOutcome};
use chipacabra_core::{i18n::TextMessage, leftovers, model::AppUpdate, oplog::OperationLog};
use serde::Serialize;
use tauri::{AppHandle, State};

#[cfg(target_os = "macos")]
pub(crate) use views::UninstallPlanView;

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

/// Finds a cached update, skipped update or up-to-date app by its key.
fn cached_update(state: &State<'_, AppState>, key: &str) -> Result<AppUpdate, String> {
    state.find_uninstall_target(key)
}

/// Summary of cleaning one leftover item.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LeftoverSummary {
    /// Display name of the cleaned item.
    name: String,
    /// Files, directories and registry keys that were removed.
    removed: Vec<String>,
    /// Informational follow-up for successful cleanup (for example undo hint).
    notes: Vec<String>,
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
                let detail = format!("removed {count} item(s)");
                let entry = chipacabra_core::state::HistoryEntry::new(
                    "cleanup",
                    &outcome.name,
                    None,
                    true,
                    detail.clone(),
                )
                .with_detail_message(
                    TextMessage::new("history.detail.cleanupRemoved", detail)
                        .with_param("count", count.to_string()),
                );
                let _ = chipacabra_core::state::append_history(&entry);
                Ok(LeftoverSummary {
                    name: outcome.name,
                    removed,
                    notes: outcome.notes,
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
                )
                .with_detail_message(TextMessage::new("", error.clone()));
                let _ = chipacabra_core::state::append_history(&entry);
                Err(error)
            }
        }
    })
    .await
    .map_err(|error| format!("cleanup task failed: {error}"))?
}

/// Preview of a non-macOS uninstall.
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
    /// Keyed translation of the uninstall method.
    method_message: TextMessage,
    /// Native command preview.
    command: Option<String>,
    /// There is no selectable leftover checklist outside macOS.
    items: Vec<serde_json::Value>,
    /// Whether administrator authorisation is requested in the preview.
    admin_required: bool,
    /// General notes.
    notes: Vec<String>,
    /// Keyed translations of the general notes.
    note_messages: Vec<TextMessage>,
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
    if let Some(plan) = provider_uninstall_plan(update) {
        return Ok(plan);
    }
    let command = uninstall::plan::plan_command(&update.app)
        .map_err(|error| error.to_string())?
        .map(|plan| plan.display());
    let method = if command.is_some() {
        "Windows uninstaller"
    } else {
        "Install directory cleanup"
    };
    let note =
        "The uninstaller runs and leftover files and shortcuts are cleaned up automatically.";
    let method_key = if command.is_some() {
        "uninstall.method.windowsUninstaller"
    } else {
        "uninstall.method.installDirCleanup"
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
        method_message: TextMessage::new(method_key, method),
        command,
        items: Vec::new(),
        admin_required: false,
        notes: vec![note.to_owned()],
        note_messages: vec![TextMessage::new("uninstall.note.autoCleanup", note)],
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
        let command = chipacabra_core::wsl::uninstall_plan_for(distro, update)?;
        let method = format!("WSL package ({manager})");
        let note = format!("The package is removed inside the {distro} distribution.");
        let plan = PortablePlanView {
            name: update.app.name.clone(),
            bundle_id: None,
            bundle_path: Some(format!("WSL {distro}")),
            method: method.clone(),
            method_message: TextMessage::new("uninstall.method.wslPackage", method)
                .with_param("manager", manager),
            command: Some(command),
            items: Vec::new(),
            admin_required: false,
            notes: vec![note.clone()],
            note_messages: vec![
                TextMessage::new("uninstall.note.wslPackage", note).with_param("distro", distro),
            ],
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
    if let Some(plan) = provider_uninstall_plan(&update) {
        return serde_json::to_value(plan)
            .map_err(|error| format!("cannot serialize uninstall plan: {error}"));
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
    if let Some(command) = provider_command(update) {
        chipacabra_core::ops::uninstall_update(update).map_err(|error| error.to_string())?;
        return Ok(UninstallSummary {
            key,
            name,
            command: Some(command),
            ..UninstallSummary::default()
        });
    }
    if let Some(distro) = update.scope.wsl_distro() {
        #[cfg(windows)]
        {
            let command = chipacabra_core::wsl::uninstall_plan_for(distro, update)?;
            chipacabra_core::wsl::uninstall_update_for(distro, update)?;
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
    app: AppHandle,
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
                let detail = format!(
                    "removed {} path(s), {} registry key(s)",
                    summary.removed_paths.len(),
                    summary.removed_registry_keys.len()
                );
                let entry = chipacabra_core::state::HistoryEntry::new(
                    "uninstall",
                    &summary.name,
                    None,
                    true,
                    detail.clone(),
                )
                .with_detail_message(
                    TextMessage::new("history.detail.removedPaths", detail)
                        .with_param("paths", summary.removed_paths.len().to_string())
                        .with_param("keys", summary.removed_registry_keys.len().to_string()),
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
                )
                .with_detail_message(TextMessage::new("", error.clone()));
                let _ = chipacabra_core::state::append_history(&entry);
                Err(error)
            }
        }
    })
    .await
    .map_err(|error| format!("uninstall task failed: {error}"))??;
    let remaining = state.remove_uninstalled(&key)?;
    crate::tray::set_count(&app, remaining);
    Ok(summary)
}
