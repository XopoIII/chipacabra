//! Host and background WSL2 update checks for the desktop GUI.

use chipacabra_core::model::AppUpdate;
use chipacabra_core::ops;
use chipacabra_core::state::CheckSnapshot;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::{
    AppState, CheckView, UnmanagedView, UpToDateView, UpdateView, load_profile, resolve_profile,
    tray,
};

/// Builds the webview view from one check report.
pub(crate) fn check_view(
    report: &ops::CheckReport,
    sync_error: Option<String>,
    check_id: u64,
    wsl_pending: bool,
) -> CheckView {
    CheckView {
        updates: report.updates.iter().map(UpdateView::from).collect(),
        skipped: report.skipped.iter().map(UpdateView::from).collect(),
        up_to_date: report.up_to_date.iter().map(UpToDateView::from).collect(),
        errors: report.errors.iter().map(ToString::to_string).collect(),
        unmanaged: report
            .unmanaged
            .iter()
            .map(|app| UnmanagedView {
                name: app.name.clone(),
                reason: ops::unmanaged_reason(app),
            })
            .collect(),
        leftovers: report.leftovers.clone(),
        sync_error,
        check_id,
        wsl_pending,
    }
}

impl AppState {
    /// Reserves the next check identifier, invalidating older background work.
    pub(crate) fn next_check_id(&self) -> Result<u64, String> {
        let mut generation = self
            .check_generation
            .lock()
            .map_err(|_| "check generation is poisoned".to_owned())?;
        *generation = generation.wrapping_add(1);
        if *generation == 0 {
            *generation = 1;
        }
        Ok(*generation)
    }

    /// Replaces cached host results when `check_id` is still the current check.
    pub(crate) fn replace_results(
        &self,
        check_id: u64,
        updates: Vec<AppUpdate>,
        skipped: Vec<AppUpdate>,
    ) -> Result<Option<usize>, String> {
        let generation = self
            .check_generation
            .lock()
            .map_err(|_| "check generation is poisoned".to_owned())?;
        if *generation != check_id {
            return Ok(None);
        }
        let mut cached = self
            .updates
            .lock()
            .map_err(|_| "update cache is poisoned".to_owned())?;
        let mut skipped_cache = self
            .skipped
            .lock()
            .map_err(|_| "skipped update cache is poisoned".to_owned())?;
        *cached = updates;
        *skipped_cache = skipped;
        Ok(Some(cached.len()))
    }

    /// Appends background WSL2 results when `check_id` is still the current check.
    pub(crate) fn append_wsl_results(
        &self,
        check_id: u64,
        updates: &[AppUpdate],
        skipped: &[AppUpdate],
    ) -> Result<Option<usize>, String> {
        let generation = self
            .check_generation
            .lock()
            .map_err(|_| "check generation is poisoned".to_owned())?;
        if *generation != check_id {
            return Ok(None);
        }
        let mut cached = self
            .updates
            .lock()
            .map_err(|_| "update cache is poisoned".to_owned())?;
        let mut skipped_cache = self
            .skipped
            .lock()
            .map_err(|_| "skipped update cache is poisoned".to_owned())?;
        cached.extend(updates.iter().cloned());
        skipped_cache.extend(skipped.iter().cloned());
        Ok(Some(cached.len()))
    }
}

/// Progress event emitted while the background WSL2 check runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct WslCheckProgress {
    /// Identifier of the check this progress belongs to.
    check_id: u64,
    /// Current stage label.
    label: String,
    /// Approximate completion percentage from 0 to 100.
    percent: u8,
}

/// Runs the background WSL2 check requested after host results are displayed.
#[tauri::command]
pub(crate) async fn check_wsl_updates(
    profile_path: Option<String>,
    check_id: u64,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<CheckView, String> {
    let path = resolve_profile(profile_path);
    let tray_app = app.clone();
    let progress_app = app.clone();
    let (report, view) = tauri::async_runtime::spawn_blocking(move || {
        let profile = load_profile(&path)?;
        let report = ops::check_wsl_with_progress(&profile, |label, percent| {
            let _ = progress_app.emit(
                "wsl-check-progress",
                WslCheckProgress {
                    check_id,
                    label: label.to_owned(),
                    percent,
                },
            );
        });
        let view = check_view(&report, None, check_id, false);
        Ok::<_, String>((report, view))
    })
    .await
    .map_err(|error| format!("WSL2 check task failed: {error}"))??;
    let count = state.append_wsl_results(check_id, &report.updates, &report.skipped)?;
    if let Some(count) = count {
        merge_snapshot(&report);
        tray::set_count(&tray_app, count);
    }
    Ok(view)
}

/// Adds WSL2 findings to the latest persisted check snapshot.
fn merge_snapshot(report: &ops::CheckReport) {
    let Some(mut snapshot) = CheckSnapshot::load() else {
        return;
    };
    snapshot.updates.extend(report.updates.iter().cloned());
    snapshot.leftovers.extend(report.leftovers.iter().cloned());
    snapshot.leftovers.sort_by(|left, right| {
        left.kind
            .cmp(&right.kind)
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
            .then_with(|| left.id.cmp(&right.id))
    });
    snapshot
        .errors
        .extend(report.errors.iter().map(ToString::to_string));
    let _ = snapshot.save();
}
