//! Tauri host for the chipacabra desktop GUI.
//!
//! The webview asks the backend to check for updates and to install the
//! selected ones. Installation reports per-item progress through app events,
//! mirroring the CLI and TUI operations from the shared core.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![expect(
    clippy::unreachable,
    clippy::disallowed_types,
    reason = "Tauri's command and context macros expand to unreachable! and HashMap"
)]

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chipacabra_core::config::Profile;
use chipacabra_core::model::AppUpdate;
use chipacabra_core::oplog::OperationLog;
use chipacabra_core::ops;
use chipacabra_core::providers::ProviderError;
use chipacabra_core::uninstall::{self, UninstallOutcome};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

/// Cached updates from the last check, used to resolve selected packages.
#[derive(Debug, Default)]
struct AppState {
    updates: Mutex<Vec<AppUpdate>>,
}

/// One update as sent to the webview.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateView {
    /// Provider-specific package id.
    package: String,
    /// Provider identifier, for example `winget` or `brew`.
    provider: String,
    /// Display name of the installed application.
    name: String,
    /// Installed version, when known.
    version: Option<String>,
    /// Version the provider offers.
    available: String,
    /// Release date of the installed version (`YYYY-MM-DD`), when known.
    current_released: Option<String>,
    /// Release date of the offered version (`YYYY-MM-DD`), when known.
    available_released: Option<String>,
}

impl From<&AppUpdate> for UpdateView {
    fn from(update: &AppUpdate) -> Self {
        Self {
            package: update.package.clone(),
            provider: update.provider.clone(),
            name: update.app.name.clone(),
            version: update.app.version.as_ref().map(ToString::to_string),
            available: update.available.clone(),
            current_released: update.current_released.clone(),
            available_released: update.available_released.clone(),
        }
    }
}

/// Result of one check.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CheckView {
    /// Updates offered by the providers.
    updates: Vec<UpdateView>,
    /// Provider errors that did not stop the check.
    errors: Vec<String>,
}

/// Progress event emitted before each installation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallProgress {
    /// Index of the item being installed.
    done: usize,
    /// Total number of selected items.
    total: usize,
    /// Display name of the item.
    name: String,
    /// Package id of the item.
    package: String,
}

/// Result event emitted after each installation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallResult {
    /// Package id of the item.
    package: String,
    /// Display name of the item.
    name: String,
    /// Whether the installation succeeded.
    ok: bool,
    /// Failure message, when it failed.
    error: Option<String>,
}

/// One notification produced while installing updates.
#[derive(Debug, Clone, PartialEq, Eq)]
enum InstallEvent {
    /// Emitted before an item starts installing.
    Progress(InstallProgress),
    /// Emitted after an item finishes.
    Result(InstallResult),
}

/// Summary of one install run.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallSummary {
    /// Items installed successfully.
    succeeded: usize,
    /// Items that failed.
    failed: usize,
    /// Path of the operation log, when one was created.
    log_path: Option<String>,
}

/// Summary of one uninstall run.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct UninstallSummary {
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
    /// Paths left in place because they were outside safe install roots.
    kept_paths: Vec<String>,
    /// Best-effort cleanup warnings.
    warnings: Vec<String>,
}

impl UninstallSummary {
    /// Builds the summary from a core uninstall outcome.
    fn from_outcome(key: String, name: &str, outcome: UninstallOutcome) -> Self {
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
            kept_paths: list(outcome.kept_paths),
            warnings: outcome.warnings,
        }
    }
}

/// Key used by the webview to identify one offered update.
fn update_key(update: &AppUpdate) -> String {
    format!("{}:{}", update.provider, update.package)
}

/// Resolves the profile path requested by the webview.
fn resolve_profile(requested: Option<String>) -> PathBuf {
    requested.map_or_else(|| PathBuf::from("apps.toml"), PathBuf::from)
}

/// Loads a profile, treating a missing file as an empty one.
fn load_profile(path: &Path) -> Result<Profile, String> {
    Profile::load_or_default(path).map_err(|error| error.to_string())
}

/// Runs a check on a blocking thread and caches the resulting updates.
#[tauri::command]
async fn check_updates(
    profile_path: Option<String>,
    state: State<'_, AppState>,
) -> Result<CheckView, String> {
    let path = resolve_profile(profile_path);
    let (updates, view) = tauri::async_runtime::spawn_blocking(move || {
        let profile = load_profile(&path)?;
        let report = ops::check(&profile);
        let view = CheckView {
            updates: report.updates.iter().map(UpdateView::from).collect(),
            errors: report.errors.iter().map(ToString::to_string).collect(),
        };
        Ok::<_, String>((report.updates, view))
    })
    .await
    .map_err(|error| format!("check task failed: {error}"))??;
    let mut cached = state
        .updates
        .lock()
        .map_err(|_| "update cache is poisoned".to_owned())?;
    *cached = updates;
    Ok(view)
}

