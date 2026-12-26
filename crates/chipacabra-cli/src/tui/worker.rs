//! Background workers for checking, installing, planning, learning and settings.
//!
//! Every worker delegates to `chipacabra-app` and reports results through a
//! shared `mpsc::Sender<WorkerEvent>` so multiple non-mutating tasks (for
//! example host check, WSL2 scan, doctor and maintenance plan) can run
//! concurrently without blocking the terminal event loop.

use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::thread;

use chipacabra_app::removal::UninstallSelection;
use chipacabra_app::{AppEvent, CheckMode, CheckRequest, OperationContext};
use chipacabra_core::automation::ScheduleMode;
use chipacabra_core::config::Profile;
use chipacabra_core::model::{AppUpdate, InstalledApp};
use chipacabra_core::self_update::AvailableUpdate;

use super::model::{OperationResult, WorkerEvent};

/// Spawns a host provider check (or full check on non-Windows platforms).
pub(super) fn spawn_check_host(profile_path: PathBuf, tx: Sender<WorkerEvent>) {
    thread::spawn(move || {
        let context = OperationContext::new();
        let mode = if cfg!(windows) {
            CheckMode::Host
        } else {
            CheckMode::All
        };
        let request = CheckRequest {
            profile_path,
            mode,
            sync: true,
        };
        let mut sink = |event: AppEvent| {
            let _ = tx.send(WorkerEvent::Event(event));
        };
        let result = chipacabra_app::updates::check(&request, &context, &mut sink)
            .map_err(|error| error.to_string());
        let _ = tx.send(WorkerEvent::Checked(result));
    });
}

/// Spawns a background WSL2 check on Windows.
pub(super) fn spawn_check_wsl(profile_path: PathBuf, tx: Sender<WorkerEvent>) {
    thread::spawn(move || {
        let context = OperationContext::new();
        let request = CheckRequest {
            profile_path,
            mode: CheckMode::Wsl,
            sync: false,
        };
        let mut sink = |event: AppEvent| {
            if let AppEvent::CheckProgress { label, percent } = event {
                let _ = tx.send(WorkerEvent::WslProgress { label, percent });
            }
        };
        let result = chipacabra_app::updates::check(&request, &context, &mut sink)
            .map_err(|error| error.to_string());
        let _ = tx.send(WorkerEvent::WslChecked(result));
    });
}

/// Spawns background environment diagnostics (`cpc doctor`).
pub(super) fn spawn_doctor(tx: Sender<WorkerEvent>) {
    thread::spawn(move || {
        let checks = chipacabra_app::diagnostics::doctor_checks();
        let _ = tx.send(WorkerEvent::DoctorLoaded(checks));
    });
}

/// Spawns background source cache maintenance planning.
pub(super) fn spawn_maintenance_plan(providers: Vec<String>, tx: Sender<WorkerEvent>) {
    thread::spawn(move || {
        let actions = chipacabra_app::cleanup::maintenance_plan(&providers);
        let _ = tx.send(WorkerEvent::MaintenanceLoaded(actions));
    });
}

/// Spawns background uninstall preview planning for one or more applications.
pub(super) fn spawn_plan_uninstall(updates: Vec<AppUpdate>, tx: Sender<WorkerEvent>) {
    thread::spawn(move || {
        let result = chipacabra_app::removal::plan_uninstall_batch(&updates)
            .map_err(|error| error.to_string());
        let _ = tx.send(WorkerEvent::UninstallPlanned(result));
    });
}

/// Installs selected updates on a background thread.
pub(super) fn spawn_install(
    profile: Profile,
    updates: Vec<AppUpdate>,
    context: OperationContext,
    tx: Sender<WorkerEvent>,
) {
    thread::spawn(move || {
        let mut sink = |event: AppEvent| {
            let _ = tx.send(WorkerEvent::Event(event));
        };
        let summary =
            chipacabra_app::install::install_batch(&profile, &updates, &context, &mut sink);
        let _ = tx.send(WorkerEvent::Finished(OperationResult::Install(summary)));
    });
}

/// Uninstalls applications on a background thread.
pub(super) fn spawn_uninstall(
    updates: Vec<AppUpdate>,
    selections: Vec<UninstallSelection>,
    context: OperationContext,
    tx: Sender<WorkerEvent>,
) {
    thread::spawn(move || {
        let mut sink = |event: AppEvent| {
            let _ = tx.send(WorkerEvent::Event(event));
        };
        match chipacabra_app::removal::uninstall_batch(&updates, &selections, &context, &mut sink) {
            Ok(summary) => {
                let _ = tx.send(WorkerEvent::Finished(OperationResult::Uninstall(summary)));
            }
            Err(error) => {
                let _ = tx.send(WorkerEvent::Failed(error.to_string()));
            }
        }
    });
}

