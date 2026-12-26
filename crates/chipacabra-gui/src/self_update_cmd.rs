//! Tauri commands for updating the desktop app and the installed `cpc` CLI.
//!
//! Windows and macOS desktop updates go through `tauri-plugin-updater`.
//! Linux desktop updates and every `cpc` CLI update use the signed release
//! manifest shared with the CLI through `chipacabra_app::self_update`.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use chipacabra_app::self_update::DownloadProgress;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

/// Timeout for querying an installed `cpc --version`.
const VERSION_TIMEOUT: Duration = Duration::from_secs(8);

/// File name of the installed `cpc` executable on Windows.
#[cfg(windows)]
const CLI_BINARY_NAME: &str = "cpc.exe";

/// File name of the installed `cpc` executable on Unix platforms.
#[cfg(not(windows))]
const CLI_BINARY_NAME: &str = "cpc";

/// Creation flag that hides the console window of a spawned helper process.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Update information shown in the Settings dialog and update banner.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SelfUpdateView {
    /// Version currently running.
    current_version: String,
    /// Version available from the signed release manifest.
    version: String,
    /// Release notes, when the manifest includes them.
    notes: Option<String>,
    /// Publication date string, when present.
    date: Option<String>,
}

/// Update information for the installed `cpc` CLI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CliUpdateView {
    /// Version reported by the installed `cpc --version`.
    current_version: String,
    /// Version available from the signed release manifest.
    version: String,
    /// Path of the installed `cpc` executable.
    path: String,
}

/// Download progress emitted while installing a desktop or CLI update.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SelfUpdateProgress {
    /// Bytes downloaded so far.
    downloaded: u64,
    /// Total archive size, when known.
    total: Option<u64>,
    /// What is being updated: `app` or `cli`.
    source: String,
}

/// Emits one self-update download progress event.
fn emit_progress(app: &AppHandle, source: &str, downloaded: u64, total: Option<u64>) {
    let _ = app.emit(
        "self-update-progress",
        SelfUpdateProgress {
            downloaded,
            total,
            source: source.to_owned(),
        },
    );
}

/// Checks for an available desktop application update.
#[tauri::command]
pub(crate) async fn self_update_check(app: AppHandle) -> Result<Option<SelfUpdateView>, String> {
    #[cfg(target_os = "linux")]
    {
        let _ = app;
        check_desktop_linux().await
    }
    #[cfg(not(target_os = "linux"))]
    {
        check_desktop_plugin(app).await
    }
}

/// Downloads, verifies and installs the available desktop update, then restarts.
#[tauri::command]
pub(crate) async fn self_update_install(
    app: AppHandle,
    state: State<'_, crate::AppState>,
) -> Result<(), String> {
    let handle = state.operations.begin(
        "self-update",
        "updating chipacabra",
        crate::operations::global_claims(),
        Some(&app),
    )?;
    #[cfg(target_os = "linux")]
    let result = install_desktop_linux(app).await;
    #[cfg(not(target_os = "linux"))]
    let result = install_desktop_plugin(app).await;
    drop(handle);
    result
}

/// Checks the signed manifest for a desktop update on Linux.
#[cfg(target_os = "linux")]
async fn check_desktop_linux() -> Result<Option<SelfUpdateView>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let current = env!("CARGO_PKG_VERSION");
        let update = chipacabra_app::self_update::check_gui(current)?;
        Ok::<_, String>(update.map(|update| SelfUpdateView {
            current_version: current.to_owned(),
            version: update.version().to_owned(),
            notes: None,
            date: update.manifest.published_at,
        }))
    })
    .await
    .map_err(|error| format!("self-update task failed: {error}"))?
}

/// Downloads and installs the desktop update on Linux, then restarts.
#[cfg(target_os = "linux")]
async fn install_desktop_linux(app: AppHandle) -> Result<(), String> {
    let progress_app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let current = env!("CARGO_PKG_VERSION");
        let update = chipacabra_app::self_update::check_gui(current)?
            .ok_or_else(|| "no update available".to_owned())?;
        let mut progress = |DownloadProgress { downloaded, total }| {
            emit_progress(&progress_app, "app", downloaded, total);
        };
        chipacabra_app::self_update::install_gui(&update, &mut progress)
    })
    .await
    .map_err(|error| format!("self-update task failed: {error}"))??;
    app.restart();
}

/// Checks the Tauri updater endpoint for a desktop release.
#[cfg(not(target_os = "linux"))]
async fn check_desktop_plugin(app: AppHandle) -> Result<Option<SelfUpdateView>, String> {
    use tauri_plugin_updater::UpdaterExt;

    let updater = app
        .updater_builder()
        .build()
        .map_err(|error| error.to_string())?;
    let update = updater.check().await.map_err(|error| error.to_string())?;
    Ok(update.map(|update| SelfUpdateView {
        current_version: update.current_version,
        version: update.version,
        notes: update.body,
        date: update.date.map(|date| date.to_string()),
    }))
}

