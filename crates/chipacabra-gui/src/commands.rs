//! Tauri commands for update skipping, quarantine undo, history, diagnostics and learning.

use chipacabra_core::config::Profile;
use chipacabra_core::ops;
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::operations::ActiveOperationView;
use crate::{AppState, UpToDateView, UpdateView, resolve_profile, update_key};

/// One GitHub repository candidate shown in the Find source dialog.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SourceCandidateView {
    /// Canonical `owner/name`.
    full_name: String,
    /// Repository description.
    description: Option<String>,
    /// Star count.
    stars: u64,
    /// Primary language.
    language: Option<String>,
    /// Last push timestamp.
    pushed_at: Option<String>,
    /// Whether the repository is archived.
    archived: bool,
    /// Whether the repository is a fork.
    fork: bool,
    /// HTML URL of the repository.
    html_url: String,
}

impl SourceCandidateView {
    fn from_match(matched: &chipacabra_core::matching::RepoMatch) -> Self {
        let candidate = &matched.candidate;
        Self {
            full_name: candidate.full_name.clone(),
            description: candidate.description.clone(),
            stars: candidate.stars,
            language: candidate.language.clone(),
            pushed_at: candidate.pushed_at.clone(),
            archived: candidate.archived,
            fork: candidate.fork,
            html_url: candidate
                .html_url
                .clone()
                .unwrap_or_else(|| format!("https://github.com/{}", candidate.full_name)),
        }
    }
}

/// Searches GitHub for repositories that could host an application.
#[tauri::command]
pub(crate) async fn search_sources(name: String) -> Result<Vec<SourceCandidateView>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let apps = chipacabra_core::scan::installed_apps();
        let matches = chipacabra_app::updates::search_github(&Profile::default(), &apps, &name)
            .map_err(|error| error.to_string())?;
        Ok::<_, String>(
            matches
                .iter()
                .map(SourceCandidateView::from_match)
                .collect(),
        )
    })
    .await
    .map_err(|error| format!("source search task failed: {error}"))?
}

/// Searches winget/msstore packages that could update an application.
#[tauri::command]
pub(crate) async fn search_package_sources(
    name: String,
) -> Result<Vec<ops::PackageCandidate>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        chipacabra_app::updates::search_package_sources(&name).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("package search task failed: {error}"))?
}

/// Validates a repository URL or `owner/repo` and previews its latest release.
#[tauri::command]
pub(crate) async fn preview_source(
    repo: String,
) -> Result<chipacabra_core::providers::github::RepoPreview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        chipacabra_app::updates::preview_github(&repo).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("source preview task failed: {error}"))?
}

/// Skips one offered version in the profile and moves it to the skipped cache.
#[tauri::command]
pub(crate) async fn skip_update(
    profile_path: Option<String>,
    key: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let path = resolve_profile(profile_path);
    let update = {
        let cached = state
            .updates
            .lock()
            .map_err(|_| "update cache is poisoned".to_owned())?;
        cached
            .iter()
            .find(|update| update_key(update) == key)
            .cloned()
            .ok_or_else(|| "update is no longer available; run a check again".to_owned())?
    };
    let mut profile = Profile::load_or_default(&path).map_err(|error| error.to_string())?;
    profile.skip_update(&update);
    profile.save(&path).map_err(|error| error.to_string())?;
    let _ = chipacabra_core::gist_sync::auto_sync(&path);
    let remaining = {
        let mut cached = state
            .updates
            .lock()
            .map_err(|_| "update cache is poisoned".to_owned())?;
        let mut skipped = state
            .skipped
            .lock()
            .map_err(|_| "skipped update cache is poisoned".to_owned())?;
        cached.retain(|cached| update_key(cached) != key);
        skipped.retain(|cached| update_key(cached) != key);
        skipped.push(update);
        cached.len()
    };
    crate::tray::set_count(&app, remaining);
    Ok(())
}

