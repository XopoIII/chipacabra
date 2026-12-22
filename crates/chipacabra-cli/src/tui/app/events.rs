//! Draining and applying background worker events in the TUI.

use std::sync::mpsc::TryRecvError;

use chipacabra_app::AppEvent;

use super::App;
use crate::tui::model::{OperationResult, Phase, WorkerEvent};

impl App {
    /// Applies all worker events that are already queued.
    pub(in crate::tui) fn drain_events(&mut self) {
        let Some(rx) = self.rx.take() else {
            return;
        };
        let mut events = Vec::new();
        let mut disconnected = false;
        loop {
            match rx.try_recv() {
                Ok(event) => events.push(event),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        for event in events {
            self.apply_event(event);
        }
        if self.phase == Phase::Ready {
            return;
        }
        if disconnected {
            self.set_status("background operation stopped unexpectedly");
            self.errors
                .push("background operation stopped unexpectedly".to_owned());
            self.phase = Phase::Ready;
            self.operation_context = None;
            self.progress = None;
        } else {
            self.rx = Some(rx);
        }
    }

    /// Applies one worker event.
    pub(in crate::tui) fn apply_event(&mut self, event: WorkerEvent) {
        match event {
            WorkerEvent::Checked(Ok(results)) => self.on_checked(results),
            WorkerEvent::Checked(Err(message)) => {
                self.phase = Phase::Ready;
                self.operation_context = None;
                self.progress = None;
                self.errors.push(message.clone());
                self.set_status(message);
            }
            WorkerEvent::Event(event) => self.apply_app_event(event),
            WorkerEvent::Finished(result) => self.apply_finished(result),
            WorkerEvent::Failed(message) => {
                self.phase = Phase::Ready;
                self.operation_context = None;
                self.progress = None;
                self.push_log(format!("failed: {message}"));
                self.errors.push(message.clone());
                self.set_status(message);
            }
        }
    }

    /// Applies a completed provider check.
    fn on_checked(&mut self, results: chipacabra_app::CheckResults) {
        let count = results.updates.len();
        let skipped = results.skipped.len();
        let unmanaged = results.unmanaged.len();
        self.errors = results.errors.clone();
        self.results = results;
        self.update_selected.clear();
        self.selected_apps.clear();
        self.leftover_selected.clear();
        self.action_selected.clear();
        self.blockers.clear();
        self.phase = Phase::Ready;
        self.operation_context = None;
        self.progress = None;
        self.filter_editing = false;
        self.filter.clear();
        self.clamp_cursor();
        let notes = [
            (skipped > 0).then(|| format!("; {skipped} skipped")),
            (unmanaged > 0).then(|| format!("; {unmanaged} without an update source")),
        ]
        .into_iter()
        .flatten()
        .collect::<String>();
        self.status = if !self.errors.is_empty() {
            format!(
                "{count} update(s) available; {} provider error(s) were recorded{notes}",
                self.errors.len()
            )
        } else if count == 0 {
            format!("everything is up to date{notes}")
        } else {
            format!("{count} update(s) available{notes}")
        };
    }

    /// Applies progress or per-item result events.
    fn apply_app_event(&mut self, event: AppEvent) {
        match event {
            AppEvent::CheckProgress { label, percent } => {
                self.phase = Phase::Checking;
                self.set_status(format!("{label} ({percent}%)"));
            }
            AppEvent::InstallProgress(progress) => {
                self.progress = Some((progress.done, progress.total, progress.name.clone()));
                self.set_status(format!(
                    "installing {}/{}: {}",
                    progress.done + 1,
                    progress.total,
                    progress.name
                ));
                self.push_log(format!("installing {}", progress.name));
            }
            AppEvent::InstallStage(stage) => {
                let detail = stage
                    .detail
                    .as_deref()
                    .map_or_else(String::new, |detail| format!(" — {detail}"));
                self.set_status(format!(
                    "installing {}/{}: {} — {}{detail}",
                    stage.done + 1,
                    stage.total,
                    stage.name,
                    stage.stage
                ));
            }
            AppEvent::InstallResult(result) => {
                if result.ok {
                    self.results.remove_target(&result.key);
                    self.push_log(format!("done: {}", result.name));
                    self.update_selected.remove(&result.key);
                } else {
                    let error = result.error.as_deref().unwrap_or("update failed");
                    self.push_log(format!("failed: {}: {error}", result.name));
                    if !result.blockers.is_empty() {
                        self.blockers = result.blockers;
                        let list = chipacabra_core::blockers::describe(&self.blockers);
                        self.set_status(format!(
                            "{} is blocked by {list} — press c to close and retry",
                            result.name
                        ));
                    }
                }
                self.clamp_cursor();
            }
            AppEvent::UninstallProgress(progress) => {
                self.progress = Some((progress.done, progress.total, progress.name.clone()));
                self.set_status(format!(
                    "uninstalling {}/{}: {}",
                    progress.done + 1,
                    progress.total,
                    progress.name
                ));
                self.push_log(format!("uninstalling {}", progress.name));
            }
            AppEvent::UninstallResult(result) => {
                let warnings = result
                    .summary
                    .as_ref()
                    .map_or_default(|summary| summary.warnings.clone());
                if result.ok {
                    self.results.remove_target(&result.key);
                    self.push_log(format!("removed: {}", result.name));
                } else {
                    let error = result.error.as_deref().unwrap_or("uninstall failed");
                    self.push_log(format!("failed: {}: {error}", result.name));
                }
                for warning in warnings {
                    self.push_log(format!("warning: {warning}"));
                }
                self.clamp_cursor();
            }
            AppEvent::CleanupProgress(progress) => {
                let label = if progress.kind == "maintenance" {
                    progress.action_id.as_deref().unwrap_or(&progress.label)
                } else {
                    &progress.label
                };
                let current = progress
                    .current
                    .unwrap_or_else(|| format!("{} item(s)", progress.done));
                self.set_status(format!("cleaning {label}: {current}"));
            }
        }
    }

    /// Applies the terminal result of a mutating operation.
    fn apply_finished(&mut self, result: OperationResult) {
        self.phase = Phase::Ready;
        self.operation_context = None;
        self.progress = None;
        self.blockers.clear();
        match result {
            OperationResult::Install(summary) => self.finish_install(summary),
            OperationResult::Uninstall(summary) => self.finish_uninstall(summary),
            OperationResult::Cleanup(summary) => self.finish_cleanup(summary),
            OperationResult::Maintenance { summaries, errors } => {
                self.finish_maintenance(summaries, errors);
            }
            OperationResult::Doctor(report) => self.finish_doctor(report),
            OperationResult::Undo(report) => self.finish_undo(&report),
        }
    }

    /// Applies a finished install batch.
    fn finish_install(&mut self, summary: chipacabra_app::InstallSummary) {
        self.log_path = summary.log_path.clone().map(std::path::PathBuf::from);
        let verb = if summary.cancelled {
            "installation cancelled"
        } else {
            "installation finished"
        };
        self.set_status(format!(
            "{verb}: {} succeeded, {} failed",
            summary.succeeded, summary.failed
        ));
        self.push_log(format!(
            "finished: {} succeeded, {} failed",
            summary.succeeded, summary.failed
        ));
        self.clamp_cursor();
    }

    /// Applies a finished uninstall batch.
    fn finish_uninstall(&mut self, summary: chipacabra_app::UninstallBatchSummary) {
        if let Some(path) = &summary.log_path {
            self.log_path = Some(std::path::PathBuf::from(path));
        }
        self.selected_apps.clear();
        let verb = if summary.cancelled {
            "uninstall cancelled"
        } else {
            "uninstall finished"
        };
        self.set_status(format!(
            "{verb}: {} succeeded, {} failed",
            summary.succeeded, summary.failed
        ));
        self.push_log(format!(
            "uninstall finished: {} succeeded, {} failed",
            summary.succeeded, summary.failed
        ));
        self.clamp_cursor();
    }

    /// Applies a finished leftover cleanup batch.
    fn finish_cleanup(&mut self, summary: chipacabra_app::LeftoverBatchSummary) {
        let succeeded = summary.results.iter().filter(|result| result.ok).count();
        let failed = summary.results.len().saturating_sub(succeeded);
        for result in &summary.results {
            if result.ok {
                self.results.leftovers.retain(|item| item.id != result.id);
                self.push_log(format!("cleaned: {}", result.name));
            } else {
                self.push_log(format!(
                    "failed: {}: {}",
                    result.name,
                    result.error.as_deref().unwrap_or("cleanup failed")
                ));
            }
        }
        self.leftover_selected.clear();
        self.set_status(format!(
            "cleanup finished: {succeeded} cleaned, {failed} failed"
        ));
        self.clamp_cursor();
    }

    /// Applies finished maintenance actions.
    fn finish_maintenance(
        &mut self,
        summaries: Vec<chipacabra_app::MaintenanceSummary>,
        errors: Vec<String>,
    ) {
        let succeeded = summaries.len();
        for summary in &summaries {
            if let Some(path) = &summary.log_path {
                self.log_path = Some(std::path::PathBuf::from(path));
            }
            self.push_log(format!(
                "cleaned: {} ({} item(s))",
                summary.action_id, summary.removed_items
            ));
        }
        for error in &errors {
            self.push_log(format!("failed: {error}"));
        }
        self.errors.extend(errors.iter().cloned());
        self.action_selected.clear();
        self.set_status(format!(
            "maintenance finished: {succeeded} action(s) succeeded, {} failed",
            errors.len()
        ));
    }

    /// Applies a finished doctor-fix run.
    fn finish_doctor(&mut self, report: chipacabra_app::DoctorFixReport) {
        if !report.checks.is_empty() {
            self.doctor_checks = report.checks;
        }
        for fixed in &report.fixed {
            self.push_log(format!("fixed: {fixed}"));
        }
        for manual in &report.manual {
            self.push_log(format!("manual: {manual}"));
        }
        for failed in &report.failed {
            self.push_log(format!("failed: {failed}"));
        }
        self.set_status(format!(
            "doctor fix finished: {} fixed, {} manual, {} failed",
            report.fixed.len(),
            report.manual.len(),
            report.failed.len()
        ));
        self.clamp_cursor();
    }

    /// Applies a finished quarantine undo.
    fn finish_undo(&mut self, report: &chipacabra_core::quarantine::UndoReport) {
        self.set_status(format!(
            "restored operation {}: {} path(s), {} registry key(s)",
            report.id,
            report.restored_paths.len(),
            report.restored_registry_keys.len()
        ));
        self.push_log(format!("restored operation {}", report.id));
        self.results.leftovers = chipacabra_app::cleanup::plan_leftovers();
        self.leftover_selected.clear();
        self.clamp_cursor();
    }
}
