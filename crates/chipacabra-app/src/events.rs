//! Typed events emitted by application services.

use serde::{Deserialize, Serialize};

use crate::types::{
    CleanupProgress, InstallProgress, InstallResult, InstallStageEvent, UninstallProgress,
    UninstallResult,
};

/// One progress or result event from a running operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum AppEvent {
    /// A provider check entered a new stage.
    CheckProgress {
        /// Human-readable stage label.
        label: String,
        /// Approximate completion percentage.
        percent: u8,
    },
    /// An install batch item is starting.
    InstallProgress(InstallProgress),
    /// An install item entered a new stage.
    InstallStage(InstallStageEvent),
    /// An install item finished.
    InstallResult(InstallResult),
    /// An uninstall batch item is starting.
    UninstallProgress(UninstallProgress),
    /// An uninstall item finished.
    UninstallResult(UninstallResult),
    /// A cleanup action or leftover reported progress.
    CleanupProgress(CleanupProgress),
}
