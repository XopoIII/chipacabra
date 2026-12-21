//! Elevated helper process protocol and install execution.
//!
//! The non-elevated GUI writes a job file and starts the same executable with
//! `--elevated-install <job.json>` through one UAC prompt. The helper appends
//! JSON-line events to `events_path` and exits when the batch finishes. The
//! parent tails that file and forwards events to the webview.

use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use chipacabra_core::config::Profile;
use chipacabra_core::journal::ActiveBatch;
use chipacabra_core::model::AppUpdate;
use chipacabra_core::oplog::OperationLog;
use chipacabra_core::ops;
use serde::{Deserialize, Serialize};

/// Job handed to the elevated install helper.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InstallJob {
    /// Path of the profile used for provider rules.
    pub(crate) profile_path: String,
    /// Updates selected for installation, in execution order.
    pub(crate) updates: Vec<AppUpdate>,
    /// File receiving one JSON event per line.
    pub(crate) events_path: String,
    /// Operation log receiving helper lines.
    #[serde(default)]
    pub(crate) log_path: String,
    /// Unix timestamp when the batch started.
    #[serde(default)]
    pub(crate) started_at: u64,
    /// Heartbeat file refreshed while the helper process is alive.
    #[serde(default)]
    pub(crate) heartbeat_path: String,
    /// Optional cancellation flag file.
    #[serde(default)]
    pub(crate) cancel_path: Option<String>,
}

/// How often the helper refreshes its liveness heartbeat file.
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(2);

/// How often the helper writes an installing heartbeat into the operation log.
const LOG_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(30);

/// One event written by the elevated install helper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum HelperEvent {
    /// Item or stage progress.
    Progress {
        /// Zero-based item index.
        done: usize,
        /// Total items in the batch.
        total: usize,
        /// Display name.
        name: String,
        /// Package id.
        package: String,
        /// Update key including scope.
        key: String,
        /// Stage identifier for intra-item progress events.
        #[serde(default)]
        stage: Option<String>,
        /// Bytes downloaded so far.
        #[serde(default)]
        downloaded: Option<u64>,
        /// Total bytes expected.
        #[serde(default)]
        total_bytes: Option<u64>,
        /// Transfer rate in bytes per second.
        #[serde(default)]
        bytes_per_second: Option<u64>,
        /// Optional status detail such as a retry notice.
        #[serde(default)]
        detail: Option<String>,
    },
    /// Final result of one item.
    Result {
        /// Package id.
        package: String,
        /// Display name.
        name: String,
        /// Update key including scope.
        key: String,
        /// Whether installation succeeded.
        ok: bool,
        /// Error text when it failed.
        error: Option<String>,
        /// How long the item took.
        elapsed_ms: u64,
    },
}

/// Runs the elevated helper when the process was started with a helper flag.
///
/// Returns the process exit code when a helper mode matched.
pub(crate) fn maybe_run_helper() -> Option<i32> {
    let mut args = std::env::args().skip(1);
    let mode = args.next()?;
    let job_path = args.next()?;
    match mode.as_str() {
        "--elevated-install" => Some(run_install_job(Path::new(&job_path))),
        "--elevated-uninstall" => Some(crate::removal::run_uninstall_helper(Path::new(&job_path))),
        _ => None,
    }
}

