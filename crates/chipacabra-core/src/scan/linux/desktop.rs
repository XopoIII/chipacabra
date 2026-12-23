//! Discovery of XDG desktop entries on Linux.
//!
//! `.desktop` files are read from the user data directory, `XDG_DATA_DIRS`,
//! and the Flatpak and Snap export directories. Entries with the same id in
//! several directories resolve to the first one in precedence order, matching
//! the desktop-entry specification.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::model::{AppMeta, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions};
use crate::scan::normalize;

/// Prefix of every [`EntryId`] produced for a desktop entry.
const ID_PREFIX: &str = "linux-desktop:";

/// Discovers user-facing applications from XDG desktop entries.
pub(crate) fn discover() -> Vec<InstalledApp> {
    let mut files: BTreeMap<String, PathBuf> = BTreeMap::new();
    for dir in application_dirs() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
        paths.sort();
        for path in paths {
            if !path.is_file() {
                continue;
            }
            let Some(id) = desktop_id(&path) else {
                continue;
            };
            files.entry(id).or_insert(path);
        }
    }
    let mut apps: Vec<InstalledApp> = files
        .into_iter()
        .filter_map(|(id, path)| read_entry(&id, &path))
        .collect();
    apps.sort_by(|left, right| left.entry_id.cmp(&right.entry_id));
    apps
}

/// Application directories in precedence order.
fn application_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|home| home.join(".local/share")));
    if let Some(data_home) = data_home {
        dirs.push(data_home.join("applications"));
        dirs.push(data_home.join("flatpak/exports/share/applications"));
    }
    let data_dirs = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());
    dirs.extend(
        data_dirs
            .split(':')
            .filter(|dir| !dir.trim().is_empty())
            .map(|dir| PathBuf::from(dir).join("applications")),
    );
    dirs.push(PathBuf::from("/var/lib/flatpak/exports/share/applications"));
    dirs.push(PathBuf::from("/var/lib/snapd/desktop/applications"));
    let mut unique = Vec::new();
    for dir in dirs {
        if !unique.contains(&dir) {
            unique.push(dir);
        }
    }
    unique
}

/// Desktop-entry id from a `.desktop` file name.
fn desktop_id(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let id = name.strip_suffix(".desktop")?;
    (!id.is_empty()).then(|| id.to_owned())
}

/// Builds one application entry, skipping hidden, non-application and stale rows.
fn read_entry(id: &str, path: &Path) -> Option<InstalledApp> {
    let text = std::fs::read_to_string(path).ok()?;
    let fields = parse_desktop_entry(&text);
    if fields.get("Type").map(String::as_str) != Some("Application") {
        return None;
    }
    if is_true(fields.get("NoDisplay")) || is_true(fields.get("Hidden")) {
        return None;
    }
    let name = normalize::non_empty(&fields.get("Name").cloned().unwrap_or_default())?;
    if let Some(try_exec) = fields.get("TryExec") {
        let try_exec = unescape(try_exec.trim());
        if !try_exec.is_empty() && resolve_program(&try_exec).is_none() {
            return None;
        }
    }
    let exec = fields.get("Exec").map(|value| unescape(value.trim()));
    let executable = exec.as_deref().and_then(exec_program);
    // Entries without a resolvable command are not launchable.
    if executable.is_none() && fields.contains_key("Exec") {
        return None;
    }
    let flatpak_id = fields
        .get("X-Flatpak")
        .and_then(|value| normalize::non_empty(&unescape(value.trim())));
    let snap_name = fields
        .get("X-SnapInstanceName")
        .and_then(|value| normalize::non_empty(&unescape(value.trim())))
        .or_else(|| snap_name_from_path(path));
    let source = if flatpak_id.is_some() {
        InstallSource::Flatpak
    } else if snap_name.is_some() {
        InstallSource::Snap
    } else {
        InstallSource::LinuxDesktopEntry
    };
    let icon = fields
        .get("Icon")
        .and_then(|value| normalize::non_empty(&unescape(value.trim())));
    let entry_id = if let Some(flatpak_id) = &flatpak_id {
        format!("flatpak:{flatpak_id}")
    } else if let Some(snap_name) = &snap_name {
        format!("snap:{snap_name}")
    } else {
        format!("{ID_PREFIX}{id}")
    };
    Some(InstalledApp {
        entry_id: EntryId::new(entry_id),
        name,
        publisher: None,
        version: None,
        reported_versions: ReportedVersions::default(),
        source,
        install: InstallInfo {
            location: None,
            executable,
            exe: None,
        },
        uninstall: None,
        meta: AppMeta {
            desktop_id: Some(id.to_owned()),
            desktop_file: Some(path.to_path_buf()),
            flatpak_id,
            snap_name,
            icon,
            ..AppMeta::default()
        },
    })
}

