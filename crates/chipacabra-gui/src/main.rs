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

mod removal;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chipacabra_core::config::Profile;
use chipacabra_core::model::{AppUpdate, Scope};
use chipacabra_core::oplog::OperationLog;
use chipacabra_core::ops;
use chipacabra_core::providers::ProviderError;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

/// Cached updates from the last check, used to resolve selected packages.
#[derive(Debug, Default)]
pub(crate) struct AppState {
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
    /// WSL distribution name when the update is inside WSL2.
    wsl_distro: Option<String>,
    /// Package manager inside WSL (`apt`, `dnf`, `pacman`, `zypper`).
    manager: Option<String>,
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
    /// Release notes of the offered version, when the provider publishes them.
    release_notes: Option<String>,
    /// Link to the offered release's page or notes, when known.
    release_url: Option<String>,
    /// PNG application icon as a data URL, when one could be extracted.
    icon: Option<String>,
}

impl From<&AppUpdate> for UpdateView {
    fn from(update: &AppUpdate) -> Self {
        let wsl_distro = update.scope.wsl_distro().map(str::to_owned);
        let manager = wsl_distro.as_ref().and_then(|_| update.source.clone());
        Self {
            package: update.package.clone(),
            provider: update.provider.clone(),
            wsl_distro,
            manager,
            name: update.app.name.clone(),
            version: update.app.version.as_ref().map(ToString::to_string),
            available: update.available.clone(),
            current_released: update.current_released.clone(),
            available_released: update.available_released.clone(),
            release_notes: update.release_notes.clone(),
            release_url: update.release_url.clone(),
            icon: update
                .scope
                .is_host()
                .then(|| chipacabra_core::icon::icon_data_url(&update.app))
                .flatten(),
        }
    }
}

/// Progress event emitted while a check is running.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct CheckProgress {
    /// Current stage label, for example `Checking winget packages`.
    label: String,
    /// Approximate completion percentage from 0 to 100.
    percent: u8,
}

/// Result of one check.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CheckView {
    /// Updates offered by the providers.
    updates: Vec<UpdateView>,
    /// Provider errors that did not stop the check.
    errors: Vec<String>,
    /// Orphaned uninstall entries and broken shortcuts available for cleanup.
    leftovers: Vec<chipacabra_core::leftovers::Leftover>,
    /// Installed application names no provider or rule can update.
    unmanaged: Vec<String>,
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
    /// Unique update key including scope.
    key: String,
}

/// Result event emitted after each installation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallResult {
    /// Package id of the item.
    package: String,
    /// Display name of the item.
    name: String,
    /// Unique update key including scope.
    key: String,
    /// Whether the installation succeeded.
    ok: bool,
    /// Failure message, when it failed.
    error: Option<String>,
    /// Processes that appear to block this update, when detected.
    blockers: Vec<chipacabra_core::blockers::Blocker>,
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

/// Key used by the webview to identify one offered update.
pub(crate) fn update_key(update: &AppUpdate) -> String {
    match &update.scope {
        Scope::Host => format!("{}:{}", update.provider, update.package),
        Scope::Wsl { distro } => format!("{}:{distro}:{}", update.provider, update.package),
    }
}

/// Resolves the profile path requested by the webview.
///
/// An explicit path always wins. Otherwise a local `apps.toml` in the current
/// directory (the checkout or a dev launch) is preferred, and on macOS the
/// app falls back to `~/Library/Application Support/dev.chipacabra.gui/apps.toml`
/// so a bundled `.app` launched from Finder still finds its profile.
fn resolve_profile(requested: Option<String>) -> PathBuf {
    if let Some(path) = requested {
        return PathBuf::from(path);
    }
    let cwd = std::env::current_dir().unwrap_or_default();
    let fallback = default_profile_path();
    let path = resolve_profile_with(None, &cwd, &fallback);
    if path == fallback
        && let Some(parent) = path.parent()
    {
        let _ = std::fs::create_dir_all(parent);
    }
    path
}

/// Pure profile resolution used by [`resolve_profile`] and tests.
fn resolve_profile_with(requested: Option<String>, cwd: &Path, fallback: &Path) -> PathBuf {
    if let Some(path) = requested {
        return PathBuf::from(path);
    }
    let local = cwd.join("apps.toml");
    if local.is_file() {
        local
    } else {
        fallback.to_path_buf()
    }
}

/// Default profile location when no local `apps.toml` exists.
#[cfg(target_os = "macos")]
fn default_profile_path() -> PathBuf {
    std::env::var_os("HOME").map_or_else(
        || PathBuf::from("apps.toml"),
        |home| PathBuf::from(home).join("Library/Application Support/dev.chipacabra.gui/apps.toml"),
    )
}

/// Default profile location when no local `apps.toml` exists.
#[cfg(not(target_os = "macos"))]
fn default_profile_path() -> PathBuf {
    PathBuf::from("apps.toml")
}

/// Loads a profile, treating a missing file as an empty one.
fn load_profile(path: &Path) -> Result<Profile, String> {
    Profile::load_or_default(path).map_err(|error| error.to_string())
}