/// Executes an install job and writes events for the parent process.
#[expect(
    clippy::too_many_lines,
    reason = "the helper batch loop stays linear so log and event order is easy to audit"
)]
fn run_install_job(job_path: &Path) -> i32 {
    let job: InstallJob = match read_job(job_path) {
        Ok(job) => job,
        Err(_) => return 1,
    };
    let profile = Profile::load_or_default(Path::new(&job.profile_path)).unwrap_or_default();
    let events_path = PathBuf::from(&job.events_path);
    let cancel_path = job.cancel_path.as_deref().map(PathBuf::from);
    let mut log = OperationLog::open_existing(Path::new(&job.log_path), job.started_at).ok();
    chipacabra_core::cancel::clear();
    let stop = Arc::new(AtomicBool::new(false));
    let heartbeat = spawn_heartbeat(
        PathBuf::from(&job.heartbeat_path),
        cancel_path.clone(),
        Arc::clone(&stop),
    );
    let mut journal = ActiveBatch::load();
    let total = job.updates.len();
    let mut succeeded = 0usize;
    let mut failed = 0usize;
    let mut cancelled = false;
    for (index, update) in job.updates.iter().enumerate() {
        if is_cancelled(cancel_path.as_deref()) {
            cancelled = true;
            break;
        }
        let key = crate::update_key(update);
        let label = format!("{} ({})", update.app.name, update.package);
        emit_item_start(&events_path, update, &key, index, total);
        if let Some(journal) = journal.as_mut() {
            journal.current = Some(label.clone());
            let _ = journal.save();
        }
        if let Some(log) = log.as_mut() {
            log.record(&format!("{}/{total} installing {label}", index + 1));
        }
        let (ok, error, elapsed_ms) =
            run_item(&profile, update, &key, index, total, &events_path, &mut log);
        let seconds = elapsed_ms / 1000;
        if !ok && error.as_deref() == Some("cancelled") && is_cancelled(cancel_path.as_deref()) {
            cancelled = true;
            if let Some(log) = log.as_mut() {
                log.record(&format!("cancelled {label} ({seconds}s)"));
            }
            if let Some(journal) = journal.as_mut() {
                journal.current = None;
                let _ = journal.save();
            }
            break;
        }
        if ok {
            succeeded += 1;
            if let Some(log) = log.as_mut() {
                log.record(&format!("ok {label} ({seconds}s)"));
            }
        } else {
            failed += 1;
            if let Some(log) = log.as_mut() {
                let message = error.as_deref().unwrap_or("update failed");
                log.record(&format!("failed {label}: {message} ({seconds}s)"));
            }
        }
        let result = crate::install::InstallResult {
            package: update.package.clone(),
            name: update.app.name.clone(),
            key: key.clone(),
            ok,
            error: error.clone(),
            blockers: Vec::new(),
            elapsed_ms,
        };
        crate::install::append_install_history(Some(update), &result);
        emit(
            &events_path,
            &HelperEvent::Result {
                package: update.package.clone(),
                name: update.app.name.clone(),
                key,
                ok,
                error,
                elapsed_ms,
            },
        );
        if let Some(journal) = journal.as_mut() {
            journal.current = None;
            journal.completed = journal.completed.saturating_add(1);
            let _ = journal.save();
        }
        if is_cancelled(cancel_path.as_deref()) {
            cancelled = true;
            break;
        }
    }
    if let Some(log) = log.as_mut() {
        if cancelled {
            let processed = succeeded + failed;
            log.record(&format!("cancelled after {processed} of {total} update(s)"));
        } else {
            log.record(&format!("finished: {succeeded} succeeded, {failed} failed"));
        }
    }
    ActiveBatch::clear();
    chipacabra_core::cancel::clear();
    stop.store(true, Ordering::Relaxed);
    let _ = heartbeat.join();
    0
}

/// Whether the user requested cancellation through the flag or global state.
fn is_cancelled(cancel_path: Option<&Path>) -> bool {
    chipacabra_core::cancel::is_requested() || cancel_path.is_some_and(Path::exists)
}

/// Emits the item boundary progress event.
fn emit_item_start(events_path: &Path, update: &AppUpdate, key: &str, index: usize, total: usize) {
    emit(
        events_path,
        &HelperEvent::Progress {
            done: index,
            total,
            name: update.app.name.clone(),
            package: update.package.clone(),
            key: key.to_owned(),
            stage: None,
            downloaded: None,
            total_bytes: None,
            bytes_per_second: None,
            detail: None,
        },
    );
}

