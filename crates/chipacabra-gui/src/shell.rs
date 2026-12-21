//! Safe OS shell commands for opening release links and revealing local paths.

use std::path::Path;
use std::process::{Command, Stdio};

/// Validates an external URL before passing it to the operating system.
pub(crate) fn validate_external_url(url: &str) -> Result<&str, String> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err("only http:// and https:// URLs can be opened".to_owned());
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err("URL contains invalid whitespace or control characters".to_owned());
    }
    Ok(trimmed)
}

/// Opens a validated external `http(s)` URL in the user's default browser.
#[tauri::command]
pub(crate) fn open_url(url: String) -> Result<(), String> {
    let url = validate_external_url(&url)?;
    let mut command = if cfg!(target_os = "macos") {
        let mut command = Command::new("open");
        command.arg(url);
        command
    } else if cfg!(windows) {
        let mut command = Command::new("explorer.exe");
        command.arg(url);
        command
    } else {
        let mut command = Command::new("xdg-open");
        command.arg(url);
        command
    };
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("cannot open URL: {error}"))
}

/// Reveals a local file or directory in Finder (macOS), Explorer (Windows) or a file manager.
#[tauri::command]
pub(crate) fn reveal_path(path: String) -> Result<(), String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("path is empty".to_owned());
    }
    let target = Path::new(trimmed);
    if !target.exists() {
        return Err(format!("path does not exist: {trimmed}"));
    }
    let mut command = if cfg!(target_os = "macos") {
        let mut command = Command::new("open");
        command.args(["-R", trimmed]);
        command
    } else if cfg!(windows) {
        let mut command = Command::new("explorer.exe");
        if target.is_dir() {
            command.arg(trimmed);
        } else {
            command.arg(format!("/select,{trimmed}"));
        }
        command
    } else {
        let open_target = target.parent().unwrap_or(target);
        let mut command = Command::new("xdg-open");
        command.arg(open_target);
        command
    };
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("cannot reveal path: {error}"))
}
