//! Environment diagnostics and automated remediation for the desktop GUI.
//!
//! The fix policy and messages live in `chipacabra-app`; this adapter only
//! maps fresh checks to the localized GUI view model.

use chipacabra_core::i18n::TextMessage;
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::messages::{DoctorCheckView, doctor_check_view};
use crate::resolve_profile;

/// Result of attempting to automatically fix one or more doctor findings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DoctorFixReport {
    /// Checks that were fixed automatically.
    pub(crate) fixed: Vec<String>,
    /// Keyed translations of [`Self::fixed`].
    pub(crate) fixed_messages: Vec<TextMessage>,
    /// Checks that require user action (for example signing in to GitHub).
    pub(crate) manual: Vec<String>,
    /// Keyed translations of [`Self::manual`].
    pub(crate) manual_messages: Vec<TextMessage>,
    /// Checks whose automatic fix failed.
    pub(crate) failed: Vec<String>,
    /// Keyed translations of [`Self::failed`].
    pub(crate) failed_messages: Vec<TextMessage>,
    /// Whether the GUI should run a fresh update check (for `last-check`).
    pub(crate) should_recheck: bool,
    /// Whether the GUI should open Settings for GitHub authentication.
    pub(crate) open_settings: bool,
    /// Fresh doctor results after running fixes.
    pub(crate) checks: Vec<DoctorCheckView>,
}

/// Attempts to automatically remediate all warning/failing doctor checks.
#[tauri::command]
pub(crate) async fn doctor_fix(
    profile_path: Option<String>,
    app: AppHandle,
    state: State<'_, crate::AppState>,
) -> Result<DoctorFixReport, String> {
    let handle = state.operations.begin(
        "doctor",
        "applying environment fixes",
        crate::operations::global_claims(),
        Some(&app),
    )?;
    let token = handle.token();
    let profile = resolve_profile(profile_path);
    let result = tauri::async_runtime::spawn_blocking(move || {
        let context = chipacabra_app::OperationContext::with_token(token);
        let report = chipacabra_app::diagnostics::doctor_fix(&profile, &context)
            .map_err(|error| error.to_string())?;
        Ok::<_, String>(DoctorFixReport {
            fixed: report.fixed,
            fixed_messages: report.fixed_messages,
            manual: report.manual,
            manual_messages: report.manual_messages,
            failed: report.failed,
            failed_messages: report.failed_messages,
            should_recheck: report.should_recheck,
            open_settings: report.open_settings,
            checks: report.checks.iter().map(doctor_check_view).collect(),
        })
    })
    .await
    .map_err(|error| format!("doctor fix task failed: {error}"))?;
    drop(handle);
    result
}
