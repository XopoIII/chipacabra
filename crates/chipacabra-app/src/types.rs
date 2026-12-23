//! Serializable data-transfer types shared by CLI, TUI and GUI.

use chipacabra_core::blockers::Blocker;
use chipacabra_core::model::AppUpdate;
use chipacabra_core::ops;
use serde::{Deserialize, Serialize};

use crate::keys::update_key;

/// Serializable result of one provider check.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckResults {
    /// Unix timestamp when the check finished.
    pub checked_at: u64,
    /// Offered updates.
    pub updates: Vec<AppUpdate>,
    /// Updates withheld because the offered version is skipped.
    #[serde(default)]
    pub skipped: Vec<AppUpdate>,
    /// Managed applications with no active or skipped update.
    #[serde(default)]
    pub up_to_date: Vec<ops::UpToDateApp>,
    /// Provider errors as display strings.
    #[serde(default)]
    pub errors: Vec<String>,
    /// Cleanup leftovers discovered by the scan.
    #[serde(default)]
    pub leftovers: Vec<chipacabra_core::leftovers::Leftover>,
    /// Applications without an update source.
    #[serde(default)]
    pub unmanaged: Vec<chipacabra_core::model::InstalledApp>,
    /// Installed packages inside WSL2 distributions.
    #[serde(default)]
    pub wsl_packages: Vec<AppUpdate>,
    /// Installed Linux system packages on the host.
    #[serde(default)]
    pub system_packages: Vec<AppUpdate>,
    /// Failure of the automatic profile sync, when configured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_error: Option<String>,
    /// Update policy hints keyed by update key.
    #[serde(default)]
    pub hints: std::collections::BTreeMap<String, chipacabra_core::policy::UpdateHints>,
    /// Advisory comparison keyed by update key.
    #[serde(default)]
    pub security: std::collections::BTreeMap<String, chipacabra_core::osv::SecurityInfo>,
    /// Non-fatal lookup warnings.
    #[serde(default)]
    pub warnings: Vec<String>,
}

impl CheckResults {
    /// Builds results from a core report.
    pub fn from_report(report: &ops::CheckReport, sync_error: Option<String>) -> Self {
        Self {
            checked_at: chipacabra_core::state::now_unix(),
            updates: report.updates.clone(),
            skipped: report.skipped.clone(),
            up_to_date: report.up_to_date.clone(),
            errors: report.errors.iter().map(ToString::to_string).collect(),
            leftovers: report.leftovers.clone(),
            unmanaged: report.unmanaged.clone(),
            wsl_packages: report.wsl_packages.clone(),
            system_packages: report.system_packages.clone(),
            sync_error,
            hints: report.hints.clone(),
            security: report.security.clone(),
            warnings: report.warnings.clone(),
        }
    }

    /// Merges incremental results (for example a background WSL2 pass).
    pub fn extend(&mut self, other: Self) {
        self.updates.extend(other.updates);
        self.skipped.extend(other.skipped);
        self.up_to_date.extend(other.up_to_date);
        self.errors.extend(other.errors);
        self.leftovers.extend(other.leftovers);
        self.unmanaged.extend(other.unmanaged);
        self.wsl_packages.extend(other.wsl_packages);
        self.system_packages.extend(other.system_packages);
        self.hints.extend(other.hints);
        self.security.extend(other.security);
        self.warnings.extend(other.warnings);
        if other.sync_error.is_some() {
            self.sync_error = other.sync_error;
        }
    }

    /// Finds the update, skipped update, WSL package or up-to-date app by key.
    pub fn find_target(&self, key: &str) -> Option<AppUpdate> {
        self.updates
            .iter()
            .chain(&self.skipped)
            .chain(&self.wsl_packages)
            .chain(&self.system_packages)
            .find(|update| update_key(update) == key)
            .cloned()
            .or_else(|| {
                self.up_to_date
                    .iter()
                    .find(|item| {
                        crate::keys::up_to_date_key(
                            &item.provider,
                            item.source.as_deref(),
                            item.app.entry_id.as_str(),
                        ) == key
                    })
                    .map(crate::keys::up_to_date_as_update)
            })
    }

    /// Removes one target from every cached list.
    pub fn remove_target(&mut self, key: &str) {
        self.updates.retain(|update| update_key(update) != key);
        self.skipped.retain(|update| update_key(update) != key);
        self.wsl_packages.retain(|update| update_key(update) != key);
        self.system_packages
            .retain(|update| update_key(update) != key);
        self.up_to_date.retain(|item| {
            crate::keys::up_to_date_key(
                &item.provider,
                item.source.as_deref(),
                item.app.entry_id.as_str(),
            ) != key
        });
    }

