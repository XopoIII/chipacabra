//! High-confidence orphaned autostart entries.
//!
//! On macOS these are LaunchAgents/LaunchDaemons whose `Program` or
//! `ProgramArguments[0]` no longer exists. On Windows these are `Run` values
//! whose executable is gone.

#[cfg(target_os = "macos")]
mod clean;

use super::{Leftover, LeftoverOutcome};
#[cfg(any(target_os = "macos", windows))]
use super::{LeftoverKind, LeftoverRisk};

/// Scans for autostart entries pointing at missing programs.
pub(crate) fn scan() -> Vec<Leftover> {
    #[cfg(target_os = "macos")]
    {
        scan_macos()
    }
    #[cfg(windows)]
    {
        scan_windows()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Vec::new()
    }
}

/// Cleans one autostart leftover by id.
pub(crate) fn clean(id: &str) -> Result<LeftoverOutcome, String> {
    #[cfg(target_os = "macos")]
    {
        clean::clean_macos(id)
    }
    #[cfg(windows)]
    {
        clean_windows(id)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = id;
        Err("autostart cleanup is not supported on this platform".to_owned())
    }
}

/// Extracts `(label, program)` from a launchd plist.
#[cfg(any(target_os = "macos", test))]
fn plist_program(bytes: &[u8]) -> Option<(Option<String>, std::path::PathBuf)> {
    let value = plist::Value::from_reader(std::io::Cursor::new(bytes)).ok()?;
    let dict = value.as_dictionary()?;
    let label = dict
        .get("Label")
        .and_then(plist::Value::as_string)
        .map(str::to_owned);
    let program = dict
        .get("Program")
        .and_then(plist::Value::as_string)
        .map(str::to_owned)
        .or_else(|| {
            dict.get("ProgramArguments")
                .and_then(plist::Value::as_array)
                .and_then(|arguments| arguments.first())
                .and_then(plist::Value::as_string)
                .map(str::to_owned)
        })?;
    Some((label, std::path::PathBuf::from(program)))
}

#[cfg(target_os = "macos")]
fn scan_macos() -> Vec<Leftover> {
    let mut dirs = vec![
        std::path::PathBuf::from("/Library/LaunchAgents"),
        std::path::PathBuf::from("/Library/LaunchDaemons"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(std::path::PathBuf::from(home).join("Library/LaunchAgents"));
    }
    let mut items = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("plist") {
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            let Some((label, program)) = plist_program(&bytes) else {
                continue;
            };
            if !program.is_absolute() || program.exists() {
                continue;
            }
            let name = label.unwrap_or_else(|| {
                path.file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or("launchd item")
                    .to_owned()
            });
            let size = std::fs::symlink_metadata(&path).map_or(0, |meta| meta.len());
            let detail = format!(
                "{} runs missing program {}",
                path.display(),
                program.display()
            );
            let reason = format!("Autostart program does not exist: {}", program.display());
            let program_text = program.display().to_string();
            items.push(Leftover {
                id: format!("autostart:{}", path.display()),
                kind: LeftoverKind::OrphanedAutostart,
                name,
                detail: detail.clone(),
                path: Some(path.clone()),
                reason: reason.clone(),
                size_bytes: size,
                risk: LeftoverRisk::Safe,
                detail_message: Some(
                    crate::i18n::TextMessage::new("leftover.detail.autostartLaunchd", detail)
                        .with_param("path", path.display().to_string())
                        .with_param("program", program_text.clone()),
                ),
                reason_message: Some(
                    crate::i18n::TextMessage::new("leftover.reason.autostart", reason)
                        .with_param("program", program_text),
                ),
            });
        }
    }
    items
}

/// Parses `reg query` output into `(value name, command)` pairs.
#[cfg(any(windows, test))]
fn parse_run_values(text: &str) -> Vec<(String, String)> {
    let mut values = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("HKEY_") {
            continue;
        }
        let Some((name, rest)) = trimmed.split_once("    ") else {
            continue;
        };
        let rest = rest.trim_start();
        let Some((kind, data)) = rest.split_once("    ") else {
            continue;
        };
        if !matches!(kind.trim(), "REG_SZ" | "REG_EXPAND_SZ") {
            continue;
        }
        let name = name.trim();
        let data = data.trim();
        if !name.is_empty() && !data.is_empty() {
            values.push((name.to_owned(), data.to_owned()));
        }
    }
    values
}

