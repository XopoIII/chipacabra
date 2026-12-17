use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::scan::MacEnv;
use super::{BREW_INFO_TIMEOUT, LeftoverItem, LeftoverKind, TOOL_TIMEOUT, push_item};
use crate::model::InstalledApp;
use crate::providers::process::run;

/// Reads the bundle id from an app's `Info.plist`.
pub(super) fn bundle_identifier(bundle: &Path) -> Option<String> {
    let value = plist::Value::from_file(bundle.join("Contents").join("Info.plist")).ok()?;
    value
        .as_dictionary()?
        .get("CFBundleIdentifier")?
        .as_string()
        .map(str::to_owned)
}

/// Reads application group ids from the bundle's code signature entitlements.
pub(super) fn entitlement_groups(bundle: &Path) -> Vec<String> {
    let mut command = Command::new("/usr/bin/codesign");
    command
        .arg("-d")
        .arg("--entitlements")
        .arg("-")
        .arg("--xml")
        .arg(bundle);
    let Ok(output) = run(command, TOOL_TIMEOUT) else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let Ok(value) = plist::Value::from_reader(std::io::Cursor::new(output.stdout)) else {
        return Vec::new();
    };
    let Some(array) = value
        .as_dictionary()
        .and_then(|dictionary| dictionary.get("com.apple.security.application-groups"))
        .and_then(plist::Value::as_array)
    else {
        return Vec::new();
    };
    array
        .iter()
        .filter_map(plist::Value::as_string)
        .map(str::to_owned)
        .collect()
}

/// Label and program references of a launchd plist.
pub(super) struct LaunchdIdentity {
    /// `Label` value.
    pub(super) label: String,
    /// Program and arguments.
    pub(super) programs: Vec<String>,
}

/// Reads matching strings from a launchd plist.
pub(super) fn launchd_identity(path: &Path) -> Option<LaunchdIdentity> {
    if path.extension().and_then(|extension| extension.to_str()) != Some("plist") {
        return None;
    }
    let value = plist::Value::from_file(path).ok()?;
    let dictionary = value.as_dictionary()?;
    let label = dictionary
        .get("Label")
        .and_then(plist::Value::as_string)
        .unwrap_or_default()
        .to_owned();
    let mut programs = Vec::new();
    if let Some(program) = dictionary.get("Program").and_then(plist::Value::as_string) {
        programs.push(program.to_owned());
    }
    if let Some(arguments) = dictionary
        .get("ProgramArguments")
        .and_then(plist::Value::as_array)
    {
        programs.extend(
            arguments
                .iter()
                .filter_map(plist::Value::as_string)
                .map(str::to_owned),
        );
    }
    Some(LaunchdIdentity { label, programs })
}

/// Collects labels and paths from a launchd identity for name matching.
pub(super) fn identity_labels(identity: &LaunchdIdentity) -> Vec<String> {
    let mut values = identity.programs.clone();
    if !identity.label.is_empty() {
        values.push(identity.label.clone());
    }
    values
}

/// Adds zap paths declared by the app's Homebrew cask, when any.
pub(super) fn collect_cask_zap(
    app: &InstalledApp,
    env: &MacEnv,
    items: &mut Vec<LeftoverItem>,
    seen: &mut BTreeSet<String>,
    notes: &mut Vec<String>,
) {
    let Some(token) = app.meta.cask_token.as_deref() else {
        return;
    };
    let mut command = Command::new("brew");
    command
        .args(["info", "--json=v2", "--cask", token])
        .env("HOMEBREW_NO_AUTO_UPDATE", "1")
        .env("HOMEBREW_NO_ENV_HINTS", "1")
        .env("HOMEBREW_NO_ANALYTICS", "1")
        .env("NONINTERACTIVE", "1");
    let Ok(output) = run(command, BREW_INFO_TIMEOUT) else {
        return;
    };
    if !output.status.success() {
        return;
    }
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(&output.stdout) else {
        return;
    };
    let Some(cask) = value
        .get("casks")
        .and_then(serde_json::Value::as_array)
        .and_then(|casks| casks.first())
    else {
        return;
    };
    let Some(artifacts) = cask.get("artifacts").and_then(serde_json::Value::as_array) else {
        return;
    };
    let zap_entries = zap_paths(artifacts);
    if zap_entries.is_empty() {
        notes.push(format!("Homebrew cask {token} has no zap entries"));
    }
    for entry in zap_entries {
        for path in expand_home_path(&entry, &env.home) {
            if !path.exists() {
                continue;
            }
            let requires_admin = env
                .system_library
                .as_ref()
                .is_some_and(|system| path.starts_with(system));
            let kind = classify_path(&path, env);
            push_item(
                items,
                seen,
                LeftoverItem::file(path, kind, false, requires_admin),
            );
        }
    }
}

