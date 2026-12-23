//! Host and background WSL2 update checks for the desktop GUI.

use chipacabra_core::model::AppUpdate;
use chipacabra_core::ops;
use chipacabra_core::state::CheckSnapshot;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::{
    AppState, CheckView, LeftoverListView, UnmanagedView, UpToDateView, UpdateView, WslAppView,
    load_profile, messages::progress_message, resolve_profile, tray, up_to_date_as_update,
    up_to_date_key, update_key,
};

/// Builds the webview view from one check report.
pub(crate) fn check_view(
    report: &ops::CheckReport,
    sync_error: Option<chipacabra_core::i18n::TextMessage>,
    check_id: u64,
    wsl_pending: bool,
) -> CheckView {
    CheckView {
        updates: report.updates.iter().map(UpdateView::from).collect(),
        skipped: report.skipped.iter().map(UpdateView::from).collect(),
        up_to_date: report.up_to_date.iter().map(UpToDateView::from).collect(),
        errors: report
            .errors
            .iter()
            .map(crate::messages::provider_error_message)
            .collect(),
        unmanaged: report
            .unmanaged
            .iter()
            .map(|app| UnmanagedView::from_app(app, ops::unmanaged_reason_message(app)))
            .collect(),
        wsl_apps: report
            .wsl_packages
            .iter()
            .chain(report.system_packages.iter())
            .map(|package| {
                let key = update_key(package);
                let available = report
                    .updates
                    .iter()
                    .chain(report.skipped.iter())
                    .find(|update| update_key(update) == key)
                    .map(|update| update.available.clone());
                WslAppView::from_package(package, available)
            })
            .collect(),
        leftovers: report
            .leftovers
            .iter()
            .map(LeftoverListView::from)
            .collect(),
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
        up_to_date: Vec<ops::UpToDateApp>,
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
        let mut up_to_date_cache = self
            .up_to_date
            .lock()
            .map_err(|_| "up-to-date cache is poisoned".to_owned())?;
        let mut wsl_packages = self
            .wsl_packages
            .lock()
            .map_err(|_| "WSL package cache is poisoned".to_owned())?;
        *cached = updates;
        *skipped_cache = skipped;
        *up_to_date_cache = up_to_date;
        wsl_packages.clear();
        Ok(Some(cached.len()))
    }

    /// Appends background WSL2 results when `check_id` is still the current check.
    pub(crate) fn append_wsl_results(
        &self,
        check_id: u64,
        updates: &[AppUpdate],
        skipped: &[AppUpdate],
        up_to_date: &[ops::UpToDateApp],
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
        let mut up_to_date_cache = self
            .up_to_date
            .lock()
            .map_err(|_| "up-to-date cache is poisoned".to_owned())?;
        cached.extend(updates.iter().cloned());
        skipped_cache.extend(skipped.iter().cloned());
        up_to_date_cache.extend(up_to_date.iter().cloned());
        Ok(Some(cached.len()))
    }

    /// Caches the installed WSL2 package inventory for uninstall planning.
    pub(crate) fn cache_wsl_packages(
        &self,
        check_id: u64,
        packages: &[AppUpdate],
    ) -> Result<(), String> {
        let generation = self
            .check_generation
            .lock()
            .map_err(|_| "check generation is poisoned".to_owned())?;
        if *generation != check_id {
            return Ok(());
        }
        let mut cached = self
            .wsl_packages
            .lock()
            .map_err(|_| "WSL package cache is poisoned".to_owned())?;
        for package in packages {
            let key = update_key(package);
            if let Some(existing) = cached
                .iter_mut()
                .find(|existing| update_key(existing) == key)
            {
                *existing = package.clone();
            } else {
                cached.push(package.clone());
            }
        }
        Ok(())
    }

    /// Resolves a cached update, skipped update or up-to-date app for uninstall.
    pub(crate) fn find_uninstall_target(&self, key: &str) -> Result<AppUpdate, String> {
        {
            let cached = self
                .updates
                .lock()
                .map_err(|_| "update cache is poisoned".to_owned())?;
            if let Some(found) = cached.iter().find(|update| update_key(update) == key) {
                return Ok(found.clone());
            }
        }
        {
            let skipped = self
                .skipped
                .lock()
                .map_err(|_| "skipped update cache is poisoned".to_owned())?;
            if let Some(found) = skipped.iter().find(|update| update_key(update) == key) {
                return Ok(found.clone());
            }
        }
        {
            let wsl_packages = self
                .wsl_packages
                .lock()
                .map_err(|_| "WSL package cache is poisoned".to_owned())?;
            if let Some(found) = wsl_packages.iter().find(|update| update_key(update) == key) {
                return Ok(found.clone());
            }
        }
        let up_to_date = self
            .up_to_date
            .lock()
            .map_err(|_| "up-to-date cache is poisoned".to_owned())?;
        up_to_date
            .iter()
            .find(|item| {
                up_to_date_key(
                    &item.provider,
                    item.source.as_deref(),
                    item.app.entry_id.as_str(),
                ) == key
            })
            .map(up_to_date_as_update)
            .ok_or_else(|| "unknown application; run a check first".to_owned())
    }

    /// Removes an uninstalled entry from all caches and returns the remaining update count.
    pub(crate) fn remove_uninstalled(&self, key: &str) -> Result<usize, String> {
        let mut cached = self
            .updates
            .lock()
            .map_err(|_| "update cache is poisoned".to_owned())?;
        cached.retain(|update| update_key(update) != key);
        if let Ok(mut skipped) = self.skipped.lock() {
            skipped.retain(|update| update_key(update) != key);
        }
        if let Ok(mut wsl_packages) = self.wsl_packages.lock() {
            wsl_packages.retain(|update| update_key(update) != key);
        }
        if let Ok(mut up_to_date) = self.up_to_date.lock() {
            up_to_date.retain(|item| {
                up_to_date_key(
                    &item.provider,
                    item.source.as_deref(),
                    item.app.entry_id.as_str(),
                ) != key
            });
        }
        Ok(cached.len())
    }

    /// Stores a newly learned up-to-date app so it can be inspected or uninstalled.
    pub(crate) fn upsert_up_to_date(&self, item: ops::UpToDateApp) {
        if let Ok(mut up_to_date) = self.up_to_date.lock() {
            up_to_date.retain(|existing| existing.app.name != item.app.name);
            up_to_date.push(item);
        }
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
    /// Keyed translation of the stage label.
    message: chipacabra_core::i18n::TextMessage,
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
                    message: progress_message(label),
                },
            );
        });
        let view = check_view(&report, None, check_id, false);
        Ok::<_, String>((report, view))
    })
    .await
    .map_err(|error| format!("WSL2 check task failed: {error}"))??;
    let count = state.append_wsl_results(
        check_id,
        &report.updates,
        &report.skipped,
        &report.up_to_date,
    )?;
    state.cache_wsl_packages(check_id, &report.wsl_packages)?;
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