/// Extracts the executable path from a Windows Run command line.
#[cfg(any(windows, test))]
fn run_executable(command: &str) -> Option<std::path::PathBuf> {
    let command = command.trim();
    if command.is_empty() {
        return None;
    }
    let exe = if let Some(rest) = command.strip_prefix('"') {
        rest.split('"').next().unwrap_or("")
    } else {
        command.split_whitespace().next().unwrap_or("")
    };
    if exe.is_empty() || exe.contains('%') {
        return None;
    }
    let path = std::path::Path::new(exe);
    let bytes = exe.as_bytes();
    let windows_drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/');
    ((windows_drive || path.is_absolute()) && path.extension().is_some())
        .then(|| path.to_path_buf())
}

#[cfg(windows)]
fn scan_windows() -> Vec<Leftover> {
    use std::time::Duration;

    let keys = [
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
        r"HKLM\Software\Microsoft\Windows\CurrentVersion\Run",
        r"HKLM\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run",
    ];
    let mut items = Vec::new();
    for key in keys {
        let Ok(output) =
            crate::providers::process::run_command("reg", &["query", key], Duration::from_secs(10))
        else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        let text = crate::text::decode_console(&output.stdout);
        for (name, command) in parse_run_values(&text) {
            let Some(exe) = run_executable(&command) else {
                continue;
            };
            if exe.exists() {
                continue;
            }
            let detail = format!("{key} → {name} runs missing {}", exe.display());
            let reason = format!("Autostart program does not exist: {}", exe.display());
            let program = exe.display().to_string();
            items.push(Leftover {
                id: format!("autostart:{key}|{name}"),
                kind: LeftoverKind::OrphanedAutostart,
                name: name.clone(),
                detail: detail.clone(),
                path: None,
                reason: reason.clone(),
                size_bytes: 0,
                risk: LeftoverRisk::Safe,
                detail_message: Some(
                    crate::i18n::TextMessage::new("leftover.detail.autostartRun", detail)
                        .with_param("key", key)
                        .with_param("name", name.clone())
                        .with_param("program", program.clone()),
                ),
                reason_message: Some(
                    crate::i18n::TextMessage::new("leftover.reason.autostart", reason)
                        .with_param("program", program),
                ),
            });
        }
    }
    items.extend(scan_tasks());
    items
}

/// Extracts the `<Command>` value from a Task Scheduler XML document.
#[cfg(any(windows, test))]
fn task_command(xml: &str) -> Option<String> {
    let open = "<Command>";
    let close = "</Command>";
    let start = xml.find(open)? + open.len();
    let end = xml[start..].find(close)? + start;
    let value = xml[start..end].trim();
    (!value.is_empty()).then(|| value.to_owned())
}

/// Extracts the executable path from a task command, expanding `%VAR%`.
#[cfg(any(windows, test))]
fn task_executable<F: Fn(&str) -> Option<String>>(
    command: &str,
    expand: &F,
) -> Option<std::path::PathBuf> {
    let trimmed = command.trim();
    let raw = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split('"').next().unwrap_or("")
    } else {
        trimmed.split_whitespace().next().unwrap_or("")
    };
    let mut expanded = raw.to_owned();
    while let Some(start) = expanded.find('%') {
        let end = expanded[start + 1..].find('%')?;
        let name = &expanded[start + 1..start + 1 + end];
        let value = expand(name)?;
        expanded.replace_range(start..=start + 1 + end, &value);
    }
    let path = std::path::PathBuf::from(&expanded);
    let bytes = expanded.as_bytes();
    let windows_drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/');
    (windows_drive || path.is_absolute()).then_some(path)
}

/// Expands a Windows environment variable by name, case-insensitively.
#[cfg(windows)]
fn expand_env(name: &str) -> Option<String> {
    for (key, value) in std::env::vars() {
        if key.eq_ignore_ascii_case(name) {
            return Some(value);
        }
    }
    None
}

/// Recursively collects task XML files under a Task Scheduler directory.
#[cfg(windows)]
fn task_files(root: &std::path::Path) -> Vec<std::path::PathBuf> {
    fn visit(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                visit(&path, out);
            } else if path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("xml"))
            {
                out.push(path);
            }
        }
    }
    let mut files = Vec::new();
    visit(root, &mut files);
    files
}