/// Extracts `zap` trash paths from a cask artifact list.
fn zap_paths(artifacts: &[serde_json::Value]) -> Vec<String> {
    let mut paths = Vec::new();
    for artifact in artifacts {
        let Some(zap) = artifact.get("zap").and_then(serde_json::Value::as_array) else {
            continue;
        };
        for entry in zap {
            let Some(trash) = entry.get("trash").and_then(serde_json::Value::as_array) else {
                continue;
            };
            paths.extend(
                trash
                    .iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(str::to_owned),
            );
        }
    }
    paths
}

/// Expands `~` and a trailing `*` wildcard in a cask zap path.
pub(super) fn expand_home_path(entry: &str, home: &Path) -> Vec<PathBuf> {
    let expanded = if let Some(rest) = entry.strip_prefix("~/") {
        home.join(rest)
    } else if entry == "~" {
        home.to_path_buf()
    } else {
        PathBuf::from(entry)
    };
    let Some(name) = expanded.file_name().and_then(|name| name.to_str()) else {
        return vec![expanded];
    };
    if !name.contains('*') {
        return vec![expanded];
    }
    let Some(parent) = expanded.parent() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(parent) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| wildcard_match(name, &entry.file_name().to_string_lossy()))
        .map(|entry| entry.path())
        .collect()
}

/// Matches a pattern that may contain `*` wildcards.
pub(super) fn wildcard_match(pattern: &str, value: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == value;
    }
    let mut rest = value;
    for (index, part) in parts.iter().enumerate() {
        if part.is_empty() {
            continue;
        }
        if index == 0 {
            let Some(stripped) = rest.strip_prefix(part) else {
                return false;
            };
            rest = stripped;
        } else if index == parts.len() - 1 {
            return rest.ends_with(part);
        } else if let Some(position) = rest.find(part) {
            rest = &rest[position + part.len()..];
        } else {
            return false;
        }
    }
    true
}

/// Guesses the leftover category of a zap path.
pub(super) fn classify_path(path: &Path, env: &MacEnv) -> LeftoverKind {
    let text = path.to_string_lossy().to_lowercase();
    let home = env.home.to_string_lossy().to_lowercase();
    let relative = text.strip_prefix(&home).unwrap_or(&text);
    if relative.contains("/library/caches/") || relative.contains("/library/caches") {
        LeftoverKind::Cache
    } else if relative.contains("/library/preferences/") {
        LeftoverKind::Preferences
    } else if relative.contains("/library/application support/") {
        LeftoverKind::AppData
    } else if relative.contains("/library/containers/") {
        LeftoverKind::Container
    } else if relative.contains("/library/group containers/") {
        LeftoverKind::GroupContainer
    } else if relative.contains("/library/logs/") {
        LeftoverKind::Log
    } else if relative.contains("/library/launchagents/") {
        LeftoverKind::LaunchAgent
    } else if relative.contains("/library/launchdaemons/") {
        LeftoverKind::LaunchDaemon
    } else if relative.contains("/library/saved application state/") {
        LeftoverKind::SavedState
    } else {
        LeftoverKind::Other
    }
}
