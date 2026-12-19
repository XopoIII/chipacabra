//! High-confidence orphaned autostart entries.
//!
//! On macOS these are LaunchAgents/LaunchDaemons whose `Program` or
//! `ProgramArguments[0]` no longer exists. On Windows these are `Run` values
//! whose executable is gone.

#[cfg(target_os = "macos")]
use super::quarantine_remove;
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
        let item = scan()
            .into_iter()
            .find(|item| item.id == id)
            .ok_or_else(|| "leftover was not found; refresh the list".to_owned())?;
        let Some(path) = item.path.clone() else {
            return Err("leftover has no path".to_owned());
        };
        if let Err(quarantine_error) = quarantine_remove(&item.name, &path) {
            std::fs::remove_file(&path).map_err(|error| {
                format!(
                    "{quarantine_error}; cannot remove {}: {error}",
                    path.display()
                )
            })?;
        }
        Ok(LeftoverOutcome {
            name: item.name,
            removed_paths: vec![path],
            removed_registry_keys: Vec::new(),
            removed_packages: Vec::new(),
            notes: Vec::new(),
            warnings: Vec::new(),
        })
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
            items.push(Leftover {
                id: format!("autostart:{}", path.display()),
                kind: LeftoverKind::OrphanedAutostart,
                name,
                detail: format!(
                    "{} runs missing program {}",
                    path.display(),
                    program.display()
                ),
                path: Some(path),
                reason: format!("Autostart program does not exist: {}", program.display()),
                size_bytes: size,
                risk: LeftoverRisk::Safe,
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
        let text = String::from_utf8_lossy(&output.stdout);
        for (name, command) in parse_run_values(&text) {
            let Some(exe) = run_executable(&command) else {
                continue;
            };
            if exe.exists() {
                continue;
            }
            items.push(Leftover {
                id: format!("autostart:{key}|{name}"),
                kind: LeftoverKind::OrphanedAutostart,
                name: name.clone(),
                detail: format!("{key} → {name} runs missing {}", exe.display()),
                path: None,
                reason: format!("Autostart program does not exist: {}", exe.display()),
                size_bytes: 0,
                risk: LeftoverRisk::Safe,
            });
        }
    }
    items
}

#[cfg(windows)]
fn clean_windows(id: &str) -> Result<LeftoverOutcome, String> {
    use std::time::Duration;

    use crate::providers::process::run_command;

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
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_run_values, plist_program, run_executable};

    #[test]
    fn reads_launchd_program_arguments() {
        let xml = br#"<?xml version="1.0" encoding="UTF-8"?>
        <plist version="1.0"><dict>
          <key>Label</key><string>com.example.agent</string>
          <key>ProgramArguments</key>
          <array><string>/Applications/Gone.app/Contents/MacOS/run</string></array>
        </dict></plist>"#;
        let (label, program) = plist_program(xml).expect("plist parses");
        assert_eq!(label.as_deref(), Some("com.example.agent"));
        assert_eq!(
            program,
            std::path::PathBuf::from("/Applications/Gone.app/Contents/MacOS/run")
        );
        assert!(plist_program(b"not a plist").is_none());
    }

    #[test]
    fn parses_run_values_and_executables() {
        let text = "\
HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Run
    GoneApp    REG_SZ    \"C:\\Program Files\\Gone\\gone.exe\" --minimized
    EnvApp     REG_EXPAND_SZ    %LOCALAPPDATA%\\App\\app.exe
    Number     REG_DWORD    0x1
";
        let values = parse_run_values(text);
        assert_eq!(values.len(), 2);
        assert_eq!(values[0].0, "GoneApp");
        assert_eq!(
            run_executable(&values[0].1),
            Some(std::path::PathBuf::from(
                "C:\\Program Files\\Gone\\gone.exe"
            ))
        );
        assert!(run_executable("\"C:\\A B\\x.exe\" /x").is_some());
        assert!(run_executable("%LOCALAPPDATA%\\app.exe").is_none());
        assert!(run_executable("notepad.exe").is_none());
    }
}
