//! Python packages managed through pip.

use std::process::Output;

use crate::model::AppUpdate;
use crate::providers::ProviderError;
use crate::version::AppVersion;

use super::command::{
    CHECK_TIMEOUT, QUERY_TIMEOUT, UPDATE_TIMEOUT, failed, find_program, run_tool, stdout,
};
use super::{EcosystemCheck, InstalledPackage, OutdatedPackage, package_entry_id};

/// One outdated pip distribution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PipOutdated {
    /// Distribution name as reported by pip.
    pub(crate) name: String,
    /// Installed version.
    pub(crate) installed: String,
    /// Latest version on the package index.
    pub(crate) available: String,
}

/// Runs pip arguments using the first available interpreter or pip script.
pub(crate) fn run_pip(
    args: &[&str],
    timeout: std::time::Duration,
) -> Result<Option<Output>, ProviderError> {
    let mut candidates: Vec<(std::path::PathBuf, Vec<String>)> = Vec::new();
    for program in ["python", "python3"] {
        if let Some(path) = find_program(program) {
            let prefix = vec!["-m".to_owned(), "pip".to_owned()];
            candidates.push((path, prefix));
        }
    }
    for program in ["pip3", "pip"] {
        if let Some(path) = find_program(program)
            && !candidates.iter().any(|(existing, _)| existing == &path)
        {
            candidates.push((path, Vec::new()));
        }
    }
    run_pip_candidates(candidates, args, timeout)
}

/// Runs pip through a Python interpreter as `python -m pip`.
///
/// Newer pip releases refuse to modify themselves when invoked through the
/// `pip` launcher and ask the caller to run `python -m pip` instead.
fn run_pip_via_interpreter(
    args: &[&str],
    timeout: std::time::Duration,
) -> Result<Option<Output>, ProviderError> {
    let prefix = vec!["-m".to_owned(), "pip".to_owned()];
    let candidates: Vec<(std::path::PathBuf, Vec<String>)> = ["python", "python3"]
        .iter()
        .filter_map(|program| find_program(program).map(|path| (path, prefix.clone())))
        .collect();
    run_pip_candidates(candidates, args, timeout)
}

/// Runs the first pip candidate that succeeds, keeping the last failure.
fn run_pip_candidates(
    candidates: Vec<(std::path::PathBuf, Vec<String>)>,
    args: &[&str],
    timeout: std::time::Duration,
) -> Result<Option<Output>, ProviderError> {
    let mut last_failure = None;
    for (program, prefix) in candidates {
        let mut all: Vec<String> = prefix;
        all.extend(args.iter().map(|arg| (*arg).to_owned()));
        let borrowed: Vec<&str> = all.iter().map(String::as_str).collect();
        if let Some(output) = run_tool(&program, &borrowed, timeout)? {
            if output.status.success() {
                return Ok(Some(output));
            }
            last_failure = Some(output);
        }
    }
    Ok(last_failure)
}

/// Whether pip asks to be rerun as `python -m pip` to modify itself.
pub(crate) fn needs_interpreter_text(text: &str) -> bool {
    let lowered = text.to_ascii_lowercase();
    lowered.contains("to modify pip")
        || (lowered.contains("please run the following command") && lowered.contains("-m pip"))
}

/// Whether pip output asks to be rerun through a Python interpreter.
fn needs_interpreter(output: &Output) -> bool {
    let text = format!(
        "{}\n{}",
        crate::text::decode_console(&output.stdout),
        crate::text::decode_console(&output.stderr)
    );
    needs_interpreter_text(&text)
}

/// Inserts `--break-system-packages` after the pip subcommand.
///
/// Debian and Ubuntu mark their system Python as externally managed (PEP 668)
/// and pip refuses install/uninstall without this switch. Older pip versions
/// do not know the flag, so callers retry without it when it is rejected.
pub(crate) fn with_break_system_packages(args: &[&str]) -> Vec<String> {
    let mut result = Vec::with_capacity(args.len() + 1);
    if let Some((command, rest)) = args.split_first() {
        result.push((*command).to_owned());
        result.push("--break-system-packages".to_owned());
        result.extend(rest.iter().map(|arg| (*arg).to_owned()));
    }
    result
}

