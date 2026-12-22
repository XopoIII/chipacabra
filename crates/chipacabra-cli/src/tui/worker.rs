//! Background workers for checking, installing and mutating operations.
//!
//! Every worker delegates to `chipacabra-app`; the TUI only forwards events and
//! cancels or confirms through the shared operation context.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use chipacabra_app::{AppEvent, CheckMode, CheckRequest, OperationContext};
// OperationContext is passed in by the TUI so cancellation keys can stop
// install, uninstall, cleanup, maintenance and diagnostic operations.
use chipacabra_core::config::Profile;
use chipacabra_core::model::AppUpdate;

use super::model::{OperationResult, WorkerEvent};

/// Boots a background provider check.
pub(super) fn spawn_check(profile_path: PathBuf) -> Receiver<WorkerEvent> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let context = OperationContext::new();
        let request = CheckRequest {
            profile_path,
            mode: CheckMode::All,
            sync: true,
        };
        let mut sink = |event: AppEvent| {
            let _ = tx.send(WorkerEvent::Event(event));
        };
        let result = chipacabra_app::updates::check(&request, &context, &mut sink)
            .map_err(|error| error.to_string());
        let _ = tx.send(WorkerEvent::Checked(result));
    });
    rx
}

/// Installs selected updates on a background thread.
pub(super) fn spawn_install(
    profile: Profile,
    updates: Vec<AppUpdate>,
    context: OperationContext,
) -> Receiver<WorkerEvent> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut sink = |event: AppEvent| {
            let _ = tx.send(WorkerEvent::Event(event));
        };
        let summary =
            chipacabra_app::install::install_batch(&profile, &updates, &context, &mut sink);
        let _ = tx.send(WorkerEvent::Finished(OperationResult::Install(summary)));
    });
    rx
}

/// Uninstalls applications on a background thread.
pub(super) fn spawn_uninstall(
    updates: Vec<AppUpdate>,
    selections: Vec<chipacabra_app::removal::UninstallSelection>,
    context: OperationContext,
) -> Receiver<WorkerEvent> {
    let (tx, rx) = mpsc::channel();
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
    rx
}

/// Cleans leftovers on a background thread.
pub(super) fn spawn_cleanup(
    items: Vec<chipacabra_app::cleanup::LeftoverChoice>,
    context: OperationContext,
) -> Receiver<WorkerEvent> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut sink = |event: AppEvent| {
            let _ = tx.send(WorkerEvent::Event(event));
        };
        let summary = chipacabra_app::cleanup::clean_leftovers(&items, &context, &mut sink);
        let _ = tx.send(WorkerEvent::Finished(OperationResult::Cleanup(summary)));
    });
    rx
}

/// Runs selected maintenance actions sequentially on a background thread.
pub(super) fn spawn_maintenance(
    actions: Vec<(String, String)>,
    context: OperationContext,
) -> Receiver<WorkerEvent> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut summaries = Vec::new();
        let mut errors = Vec::new();
        for (provider, action_id) in actions {
            let mut sink = |event: AppEvent| {
                let _ = tx.send(WorkerEvent::Event(event));
            };
            match chipacabra_app::cleanup::run_maintenance(
                &provider, &action_id, &context, &mut sink,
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
    rx
}

/// Undoes the newest (or named) quarantined cleanup.
pub(super) fn spawn_undo(id: Option<String>, context: OperationContext) -> Receiver<WorkerEvent> {
    let (tx, rx) = mpsc::channel();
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
    rx
}

/// Runs safe environment fixes on a background thread.
pub(super) fn spawn_doctor_fix(
    profile_path: PathBuf,
    context: OperationContext,
) -> Receiver<WorkerEvent> {
    let (tx, rx) = mpsc::channel();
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
    rx
}