/// Snap instance name from entries stored under `/var/lib/snapd/desktop`.
fn snap_name_from_path(path: &Path) -> Option<String> {
    let text = path.to_string_lossy();
    if !text.starts_with("/var/lib/snapd/desktop/applications/") {
        return None;
    }
    let id = desktop_id(path)?;
    normalize::non_empty(id.split('_').next().unwrap_or_default())
}

/// Parses the `[Desktop Entry]` group into key/value pairs.
fn parse_desktop_entry(text: &str) -> BTreeMap<String, String> {
    let mut fields = BTreeMap::new();
    let mut in_entry = false;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            fields.insert(key.trim().to_owned(), value.trim().to_owned());
        }
    }
    fields
}

/// Whether a desktop-entry boolean value is true.
fn is_true(value: Option<&String>) -> bool {
    value.is_some_and(|value| value.trim().eq_ignore_ascii_case("true"))
}

/// Unescapes desktop-entry string escape sequences.
fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(character) = chars.next() {
        if character != '\\' {
            out.push(character);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') | None => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
        }
    }
    out
}

/// Extracts the executable path from a desktop entry `Exec` line.
fn exec_program(exec: &str) -> Option<PathBuf> {
    let tokens = split_exec(exec);
    let mut index = 0usize;
    while let Some(token) = tokens.get(index) {
        if token == "env" {
            index += 1;
            while tokens
                .get(index)
                .is_some_and(|candidate| candidate.contains('='))
            {
                index += 1;
            }
            continue;
        }
        break;
    }
    let program = tokens.get(index)?;
    if program.is_empty() {
        return None;
    }
    resolve_program(program)
}

/// Splits an `Exec` line into words, honoring double quotes.
fn split_exec(exec: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut started = false;
    let mut quoted = false;
    let mut chars = exec.chars();
    while let Some(character) = chars.next() {
        match character {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            '\\' if quoted => {
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            character if character.is_whitespace() && !quoted => {
                if started {
                    tokens.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            '%' if !quoted => {
                if let Some(code) = chars.next()
                    && matches!(
                        code,
                        '%' | 'f' | 'F' | 'u' | 'U' | 'i' | 'c' | 'k' | 'v' | 'm'
                    )
                {
                    continue;
                }
                current.push('%');
                started = true;
            }
            character => {
                current.push(character);
                started = true;
            }
        }
    }
    if started {
        tokens.push(current);
    }
    tokens
}

/// Resolves a program name or absolute path to an existing file.
fn resolve_program(program: &str) -> Option<PathBuf> {
    let path = Path::new(program);
    if path.is_absolute() {
        return path.is_file().then(|| path.to_path_buf());
    }
    if program.contains('/') {
        return None;
    }
    crate::ecosystems::command::find_program(program)
}

#[cfg(test)]
mod tests {
    use super::{exec_program, parse_desktop_entry, split_exec, unescape};
    use std::path::PathBuf;

    const ENTRY: &str = "\
[Desktop Entry]
Type=Application
Name=Example App
Name[ru]=Localized
Exec=example --flag %U
Icon=example-icon
NoDisplay=false
StartupNotify=true

[Desktop Action New]
Name=New Window
Exec=example --new
";

    #[test]
    fn parses_only_the_desktop_entry_group() {
        let fields = parse_desktop_entry(ENTRY);
        assert_eq!(fields.get("Name").map(String::as_str), Some("Example App"));
        assert_eq!(
            fields.get("Exec").map(String::as_str),
            Some("example --flag %U")
        );
        assert_eq!(
            fields.get("Name[ru]").map(String::as_str),
            Some("Localized")
        );
        assert!(!fields.contains_key("StartupNotify") || fields["StartupNotify"] == "true");
    }

    #[test]
    fn unescapes_and_splits_exec_lines() {
        assert_eq!(unescape("a\\sb\\nc"), "a b\nc");
        assert_eq!(
            split_exec("\"/opt/My App/run\" --flag %U %F"),
            vec!["/opt/My App/run", "--flag"]
        );
        assert_eq!(
            exec_program("/bin/sh -c true"),
            Some(PathBuf::from("/bin/sh"))
        );
        assert_eq!(
            exec_program("env FOO=bar /bin/sh -c true"),
            Some(PathBuf::from("/bin/sh"))
        );
    }

    #[test]
    fn ignores_hidden_entries() {
        let fields =
            parse_desktop_entry("[Desktop Entry]\nType=Application\nName=Hidden\nNoDisplay=true\n");
        assert!(super::is_true(fields.get("NoDisplay")));
    }
}
