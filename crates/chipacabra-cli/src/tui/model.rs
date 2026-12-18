//! Small state types shared by the TUI modules.

use chipacabra_core::ops::CheckReport;

/// Events sent by background worker threads.
#[derive(Debug)]
pub(super) enum WorkerEvent {
    /// A background check finished, possibly with provider errors.
    Checked(CheckReport),
    /// One selected update is about to be installed.
    InstallStarted {
        /// How many updates already finished.
        done: usize,
        /// How many updates are queued in total.
        total: usize,
        /// Application being installed.
        name: String,
    },
    /// One selected update finished installing.
    InstallFinished {
        /// Application name.
        name: String,
        /// Error message when installation failed.
        result: Result<(), String>,
        /// Processes that appear to block the application, when detected.
        blockers: Vec<chipacabra_core::blockers::Blocker>,
    },
    /// All selected updates were processed.
    InstallDone {
        /// Updates that installed successfully.
        succeeded: usize,
        /// Updates that failed.
        failed: usize,
    },
}

/// What the TUI is doing right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase {
    /// A provider check is running in the background.
    Checking,
    /// Updates are listed and the user can pick and install them.
    Ready,
    /// Selected updates are being installed in the background.
    Installing,
}

/// What the event loop should do after a key press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    /// Nothing beyond the state change already applied.
    None,
    /// Start a new provider check.
    Refresh,
    /// Install the selected updates.
    Install,
}