    /// Replaces or inserts one up-to-date application.
    pub fn upsert_up_to_date(&mut self, item: ops::UpToDateApp) {
        let key = crate::keys::up_to_date_key(
            &item.provider,
            item.source.as_deref(),
            item.app.entry_id.as_str(),
        );
        self.up_to_date.retain(|existing| {
            crate::keys::up_to_date_key(
                &existing.provider,
                existing.source.as_deref(),
                existing.app.entry_id.as_str(),
            ) != key
        });
        self.up_to_date.push(item);
    }
}

/// Summary of one install batch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallSummary {
    /// Updates installed successfully.
    pub succeeded: usize,
    /// Updates that failed.
    pub failed: usize,
    /// Path of the operation log, when one was created.
    pub log_path: Option<String>,
    /// Whether the batch stopped early because of cancellation.
    pub cancelled: bool,
}

/// Progress before one item of an install batch starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallProgress {
    /// Zero-based item index.
    pub done: usize,
    /// Total items in the batch.
    pub total: usize,
    /// Stable update key.
    pub key: String,
    /// Display name.
    pub name: String,
    /// Package id.
    pub package: String,
}

/// Intra-item install stage event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallStageEvent {
    /// Zero-based item index.
    pub done: usize,
    /// Total items in the batch.
    pub total: usize,
    /// Stable update key.
    pub key: String,
    /// Display name.
    pub name: String,
    /// Package id.
    pub package: String,
    /// Stage identifier (`preparing`, `downloading`, `verifying`, `installing`).
    pub stage: String,
    /// Bytes downloaded so far.
    pub downloaded: Option<u64>,
    /// Expected total bytes.
    pub total_bytes: Option<u64>,
    /// Transfer rate in bytes per second.
    pub bytes_per_second: Option<u64>,
    /// Optional status detail or retry notice.
    pub detail: Option<String>,
}

/// Result of one item in an install batch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallResult {
    /// Stable update key.
    pub key: String,
    /// Display name.
    pub name: String,
    /// Package id.
    pub package: String,
    /// Whether installation succeeded.
    pub ok: bool,
    /// Failure message, when it failed.
    pub error: Option<String>,
    /// Processes blocking a failed install.
    #[serde(default)]
    pub blockers: Vec<Blocker>,
    /// Duration in milliseconds.
    pub elapsed_ms: u64,
}

/// Progress of one cleanup action or leftover.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupProgress {
    /// `maintenance` or `leftovers`.
    pub kind: String,
    /// Display label.
    pub label: String,
    /// Provider, when applicable.
    pub provider: Option<String>,
    /// Maintenance action id, when applicable.
    pub action_id: Option<String>,
    /// Current item or output line.
    pub current: Option<String>,
    /// Items processed so far.
    pub done: u64,
    /// Total items, when known.
    pub total: Option<u64>,
    /// Bytes freed so far.
    pub bytes: Option<u64>,
    /// Whether the operation responds to cancellation.
    pub cancellable: bool,
}

/// Summary of cleaning one leftover.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftoverSummary {
    /// Display name of the cleaned item.
    pub name: String,
    /// Files, directories, registry keys and packages removed.
    pub removed: Vec<String>,
    /// Informational follow-up notes (for example undo hints).
    pub notes: Vec<String>,
    /// Best-effort cleanup warnings.
    pub warnings: Vec<String>,
    /// Path of the operation log, when one was created.
    pub log_path: Option<String>,
}

/// Result of one leftover inside a batch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftoverBatchResult {
    /// Leftover id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Whether cleaning succeeded.
    pub ok: bool,
    /// Summary on success.
    pub summary: Option<LeftoverSummary>,
    /// Error on failure.
    pub error: Option<String>,
}

/// Summary of a leftover cleanup batch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftoverBatchSummary {
    /// Outcomes in execution order.
    pub results: Vec<LeftoverBatchResult>,
    /// Whether the batch stopped early.
    pub cancelled: bool,
}

/// Summary of one uninstall run.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallSummary {
    /// Stable update key of the removed application.
    pub key: String,
    /// Display name.
    pub name: String,
    /// Uninstaller command line, when one ran.
    pub command: Option<String>,
    /// Files and directories removed.
    pub removed_paths: Vec<String>,
    /// Registry keys removed.
    pub removed_registry_keys: Vec<String>,
    /// Installer receipts forgotten.
    #[serde(default)]
    pub forgotten_receipts: Vec<String>,
    /// Launchd services stopped.
    #[serde(default)]
    pub stopped_services: Vec<String>,
    /// Whether privacy permissions were reset.
    #[serde(default)]
    pub reset_permissions: bool,
    /// Paths left in place outside safe roots.
    pub kept_paths: Vec<String>,
    /// Best-effort cleanup warnings.
    pub warnings: Vec<String>,
    /// Path of the operation log, when one was created.
    pub log_path: Option<String>,
}