/// Installs the selected updates and reports progress through events.
#[tauri::command]
async fn install_updates(
    profile_path: Option<String>,
    keys: Vec<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<InstallSummary, String> {
    let selected: Vec<AppUpdate> = {
        let cached = state
            .updates
            .lock()
            .map_err(|_| "update cache is poisoned".to_owned())?;
        cached
            .iter()
            .filter(|update| keys.contains(&update_key(update)))
            .cloned()
            .collect()
    };
    if selected.is_empty() {
        return Err("no updates selected; run a check first".to_owned());
    }
    let path = resolve_profile(profile_path);
    let summary = tauri::async_runtime::spawn_blocking(move || {
        let profile = load_profile(&path)?;
        Ok::<_, String>(install_selected(&profile, &selected, &app))
    })
    .await
    .map_err(|error| format!("install task failed: {error}"))??;
    state
        .updates
        .lock()
        .map_err(|_| "update cache is poisoned".to_owned())?
        .clear();
    Ok(summary)
}

/// Uninstalls one offered application and cleans its leftovers.
#[tauri::command]
async fn uninstall_app(
    key: String,
    state: State<'_, AppState>,
) -> Result<UninstallSummary, String> {
    let update = {
        let cached = state
            .updates
            .lock()
            .map_err(|_| "update cache is poisoned".to_owned())?;
        cached
            .iter()
            .find(|update| update_key(update) == key)
            .cloned()
    }
    .ok_or_else(|| "unknown application; run a check first".to_owned())?;
    let name = update.app.name.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        uninstall::uninstall(&update.app).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("uninstall task failed: {error}"))??;
    state
        .updates
        .lock()
        .map_err(|_| "update cache is poisoned".to_owned())?
        .clear();
    Ok(UninstallSummary::from_outcome(key, &name, outcome))
}

/// Installs updates one by one, logging and emitting progress events.
fn install_selected(profile: &Profile, updates: &[AppUpdate], app: &AppHandle) -> InstallSummary {
    let mut log = OperationLog::create().ok();
    let summary = install_with(
        profile,
        updates,
        log.as_mut(),
        ops::install,
        |event| match event {
            InstallEvent::Progress(progress) => {
                let _ = app.emit("install-progress", progress);
            }
            InstallEvent::Result(result) => {
                let _ = app.emit("install-result", result);
            }
        },
    );
    InstallSummary {
        succeeded: summary.succeeded,
        failed: summary.failed,
        log_path: log.as_ref().map(|log| log.path().display().to_string()),
    }
}

/// Runs each installation, logging and notifying the caller around every item.
///
/// A failed installation is recorded and the next item still runs.
fn install_with<F, N>(
    profile: &Profile,
    updates: &[AppUpdate],
    mut log: Option<&mut OperationLog>,
    mut install: F,
    mut notify: N,
) -> InstallSummary
where
    F: FnMut(&Profile, &AppUpdate) -> Result<(), ProviderError>,
    N: FnMut(InstallEvent),
{
    let total = updates.len();
    if let Some(log) = log.as_mut() {
        log.record(&format!("start installing {total} update(s)"));
    }
    let mut succeeded = 0usize;
    let mut failed = 0usize;
    for (index, update) in updates.iter().enumerate() {
        let label = format!("{} ({})", update.app.name, update.package);
        notify(InstallEvent::Progress(InstallProgress {
            done: index,
            total,
            name: update.app.name.clone(),
            package: update.package.clone(),
        }));
        if let Some(log) = log.as_mut() {
            log.record(&format!("{}/{total} installing {label}", index + 1));
        }
        match install(profile, update) {
            Ok(()) => {
                succeeded += 1;
                if let Some(log) = log.as_mut() {
                    log.record(&format!("ok {label}"));
                }
                notify(InstallEvent::Result(result_for(update, Ok(()))));
            }
            Err(error) => {
                failed += 1;
                let message = error.to_string();
                if let Some(log) = log.as_mut() {
                    log.record(&format!("failed {label}: {message}"));
                }
                notify(InstallEvent::Result(result_for(update, Err(message))));
            }
        }
    }
    if let Some(log) = log.as_mut() {
        log.record(&format!("finished: {succeeded} succeeded, {failed} failed"));
    }
    InstallSummary {
        succeeded,
        failed,
        log_path: None,
    }
}

/// Builds the result payload for one update.
fn result_for(update: &AppUpdate, result: Result<(), String>) -> InstallResult {
    let (ok, error) = match result {
        Ok(()) => (true, None),
        Err(message) => (false, Some(message)),
    };
    InstallResult {
        package: update.package.clone(),
        name: update.app.name.clone(),
        ok,
        error,
    }
}

/// Entry point of the GUI binary.
fn main() {
    if let Err(error) = run() {
        eprintln!("chipacabra-gui: {error}");
        std::process::exit(1);
    }
}

/// Builds and runs the Tauri application.
fn run() -> Result<(), Box<dyn std::error::Error>> {
    tauri::Builder::default()
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            check_updates,
            install_updates,
            uninstall_app
        ])
        .run(tauri::generate_context!())?;
    Ok(())
}

#[cfg(test)]
mod tests;
