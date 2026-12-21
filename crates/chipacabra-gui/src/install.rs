//! Installing selected updates with progress events and history recording.

use chipacabra_core::config::Profile;
use chipacabra_core::model::AppUpdate;
use chipacabra_core::oplog::OperationLog;
use chipacabra_core::ops;
use chipacabra_core::providers::ProviderError;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{AppState, load_profile, resolve_profile, tray, update_key};

#[cfg(target_os = "macos")]
mod appstore;

/// Progress event emitted before each installation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InstallProgress {
    /// Index of the item being installed.
    pub(crate) done: usize,
    /// Total number of selected items.
    pub(crate) total: usize,
    /// Display name of the item.
    pub(crate) name: String,
    /// Package id of the item.
    pub(crate) package: String,
    /// Unique update key including scope.
    pub(crate) key: String,
}

/// Result event emitted after each installation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InstallResult {
    /// Package id of the item.
    pub(crate) package: String,
    /// Display name of the item.
    pub(crate) name: String,
    /// Unique update key including scope.
    pub(crate) key: String,
    /// Whether the installation succeeded.
    pub(crate) ok: bool,
    /// Failure message, when it failed.
    pub(crate) error: Option<String>,
    /// Processes that appear to block this update, when detected.
    pub(crate) blockers: Vec<chipacabra_core::blockers::Blocker>,
}

/// One notification produced while installing updates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum InstallEvent {
    /// Emitted before an item starts installing.
    Progress(InstallProgress),
    /// Emitted after an item finishes.
    Result(InstallResult),
}

/// Summary of one install run.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InstallSummary {
    /// Items installed successfully.
    pub(crate) succeeded: usize,
    /// Items that failed.
    pub(crate) failed: usize,
    /// Path of the operation log, when one was created.
    pub(crate) log_path: Option<String>,
}

/// Installs the selected updates and reports progress through events.
#[tauri::command]
pub(crate) async fn install_updates(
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
    #[cfg(target_os = "macos")]
    if updates.iter().any(|update| update.provider == "appstore") {
        return appstore::install_selected(profile, updates, app);
    }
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
            InstallEvent::Result(result) => record_install_result(app, result),
        },
    );
    InstallSummary {
        succeeded: summary.succeeded,
        failed: summary.failed,
        log_path: log.as_ref().map(|log| log.path().display().to_string()),
    }
}

/// Records history and emits the result event for one finished installation.
fn record_install_result(app: &AppHandle, result: InstallResult) {
    let message = if result.ok {
        chipacabra_core::i18n::TextMessage::new("history.detail.updated", "updated")
    } else if let Some(error) = &result.error {
        chipacabra_core::i18n::TextMessage::new("", error.clone())
    } else {
        chipacabra_core::i18n::TextMessage::new("activity.updateFailed", "update failed")
    };
    let entry = chipacabra_core::state::HistoryEntry::new(
        "install",
        &result.name,
        Some(&result.package),
        result.ok,
        if result.ok {
            "updated".to_owned()
        } else {
            result
                .error
                .clone()
                .unwrap_or_else(|| "update failed".to_owned())
        },
    )
    .with_detail_message(message);
    let _ = chipacabra_core::state::append_history(&entry);
    if result.ok {
        forget_cached_update(app, &result.key);
    }
    let _ = app.emit("install-result", result);
}

/// Shared progress, log and result state for one installation run.
struct InstallState {
    total: usize,
    position: usize,
    succeeded: usize,
    failed: usize,
    log: Option<OperationLog>,
}

impl InstallState {
    fn new(total: usize) -> Self {
        let mut log = OperationLog::create().ok();
        if let Some(log) = log.as_mut() {
            log.record(&format!("start installing {total} update(s)"));
        }
        Self {
            total,
            position: 0,
            succeeded: 0,
            failed: 0,
            log,
        }
    }

    fn log_line(&mut self, message: &str) {
        if let Some(log) = self.log.as_mut() {
            log.record(message);
        }
    }

    fn announce(&mut self, app: &AppHandle, update: &AppUpdate) {
        let label = format!("{} ({})", update.app.name, update.package);
        let _ = app.emit(
            "install-progress",
            InstallProgress {
                done: self.position,
                total: self.total,
                name: update.app.name.clone(),
                package: update.package.clone(),
                key: update_key(update),
            },
        );
        self.log_line(&format!(
            "{}/{} installing {label}",
            self.position + 1,
            self.total
        ));
        self.position += 1;
    }

    fn finish(
        &mut self,
        app: &AppHandle,
        update: &AppUpdate,
        result: Result<(), String>,
        detect_blockers: bool,
    ) {
        let label = format!("{} ({})", update.app.name, update.package);
        match &result {
            Ok(()) => self.log_line(&format!("ok {label}")),
            Err(message) => self.log_line(&format!("failed {label}: {message}")),
        }
        let outcome = result_for(update, result, detect_blockers);
        if outcome.ok {
            self.succeeded += 1;
        } else {
            self.failed += 1;
        }
        record_install_result(app, outcome);
    }

    fn into_summary(mut self) -> InstallSummary {
        self.log_line(&format!(
            "finished: {} succeeded, {} failed",
            self.succeeded, self.failed
        ));
        InstallSummary {
            succeeded: self.succeeded,
            failed: self.failed,
            log_path: self
                .log
                .as_ref()
                .map(|log| log.path().display().to_string()),
        }
    }
}

/// Drops an updated package from the cache and refreshes the tray counter.
fn forget_cached_update(app: &AppHandle, key: &str) {
    let state = app.state::<AppState>();
    let count = state.updates.lock().map(|mut cached| {
        cached.retain(|update| update_key(update) != key);
        cached.len()
    });
    if let Ok(count) = count {
        tray::set_count(app, count);
    }
}

/// Runs each installation, logging and notifying the caller around every item.
///
/// A failed installation is recorded and the next item still runs.
pub(crate) fn install_with<F, N>(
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
                notify(InstallEvent::Result(result_for(update, Ok(()), false)));
            }
            Err(error) => {
                failed += 1;
                let detect_blockers = error_allows_blockers(&error);
                let message = error.to_string();
                if let Some(log) = log.as_mut() {
                    log.record(&format!("failed {label}: {message}"));
                }
                notify(InstallEvent::Result(result_for(
                    update,
                    Err(message),
                    detect_blockers,
                )));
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

/// Whether a failed update can plausibly be fixed by closing processes.
pub(super) fn error_allows_blockers(error: &ProviderError) -> bool {
    matches!(error, ProviderError::CommandFailed { .. })
}

/// Builds the result payload for one update.
fn result_for(
    update: &AppUpdate,
    result: Result<(), String>,
    detect_blockers: bool,
) -> InstallResult {
    let (ok, error, blockers) = match result {
        Ok(()) => (true, None, Vec::new()),
        Err(message) => (
            false,
            Some(message),
            if detect_blockers {
                chipacabra_core::blockers::detect(update)
            } else {
                Vec::new()
            },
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
