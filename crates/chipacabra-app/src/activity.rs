//! Operation history, snapshots and interrupted-batch recovery.

use chipacabra_core::journal::{self, InterruptedBatch};
use chipacabra_core::state::{self, CheckSnapshot, HistoryEntry};

/// Returns recorded operation history, oldest first.
pub fn history() -> Vec<HistoryEntry> {
    state::load_history()
}

/// Returns the last saved check snapshot, when one exists.
pub fn last_snapshot() -> Option<CheckSnapshot> {
    CheckSnapshot::load()
}

/// Recovers an interrupted batch journal, if one was left behind.
pub fn recover_interrupted() -> Option<InterruptedBatch> {
    journal::recover_interrupted()
}

/// Removes expired quarantine entries using the default limits.
pub fn prune_quarantine() {
    chipacabra_core::quarantine::prune_defaults();
}

/// Returns the operation logs directory.
pub fn logs_dir() -> std::path::PathBuf {
    chipacabra_core::oplog::logs_dir()
}