/// Restores one skipped offered version and returns it to the active cache.
#[tauri::command]
pub(crate) async fn unskip_update(
    profile_path: Option<String>,
    key: String,
    version: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<UpdateView, String> {
    let path = resolve_profile(profile_path);
    let update = {
        let skipped = state
            .skipped
            .lock()
            .map_err(|_| "skipped update cache is poisoned".to_owned())?;
        skipped
            .iter()
            .find(|update| update_key(update) == key && update.available == version)
            .cloned()
            .ok_or_else(|| "skipped update is no longer available; run a check again".to_owned())?
    };
    let mut profile = Profile::load_or_default(&path).map_err(|error| error.to_string())?;
    if !profile.unskip_update(&update) {
        return Err("skipped version was not found in the profile".to_owned());
    }
    profile.save(&path).map_err(|error| error.to_string())?;
    let _ = chipacabra_core::gist_sync::auto_sync(&path);
    let remaining = {
        let mut cached = state
            .updates
            .lock()
            .map_err(|_| "update cache is poisoned".to_owned())?;
        let mut skipped = state
            .skipped
            .lock()
            .map_err(|_| "skipped update cache is poisoned".to_owned())?;
        skipped
            .retain(|cached| !(update_key(cached) == key && cached.available == update.available));
        cached.retain(|cached| update_key(cached) != key);
        cached.push(update.clone());
        cached.len()
    };
    crate::tray::set_count(&app, remaining);
    Ok(UpdateView::from(&update))
}

/// Lists quarantined cleanup operations, oldest first.
#[tauri::command]
pub(crate) async fn quarantine_list() -> Result<Vec<chipacabra_core::quarantine::Manifest>, String>
{
    Ok(chipacabra_app::cleanup::quarantine_list())
}

/// Restores the newest (or a named) quarantined cleanup operation.
#[tauri::command]
pub(crate) async fn undo_quarantine(
    id: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<chipacabra_core::quarantine::UndoReport, String> {
    let handle = state.operations.begin(
        "undo",
        "restoring quarantined files",
        crate::operations::global_claims(),
        Some(&app),
    )?;
    let token = handle.token();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let context = chipacabra_app::OperationContext::with_token(token);
        chipacabra_app::cleanup::undo_quarantine(id.as_deref(), &context)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("undo task failed: {error}"))?;
    drop(handle);
    result
}

/// Returns recorded operation history for the activity list.
#[tauri::command]
pub(crate) async fn operation_history() -> Result<Vec<chipacabra_core::state::HistoryEntry>, String>
{
    Ok(chipacabra_app::activity::history())
}

/// Returns active operations and their resource claims for the webview.
#[tauri::command]
pub(crate) fn active_operations(state: State<'_, AppState>) -> Vec<ActiveOperationView> {
    state.operations.active_views()
}

/// Requests cancellation of one active operation by id.
#[tauri::command]
pub(crate) fn cancel_operation(id: String, state: State<'_, AppState>) -> Result<bool, String> {
    let cancelled = state.operations.cancel(&id);
    if cancelled {
        let _ = crate::cancel_cmd::request_helper_cancel();
    }
    Ok(cancelled)
}

/// Returns the preferred system locale as a BCP 47 tag, when the OS reports one.
#[tauri::command]
pub(crate) fn system_locale() -> Option<String> {
    sys_locale::get_locale()
}

/// Runs environment diagnostics for the footer indicator.
#[tauri::command]
pub(crate) async fn doctor_checks() -> Result<Vec<crate::messages::DoctorCheckView>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        chipacabra_app::diagnostics::doctor_checks()
            .iter()
            .map(crate::messages::doctor_check_view)
            .collect()
    })
    .await
    .map_err(|error| format!("doctor task failed: {error}"))
}