/// Scheduled tasks whose action points at a missing executable.
#[cfg(windows)]
fn scan_tasks() -> Vec<Leftover> {
    let root = std::env::var_os("SystemRoot")
        .map_or_else(
            || std::path::PathBuf::from(r"C:\Windows"),
            std::path::PathBuf::from,
        )
        .join("System32")
        .join("Tasks");
    let mut items = Vec::new();
    for file in task_files(&root) {
        let Ok(xml) = std::fs::read_to_string(&file) else {
            continue;
        };
        let Some(command) = task_command(&xml) else {
            continue;
        };
        let Some(exe) = task_executable(&command, &expand_env) else {
            continue;
        };
        if exe.exists() {
            continue;
        }
        let Ok(relative) = file.strip_prefix(&root) else {
            continue;
        };
        let task_name = relative
            .with_extension("")
            .components()
            .map(|component| component.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("\\");
        if task_name.to_ascii_lowercase().starts_with("microsoft\\") {
            continue;
        }
        let size = file.metadata().map_or(0, |meta| meta.len());
        let detail = format!("Scheduled task {task_name} runs missing {}", exe.display());
        let reason = format!("Autostart program does not exist: {}", exe.display());
        let program = exe.display().to_string();
        items.push(Leftover {
            id: format!("autostart:task:{task_name}"),
            kind: LeftoverKind::OrphanedAutostart,
            name: task_name.clone(),
            detail: detail.clone(),
            path: None,
            reason: reason.clone(),
            size_bytes: size,
            risk: LeftoverRisk::Safe,
            detail_message: Some(
                crate::i18n::TextMessage::new("leftover.detail.autostartTask", detail)
                    .with_param("task", task_name.clone())
                    .with_param("program", program.clone()),
            ),
            reason_message: Some(
                crate::i18n::TextMessage::new("leftover.reason.autostart", reason)
                    .with_param("program", program),
            ),
        });
    }
    items
}

/// Deletes one scheduled task whose executable is missing.
#[cfg(windows)]
fn clean_task(task_name: &str) -> Result<LeftoverOutcome, String> {
    use std::time::Duration;

    use crate::providers::process::run_command;

    let id = format!("autostart:task:{task_name}");
    let item = scan()
        .into_iter()
        .find(|item| item.id == id)
        .ok_or_else(|| "leftover was not found; refresh the list".to_owned())?;
    let output = run_command(
        "schtasks",
        &["/Delete", "/TN", task_name, "/F"],
        Duration::from_secs(10),
    )
    .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(LeftoverOutcome {
            name: item.name,
            removed_paths: Vec::new(),
            removed_registry_keys: Vec::new(),
            removed_packages: Vec::new(),
            notes: vec![format!("Removed scheduled task {task_name}")],
            warnings: Vec::new(),
        })
    } else {
        Err(format!(
            "cannot delete scheduled task {task_name}: {}",
            crate::text::decode_console(&output.stderr).trim()
        ))
    }
}

#[cfg(windows)]
fn clean_windows(id: &str) -> Result<LeftoverOutcome, String> {
    use std::time::Duration;

    use crate::providers::process::run_command;

    if let Some(task_name) = id.strip_prefix("autostart:task:") {
        return clean_task(task_name);
    }
    let payload = id
        .strip_prefix("autostart:")
        .ok_or_else(|| "unknown leftover".to_owned())?;
    let (key, name) = payload
        .split_once('|')
        .ok_or_else(|| "unknown leftover".to_owned())?;
    let item = scan()
        .into_iter()
        .find(|item| item.id == id)
        .ok_or_else(|| "leftover was not found; refresh the list".to_owned())?;
    if let Ok(mut session) = crate::quarantine::Session::new(&item.name) {
        let (export_path, stored) = session.registry_export_path();
        let export_text = export_path.to_string_lossy().into_owned();
        if run_command(
            "reg",
            &["export", key, &export_text, "/y"],
            Duration::from_secs(10),
        )
        .is_ok_and(|output| output.status.success())
        {
            session.record_registry(key, stored);
        }
        let _ = session.finish();
    }
    let output = run_command(
        "reg",
        &["delete", key, "/v", name, "/f"],
        Duration::from_secs(10),
    )
    .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(LeftoverOutcome {
            name: item.name,
            removed_paths: Vec::new(),
            removed_registry_keys: vec![format!("{key}\\{name}")],
            removed_packages: Vec::new(),
            notes: Vec::new(),
            warnings: Vec::new(),
        })
    } else {
        Err(format!(
            "cannot delete autostart value {name}: {}",
            crate::text::decode_console(&output.stderr).trim()
        ))
    }
}

#[cfg(test)]
mod tests;
