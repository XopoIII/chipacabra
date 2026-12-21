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

mod commands;
mod github;
mod install;
mod removal;
mod sync_cmd;
mod tray;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chipacabra_core::config::Profile;
use chipacabra_core::model::{AppUpdate, InstalledApp, Scope};
use chipacabra_core::ops;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

/// Cached updates from the last check, used to resolve selected packages.
#[derive(Debug, Default)]
pub(crate) struct AppState {
    updates: Mutex<Vec<AppUpdate>>,
    skipped: Mutex<Vec<AppUpdate>>,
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
    /// Variant of the package, such as an nvm-managed Node version.
    target: Option<String>,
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
            target: update.app.meta.ecosystem_target.clone(),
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

/// Managed application with no available update, sent to the webview.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpToDateView {
    /// Display name of the installed application.
    name: String,
    /// Installed version, when known.
    version: Option<String>,
    /// Provider covering the application.
    provider: String,
    /// Provider-specific package id or repository, when known.
    source: Option<String>,
    /// PNG application icon as a data URL, when one could be extracted.
    icon: Option<String>,
}

impl UpToDateView {
    pub(crate) fn from_parts(app: &InstalledApp, provider: String, source: Option<String>) -> Self {
        Self {
            name: app.name.clone(),
            version: app.version.as_ref().map(ToString::to_string),
            provider,
            source,
            icon: chipacabra_core::icon::icon_data_url(app),
        }
    }
}

impl From<&ops::UpToDateApp> for UpToDateView {
    fn from(item: &ops::UpToDateApp) -> Self {
        Self::from_parts(&item.app, item.provider.clone(), item.source.clone())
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

/// One installed application without an update source.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct UnmanagedView {
    /// Display name of the application.
    name: String,
    /// Why no source covers it.
    reason: String,
}

/// Result of one check.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CheckView {
    /// Updates offered by the providers.
    updates: Vec<UpdateView>,
    /// Updates withheld because the offered version was skipped.
    skipped: Vec<UpdateView>,
    /// Managed applications with no active or skipped update.
    up_to_date: Vec<UpToDateView>,
    /// Provider errors that did not stop the check.
    errors: Vec<String>,
    /// Orphaned uninstall entries and broken shortcuts available for cleanup.
    leftovers: Vec<chipacabra_core::leftovers::Leftover>,
    /// Installed applications no provider or rule can update, with reasons.
    unmanaged: Vec<UnmanagedView>,
    /// Failure of the automatic profile sync, when Gist sync is configured.
    sync_error: Option<String>,
}

/// Key used by the webview to identify one offered update.
pub(crate) fn update_key(update: &AppUpdate) -> String {
    let target = update
        .app
        .meta
        .ecosystem_target
        .as_deref()
        .map(|target| format!("@{target}"))
        .unwrap_or_default();
    match &update.scope {
        Scope::Host => format!("{}:{}{target}", update.provider, update.package),
        Scope::Wsl { distro } => format!(
            "{}:{distro}:{}:{}{target}",
            update.provider,
            update.source.as_deref().unwrap_or(""),
            update.package
        ),
    }
}

/// Resolves the profile path requested by the webview.
///
/// An explicit path always wins. Otherwise a local `apps.toml` in the current
/// directory (the checkout or a dev launch) is preferred, and on macOS the
/// app falls back to `~/Library/Application Support/dev.chipacabra.gui/apps.toml`
/// so a bundled `.app` launched from Finder still finds its profile.
pub(crate) fn resolve_profile(requested: Option<String>) -> PathBuf {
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
    let tray_app = app.clone();
    let (updates, skipped_updates, view) = tauri::async_runtime::spawn_blocking(move || {
        let sync_error = match chipacabra_core::gist_sync::auto_sync(&path) {
            Ok(_) => None,
            Err(error) => Some(error.to_string()),
        };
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
            skipped: report.skipped.iter().map(UpdateView::from).collect(),
            up_to_date: report.up_to_date.iter().map(UpToDateView::from).collect(),
            errors: report.errors.iter().map(ToString::to_string).collect(),
            unmanaged: report
                .unmanaged
                .iter()
                .map(|app| UnmanagedView {
                    name: app.name.clone(),
                    reason: ops::unmanaged_reason(app),
                })
                .collect(),
            leftovers: report.leftovers,
            sync_error,
        };
        Ok::<_, String>((report.updates, report.skipped, view))
    })
    .await
    .map_err(|error| format!("check task failed: {error}"))??;
    let count = {
        let mut cached = state
            .updates
            .lock()
            .map_err(|_| "update cache is poisoned".to_owned())?;
        let mut skipped = state
            .skipped
            .lock()
            .map_err(|_| "skipped update cache is poisoned".to_owned())?;
        *cached = updates;
        *skipped = skipped_updates;
        cached.len()
    };
    tray::set_count(&tray_app, count);
    Ok(view)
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
        .manage(github::GithubLoginState::default())
        .setup(|app| {
            tray::setup(app.handle())?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            check_updates,
            commands::skip_update,
            commands::unskip_update,
            commands::search_sources,
            commands::search_package_sources,
            commands::preview_source,
            commands::learn_app,
            commands::learn_package_app,
            commands::close_blockers,
            github::github_status,
            github::github_login_start,
            github::github_login_poll,
            github::github_login_cancel,
            github::github_login_token,
            github::github_logout,
            github::github_open_browser,
            sync_cmd::github_sync_info,
            sync_cmd::github_sync_enable,
            sync_cmd::github_sync_link,
            sync_cmd::github_sync_now,
            sync_cmd::github_sync_disconnect,
            sync_cmd::github_sync_delete,
            commands::operation_history,
            commands::quarantine_list,
            commands::undo_quarantine,
            commands::doctor_checks,
            install::install_updates,
            removal::plan_uninstall,
            removal::uninstall_app,
            removal::clean_leftover
        ])
        .run(tauri::generate_context!())?;
    Ok(())
}

#[cfg(test)]
mod tests;
