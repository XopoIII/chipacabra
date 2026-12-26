//! Application services shared by the chipacabra CLI, TUI and GUI.
//!
//! This crate owns orchestration: checks, installations, cleanup, removal,
//! diagnostics and settings. Frontends only render results, ask for
//! confirmation and forward progress or cancellation events.

pub mod activity;
pub mod cleanup;
pub mod context;
pub mod diagnostics;
pub mod error;
pub mod events;
pub mod install;
pub mod keys;
pub mod profile;
pub mod removal;
pub mod self_update;
pub mod settings;
pub mod types;
pub mod updates;

pub use cleanup::MaintenanceSummary;
pub use context::{EventSink, OperationContext};
pub use error::{AppError, AppResult};
pub use events::AppEvent;
pub use keys::{install_source_label, up_to_date_as_update, up_to_date_key, update_key};
pub use types::{
    BatchUninstallPlan, CheckResults, CleanupProgress, DoctorFixReport, InstallProgress,
    InstallResult, InstallStageEvent, InstallSummary, LeftoverBatchResult, LeftoverBatchSummary,
    LeftoverSummary, UninstallBatchSummary, UninstallItem, UninstallPlan, UninstallProgress,
    UninstallResult, UninstallSummary,
};
pub use updates::{CheckMode, CheckRequest};

/// Ignores every event; useful in CLI one-shot commands and tests.
pub fn ignore_event(_event: AppEvent) {}

#[cfg(test)]
mod tests;