/// Result of saving a GitHub source and checking only that application.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LearnAppResult {
    /// Canonical repository reference saved in the profile.
    repo: String,
    /// Update offered by the new source, when a newer version exists.
    update: Option<UpdateView>,
    /// Update withheld because its offered version is skipped.
    skipped: Option<UpdateView>,
    /// Application covered by the new source with no newer version.
    up_to_date: Option<UpToDateView>,
    /// Failure of the targeted check after the source was saved.
    check_error: Option<String>,
}

/// Searches GitHub for a repository for an unmanaged app and remembers it.
///
/// The newly added rule is checked against the scan already done here, so the
/// UI does not need to rescan every provider and application afterwards.
#[tauri::command]
pub(crate) async fn learn_app(
    profile_path: Option<String>,
    name: String,
    repo: Option<String>,
    asset: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LearnAppResult, String> {
    let path = resolve_profile(profile_path);
    let app_name = name.clone();
    let (repo, update, skipped_update, up_to_date, check_error) =
        tauri::async_runtime::spawn_blocking(move || {
            let mut profile = Profile::load_or_default(&path).map_err(|error| error.to_string())?;
            let apps = chipacabra_core::scan::installed_apps();
            let result = ops::learn_github(
                &mut profile,
                &apps,
                &name,
                repo.as_deref(),
                asset.as_deref(),
                None,
            )
            .map_err(|error| match error {
                ops::LearnError::Ambiguous(matches) => {
                    let names = matches
                        .iter()
                        .take(3)
                        .map(|matched| matched.candidate.full_name.clone())
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!("ambiguous GitHub match: {names}; use cpc learn \"{name}\" owner/repo")
                }
                other => other.to_string(),
            })?;
            profile.save(&path).map_err(|error| error.to_string())?;
            let _ = chipacabra_core::gist_sync::auto_sync(&path);
            let checked = ops::check_github_app(&profile, &apps, &name);
            let check_error = checked.errors.first().map(ToString::to_string);
            let (skipped_updates, active_updates): (Vec<_>, Vec<_>) = checked
                .updates
                .into_iter()
                .partition(|update| profile.skips_update(update));
            let update = active_updates.into_iter().next();
            let skipped_update = skipped_updates.into_iter().next();
            let up_to_date =
                if check_error.is_none() && update.is_none() && skipped_update.is_none() {
                    apps.iter().find(|app| app.name == name).map(|app| {
                        let (provider, source) = ops::managed_app_source(&profile, app);
                        ops::UpToDateApp {
                            app: app.clone(),
                            provider,
                            source,
                        }
                    })
                } else {
                    None
                };
            Ok::<_, String>((result.repo, update, skipped_update, up_to_date, check_error))
        })
        .await
        .map_err(|error| format!("learn task failed: {error}"))??;
    let update_view = update.as_ref().map(UpdateView::from);
    let skipped_view = skipped_update.as_ref().map(UpdateView::from);
    let up_to_date_view = up_to_date.as_ref().map(UpToDateView::from);
    let remaining = {
        let mut cached = state
            .updates
            .lock()
            .map_err(|_| "update cache is poisoned".to_owned())?;
        let mut skipped = state
            .skipped
            .lock()
            .map_err(|_| "skipped update cache is poisoned".to_owned())?;
        let stale = |cached: &chipacabra_core::model::AppUpdate| {
            cached.provider == "github" && cached.app.name == app_name
        };
        cached.retain(|cached| !stale(cached));
        skipped.retain(|cached| !stale(cached));
        if let Some(update) = update {
            cached.push(update);
        }
        if let Some(skipped_update) = skipped_update {
            skipped.push(skipped_update);
        }
        cached.len()
    };
    if let Some(item) = up_to_date {
        state.upsert_up_to_date(item);
    }
    crate::tray::set_count(&app, remaining);
    Ok(LearnAppResult {
        repo,
        update: update_view,
        skipped: skipped_view,
        up_to_date: up_to_date_view,
        check_error,
    })
}

/// Saves an explicit winget or Microsoft Store rule and checks that app.
#[tauri::command]
pub(crate) async fn learn_package_app(
    profile_path: Option<String>,
    name: String,
    provider: String,
    id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LearnAppResult, String> {
    let path = resolve_profile(profile_path);
    let app_name = name.clone();
    let (saved_id, provider_name, update, skipped_update, up_to_date, check_error) =
        tauri::async_runtime::spawn_blocking(move || {
            let mut profile = Profile::load_or_default(&path).map_err(|error| error.to_string())?;
            let apps = chipacabra_core::scan::installed_apps();
            let saved_id = ops::learn_package(&mut profile, &name, &provider, &id)
                .map_err(|error| error.to_string())?;
            profile.save(&path).map_err(|error| error.to_string())?;
            let _ = chipacabra_core::gist_sync::auto_sync(&path);
            let checked = ops::check_package_app(&profile, &apps, &name);
            let check_error = checked.errors.first().map(ToString::to_string);
            let (skipped_updates, active_updates): (Vec<_>, Vec<_>) = checked
                .updates
                .into_iter()
                .partition(|update| profile.skips_update(update));
            let update = active_updates.into_iter().next();
            let skipped_update = skipped_updates.into_iter().next();
            let up_to_date = if check_error.is_none()
                && update.is_none()
                && skipped_update.is_none()
            {
                let key = chipacabra_core::scan::normalize::coverage_key(&name);
                apps.iter()
                    .find(|app| chipacabra_core::scan::normalize::coverage_key(&app.name) == key)
                    .map(|app| {
                        let (provider, source) = ops::managed_app_source(&profile, app);
                        ops::UpToDateApp {
                            app: app.clone(),
                            provider,
                            source,
                        }
                    })
            } else {
                None
            };
            Ok::<_, String>((
                saved_id,
                provider,
                update,
                skipped_update,
                up_to_date,
                check_error,
            ))
        })
        .await
        .map_err(|error| format!("learn task failed: {error}"))??;
    let update_view = update.as_ref().map(UpdateView::from);
    let skipped_view = skipped_update.as_ref().map(UpdateView::from);
    let up_to_date_view = up_to_date.as_ref().map(UpToDateView::from);
    let remaining = {
        let mut cached = state
            .updates
            .lock()
            .map_err(|_| "update cache is poisoned".to_owned())?;
        let mut skipped = state
            .skipped
            .lock()
            .map_err(|_| "skipped update cache is poisoned".to_owned())?;
        let key = chipacabra_core::scan::normalize::coverage_key(&app_name);
        let stale = |cached: &chipacabra_core::model::AppUpdate| {
            cached.provider == provider_name
                && chipacabra_core::scan::normalize::coverage_key(&cached.app.name) == key
        };
        cached.retain(|cached| !stale(cached));
        skipped.retain(|cached| !stale(cached));
        if let Some(update) = update {
            cached.push(update);
        }
        if let Some(skipped_update) = skipped_update {
            skipped.push(skipped_update);
        }
        cached.len()
    };
    if let Some(item) = up_to_date {
        state.upsert_up_to_date(item);
    }
    crate::tray::set_count(&app, remaining);
    Ok(LearnAppResult {
        repo: saved_id,
        update: update_view,
        skipped: skipped_view,
        up_to_date: up_to_date_view,
        check_error,
    })
}

/// Closes processes blocking a cached update so it can be retried.
#[tauri::command]
pub(crate) async fn close_blockers(key: String, state: State<'_, AppState>) -> Result<(), String> {
    let update = {
        let cached = state
            .updates
            .lock()
            .map_err(|_| "update cache is poisoned".to_owned())?;
        cached
            .iter()
            .find(|update| update_key(update) == key)
            .cloned()
            .ok_or_else(|| "update is no longer available; run a check again".to_owned())?
    };
    let blockers = chipacabra_app::updates::detect_blockers(&update);
    if blockers.is_empty() {
        return Err("no blocking processes were found".to_owned());
    }
    chipacabra_app::updates::close_blockers(&blockers).map_err(|error| error.to_string())
}