impl UninstallSummary {
    /// Builds a summary from a core non-macOS uninstall outcome.
    pub fn from_outcome(
        key: String,
        name: &str,
        outcome: chipacabra_core::uninstall::UninstallOutcome,
    ) -> Self {
        let list = |paths: Vec<std::path::PathBuf>| {
            paths
                .iter()
                .map(|path| path.display().to_string())
                .collect()
        };
        Self {
            key,
            name: name.to_owned(),
            command: outcome.command,
            removed_paths: list(outcome.removed_paths),
            removed_registry_keys: outcome.removed_registry_keys,
            forgotten_receipts: Vec::new(),
            stopped_services: Vec::new(),
            reset_permissions: false,
            kept_paths: list(outcome.kept_paths),
            warnings: outcome.warnings,
            log_path: None,
        }
    }
}

/// One selectable cleanup item in an uninstall preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallItem {
    /// Stable item id passed back on execution.
    pub id: String,
    /// Filesystem path for file items.
    pub path: Option<String>,
    /// Item category key.
    pub kind: String,
    /// Human-readable group label.
    pub label: String,
    /// Size in bytes.
    pub size: u64,
    /// Whether deleting may affect other applications.
    pub risky: bool,
    /// Checked by default.
    pub enabled: bool,
    /// Needs administrator authorization.
    pub requires_admin: bool,
    /// Optional warning.
    pub note: Option<String>,
}

/// Preview of uninstalling one application.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallPlan {
    /// Display name.
    pub name: String,
    /// Bundle identifier, when known.
    pub bundle_id: Option<String>,
    /// Application bundle or install path.
    pub bundle_path: Option<String>,
    /// Uninstall method.
    pub method: String,
    /// Native command preview.
    pub command: Option<String>,
    /// Optional selectable leftovers.
    #[serde(default)]
    pub items: Vec<UninstallItem>,
    /// Whether any enabled item needs administrator rights.
    pub admin_required: bool,
    /// General notes and warnings.
    pub notes: Vec<String>,
    /// Whether leftovers are cleaned automatically after uninstalling.
    pub auto_cleanup: bool,
}

/// Preview entry for one application in a batch uninstall.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchUninstallPlan {
    /// Stable update key.
    pub key: String,
    /// Single uninstall plan.
    pub plan: UninstallPlan,
}

/// Progress before one item of an uninstall batch starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallProgress {
    /// Zero-based item index.
    pub done: usize,
    /// Total items in the batch.
    pub total: usize,
    /// Stable update key.
    pub key: String,
    /// Display name.
    pub name: String,
    /// Package id.
    pub package: String,
}

/// Result of one item in an uninstall batch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallResult {
    /// Stable update key.
    pub key: String,
    /// Display name.
    pub name: String,
    /// Whether uninstalling succeeded.
    pub ok: bool,
    /// Failure message, when it failed.
    pub error: Option<String>,
    /// Detailed summary on success.
    pub summary: Option<UninstallSummary>,
    /// Duration in milliseconds.
    pub elapsed_ms: u64,
}

/// Summary of one uninstall batch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallBatchSummary {
    /// Items removed successfully.
    pub succeeded: usize,
    /// Items that failed.
    pub failed: usize,
    /// Path of the operation log, when one was created.
    pub log_path: Option<String>,
    /// Whether the batch stopped early.
    #[serde(default)]
    pub cancelled: bool,
}

/// Result of applying doctor fixes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DoctorFixReport {
    /// Checks fixed automatically.
    pub fixed: Vec<String>,
    /// Keyed translations of [`Self::fixed`].
    #[serde(default)]
    pub fixed_messages: Vec<chipacabra_core::i18n::TextMessage>,
    /// Checks that need manual action.
    pub manual: Vec<String>,
    /// Keyed translations of [`Self::manual`].
    #[serde(default)]
    pub manual_messages: Vec<chipacabra_core::i18n::TextMessage>,
    /// Checks whose automatic fix failed.
    pub failed: Vec<String>,
    /// Keyed translations of [`Self::failed`].
    #[serde(default)]
    pub failed_messages: Vec<chipacabra_core::i18n::TextMessage>,
    /// Whether the caller should re-run an update check.
    pub should_recheck: bool,
    /// Whether the caller should open GitHub authentication settings.
    pub open_settings: bool,
    /// Fresh doctor results after applying fixes.
    pub checks: Vec<chipacabra_core::doctor::Check>,
}
