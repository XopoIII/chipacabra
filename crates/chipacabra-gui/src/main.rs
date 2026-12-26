//! Tauri host for the chipacabra desktop GUI.
//!
//! The webview asks the backend to check for updates and to install the
//! selected ones. Installation reports per-item progress through app events,
//! mirroring the CLI and TUI operations from the shared core.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![expect(
    clippy::disallowed_types,
    reason = "Tauri's command and context macros expand to HashMap"
)]

mod cancel_cmd;
mod checks;
mod commands;
mod dock_icon;
mod doctor_fix;
mod elevated_install;
mod elevated_resume;
mod github;
mod helper;
mod install;
mod maintenance_cmd;
mod messages;
mod operations;
mod removal;
mod self_update_cmd;
mod shell;
mod sync_cmd;
mod touch_id;
mod tray;
mod views;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chipacabra_core::config::Profile;
use chipacabra_core::model::AppUpdate;
use chipacabra_core::ops;
use tauri::{AppHandle, Emitter, State};

pub(crate) use views::{
    CheckProgress, CheckView, LeftoverListView, UnmanagedView, UpToDateView, UpdateView,
    WslAppView, up_to_date_as_update, up_to_date_key, update_key,
};

/// Cached results from the last check, used to resolve selected and up-to-date packages.
#[derive(Debug, Default)]
pub(crate) struct AppState {
    updates: Mutex<Vec<AppUpdate>>,
    skipped: Mutex<Vec<AppUpdate>>,
    up_to_date: Mutex<Vec<ops::UpToDateApp>>,
    wsl_packages: Mutex<Vec<AppUpdate>>,
    check_generation: Mutex<u64>,
    operations: operations::OperationRegistry,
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
    let check_id = state.next_check_id()?;
    let wsl_pending = cfg!(windows);
    let tray_app = app.clone();
    let (updates, skipped_updates, up_to_date_apps, packages, view) =
        tauri::async_runtime::spawn_blocking(move || {
            let sync_error = match chipacabra_core::gist_sync::auto_sync(&path) {
                Ok(_) => None,
                Err(error) => Some(messages::gist_sync_error_message(&error)),
            };
            let profile = load_profile(&path)?;
            let report = ops::check_host_with_progress(&profile, |label, percent| {
                let _ = app.emit(
                    "check-progress",
                    CheckProgress {
                        label: label.to_owned(),
                        percent,
                        message: messages::progress_message(label),
                    },
                );
            });
            let _ = chipacabra_core::state::CheckSnapshot::from_report(&report).save();
            let view = checks::check_view(&report, sync_error, check_id, wsl_pending);
            let packages = if cfg!(target_os = "linux") {
                report.system_packages.clone()
            } else {
                report.wsl_packages.clone()
            };
            Ok::<_, String>((
                report.updates,
                report.skipped,
                report.up_to_date,
                packages,
                view,
            ))
        })
        .await
        .map_err(|error| format!("check task failed: {error}"))??;
    if let Some(count) =
        state.replace_results(check_id, updates, skipped_updates, up_to_date_apps)?
    {
        tray::set_count(&tray_app, count);
    }
    state.cache_wsl_packages(check_id, &packages)?;
    Ok(view)
}

/// Entry point of the GUI binary.
fn main() {
    if let Some(code) = helper::maybe_run_helper() {
        std::process::exit(code);
    }
    if let Err(error) = run() {
        eprintln!("chipacabra-gui: {error}");
        std::process::exit(1);
    }
}

/// Builds and runs the Tauri application.
fn run() -> Result<(), Box<dyn std::error::Error>> {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(AppState::default())
        .manage(github::GithubLoginState::default())
        .setup(|app| {
            let _ = chipacabra_core::journal::recover_interrupted();
            chipacabra_core::quarantine::prune_defaults();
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
            checks::check_wsl_updates,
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
            shell::open_url,
            shell::reveal_path,
            sync_cmd::github_sync_info,
            sync_cmd::github_sync_list_gists,
            sync_cmd::github_sync_enable,
            sync_cmd::github_sync_link,
            sync_cmd::github_sync_now,
            sync_cmd::github_sync_resolve,
            sync_cmd::github_sync_disconnect,
            sync_cmd::github_sync_delete,
            commands::system_locale,
            tray::get_icon_color,
            tray::set_icon_color,
            touch_id::touch_id_status,
            touch_id::enable_touch_id,
            touch_id::open_full_disk_access_settings,
            commands::active_operations,
            commands::cancel_operation,
            commands::operation_history,
            commands::quarantine_list,
            commands::undo_quarantine,
            commands::doctor_checks,
            doctor_fix::doctor_fix,
            maintenance_cmd::maintenance_plan,
            maintenance_cmd::run_maintenance,
            maintenance_cmd::cancel_cleanup,
            install::install_updates,
            cancel_cmd::cancel_install,
            elevated_resume::resume_active_install,
            removal::plan_uninstall,
            removal::batch::plan_uninstall_batch,
            removal::single::uninstall_app,
            removal::batch::uninstall_apps,
            removal::clean_leftover,
            removal::clean_leftovers,
            self_update_cmd::self_update_check,
            self_update_cmd::self_update_install,
            self_update_cmd::cli_update_check,
            self_update_cmd::cli_update_install
        ])
        .run(tauri::generate_context!())?;
    Ok(())
}

#[cfg(test)]
mod tests;
