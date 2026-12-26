//! Shared self-update orchestration for the CLI, TUI and desktop GUI.
//!
//! Updates are always selected from the Minisign-signed release manifest and
//! verified by size and SHA-256 before anything is installed.

use std::path::Path;

use chipacabra_core::self_update::{
    AvailableUpdate, PUBLIC_KEY, RELEASE_BASE_URL, SelfUpdateError, download_update_with_progress,
    extract_binary, extract_gui_binary, fetch_gui_update, fetch_update, install_binary,
    install_binary_at, install_gui_binary,
};

/// Environment variable overriding the release metadata URL for local tests.
pub const BASE_URL_ENV: &str = "CHIPACABRA_UPDATE_BASE_URL";

/// Download progress reported while fetching an update archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DownloadProgress {
    /// Bytes downloaded so far.
    pub downloaded: u64,
    /// Total archive size when the server or manifest reports it.
    pub total: Option<u64>,
}

/// Release metadata URL used for self-update checks.
#[must_use]
pub fn base_url() -> String {
    std::env::var(BASE_URL_ENV).unwrap_or_else(|_| RELEASE_BASE_URL.to_owned())
}

/// Checks whether a newer `cpc` release exists for `current_version`.
///
/// # Errors
/// Returns a stringified [`SelfUpdateError`] on network or signature errors.
pub fn check_cli(current_version: &str) -> Result<Option<AvailableUpdate>, String> {
    fetch_update(current_version, PUBLIC_KEY, &base_url()).map_err(|error| error.to_string())
}

/// Checks whether a newer desktop release exists for `current_version`.
///
/// # Errors
/// Returns a stringified [`SelfUpdateError`] on network or signature errors.
pub fn check_gui(current_version: &str) -> Result<Option<AvailableUpdate>, String> {
    fetch_gui_update(current_version, PUBLIC_KEY, &base_url()).map_err(|error| error.to_string())
}

/// Downloads, verifies and installs a `cpc` update over the running binary.
///
/// # Errors
/// Returns a stringified [`SelfUpdateError`] on download, verification,
/// smoke-test or replacement errors.
pub fn install_cli(
    update: &AvailableUpdate,
    progress: &mut dyn FnMut(DownloadProgress),
) -> Result<(), String> {
    let bytes = download(update, progress)?;
    let binary = extract_binary(&update.asset.name, &bytes).map_err(|error| error.to_string())?;
    install_binary(&binary).map_err(|error| error.to_string())
}

/// Downloads, verifies and installs a `cpc` update at an explicit path.
///
/// # Errors
/// Returns a stringified [`SelfUpdateError`] on download, verification,
/// smoke-test or replacement errors.
pub fn install_cli_at(
    update: &AvailableUpdate,
    target: &Path,
    progress: &mut dyn FnMut(DownloadProgress),
) -> Result<(), String> {
    let bytes = download(update, progress)?;
    let binary = extract_binary(&update.asset.name, &bytes).map_err(|error| error.to_string())?;
    install_binary_at(target, &binary).map_err(|error| error.to_string())
}

/// Downloads, verifies and installs a desktop update over the running app.
///
/// # Errors
/// Returns a stringified [`SelfUpdateError`] on download, verification or
/// replacement errors.
pub fn install_gui(
    update: &AvailableUpdate,
    progress: &mut dyn FnMut(DownloadProgress),
) -> Result<(), String> {
    let bytes = download(update, progress)?;
    let binary =
        extract_gui_binary(&update.asset.name, &bytes).map_err(|error| error.to_string())?;
    install_gui_binary(&binary).map_err(|error| error.to_string())
}

/// Downloads and verifies the archive for `update`, forwarding progress.
fn download(
    update: &AvailableUpdate,
    progress: &mut dyn FnMut(DownloadProgress),
) -> Result<Vec<u8>, String> {
    download_update_with_progress(update, &mut |downloaded, total| {
        progress(DownloadProgress { downloaded, total });
    })
    .map_err(|error| error.to_string())
}

/// Formats a self-update error for user-facing messages.
#[must_use]
pub fn error_message(error: &SelfUpdateError) -> String {
    error.to_string()
}
