//! Filesystem and registry cleanup after an uninstall or orphan cleanup.

use std::path::{Path, PathBuf};

use super::elevate::registry_key_for;
use super::plan;
use super::{Environment, SHORTCUT_DEPTH, System, TOOL_TIMEOUT, UninstallOutcome};
use crate::model::{InstallSource, InstalledApp};

/// Removes the uninstall registry key, install location, temp files and shortcuts.
pub(super) fn remove_leftovers(
    app: &InstalledApp,
    env: &Environment,
    location: Option<&Path>,
    system: &mut dyn System,
    outcome: &mut UninstallOutcome,
    session: &mut Option<crate::quarantine::Session>,
) {
    if let Some(key) = registry_key_for(app) {
        remove_registry_key(system, &key, outcome, session);
    }

    // AppX packages live under WindowsApps and are removed by Remove-AppxPackage,
    // so their package root is never treated as a leftover install directory.
    let appx = app.source == InstallSource::AppxPackage;
    if !appx
        && let Some(location) = location
        && location.exists()
    {
        if plan::is_safe_install_location(location, &env.install_roots) {
            remove_one(location, outcome, session);
        } else {
            outcome.kept_paths.push(location.to_path_buf());
        }
    }

    let candidates = plan::name_candidates(&app.name);
    cleanup_temp(env, &candidates, outcome, session);
    cleanup_shortcuts(env, &candidates, outcome, session);
}

/// Deletes a leftover uninstall registry key when it still exists.
fn remove_registry_key(
    system: &mut dyn System,
    key: &str,
    outcome: &mut UninstallOutcome,
    session: &mut Option<crate::quarantine::Session>,
) {
    let exists = system
        .run("reg", &["query", key], TOOL_TIMEOUT)
        .is_ok_and(|result| result.success);
    if !exists {
        return;
    }
    let Some(session) = session.as_mut() else {
        outcome.kept_paths.push(PathBuf::from(key));
        outcome.warnings.push(format!(
            "quarantine is unavailable; registry key {key} was kept"
        ));
        return;
    };
    let (export_path, stored) = session.registry_export_path();
    let export_text = export_path.to_string_lossy().into_owned();
    let exported = system
        .run("reg", &["export", key, &export_text, "/y"], TOOL_TIMEOUT)
        .is_ok_and(|result| result.success);
    if !exported {
        let _ = std::fs::remove_file(&export_path);
        outcome.kept_paths.push(PathBuf::from(key));
        outcome
            .warnings
            .push(format!("cannot back up registry key {key}; key was kept"));
        return;
    }
    session.record_registry(key, stored);
    match system.run("reg", &["delete", key, "/f"], TOOL_TIMEOUT) {
        Ok(result) if result.success => outcome.removed_registry_keys.push(key.to_owned()),
        Ok(result) => outcome.warnings.push(format!(
            "cannot delete registry key {key}: {}",
            result.stderr
        )),
        Err(error) => outcome
            .warnings
            .push(format!("cannot delete registry key {key}: {error}")),
    }
}

/// Deletes one file or directory, recording success or a warning.
fn remove_one(
    path: &Path,
    outcome: &mut UninstallOutcome,
    session: &mut Option<crate::quarantine::Session>,
) {
    let Some(session) = session.as_mut() else {
        outcome.kept_paths.push(path.to_path_buf());
        outcome.warnings.push(format!(
            "quarantine is unavailable; kept {}",
            path.display()
        ));
        return;
    };
    match session.quarantine_path(path) {
        Ok(()) => outcome.removed_paths.push(path.to_path_buf()),
        Err(error) => {
            outcome.kept_paths.push(path.to_path_buf());
            outcome.warnings.push(format!(
                "cannot quarantine {}: {error}; item kept",
                path.display()
            ));
        }
    }
}

/// Removes top-level temp entries whose names match the application.
pub(super) fn cleanup_temp(
    env: &Environment,
    candidates: &[String],
    outcome: &mut UninstallOutcome,
    session: &mut Option<crate::quarantine::Session>,
) {
    let Ok(entries) = std::fs::read_dir(&env.temp_dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    for path in paths {
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if plan::temp_entry_matches(name, candidates) {
            remove_one(&path, outcome, session);
        }
    }
}

/// Removes matching `.lnk` shortcuts below each shortcut directory.
pub(super) fn cleanup_shortcuts(
    env: &Environment,
    candidates: &[String],
    outcome: &mut UninstallOutcome,
    session: &mut Option<crate::quarantine::Session>,
) {
    let mut matches = Vec::new();
    for dir in &env.shortcut_dirs {
        collect_shortcuts(dir, candidates, SHORTCUT_DEPTH, &mut matches);
    }
    matches.sort();
    matches.dedup();
    for path in matches {
        remove_one(&path, outcome, session);
    }
}

/// Collects matching `.lnk` files, descending a bounded number of levels.
fn collect_shortcuts(dir: &Path, candidates: &[String], depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if file_type.is_file() {
            let is_lnk = path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("lnk"));
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default();
            if is_lnk && plan::shortcut_matches(name, candidates) {
                out.push(path);
            }
        } else if file_type.is_dir() && depth > 0 {
            collect_shortcuts(&path, candidates, depth - 1, out);
        }
    }
}
