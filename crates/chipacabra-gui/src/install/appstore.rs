//! Batched App Store installations under one administrator prompt.

use chipacabra_core::config::Profile;
use chipacabra_core::model::AppUpdate;
use chipacabra_core::ops;
use chipacabra_core::providers::appstore::{AppStore, AppStoreEvent};
use tauri::AppHandle;

use super::{InstallState, InstallSummary};

/// A single update or all selected App Store updates in one batch.
enum Job {
    Single(Box<AppUpdate>),
    AppStore(Vec<AppUpdate>),
}

/// Installs selected updates, grouping App Store items into one batch.
pub(super) fn install_selected(
    profile: &Profile,
    updates: &[AppUpdate],
    app: &AppHandle,
) -> InstallSummary {
    let mut state = InstallState::new(updates.len());
    for job in build_jobs(updates) {
        match job {
            Job::Single(update) => install_single(profile, &update, app, &mut state),
            Job::AppStore(batch) => install_batch(&batch, app, &mut state),
        }
    }
    state.into_summary()
}

/// Preserves provider order while grouping all App Store updates together.
fn build_jobs(updates: &[AppUpdate]) -> Vec<Job> {
    let mut jobs = Vec::new();
    let mut appstore = Vec::new();
    let mut appstore_index = None;
    for update in updates {
        if update.provider == "appstore" {
            if appstore_index.is_none() {
                appstore_index = Some(jobs.len());
            }
            appstore.push(update.clone());
        } else {
            jobs.push(Job::Single(Box::new(update.clone())));
        }
    }
    if !appstore.is_empty() {
        let index = appstore_index.unwrap_or(jobs.len());
        jobs.insert(index, Job::AppStore(appstore));
    }
    jobs
}

/// Installs a non-App Store update through its provider.
fn install_single(
    profile: &Profile,
    update: &AppUpdate,
    app: &AppHandle,
    state: &mut InstallState,
) {
    state.announce(app, update);
    let (result, detect_blockers) = match ops::install(profile, update) {
        Ok(()) => (Ok(()), false),
        Err(error) => {
            let (message, detect_blockers) = split_error(error);
            (Err(message), detect_blockers)
        }
    };
    state.finish(app, update, result, detect_blockers);
}

/// Converts a provider error into its text and whether blockers apply.
fn split_error(error: chipacabra_core::providers::ProviderError) -> (String, bool) {
    (error.to_string(), super::error_allows_blockers(&error))
}

/// Installs all App Store updates with one prompt, forwarding each event.
fn install_batch(batch: &[AppUpdate], app: &AppHandle, state: &mut InstallState) {
    let store = AppStore::new(chipacabra_core::cache::cache_dir());
    let mut started = vec![false; batch.len()];
    let mut pending = vec![true; batch.len()];
    let outcome = store.install_many(batch, |event| {
        handle_event(event, batch, app, state, &mut started, &mut pending);
    });
    let fallback = outcome.err().map(split_error);
    for (index, update) in batch.iter().enumerate() {
        if !started[index] {
            state.announce(app, update);
        }
        if pending[index] {
            let (message, detect_blockers) = fallback
                .clone()
                .unwrap_or_else(|| ("App Store batch did not report a result".to_owned(), false));
            state.finish(app, update, Err(message), detect_blockers);
        }
    }
}

/// Applies one batch event to the progress state.
fn handle_event(
    event: AppStoreEvent,
    batch: &[AppUpdate],
    app: &AppHandle,
    state: &mut InstallState,
    started: &mut [bool],
    pending: &mut [bool],
) {
    match event {
        AppStoreEvent::Started(index) => mark_started(index, batch, app, state, started),
        AppStoreEvent::Finished(index, result) => {
            let Some(update) = batch.get(index) else {
                return;
            };
            if !pending.get(index).copied().unwrap_or(false) {
                return;
            }
            mark_started(index, batch, app, state, started);
            pending[index] = false;
            let (result, detect_blockers) = match result {
                Ok(()) => (Ok(()), false),
                Err(error) => {
                    let (message, detect_blockers) = split_error(error);
                    (Err(message), detect_blockers)
                }
            };
            state.finish(app, update, result, detect_blockers);
        }
    }
}

/// Emits progress once for a batch item that started.
fn mark_started(
    index: usize,
    batch: &[AppUpdate],
    app: &AppHandle,
    state: &mut InstallState,
    started: &mut [bool],
) {
    let Some(update) = batch.get(index) else {
        return;
    };
    if started.get(index).copied().unwrap_or(false) {
        return;
    }
    started[index] = true;
    state.announce(app, update);
}