/// Whether pip output says it does not understand `--break-system-packages`.
pub(crate) fn unsupported_break_switch_text(text: &str) -> bool {
    let lowered = text.to_ascii_lowercase();
    lowered.contains("no such option: --break-system-packages")
        || lowered.contains("unknown option: --break-system-packages")
}

/// Whether an output reports an unsupported `--break-system-packages` flag.
pub(crate) fn unsupported_break_switch(output: &Output) -> bool {
    let text = format!(
        "{}\n{}",
        crate::text::decode_console(&output.stdout),
        crate::text::decode_console(&output.stderr)
    );
    unsupported_break_switch_text(&text)
}

/// Runs a mutating pip command, falling back for pip launchers and old pip.
fn run_pip_mutating(
    args: &[&str],
    timeout: std::time::Duration,
) -> Result<Option<Output>, ProviderError> {
    let flagged = with_break_system_packages(args);
    let refs: Vec<&str> = flagged.iter().map(String::as_str).collect();
    let output = run_pip_with_interpreter_fallback(&refs, timeout)?;
    if output
        .as_ref()
        .is_some_and(|out| !out.status.success() && unsupported_break_switch(out))
    {
        return run_pip_with_interpreter_fallback(args, timeout);
    }
    Ok(output)
}

/// Runs pip and retries through `python -m pip` when pip refuses self-edits.
fn run_pip_with_interpreter_fallback(
    args: &[&str],
    timeout: std::time::Duration,
) -> Result<Option<Output>, ProviderError> {
    let output = run_pip(args, timeout)?;
    if output
        .as_ref()
        .is_some_and(|out| !out.status.success() && needs_interpreter(out))
        && let Some(retry) = run_pip_via_interpreter(args, timeout)?
    {
        return Ok(Some(retry));
    }
    Ok(output)
}

/// Whether a Python distribution name is safe to pass to pip.
pub(crate) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 200
        && !name.starts_with('-')
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-')
        })
}

/// Parses `pip list --format=json`.
pub(crate) fn parse_installed(text: &str) -> Vec<(String, String)> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let Some(items) = value.as_array() else {
        return Vec::new();
    };
    let mut packages = Vec::new();
    for item in items {
        let Some(name) = item.get("name").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let Some(version) = item.get("version").and_then(serde_json::Value::as_str) else {
            continue;
        };
        if valid_name(name) && !version.trim().is_empty() {
            packages.push((name.to_owned(), version.trim().to_owned()));
        }
    }
    packages.sort_by_key(|left| left.0.to_lowercase());
    packages
}

/// Parses `pip list --outdated --format=json`.
pub(crate) fn parse_outdated(text: &str) -> Result<Vec<PipOutdated>, serde_json::Error> {
    let value: serde_json::Value = serde_json::from_str(text)?;
    let Some(items) = value.as_array() else {
        return Ok(Vec::new());
    };
    let mut packages = Vec::new();
    for item in items {
        let Some(name) = item.get("name").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let Some(installed) = item.get("version").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let Some(available) = item
            .get("latest_version")
            .and_then(serde_json::Value::as_str)
        else {
            continue;
        };
        if !valid_name(name)
            || installed.trim().is_empty()
            || available.trim().is_empty()
            || AppVersion::parse(installed) >= AppVersion::parse(available)
        {
            continue;
        }
        packages.push(PipOutdated {
            name: name.to_owned(),
            installed: installed.trim().to_owned(),
            available: available.trim().to_owned(),
        });
    }
    packages.sort_by_key(|left| left.name.to_lowercase());
    Ok(packages)
}

