//! Small state types shared by the TUI modules.

use chipacabra_app::cleanup::LeftoverChoice;
use chipacabra_app::{
    AppEvent, CheckResults, DoctorFixReport, InstallSummary, LeftoverBatchSummary,
    MaintenanceSummary, UninstallBatchSummary,
};

/// Top-level TUI sections.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Section {
    /// Offered updates.
    Updates,
    /// Managed and unmanaged applications.
    Apps,
    /// Leftover cleanup.
    Cleanup,
    /// Source cache maintenance actions.
    Maintenance,
    /// Recorded operation history.
    Activity,
    /// Environment diagnostics.
    Doctor,
}

impl Section {
    /// Sections in display order.
    pub(super) const ALL: [Self; 6] = [
        Self::Updates,
        Self::Apps,
        Self::Cleanup,
        Self::Maintenance,
        Self::Activity,
        Self::Doctor,
    ];

    /// Header title.
    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Updates => "Updates",
            Self::Apps => "Apps",
            Self::Cleanup => "Cleanup",
            Self::Maintenance => "Maintenance",
            Self::Activity => "Activity",
            Self::Doctor => "Doctor",
        }
    }

    /// One-based section number shown in the tab bar.
    pub(super) fn number(self) -> usize {
        Self::ALL
            .iter()
            .position(|section| *section == self)
            .map_or(1, |index| index + 1)
    }

    /// Section selected by a digit key, when valid.
    pub(super) fn from_number(number: usize) -> Option<Self> {
        number
            .checked_sub(1)
            .and_then(|index| Self::ALL.get(index).copied())
    }

    /// Next section, wrapping around.
    pub(super) fn next(self) -> Self {
        let index = self.number() % Self::ALL.len();
        Self::ALL[index]
    }

    /// Previous section, wrapping around.
    pub(super) fn previous(self) -> Self {
        let index = (self.number() + Self::ALL.len() - 2) % Self::ALL.len();
        Self::ALL[index]
    }
}

/// What the TUI is doing right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase {
    /// A provider check is running.
    Checking,
    /// Idle and ready for input.
    Ready,
    /// Updates are being installed.
    Installing,
    /// Applications are being uninstalled.
    Uninstalling,
    /// Leftovers are being cleaned.
    Cleaning,
    /// Maintenance actions are running.
    Maintaining,
    /// Diagnostics fixes are running.
    Fixing,
}

/// One destructive action waiting for confirmation.
#[derive(Debug)]
pub(super) enum PendingAction {
    /// Uninstall selected applications.
    Uninstall { keys: Vec<String> },
    /// Clean selected leftovers.
    Clean { items: Vec<LeftoverChoice> },
    /// Run selected maintenance actions.
    Maintenance { actions: Vec<(String, String)> },
    /// Run safe doctor fixes.
    DoctorFix,
}

/// Confirmation modal state.
#[derive(Debug)]
pub(super) struct ConfirmState {
    /// Question shown to the user.
    pub prompt: String,
    /// Action executed on confirmation.
    pub action: PendingAction,
}

/// Scrollable text overlay for details and release notes.
#[derive(Debug, Clone)]
pub(super) struct DetailOverlay {
    /// Popup title including key hints.
    pub title: String,
    /// Lines of text.
    pub lines: Vec<String>,
    /// Current vertical scroll offset.
    pub scroll: u16,
}

/// Result of one background operation.
#[derive(Debug)]
pub(super) enum OperationResult {
    /// Install batch summary.
    Install(InstallSummary),
    /// Uninstall batch summary.
    Uninstall(UninstallBatchSummary),
    /// Leftover cleanup summary.
    Cleanup(LeftoverBatchSummary),
    /// Maintenance summaries and failures.
    Maintenance {
        summaries: Vec<MaintenanceSummary>,
        errors: Vec<String>,
    },
    /// Doctor fix report.
    Doctor(DoctorFixReport),
    /// Undo report.
    Undo(chipacabra_core::quarantine::UndoReport),
}

/// Events sent by background worker threads.
#[derive(Debug)]
pub(super) enum WorkerEvent {
    /// A background check finished.
    Checked(Result<CheckResults, String>),
    /// Mid-operation progress or item result.
    Event(AppEvent),
    /// A mutating operation finished.
    Finished(OperationResult),
    /// A background operation failed before finishing.
    Failed(String),
}