/// Downloads, verifies and installs the desktop update through the Tauri
/// updater plugin, then restarts.
#[cfg(not(target_os = "linux"))]
async fn install_desktop_plugin(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_updater::UpdaterExt;

    let updater = app
        .updater_builder()
        .build()
        .map_err(|error| error.to_string())?;
    let Some(update) = updater.check().await.map_err(|error| error.to_string())? else {
        return Err("no update available".to_owned());
    };
    let events_app = app.clone();
    let mut downloaded = 0u64;
    update
        .download_and_install(
            move |chunk, total| {
                downloaded = downloaded.saturating_add(u64::try_from(chunk).unwrap_or(u64::MAX));
                emit_progress(&events_app, "app", downloaded, total);
            },
            || {},
        )
        .await
        .map_err(|error| error.to_string())?;
    app.restart();
}

/// Checks the installed `cpc` CLI for an available update.
#[tauri::command]
pub(crate) async fn cli_update_check() -> Result<Option<CliUpdateView>, String> {
    tauri::async_runtime::spawn_blocking(check_cli_update)
        .await
        .map_err(|error| format!("CLI update task failed: {error}"))?
}

/// Installs the available `cpc` CLI update over the located executable.
#[tauri::command]
pub(crate) async fn cli_update_install(
    app: AppHandle,
    state: State<'_, crate::AppState>,
) -> Result<(), String> {
    let handle = state.operations.begin(
        "cli-update",
        "updating cpc",
        crate::operations::global_claims(),
        Some(&app),
    )?;
    let result = tauri::async_runtime::spawn_blocking(move || install_cli_update(&app))
        .await
        .map_err(|error| format!("CLI update task failed: {error}"));
    drop(handle);
    result?
}

/// Locates `cpc`, reads its version and checks the signed release manifest.
fn check_cli_update() -> Result<Option<CliUpdateView>, String> {
    let path = locate_cli().ok_or_else(|| "cpc CLI was not found".to_owned())?;
    let current_version = cli_version(&path)?;
    let update = chipacabra_app::self_update::check_cli(&current_version)?;
    Ok(update.map(|update| CliUpdateView {
        current_version,
        version: update.version().to_owned(),
        path: path.display().to_string(),
    }))
}

/// Locates `cpc`, re-checks the manifest and installs the update at its path.
fn install_cli_update(app: &AppHandle) -> Result<(), String> {
    let path = locate_cli().ok_or_else(|| "cpc CLI was not found".to_owned())?;
    let current_version = cli_version(&path)?;
    let update = chipacabra_app::self_update::check_cli(&current_version)?
        .ok_or_else(|| "no CLI update available".to_owned())?;
    let events_app = app.clone();
    let mut progress = |DownloadProgress { downloaded, total }| {
        emit_progress(&events_app, "cli", downloaded, total);
    };
    chipacabra_app::self_update::install_cli_at(&update, &path, &mut progress)
}

/// Finds the installed `cpc` executable next to the app, in its default
/// install directory or on `PATH`.
fn locate_cli() -> Option<PathBuf> {
    cli_candidates()
        .into_iter()
        .find(|candidate| candidate.is_file())
        .or_else(|| {
            path_entries()
                .into_iter()
                .map(|directory| directory.join(CLI_BINARY_NAME))
                .find(|candidate| candidate.is_file())
        })
}

/// Well-known install locations for the `cpc` executable.
fn cli_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(directory) = exe.parent()
    {
        candidates.push(directory.join(CLI_BINARY_NAME));
    }
    #[cfg(windows)]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            candidates.push(
                PathBuf::from(local)
                    .join("Programs")
                    .join("chipacabra")
                    .join(CLI_BINARY_NAME),
            );
        }
    }
    #[cfg(not(windows))]
    {
        if let Some(home) = std::env::var_os("HOME") {
            candidates.push(
                PathBuf::from(home)
                    .join(".local")
                    .join("bin")
                    .join(CLI_BINARY_NAME),
            );
        }
    }
    candidates
}

/// Directories listed in `PATH`.
fn path_entries() -> Vec<PathBuf> {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).collect())
        .unwrap_or_default()
}

/// Reads the version reported by `path --version` with a short timeout.
fn cli_version(path: &Path) -> Result<String, String> {
    let executable = path.to_path_buf();
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut command = std::process::Command::new(&executable);
        command
            .arg("--version")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let result = command
            .output()
            .map_err(|error| format!("cannot run {}: {error}", executable.display()));
        let _ = sender.send(result);
    });
    let output = receiver
        .recv_timeout(VERSION_TIMEOUT)
        .map_err(|_| format!("{} --version timed out", path.display()))??;
    if !output.status.success() {
        return Err(format!(
            "{} --version exited with {}",
            path.display(),
            output.status
        ));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    parse_cli_version(&text)
        .ok_or_else(|| format!("unexpected cpc --version output: {}", text.trim()))
}

/// Extracts the version from `cpc --version` output such as `cpc 0.19.1`.
fn parse_cli_version(output: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let version = line.trim().strip_prefix("cpc ")?.trim();
        if version.is_empty() || version.contains(char::is_whitespace) {
            return None;
        }
        Some(version.to_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::parse_cli_version;

    #[test]
    fn parses_cpc_version_output() {
        assert_eq!(parse_cli_version("cpc 0.19.1\n").as_deref(), Some("0.19.1"));
        assert_eq!(
            parse_cli_version("warning line\r\n  cpc 1.2.3  \r\n").as_deref(),
            Some("1.2.3")
        );
        assert_eq!(parse_cli_version("chipacabra 0.19.1"), None);
        assert_eq!(parse_cli_version("cpc "), None);
        assert_eq!(parse_cli_version("cpc 0.19.1 extra"), None);
    }
}
