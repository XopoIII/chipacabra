//! Leftover cleanup, maintenance actions and quarantine undo.

use chipacabra_core::i18n::TextMessage;
use chipacabra_core::leftovers::{self, Leftover, LeftoverKind};
use chipacabra_core::maintenance::{self, MaintenanceAction};
use chipacabra_core::oplog::OperationLog;
use chipacabra_core::quarantine::{Manifest, UndoReport};
use chipacabra_core::state::HistoryEntry;
use serde::{Deserialize, Serialize};

use crate::context::{EventSink, OperationContext};
use crate::error::AppResult;
use crate::events::AppEvent;
use crate::types::{CleanupProgress, LeftoverBatchResult, LeftoverBatchSummary, LeftoverSummary};

/// Scans the machine and returns cleanup leftovers.
pub fn plan_leftovers() -> Vec<Leftover> {
    let apps = chipacabra_core::scan::installed_apps();
    leftovers::scan(&apps)
}

/// Returns only review-oriented orphaned application data candidates.
pub fn plan_orphans() -> Vec<Leftover> {
    plan_leftovers()
        .into_iter()
        .filter(|item| item.kind == LeftoverKind::OrphanedData)
        .collect()
}

/// Cleans one leftover, recording a log, history entry and undo notes.
pub fn clean_leftover(id: &str, context: &OperationContext) -> AppResult<LeftoverSummary> {
    context.scope(|| clean_one_leftover_scoped(id, true))
}

/// Cleans one leftover inside an active cancellation scope.
fn clean_one_leftover_scoped(id: &str, allow_risky: bool) -> AppResult<LeftoverSummary> {
    let mut log = OperationLog::create().ok();
    if let Some(log) = log.as_mut() {
        log.record(&format!("cleaning leftover {id}"));
    }
    match leftovers::clean_with(id, allow_risky) {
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
            let entry = HistoryEntry::new("cleanup", &outcome.name, None, true, detail.clone())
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
            let entry = HistoryEntry::new("cleanup", id, None, false, error.clone())
                .with_detail_message(TextMessage::new("", error.clone()));
            let _ = chipacabra_core::state::append_history(&entry);
            Err(crate::AppError::message("cleanup.failed", error))
        }
    }
}

/// One leftover selected for batch cleanup.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftoverChoice {
    /// Stable leftover id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Whether the frontend explicitly confirmed a risky item.
    #[serde(default)]
    pub allow_risky: bool,
}

/// Cleans several leftovers sequentially with progress and cancellation.
pub fn clean_leftovers(
    items: &[LeftoverChoice],
    context: &OperationContext,
    events: EventSink<'_>,
) -> LeftoverBatchSummary {
    context.scope(|| clean_leftovers_scoped(items, context, events))
}

/// Runs a leftover batch inside an active cancellation scope.
fn clean_leftovers_scoped(
    items: &[LeftoverChoice],
    context: &OperationContext,
    events: EventSink<'_>,
) -> LeftoverBatchSummary {
    let total = u64::try_from(items.len()).unwrap_or(u64::MAX);
    let mut results = Vec::new();
    let mut cancelled = false;
    for (index, item) in items.iter().enumerate() {
        if context.is_cancelled() {
            cancelled = true;
            break;
        }
        let done = u64::try_from(index).unwrap_or(u64::MAX);
        events(AppEvent::CleanupProgress(leftover_progress(
            &item.name,
            Some(item.name.clone()),
            done,
            total,
        )));
        match clean_one_leftover_scoped(&item.id, item.allow_risky) {
            Ok(summary) => results.push(LeftoverBatchResult {
                id: item.id.clone(),
                name: item.name.clone(),
                ok: true,
                summary: Some(summary),
                error: None,
            }),
            Err(error) => results.push(LeftoverBatchResult {
                id: item.id.clone(),
                name: item.name.clone(),
                ok: false,
                summary: None,
                error: Some(error.to_string()),
            }),
        }
        let done = u64::try_from(index + 1).unwrap_or(u64::MAX);
        events(AppEvent::CleanupProgress(leftover_progress(
            &item.name,
            Some(item.name.clone()),
            done,
            total,
        )));
    }
    LeftoverBatchSummary { results, cancelled }
}

/// Builds a leftover progress event.
fn leftover_progress(
    label: &str,
    current: Option<String>,
    done: u64,
    total: u64,
) -> CleanupProgress {
    CleanupProgress {
        kind: "leftovers".to_owned(),
        label: label.to_owned(),
        provider: None,
        action_id: None,
        current,
        done,
        total: Some(total),
        bytes: None,
        cancellable: true,
    }
}

/// Builds maintenance cleanup actions for the requested providers.
pub fn maintenance_plan(providers: &[String]) -> Vec<MaintenanceAction> {
    maintenance::plan(providers)
}

/// Runs one maintenance action with progress, history and logging.
pub fn run_maintenance(
    provider: &str,
    action_id: &str,
    selected_path: Option<&str>,
    context: &OperationContext,
    events: EventSink<'_>,
) -> AppResult<MaintenanceSummary> {
    context.scope(|| run_maintenance_scoped(provider, action_id, selected_path, events))
}

