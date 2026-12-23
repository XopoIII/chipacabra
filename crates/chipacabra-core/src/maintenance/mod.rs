//! Cache and old-install maintenance for active update sources.
//!
//! Every action has a preview (paths, command and size) and is executed only on
//! explicit confirmation from the GUI. Path actions delete the contents of
//! known cache directories; command actions call the source's own cleanup
//! command so the package manager stays consistent.

use std::time::Duration;

use serde::{Deserialize, Serialize};

mod actions;
mod commands;
mod elevated;
#[cfg(target_os = "linux")]
mod linux;
mod output;
mod run;
mod storage;
#[cfg(test)]
mod tests;
mod wsl;

use actions::provider_actions;
pub use run::{run, run_selected_with_progress, run_with_progress};

/// Timeout for one maintenance command.
pub(super) const COMMAND_TIMEOUT: Duration = Duration::from_mins(15);

/// Maximum warning lines returned for one action.
pub(super) const MAX_WARNINGS: usize = 20;

/// Maximum characters kept from a cleanup command's output.
pub(super) const OUTPUT_LIMIT: usize = 4000;

/// One path cleared by a maintenance action and its preview size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaintenancePath {
    /// Absolute path that is inspected or cleared.
    pub path: String,
    /// Approximate number of bytes that can be reclaimed at this path.
    pub size_bytes: u64,
}

/// One cleanup or old-install action offered for a source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaintenanceAction {
    /// Stable action identifier, for example `brew.cleanup`.
    pub id: String,
    /// Source/provider identifier.
    pub provider: String,
    /// WSL distribution name, when the action targets WSL2.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// Category: `cache`, `old` or `logs`.
    pub kind: String,
    /// Translation key for the action title.
    pub title_key: String,
    /// Translation key for the action description.
    pub description_key: String,
    /// Command preview, when the action runs a package-manager command.
    pub command: Option<String>,
    /// Paths that are inspected or cleared.
    pub paths: Vec<String>,
    /// Per-path previews with sizes, in the same order as `paths`.
    #[serde(default)]
    pub path_details: Vec<MaintenancePath>,
    /// Approximate number of bytes that can be reclaimed, when known.
    pub size_bytes: Option<u64>,
    /// Whether the action asks for administrator authorisation.
    pub requires_admin: bool,
}

/// Result of running one maintenance action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaintenanceOutcome {
    /// Source/provider identifier.
    pub provider: String,
    /// Action that ran.
    pub action_id: String,
    /// Files and directories removed by a path action.
    pub removed_items: usize,
    /// Bytes reclaimed, when measurable.
    pub freed_bytes: Option<u64>,
    /// Bounded command output, when a command ran.
    pub output: Option<String>,
    /// Best-effort cleanup warnings.
    pub warnings: Vec<String>,
    /// Whether the user stopped the action before it finished.
    #[serde(default)]
    pub cancelled: bool,
}

/// Progress reported while a maintenance action runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaintenanceProgress {
    /// Source/provider identifier.
    pub provider: String,
    /// Action being executed.
    pub action_id: String,
    /// Current item or output line, when known.
    pub current: Option<String>,
    /// Items processed so far.
    pub done: u64,
    /// Total items, when known before starting.
    pub total: Option<u64>,
    /// Bytes freed so far for path actions.
    pub bytes: u64,
}

/// Builds the cleanup actions for the requested sources.
pub fn plan(providers: &[String]) -> Vec<MaintenanceAction> {
    let mut actions = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for provider in providers {
        let provider = provider.trim().to_ascii_lowercase();
        if provider.is_empty() || seen.contains(&provider) {
            continue;
        }
        seen.push(provider.clone());
        actions.extend(provider_actions(&provider));
    }
    actions
}

/// Finds one concrete action by provider and id.
fn find_action(provider: &str, action_id: &str) -> Option<MaintenanceAction> {
    provider_actions(&provider.to_ascii_lowercase())
        .into_iter()
        .find(|action| action.id == action_id)
}