/// Cleans leftovers on a background thread.
pub(super) fn spawn_cleanup(
    items: Vec<chipacabra_app::cleanup::LeftoverChoice>,
    context: OperationContext,
    tx: Sender<WorkerEvent>,
) {
    thread::spawn(move || {
        let mut sink = |event: AppEvent| {
            let _ = tx.send(WorkerEvent::Event(event));
        };
        let summary = chipacabra_app::cleanup::clean_leftovers(&items, &context, &mut sink);
        let _ = tx.send(WorkerEvent::Finished(OperationResult::Cleanup(summary)));
    });
}

/// Runs selected maintenance actions sequentially on a background thread.
pub(super) fn spawn_maintenance(
    actions: Vec<(String, String)>,
    context: OperationContext,
    tx: Sender<WorkerEvent>,
) {
    thread::spawn(move || {
        let mut summaries = Vec::new();
        let mut errors = Vec::new();
        for (provider, action_id) in actions {
            let mut sink = |event: AppEvent| {
                let _ = tx.send(WorkerEvent::Event(event));
            };
            match chipacabra_app::cleanup::run_maintenance(
                &provider, &action_id, None, &context, &mut sink,
            ) {
                Ok(summary) => summaries.push(summary),
                Err(error) => errors.push(format!("{provider}/{action_id}: {error}")),
            }
        }
        let _ = tx.send(WorkerEvent::Finished(OperationResult::Maintenance {
            summaries,
            errors,
        }));
    });
}

/// Undoes the newest (or named) quarantined cleanup.
pub(super) fn spawn_undo(id: Option<String>, context: OperationContext, tx: Sender<WorkerEvent>) {
    thread::spawn(move || {
        match chipacabra_app::cleanup::undo_quarantine(id.as_deref(), &context) {
            Ok(report) => {
                let _ = tx.send(WorkerEvent::Finished(OperationResult::Undo(report)));
            }
            Err(error) => {
                let _ = tx.send(WorkerEvent::Failed(error.to_string()));
            }
        }
    });
}

/// Runs safe environment fixes on a background thread.
pub(super) fn spawn_doctor_fix(
    profile_path: PathBuf,
    context: OperationContext,
    tx: Sender<WorkerEvent>,
) {
    thread::spawn(
        move || match chipacabra_app::diagnostics::doctor_fix(&profile_path, &context) {
            Ok(report) => {
                let _ = tx.send(WorkerEvent::Finished(OperationResult::Doctor(report)));
            }
            Err(error) => {
                let _ = tx.send(WorkerEvent::Failed(error.to_string()));
            }
        },
    );
}

/// Searches GitHub and package managers for an unmanaged application.
pub(super) fn spawn_learn_search(
    profile: Profile,
    unmanaged: Vec<InstalledApp>,
    app_name: String,
    tx: Sender<WorkerEvent>,
) {
    thread::spawn(move || {
        let matches = chipacabra_app::updates::search_github(&profile, &unmanaged, &app_name)
            .map_err(|error| error.to_string());
        let packages =
            chipacabra_app::updates::search_package_sources(&app_name).unwrap_or_default();
        let _ = tx.send(WorkerEvent::LearnSearched {
            app_name,
            matches,
            packages,
        });
    });
}

/// Previews the latest release and compatible assets for a GitHub repository.
pub(super) fn spawn_learn_preview(app_name: String, repo: String, tx: Sender<WorkerEvent>) {
    thread::spawn(move || {
        let preview =
            chipacabra_app::updates::preview_github(&repo).map_err(|error| error.to_string());
        let _ = tx.send(WorkerEvent::LearnPreviewed {
            app_name,
            repo,
            preview,
        });
    });
}

/// Loads GitHub auth, Gist sync and scheduler status for Settings.
pub(super) fn spawn_load_settings(tx: Sender<WorkerEvent>) {
    thread::spawn(move || {
        let github = chipacabra_app::settings::auth_status();
        let sync = chipacabra_app::settings::sync_info();
        let schedule = chipacabra_app::settings::schedule_status();
        let _ = tx.send(WorkerEvent::SettingsLoaded {
            github,
            sync,
            schedule,
        });
    });
}

/// Starts GitHub OAuth Device Flow and spawns polling once the code is issued.
pub(super) fn spawn_github_device_start(tx: Sender<WorkerEvent>) {
    thread::spawn(move || {
        let result =
            chipacabra_app::settings::auth_start_device().map_err(|error| error.to_string());
        let _ = tx.send(WorkerEvent::GithubDeviceStarted(result));
    });
}

/// Polls GitHub Device Flow until login completes, expires or is cancelled.
pub(super) fn spawn_github_device_poll(
    device_code: String,
    interval: u64,
    expires_in: u64,
    context: OperationContext,
    tx: Sender<WorkerEvent>,
) {
    thread::spawn(move || {
        let Some(client_id) = chipacabra_app::settings::github_client_id() else {
            let _ = tx.send(WorkerEvent::GithubUpdated(Err(
                "GitHub Device Flow client id is not configured".to_owned(),
            )));
            return;
        };
        let cancelled = || context.is_cancelled();
        let result = chipacabra_app::settings::auth_complete_device(
            &client_id,
            &device_code,
            interval,
            expires_in,
            &cancelled,
        )
        .map_err(|error| error.to_string());
        let _ = tx.send(WorkerEvent::GithubUpdated(result));
    });
}

