//! Reattaching the desktop UI to an elevated install helper still running
//! after the previous GUI process exited.

use std::path::Path;
use std::time::{Duration, Instant};

use chipacabra_core::journal::ActiveBatch;
use chipacabra_core::model::AppUpdate;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::elevated_install::EventTail;
use crate::helper::{HelperEvent, InstallJob, read_json_job};
use crate::install::{
    InstallProgress, InstallResult, InstallStageEvent, emit_install_result, result_for,
};

/// Polling interval while tailing a resumed helper.
const TAIL_INTERVAL: Duration = Duration::from_millis(200);

/// Grace period after the heartbeat stops before finishing the resumed batch.
const STALE_GRACE: Duration = Duration::from_secs(2);

/// State returned to the webview when reattaching to an active helper.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ActiveInstallSnapshot {
    /// Progress of the item currently being installed.
    pub(crate) progress: InstallProgress,
    /// Last stage event for the current item.
    pub(crate) stage: Option<InstallStageEvent>,
    /// Operation log path for the tooltip.
    pub(crate) log_path: Option<String>,
}

/// Payload emitted when a resumed helper finishes its batch.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InstallBatchFinished {
    /// Items that finished successfully while reattached.
    pub(crate) succeeded: usize,
    /// Items that failed while reattached.
    pub(crate) failed: usize,
    /// Operation log written by the helper.
    pub(crate) log_path: Option<String>,
}

/// Returns the active helper snapshot and starts tailing its remaining events.
#[tauri::command]
pub(crate) async fn resume_active_install(
    app: AppHandle,
) -> Result<Option<ActiveInstallSnapshot>, String> {
    let Some(journal) = ActiveBatch::load() else {
        return Ok(None);
    };
    if journal.kind != "install" || !journal.is_helper_active() {
        return Ok(None);
    }
    let (Some(job_path), Some(events_path)) =
        (journal.job_path.as_deref(), journal.events_path.as_deref())
    else {
        return Ok(None);
    };
    let job: InstallJob =
        read_json_job(Path::new(job_path)).map_err(|error| format!("cannot read job: {error}"))?;
    let completed = journal.completed.min(job.updates.len());
    let Some(update) = job.updates.get(completed) else {
        return Ok(None);
    };
    let key = crate::update_key(update);
    let progress = InstallProgress {
        done: completed,
        total: job.updates.len(),
        name: update.app.name.clone(),
        package: update.package.clone(),
        key: key.clone(),
    };
    let bytes = std::fs::read(events_path).unwrap_or_default();
    let stage = last_stage_for(&bytes, completed, &key);
    let offset = bytes.len() as u64;
    let log_path = journal.log_path.clone();
    let updates = job.updates.clone();
    let events_path = events_path.to_owned();
    let finish_log = log_path.clone();
    std::thread::spawn(move || {
        let mut tail = EventTail::at_offset(events_path.into(), offset);
        let mut succeeded = 0usize;
        let mut failed = 0usize;
        let mut last_event = Instant::now();
        loop {
            let events = tail.read();
            if !events.is_empty() {
                last_event = Instant::now();
            }
            for event in events {
                apply_event(&app, &updates, event, &mut succeeded, &mut failed);
            }
            let active_journal = ActiveBatch::load();
            let active = active_journal
                .as_ref()
                .is_some_and(ActiveBatch::is_helper_active);
            if active_journal.is_none() || (!active && last_event.elapsed() >= STALE_GRACE) {
                for event in tail.read() {
                    apply_event(&app, &updates, event, &mut succeeded, &mut failed);
                }
                let _ = app.emit(
                    "install-batch-finished",
                    InstallBatchFinished {
                        succeeded,
                        failed,
                        log_path: finish_log.clone(),
                    },
                );
                break;
            }
            std::thread::sleep(TAIL_INTERVAL);
        }
    });
    Ok(Some(ActiveInstallSnapshot {
        progress,
        stage,
        log_path,
    }))
}

/// Scans existing events for the latest stage of the current item.
fn last_stage_for(bytes: &[u8], done: usize, key: &str) -> Option<InstallStageEvent> {
    let text = String::from_utf8_lossy(bytes);
    let mut stage = None;
    for line in text.lines() {
        let Ok(event) = serde_json::from_str::<HelperEvent>(line.trim()) else {
            continue;
        };
        if let HelperEvent::Progress {
            done: event_done,
            total,
            name,
            package,
            key: event_key,
            stage: Some(stage_name),
            downloaded,
            total_bytes,
            bytes_per_second,
            detail,
        } = event
            && event_done == done
            && event_key == key
        {
            stage = Some(InstallStageEvent {
                done,
                total,
                name,
                package,
                key: event_key,
                stage: stage_name,
                downloaded,
                total_bytes,
                bytes_per_second,
                detail,
            });
        }
    }
    stage
}

/// Applies one event from the resumed helper to the webview.
fn apply_event(
    app: &AppHandle,
    updates: &[AppUpdate],
    event: HelperEvent,
    succeeded: &mut usize,
    failed: &mut usize,
) {
    match event {
        HelperEvent::Progress {
            done,
            total,
            name,
            package,
            key,
            stage: None,
            ..
        } => {
            let _ = app.emit(
                "install-progress",
                InstallProgress {
                    done,
                    total,
                    name,
                    package,
                    key,
                },
            );
        }
        HelperEvent::Progress {
            done,
            total,
            name,
            package,
            key,
            stage: Some(stage),
            downloaded,
            total_bytes,
            bytes_per_second,
            detail,
        } => {
            let _ = app.emit(
                "install-stage",
                InstallStageEvent {
                    done,
                    total,
                    name,
                    package,
                    key,
                    stage,
                    downloaded,
                    total_bytes,
                    bytes_per_second,
                    detail,
                },
            );
        }
        HelperEvent::Result {
            package,
            name,
            key,
            ok,
            error,
            elapsed_ms,
        } => {
            let result = if let Some(update) = updates
                .iter()
                .find(|update| crate::update_key(update) == key)
            {
                let detect = !ok
                    && error
                        .as_deref()
                        .is_some_and(|message| message.contains("provider command failed"));
                result_for(
                    update,
                    if ok {
                        Ok(())
                    } else {
                        Err(error.clone().unwrap_or_default())
                    },
                    detect,
                    elapsed_ms,
                )
            } else {
                InstallResult {
                    package,
                    name,
                    key,
                    ok,
                    error,
                    blockers: Vec::new(),
                    elapsed_ms,
                }
            };
            if ok {
                *succeeded += 1;
            } else {
                *failed += 1;
            }
            emit_install_result(app, result);
        }
    }
}
