//! Elevated uninstall helper job, events and incremental tail reader.

use std::path::{Path, PathBuf};
use std::time::Instant;

use chipacabra_core::model::AppUpdate;
use serde::{Deserialize, Serialize};

use crate::helper::{append_json_line, read_json_job};

use super::UninstallSummary;

/// One preview entry in a batch uninstall.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BatchPlanItem {
    /// Webview key identifying the target.
    pub(crate) key: String,
    /// Serialized uninstall plan matching the single uninstall preview.
    pub(crate) plan: serde_json::Value,
}
/// Per-application leftover selection sent by the webview.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct BatchUninstallSelection {
    /// Webview key identifying the target.
    pub(crate) key: String,
    /// Selected macOS leftover item ids.
    #[serde(default)]
    pub(crate) selected: Option<Vec<String>>,
}

/// Item boundary progress event for batch uninstall.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UninstallProgress {
    /// Zero-based item index.
    pub(crate) done: usize,
    /// Total items in the batch.
    pub(crate) total: usize,
    /// Webview key identifying the target.
    pub(crate) key: String,
    /// Display name.
    pub(crate) name: String,
    /// Package id.
    pub(crate) package: String,
}
/// Result event emitted after one item of a batch uninstall.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UninstallResultEvent {
    /// Webview key identifying the target.
    pub(crate) key: String,
    /// Display name.
    pub(crate) name: String,
    /// Whether uninstalling succeeded.
    pub(crate) ok: bool,
    /// Failure message, when it failed.
    pub(crate) error: Option<String>,
    /// Detailed summary, when it succeeded.
    pub(crate) summary: Option<UninstallSummary>,
}

/// Summary of one batch uninstall run.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UninstallBatchSummary {
    /// Items removed successfully.
    pub(crate) succeeded: usize,
    /// Items that failed.
    pub(crate) failed: usize,
    /// Path of the operation log, when one was created.
    pub(crate) log_path: Option<String>,
}

/// One application queued for the elevated uninstall helper.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct UninstallJobTarget {
    /// Webview key identifying this uninstall target.
    pub(super) key: String,
    /// Cached update or up-to-date application.
    pub(super) update: AppUpdate,
    /// Selected macOS leftover item ids.
    #[serde(default)]
    pub(super) selected: Option<Vec<String>>,
}

/// Job handed to the elevated uninstall helper.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct UninstallJob {
    /// Applications to uninstall, in display order.
    pub(super) targets: Vec<UninstallJobTarget>,
    /// File receiving one JSON event per line.
    pub(super) events_path: String,
}

/// Event written by a helper or consumed from the tail reader.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(super) enum UninstallHelperEvent {
    /// Item boundary progress.
    Progress {
        /// Zero-based item index.
        done: usize,
        /// Total items in the batch.
        total: usize,
        /// Webview key identifying this uninstall target.
        key: String,
        /// Display name.
        name: String,
        /// Package id.
        package: String,
    },
    /// Final result of one item.
    Result {
        /// Webview key identifying this uninstall target.
        key: String,
        /// Display name.
        name: String,
        /// Whether uninstalling succeeded.
        ok: bool,
        /// Failure message, when it failed.
        error: Option<String>,
        /// Detailed summary, when it succeeded.
        summary: Option<Box<UninstallSummary>>,
        /// Duration in milliseconds.
        elapsed_ms: u64,
    },
}

/// Runs the elevated uninstall helper process for one job file.
pub(super) fn run_helper(job_path: &Path) -> i32 {
    let job: UninstallJob = match read_json_job(job_path) {
        Ok(job) => job,
        Err(_) => return 1,
    };
    let events_path = PathBuf::from(&job.events_path);
    let total = job.targets.len();
    for (index, target) in job.targets.iter().enumerate() {
        append_json_line(
            &events_path,
            &UninstallHelperEvent::Progress {
                done: index,
                total,
                key: target.key.clone(),
                name: target.update.app.name.clone(),
                package: target.update.package.clone(),
            },
        );
        let started = Instant::now();
        let outcome = super::run_uninstall(&target.update, target.selected.clone());
        let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let event = match outcome {
            Ok(summary) => UninstallHelperEvent::Result {
                key: target.key.clone(),
                name: target.update.app.name.clone(),
                ok: true,
                error: None,
                summary: Some(Box::new(summary)),
                elapsed_ms,
            },
            Err(error) => UninstallHelperEvent::Result {
                key: target.key.clone(),
                name: target.update.app.name.clone(),
                ok: false,
                error: Some(error),
                summary: None,
                elapsed_ms,
            },
        };
        append_json_line(&events_path, &event);
    }
    0
}

/// Incremental JSON-lines reader for uninstall helper events.
pub(super) struct UninstallEventTail {
    path: PathBuf,
    offset: u64,
    pending: String,
}

impl UninstallEventTail {
    /// Creates a tail reader for `path`.
    pub(super) fn new(path: PathBuf) -> Self {
        Self {
            path,
            offset: 0,
            pending: String::new(),
        }
    }

    /// Reads newly appended complete events.
    pub(super) fn read(&mut self) -> Vec<UninstallHelperEvent> {
        let Ok(bytes) = std::fs::read(&self.path) else {
            return Vec::new();
        };
        let length = bytes.len() as u64;
        if length <= self.offset {
            return Vec::new();
        }
        let start = usize::try_from(self.offset).unwrap_or(bytes.len());
        self.offset = length;
        let chunk = String::from_utf8_lossy(&bytes[start..]);
        self.pending.push_str(&chunk);
        let mut events = Vec::new();
        while let Some(position) = self.pending.find('\n') {
            let line: String = self.pending.drain(..=position).collect();
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if let Ok(event) = serde_json::from_str::<UninstallHelperEvent>(line) {
                events.push(event);
            }
        }
        events
    }
}