/// Installed pip distributions on the host.
pub(crate) fn installed() -> Vec<InstalledPackage> {
    let Ok(Some(output)) = run_pip(
        &["list", "--format=json", "--disable-pip-version-check"],
        QUERY_TIMEOUT,
    ) else {
        return Vec::new();
    };
    parse_installed(&stdout(&output))
        .into_iter()
        .map(|(name, version)| InstalledPackage {
            entry_id: package_entry_id("pip", None, &name),
            name: name.clone(),
            package: name,
            version: Some(version),
            target: None,
            location: None,
            executable: None,
        })
        .collect()
}

/// Checks outdated pip distributions on the host.
pub(crate) fn check() -> EcosystemCheck {
    let output = match run_pip(
        &[
            "list",
            "--outdated",
            "--format=json",
            "--disable-pip-version-check",
        ],
        CHECK_TIMEOUT,
    ) {
        Ok(Some(output)) => output,
        Ok(None) => return EcosystemCheck::default(),
        Err(error) => {
            return EcosystemCheck {
                updates: Vec::new(),
                errors: vec![error],
            };
        }
    };
    let text = stdout(&output);
    if !output.status.success() && text.trim().is_empty() {
        return EcosystemCheck {
            updates: Vec::new(),
            errors: vec![failed("pip list --outdated", &output)],
        };
    }
    match parse_outdated(&text) {
        Ok(items) => EcosystemCheck {
            updates: items
                .into_iter()
                .map(|item| OutdatedPackage {
                    entry_id: package_entry_id("pip", None, &item.name),
                    name: item.name.clone(),
                    package: item.name,
                    installed: Some(item.installed),
                    available: item.available,
                    target: None,
                    location: None,
                    executable: None,
                })
                .collect(),
            errors: Vec::new(),
        },
        Err(error) => EcosystemCheck {
            updates: Vec::new(),
            errors: vec![ProviderError::Unavailable(format!(
                "pip list --outdated: cannot parse JSON: {error}"
            ))],
        },
    }
}

/// Whether a failed pip self-update needs the `--ignore-installed` fallback.
///
/// Homebrew and some Linux packages ship `pip` without a `RECORD` file, so
/// pip cannot uninstall itself before installing the new wheel.
pub(crate) fn needs_ignore_installed_fallback(name: &str, output: &Output) -> bool {
    let text = format!(
        "{}\n{}",
        crate::text::decode_console(&output.stdout),
        crate::text::decode_console(&output.stderr)
    );
    needs_ignore_installed_text(name, &text)
}

/// Text-only form of [`needs_ignore_installed_fallback`] for tests.
pub(crate) fn needs_ignore_installed_text(name: &str, text: &str) -> bool {
    if name.eq_ignore_ascii_case("pip") {
        return text.contains("uninstall-no-record-file") || text.contains("installed by brew");
    }
    false
}

/// Whether a failed package update is blocked by an OS-managed dependency.
///
/// Debian and Ubuntu install Python distributions without `RECORD` files in
/// `/usr/lib`, so pip refuses to uninstall them when upgrading another package
/// pulls a newer dependency. Retrying with `--ignore-installed` installs the
/// dependency into `/usr/local` instead of removing the distribution copy.
#[cfg(windows)]
pub(crate) fn needs_debian_ignore_installed(output: &Output) -> bool {
    let text = format!(
        "{}\n{}",
        crate::text::decode_console(&output.stdout),
        crate::text::decode_console(&output.stderr)
    );
    needs_debian_ignore_installed_text(&text)
}

/// Text-only form of [`needs_debian_ignore_installed`] for tests.
#[cfg(windows)]
pub(crate) fn needs_debian_ignore_installed_text(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    (lower.contains("record file not found") || lower.contains("uninstall-no-record-file"))
        && lower.contains("installed by debian")
}

