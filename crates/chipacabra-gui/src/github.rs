//! Tauri commands for GitHub OAuth Device Flow and secure token storage.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chipacabra_core::github_device::{DeviceLogin, GithubStatus};
use chipacabra_core::{github_auth, github_device};
use tauri::State;

/// Managed state of one pending Device Flow login.
#[derive(Debug, Default)]
pub(crate) struct GithubLoginState {
    pending: Mutex<Option<PendingLogin>>,
}

/// Device flow data kept in memory while waiting for approval.
#[derive(Debug, Clone)]
struct PendingLogin {
    client_id: String,
    device_code: String,
    interval: u64,
    expires_in: u64,
    cancel: Arc<AtomicBool>,
}

/// Returns the current GitHub login, token source and API quota.
#[tauri::command]
pub(crate) async fn github_status() -> Result<GithubStatus, String> {
    tauri::async_runtime::spawn_blocking(|| {
        github_device::status_with_timeout(Duration::from_secs(15))
    })
    .await
    .map_err(|error| format!("github status task failed: {error}"))
}

/// Starts a Device Flow login and returns the one-time user code.
#[tauri::command]
pub(crate) async fn github_login_start(
    state: State<'_, GithubLoginState>,
) -> Result<DeviceLogin, String> {
    let client_id = github_auth::client_id().ok_or_else(|| {
        "GitHub Device Flow is not configured: set CHIPACABRA_GITHUB_CLIENT_ID or use a personal access token".to_owned()
    })?;
    let request_id = client_id.clone();
    let login = tauri::async_runtime::spawn_blocking(move || {
        github_device::request_device_code(&request_id)
    })
    .await
    .map_err(|error| format!("github login task failed: {error}"))??;
    let cancel = Arc::new(AtomicBool::new(false));
    let mut pending = state
        .pending
        .lock()
        .map_err(|_| "GitHub login state is poisoned".to_owned())?;
    if let Some(previous) = pending.as_ref() {
        previous.cancel.store(true, Ordering::SeqCst);
    }
    *pending = Some(PendingLogin {
        client_id,
        device_code: login.device_code.clone(),
        interval: login.interval,
        expires_in: login.expires_in,
        cancel,
    });
    Ok(login)
}

/// Waits for the pending Device Flow login and stores the token.
#[tauri::command]
pub(crate) async fn github_login_poll(
    state: State<'_, GithubLoginState>,
) -> Result<GithubStatus, String> {
    let pending = state
        .pending
        .lock()
        .map_err(|_| "GitHub login state is poisoned".to_owned())?
        .clone()
        .ok_or_else(|| "no GitHub login is in progress".to_owned())?;
    let cancel = Arc::clone(&pending.cancel);
    let result = tauri::async_runtime::spawn_blocking(move || {
        let token = github_device::wait_for_login(
            &pending.client_id,
            &pending.device_code,
            pending.interval,
            pending.expires_in,
            &|| cancel.load(Ordering::SeqCst),
        )?;
        github_device::validate_and_store(&token)
    })
    .await
    .map_err(|error| format!("github login task failed: {error}"))?;
    if let Ok(mut slot) = state.pending.lock() {
        *slot = None;
    }
    result
}

/// Cancels the pending Device Flow login.
#[tauri::command]
pub(crate) fn github_login_cancel(state: State<'_, GithubLoginState>) -> Result<(), String> {
    if let Some(pending) = state
        .pending
        .lock()
        .map_err(|_| "GitHub login state is poisoned".to_owned())?
        .as_ref()
    {
        pending.cancel.store(true, Ordering::SeqCst);
    }
    Ok(())
}

/// Validates a personal access token and saves it in the OS secret store.
#[tauri::command]
pub(crate) async fn github_login_token(token: String) -> Result<GithubStatus, String> {
    tauri::async_runtime::spawn_blocking(move || github_device::validate_and_store(&token))
        .await
        .map_err(|error| format!("github token task failed: {error}"))?
}

/// Removes the stored token and returns the resulting status.
#[tauri::command]
pub(crate) async fn github_logout() -> Result<GithubStatus, String> {
    tauri::async_runtime::spawn_blocking(|| {
        github_auth::clear_token()?;
        Ok::<_, String>(github_device::status_with_timeout(Duration::from_secs(15)))
    })
    .await
    .map_err(|error| format!("github logout task failed: {error}"))?
}

/// Opens a GitHub verification URL in the default browser.
#[tauri::command]
pub(crate) fn github_open_browser(url: String) -> Result<(), String> {
    github_device::open_browser(&url)
}