/// Runs a check on a blocking thread and caches the resulting updates.
#[tauri::command]
async fn check_updates(
    profile_path: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<CheckView, String> {
    let path = resolve_profile(profile_path);
    let (updates, view) = tauri::async_runtime::spawn_blocking(move || {
        let profile = load_profile(&path)?;
        let report = ops::check_with_progress(&profile, |label, percent| {
            let _ = app.emit(
                "check-progress",
                CheckProgress {
                    label: label.to_owned(),
                    percent,
                },
            );
        });
        let _ = chipacabra_core::state::CheckSnapshot::from_report(&report).save();
        let view = CheckView {
            updates: report.updates.iter().map(UpdateView::from).collect(),
            errors: report.errors.iter().map(ToString::to_string).collect(),
            unmanaged: report
                .unmanaged
                .iter()
                .map(|app| app.name.clone())
                .collect(),
            leftovers: report.leftovers,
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

/// Skips one offered version in the profile and forgets it in the cache.
#[tauri::command]
async fn skip_update(
    profile_path: Option<String>,
    key: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let path = resolve_profile(profile_path);
    let update = {
        let cached = state
            .updates
            .lock()
            .map_err(|_| "update cache is poisoned".to_owned())?;
        cached
            .iter()
            .find(|update| update_key(update) == key)
            .cloned()
            .ok_or_else(|| "update is no longer available; run a check again".to_owned())?
    };
    let mut profile = Profile::load_or_default(&path).map_err(|error| error.to_string())?;
    profile.skip_update(&update);
    profile.save(&path).map_err(|error| error.to_string())?;
    Ok(())
}

/// Lists quarantined cleanup operations, oldest first.
#[tauri::command]
async fn quarantine_list() -> Result<Vec<chipacabra_core::quarantine::Manifest>, String> {
    Ok(chipacabra_core::quarantine::list())
}

/// Restores the newest (or a named) quarantined cleanup operation.
#[tauri::command]
async fn undo_quarantine(
    id: Option<String>,
) -> Result<chipacabra_core::quarantine::UndoReport, String> {
    tauri::async_runtime::spawn_blocking(move || chipacabra_core::quarantine::undo(id.as_deref()))
        .await
        .map_err(|error| format!("undo task failed: {error}"))?
}

/// Returns recorded operation history for the activity list.
#[tauri::command]
async fn operation_history() -> Result<Vec<chipacabra_core::state::HistoryEntry>, String> {
    Ok(chipacabra_core::state::load_history())
}

/// Runs environment diagnostics for the footer indicator.
#[tauri::command]
async fn doctor_checks() -> Result<Vec<chipacabra_core::doctor::Check>, String> {
    tauri::async_runtime::spawn_blocking(chipacabra_core::doctor::inspect)
        .await
        .map_err(|error| format!("doctor task failed: {error}"))
}

/// Searches GitHub for a repository for an unmanaged app and remembers it.
#[tauri::command]
async fn learn_app(profile_path: Option<String>, name: String) -> Result<String, String> {
    let path = resolve_profile(profile_path);
    tauri::async_runtime::spawn_blocking(move || {
        let mut profile = Profile::load_or_default(&path).map_err(|error| error.to_string())?;
        let apps = chipacabra_core::scan::installed_apps();
        let result = ops::learn_github(&mut profile, &apps, &name, None, None, None).map_err(
            |error| match error {
                ops::LearnError::Ambiguous(matches) => {
                    let names = matches
                        .iter()
                        .take(3)
                        .map(|matched| matched.candidate.full_name.clone())
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!("ambiguous GitHub match: {names}; use cpc learn \"{name}\" owner/repo")
                }
                other => other.to_string(),
            },
        )?;
        profile.save(&path).map_err(|error| error.to_string())?;
        Ok::<_, String>(result.repo)
    })
    .await
    .map_err(|error| format!("learn task failed: {error}"))?
}

/// Closes processes blocking a cached update so it can be retried.
#[tauri::command]
async fn close_blockers(key: String, state: State<'_, AppState>) -> Result<(), String> {
    let update = {
        let cached = state
            .updates
            .lock()
            .map_err(|_| "update cache is poisoned".to_owned())?;
        cached
            .iter()
            .find(|update| update_key(update) == key)
            .cloned()
            .ok_or_else(|| "update is no longer available; run a check again".to_owned())?
    };
    let blockers = chipacabra_core::blockers::detect(&update);
    if blockers.is_empty() {
        return Err("no blocking processes were found".to_owned());
    }
    chipacabra_core::blockers::close(&blockers)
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
    // Keep the cached updates: failed items stay retryable without a full
    // re-check, and successful rows are removed from the webview list locally.
    Ok(summary)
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
                let entry = chipacabra_core::state::HistoryEntry::new(
                    "install",
                    &result.name,
                    Some(&result.package),
                    result.ok,
                    if result.ok {
                        "updated".to_owned()
                    } else {
                        result.error.clone().unwrap_or_else(|| "update failed".to_owned())
                    },
                );
                let _ = chipacabra_core::state::append_history(&entry);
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
            key: update_key(update),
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
    let (ok, error, blockers) = match result {
        Ok(()) => (true, None, Vec::new()),
        Err(message) => (
            false,
            Some(message),
            chipacabra_core::blockers::detect(update),
        ),
    };
    InstallResult {
        package: update.package.clone(),
        name: update.app.name.clone(),
        key: update_key(update),
        ok,
        error,
        blockers,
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
            skip_update,
            learn_app,
            close_blockers,
            operation_history,
            quarantine_list,
            undo_quarantine,
            doctor_checks,
            install_updates,
            removal::plan_uninstall,
            removal::uninstall_app,
            removal::clean_leftover
        ])
        .run(tauri::generate_context!())?;
    Ok(())
}

#[cfg(test)]
mod tests;