/// Validates and stores a GitHub personal access token.
pub(super) fn spawn_github_token(token: String, tx: Sender<WorkerEvent>) {
    thread::spawn(move || {
        let result =
            chipacabra_app::settings::auth_store_token(&token).map_err(|error| error.to_string());
        let _ = tx.send(WorkerEvent::GithubUpdated(result));
    });
}

/// Clears the stored GitHub token.
pub(super) fn spawn_github_logout(tx: Sender<WorkerEvent>) {
    thread::spawn(move || {
        let result = chipacabra_app::settings::auth_logout().map_err(|error| error.to_string());
        let _ = tx.send(WorkerEvent::GithubUpdated(result));
    });
}

/// Lists private profile Gists for the signed-in GitHub user.
pub(super) fn spawn_list_gists(tx: Sender<WorkerEvent>) {
    thread::spawn(move || {
        let result = chipacabra_app::settings::sync_list_gists().map_err(|error| error.to_string());
        let _ = tx.send(WorkerEvent::GistsLoaded(result));
    });
}

/// Enables Gist sync, links a specific Gist or runs an immediate sync.
pub(super) fn spawn_sync_enable(profile_path: PathBuf, tx: Sender<WorkerEvent>) {
    thread::spawn(move || {
        let result =
            chipacabra_app::settings::sync_enable(&profile_path).map_err(|error| error.to_string());
        let _ = tx.send(WorkerEvent::SyncCompleted(result));
    });
}

/// Links an existing Gist id or URL and syncs immediately.
pub(super) fn spawn_sync_link(profile_path: PathBuf, gist_id: String, tx: Sender<WorkerEvent>) {
    thread::spawn(move || {
        let result = chipacabra_app::settings::sync_link(&profile_path, &gist_id)
            .map_err(|error| error.to_string());
        let _ = tx.send(WorkerEvent::SyncCompleted(result));
    });
}

/// Runs an immediate Gist sync.
pub(super) fn spawn_sync_now(profile_path: PathBuf, tx: Sender<WorkerEvent>) {
    thread::spawn(move || {
        let result =
            chipacabra_app::settings::sync_now(&profile_path).map_err(|error| error.to_string());
        let _ = tx.send(WorkerEvent::SyncCompleted(result));
    });
}

/// Disconnects or deletes the linked Gist.
pub(super) fn spawn_sync_remove(delete_remote: bool, tx: Sender<WorkerEvent>) {
    thread::spawn(move || {
        let result = if delete_remote {
            chipacabra_app::settings::sync_delete()
        } else {
            chipacabra_app::settings::sync_disconnect()
        }
        .map_err(|error| error.to_string());
        let _ = tx.send(WorkerEvent::SyncInfoUpdated(result));
    });
}

/// Enables or disables the per-user daily scheduler.
pub(super) fn spawn_schedule_update(
    profile_path: PathBuf,
    mode: Option<ScheduleMode>,
    tx: Sender<WorkerEvent>,
) {
    thread::spawn(move || {
        let result = match mode {
            Some(mode) => std::env::current_exe()
                .map_err(|error| error.to_string())
                .and_then(|exe| {
                    chipacabra_app::settings::schedule_enable(&exe, &profile_path, "09:00", mode)
                        .map_err(|error| error.to_string())
                }),
            None => chipacabra_app::settings::schedule_disable()
                .map(|()| "scheduler disabled".to_owned())
                .map_err(|error| error.to_string()),
        };
        let status = chipacabra_app::settings::schedule_status();
        let _ = tx.send(WorkerEvent::ScheduleUpdated(
            result.map(|message| (message, status)),
        ));
    });
}

/// Checks whether a newer `cpc` release is available in the background.
pub(super) fn spawn_self_update_check(tx: Sender<WorkerEvent>) {
    thread::spawn(move || {
        let result = chipacabra_app::self_update::check_cli(env!("CARGO_PKG_VERSION"));
        let _ = tx.send(WorkerEvent::SelfUpdateChecked(result));
    });
}

/// Downloads, verifies and installs a `cpc` update in the background.
pub(super) fn spawn_self_update_install(update: AvailableUpdate, tx: Sender<WorkerEvent>) {
    thread::spawn(move || {
        let result = chipacabra_app::self_update::install_cli(&update, &mut |progress| {
            let _ = tx.send(WorkerEvent::SelfUpdateProgress {
                downloaded: progress.downloaded,
                total: progress.total,
            });
        });
        let _ = tx.send(WorkerEvent::SelfUpdateInstalled(result));
    });
}