/// Executes a maintenance action inside an active cancellation scope.
fn run_maintenance_scoped(
    provider: &str,
    action_id: &str,
    selected_path: Option<&str>,
    events: EventSink<'_>,
) -> AppResult<MaintenanceSummary> {
    let mut log = OperationLog::create().ok();
    let subject = selected_path.map_or_else(
        || format!("{provider}/{action_id}"),
        |path| format!("{provider}/{action_id} [{path}]"),
    );
    if let Some(log) = log.as_mut() {
        log.record(&format!("cleaning {subject}"));
    }
    let result =
        maintenance::run_selected_with_progress(provider, action_id, selected_path, |progress| {
            events(AppEvent::CleanupProgress(CleanupProgress {
                kind: "maintenance".to_owned(),
                label: progress.action_id.clone(),
                provider: Some(progress.provider.clone()),
                action_id: Some(progress.action_id.clone()),
                current: progress.current.clone(),
                done: progress.done,
                total: progress.total,
                bytes: Some(progress.bytes),
                cancellable: true,
            }));
        });
    match result {
        Ok(outcome) => {
            let detail = maintenance_detail(&outcome);
            if let Some(log) = log.as_mut() {
                if outcome.cancelled {
                    log.record(&format!("cancelled {subject}: {detail}"));
                } else {
                    log.record(&format!("ok {subject}: {detail}"));
                }
                for warning in &outcome.warnings {
                    log.record(&format!("warning: {warning}"));
                }
            }
            let entry = HistoryEntry::new(
                "cleanup",
                &format!("{provider}: {action_id}"),
                None,
                !outcome.cancelled,
                detail.clone(),
            )
            .with_detail_message(TextMessage::new("", detail));
            let _ = chipacabra_core::state::append_history(&entry);
            let log_path = log.as_ref().map(|log| log.path().display().to_string());
            Ok(MaintenanceSummary::from_outcome(outcome, log_path))
        }
        Err(error) => {
            let message = error.to_string();
            if let Some(log) = log.as_mut() {
                log.record(&format!("failed {subject}: {message}"));
            }
            let entry = HistoryEntry::new(
                "cleanup",
                &format!("{provider}: {action_id}"),
                None,
                false,
                message.clone(),
            )
            .with_detail_message(TextMessage::new("", message.clone()));
            let _ = chipacabra_core::state::append_history(&entry);
            Err(error.into())
        }
    }
}

/// Human-readable outcome summary used in logs and history.
fn maintenance_detail(outcome: &maintenance::MaintenanceOutcome) -> String {
    if outcome.cancelled {
        format!(
            "stopped after {} item(s), freed {} bytes",
            outcome.removed_items,
            outcome.freed_bytes.unwrap_or(0)
        )
    } else {
        outcome.freed_bytes.map_or_else(
            || format!("removed {} item(s)", outcome.removed_items),
            |bytes| {
                format!(
                    "removed {} item(s), freed {} bytes",
                    outcome.removed_items, bytes
                )
            },
        )
    }
}

/// Lists quarantined cleanup operations, oldest first.
pub fn quarantine_list() -> Vec<Manifest> {
    chipacabra_core::quarantine::list()
}

/// Restores the newest (or named) quarantined operation.
pub fn undo_quarantine(id: Option<&str>, context: &OperationContext) -> AppResult<UndoReport> {
    context.scope(|| {
        chipacabra_core::quarantine::undo(id)
            .map_err(|error| crate::AppError::message("undo.failed", error))
    })
}

/// Returns the quarantine directory path.
pub fn quarantine_path() -> std::path::PathBuf {
    chipacabra_core::quarantine::root()
}

/// Providers with known maintenance actions.
pub const MAINTENANCE_PROVIDERS: &[&str] = &[
    "brew",
    "npm",
    "pip",
    "cargo",
    "gem",
    "appstore",
    "github",
    "chipacabra",
    "storage",
    "wsl",
    "linux",
    "flatpak",
];

/// Returns the default list of maintenance providers to preview.
pub fn default_maintenance_providers() -> Vec<String> {
    MAINTENANCE_PROVIDERS
        .iter()
        .map(|provider| (*provider).to_owned())
        .collect()
}

/// Summary of a maintenance action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaintenanceSummary {
    /// Provider id.
    pub provider: String,
    /// Action id.
    pub action_id: String,
    /// Removed items count.
    pub removed_items: usize,
    /// Freed bytes, when measurable.
    pub freed_bytes: Option<u64>,
    /// Bounded command output, when a command ran.
    pub output: Option<String>,
    /// Cleanup warnings.
    pub warnings: Vec<String>,
    /// Whether the action was cancelled.
    pub cancelled: bool,
    /// Path of the operation log, when one was created.
    pub log_path: Option<String>,
}

impl MaintenanceSummary {
    /// Builds a summary from a core maintenance outcome and log path.
    pub fn from_outcome(
        outcome: maintenance::MaintenanceOutcome,
        log_path: Option<String>,
    ) -> Self {
        Self {
            provider: outcome.provider,
            action_id: outcome.action_id,
            removed_items: outcome.removed_items,
            freed_bytes: outcome.freed_bytes,
            output: outcome.output,
            warnings: outcome.warnings,
            cancelled: outcome.cancelled,
            log_path,
        }
    }
}
