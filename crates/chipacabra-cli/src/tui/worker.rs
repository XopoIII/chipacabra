//! Background workers for checking and installing updates.
//!
//! The core is blocking, so each operation runs on its own thread and reports
//! progress through a channel while the UI keeps drawing and handling keys.

use std::sync::mpsc::{self, Receiver};
use std::thread;

use chipacabra_core::config::Profile;
use chipacabra_core::model::AppUpdate;
use chipacabra_core::oplog::OperationLog;
use chipacabra_core::ops;

use super::model::WorkerEvent;

/// Scans the inventory and checks every provider on a background thread.
pub(super) fn spawn_check(profile: Profile) -> Receiver<WorkerEvent> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let report = ops::check(&profile);
        let _ = chipacabra_core::state::CheckSnapshot::from_report(&report).save();
        let _ = tx.send(WorkerEvent::Checked(report));
    });
    rx
}

/// Installs the selected updates one by one on a background thread.
pub(super) fn spawn_install(
    profile: Profile,
    updates: Vec<AppUpdate>,
    mut log: OperationLog,
) -> Receiver<WorkerEvent> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let total = updates.len();
        let mut succeeded = 0usize;
        let mut failed = 0usize;
        log.record(&format!("start installing {total} update(s)"));
        for (index, update) in updates.iter().enumerate() {
            let label = format!("{} ({})", update.app.name, update.package);
            log.record(&format!("{}/{total} installing {label}", index + 1));
            let _ = tx.send(WorkerEvent::InstallStarted {
                done: index,
                total,
                name: update.app.name.clone(),
            });
            match ops::install(&profile, update) {
                Ok(()) => {
                    succeeded += 1;
                    log.record(&format!("ok {label}"));
                    let entry = chipacabra_core::state::HistoryEntry::new(
                        "install",
                        &update.app.name,
                        Some(&update.package),
                        true,
                        format!("updated to {}", update.available),
                    );
                    let _ = chipacabra_core::state::append_history(&entry);
                    let _ = tx.send(WorkerEvent::InstallFinished {
                        name: update.app.name.clone(),
                        result: Ok(()),
                        blockers: Vec::new(),
                    });
                }
                Err(error) => {
                    failed += 1;
                    let message = error.to_string();
                    let entry = chipacabra_core::state::HistoryEntry::new(
                        "install",
                        &update.app.name,
                        Some(&update.package),
                        false,
                        message.clone(),
                    );
                    let _ = chipacabra_core::state::append_history(&entry);
                    let blockers = chipacabra_core::blockers::detect(update);
                    if !blockers.is_empty() {
                        log.record(&format!(
                            "blocked by: {}",
                            chipacabra_core::blockers::describe(&blockers)
                        ));
                    }
                    log.record(&format!("failed {label}: {message}"));
                    let _ = tx.send(WorkerEvent::InstallFinished {
                        name: update.app.name.clone(),
                        result: Err(message),
                        blockers,
                    });
                }
            }
        }
        log.record(&format!("finished: {succeeded} succeeded, {failed} failed"));
        let _ = tx.send(WorkerEvent::InstallDone { succeeded, failed });
    });
    rx
}