/// Runs one item, logging stages and forwarding events to the parent.
fn run_item(
    profile: &Profile,
    update: &AppUpdate,
    key: &str,
    index: usize,
    total: usize,
    events_path: &Path,
    log: &mut Option<OperationLog>,
) -> (bool, Option<String>, u64) {
    let label = format!("{} ({})", update.app.name, update.package);
    let started = Instant::now();
    let mut last_stage: Option<&'static str> = None;
    let mut last_detail: Option<String> = None;
    let mut last_heartbeat = Instant::now();
    let outcome = {
        let mut sink = |event: chipacabra_core::progress::ProgressEvent| {
            let stage_name = event.stage.as_str();
            let stage_changed = last_stage != Some(stage_name);
            if stage_changed {
                last_stage = Some(stage_name);
            }
            let detail_changed = event
                .detail
                .as_deref()
                .is_some_and(|detail| last_detail.as_deref() != Some(detail));
            if detail_changed {
                last_detail.clone_from(&event.detail);
            }
            let detail = detail_changed.then_some(event.detail.as_deref()).flatten();
            record_item_progress(
                log,
                &label,
                stage_name,
                stage_changed,
                detail,
                &mut last_heartbeat,
                started,
            );
            emit(
                events_path,
                &HelperEvent::Progress {
                    done: index,
                    total,
                    name: update.app.name.clone(),
                    package: update.package.clone(),
                    key: key.to_owned(),
                    stage: Some(stage_name.to_owned()),
                    downloaded: event.downloaded,
                    total_bytes: event.total,
                    bytes_per_second: event.bytes_per_second,
                    detail: event.detail,
                },
            );
        };
        ops::install_with_progress(profile, update, &mut sink)
    };
    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    match outcome {
        Ok(()) => (true, None, elapsed_ms),
        Err(error) => (false, Some(error.to_string()), elapsed_ms),
    }
}

/// Writes stage changes, retry details and periodic heartbeats to the log.
fn record_item_progress(
    log: &mut Option<OperationLog>,
    label: &str,
    stage_name: &str,
    stage_changed: bool,
    detail: Option<&str>,
    last_heartbeat: &mut Instant,
    started: Instant,
) {
    let Some(log) = log.as_mut() else {
        return;
    };
    if stage_changed {
        log.record(&format!("{label}: {stage_name}"));
    }
    if let Some(detail) = detail {
        log.record(&format!("{label}: {detail}"));
    }
    if last_heartbeat.elapsed() >= LOG_HEARTBEAT_INTERVAL {
        *last_heartbeat = Instant::now();
        log.record(&format!(
            "{label}: still {stage_name} ({}s)",
            started.elapsed().as_secs()
        ));
    }
}

/// Refreshes `path` and watches the cancellation flag while the helper runs.
fn spawn_heartbeat(
    path: PathBuf,
    cancel_path: Option<PathBuf>,
    stop: Arc<AtomicBool>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            if cancel_path.as_deref().is_some_and(Path::exists) {
                chipacabra_core::cancel::request();
            }
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_secs());
            let _ = std::fs::write(&path, format!("{stamp}\n"));
            for _ in 0..8 {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                thread::sleep(HEARTBEAT_INTERVAL / 8);
                if cancel_path.as_deref().is_some_and(Path::exists) {
                    chipacabra_core::cancel::request();
                }
            }
        }
    })
}

/// Reads a helper job file.
fn read_job<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T, String> {
    read_json_job(path)
}

/// Creates a unique temporary directory for one elevated job.
pub(crate) fn unique_temp_dir(prefix: &str) -> Result<PathBuf, String> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let dir = std::env::temp_dir().join(format!("{prefix}-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|error| format!("cannot create temp dir: {error}"))?;
    Ok(dir)
}

/// Appends one JSON line and flushes it so the parent can tail immediately.
fn emit(path: &Path, event: &HelperEvent) {
    append_json_line(path, event);
}

/// Appends any serialisable value as one JSON line and flushes it.
pub(crate) fn append_json_line<T: Serialize>(path: &Path, event: &T) {
    let Ok(line) = serde_json::to_string(event) else {
        return;
    };
    let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) else {
        return;
    };
    let _ = writeln!(file, "{line}");
    let _ = file.flush();
}

/// Reads a helper job file into a caller-chosen type.
pub(crate) fn read_json_job<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T, String> {
    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    serde_json::from_str(&text).map_err(|error| error.to_string())
}