/// Removes older `pip-*.dist-info` metadata left by the `--ignore-installed` fallback.
fn remove_stale_dist_info(name: &str, keep_version: &str) {
    let Ok(Some(output)) = run_pip(
        &["show", "--disable-pip-version-check", name],
        QUERY_TIMEOUT,
    ) else {
        return;
    };
    let text = stdout(&output);
    let location = text
        .lines()
        .find_map(|line| line.strip_prefix("Location:"))
        .map(str::trim);
    let Some(location) = location else {
        return;
    };
    let prefix = format!("{}-", name.to_ascii_lowercase());
    let Ok(entries) = std::fs::read_dir(location) else {
        return;
    };
    for entry in entries.flatten() {
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let lower = file_name.to_ascii_lowercase();
        let Some(version) = lower
            .strip_prefix(&prefix)
            .and_then(|rest| rest.strip_suffix(".dist-info"))
        else {
            continue;
        };
        if version != keep_version.to_ascii_lowercase() {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Parses `pip show <name>` output into a version string.
fn parse_show_version(text: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.strip_prefix("Version:"))
        .map(str::trim)
        .filter(|version| !version.is_empty())
        .map(str::to_owned)
}

/// Checks that pip now reports at least the offered version.
fn verify_pip_version(name: &str, available: &str) -> Result<(), ProviderError> {
    let Some(output) = run_pip(
        &["show", "--disable-pip-version-check", name],
        QUERY_TIMEOUT,
    )?
    else {
        return Err(ProviderError::Unavailable(
            "pip is not available".to_owned(),
        ));
    };
    let updated = parse_show_version(&stdout(&output))
        .is_some_and(|version| AppVersion::parse(&version) >= AppVersion::parse(available));
    if updated {
        Ok(())
    } else {
        Err(ProviderError::Unavailable(format!(
            "pip {name} is still not version {available}"
        )))
    }
}

/// Upgrades one pip distribution.
pub(crate) fn update(update: &AppUpdate) -> Result<(), ProviderError> {
    let name = update.package.as_str();
    if !valid_name(name) {
        return Err(ProviderError::Unavailable(format!(
            "pip: invalid distribution name {name:?}"
        )));
    }
    let Some(output) = run_pip_mutating(
        &["install", "--upgrade", "--disable-pip-version-check", name],
        UPDATE_TIMEOUT,
    )?
    else {
        return Err(ProviderError::Unavailable(
            "pip is not available".to_owned(),
        ));
    };
    if output.status.success() {
        return Ok(());
    }
    if needs_ignore_installed_fallback(name, &output) {
        let Some(retry) = run_pip_mutating(
            &[
                "install",
                "--upgrade",
                "--ignore-installed",
                "--disable-pip-version-check",
                name,
            ],
            UPDATE_TIMEOUT,
        )?
        else {
            return Err(ProviderError::Unavailable(
                "pip is not available".to_owned(),
            ));
        };
        if retry.status.success() {
            remove_stale_dist_info(name, &update.available);
            return verify_pip_version(name, &update.available);
        }
        return Err(failed("pip install --ignore-installed", &retry));
    }
    Err(failed("pip install", &output))
}

/// Uninstalls one pip distribution.
pub(crate) fn uninstall(update: &AppUpdate) -> Result<(), ProviderError> {
    let name = update.package.as_str();
    if !valid_name(name) {
        return Err(ProviderError::Unavailable(format!(
            "pip: invalid distribution name {name:?}"
        )));
    }
    let Some(output) = run_pip_mutating(&["uninstall", "-y", name], UPDATE_TIMEOUT)? else {
        return Err(ProviderError::Unavailable(
            "pip is not available".to_owned(),
        ));
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("pip uninstall", &output))
    }
}

/// Command preview for uninstalling one pip distribution.
pub(crate) fn uninstall_preview(update: &AppUpdate) -> Option<String> {
    Some(format!(
        "pip uninstall -y --break-system-packages {}",
        update.package
    ))
}

#[cfg(test)]
#[path = "pip_tests.rs"]
mod tests;
