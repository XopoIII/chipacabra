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
    for program in ["pip3", "pip"] {
        if let Some(path) = find_program(program) {
            candidates.push((path, Vec::new()));
        }
    }
    for program in ["python3", "python"] {
        if let Some(path) = find_program(program) {
            let prefix = vec!["-m".to_owned(), "pip".to_owned()];
            if !candidates.iter().any(|(existing, _)| existing == &path) {
                candidates.push((path, prefix));
            }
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
    let candidates: Vec<(std::path::PathBuf, Vec<String>)> = ["python3", "python"]
        .iter()
        .filter_map(|program| find_program(program).map(|path| (path, prefix.clone())))
        .collect();
    run_pip_candidates(candidates, args, timeout)
}

/// Runs the first available pip candidate with the given arguments.
fn run_pip_candidates(
    candidates: Vec<(std::path::PathBuf, Vec<String>)>,
    args: &[&str],
    timeout: std::time::Duration,
) -> Result<Option<Output>, ProviderError> {
    for (program, prefix) in candidates {
        let mut all: Vec<String> = prefix;
        all.extend(args.iter().map(|arg| (*arg).to_owned()));
        let borrowed: Vec<&str> = all.iter().map(String::as_str).collect();
        if let Some(output) = run_tool(&program, &borrowed, timeout)? {
            return Ok(Some(output));
        }
    }
    Ok(None)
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
        Ok(())
    } else {
        Err(failed("pip install", &output))
    }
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
mod tests {
    use super::{
        needs_interpreter_text, parse_installed, parse_outdated, unsupported_break_switch_text,
        with_break_system_packages,
    };

    #[test]
    fn handles_pep668_break_system_packages_flag() {
        assert_eq!(
            with_break_system_packages(&["uninstall", "-y", "example"]),
            ["uninstall", "--break-system-packages", "-y", "example"]
        );
        assert_eq!(with_break_system_packages(&[]), Vec::<String>::new());
        assert!(unsupported_break_switch_text(
            "ERROR: no such option: --break-system-packages"
        ));
        assert!(unsupported_break_switch_text(
            "error: unknown option: --break-system-packages"
        ));
        assert!(!unsupported_break_switch_text(
            "externally-managed-environment"
        ));
        assert!(needs_interpreter_text(
            "ERROR: To modify pip, please run the following command:\nC:\\Python\\python.exe -m pip install --upgrade pip"
        ));
        assert!(needs_interpreter_text(
            "Please run the following command: python -m pip install pip"
        ));
        assert!(!needs_interpreter_text("Successfully installed pip"));
    }

    #[test]
    fn parses_pip_json_outputs() {
        let installed =
            r#"[{"name":"Requests","version":"2.31.0"},{"name":"bad name","version":"1"}]"#;
        assert_eq!(
            parse_installed(installed),
            vec![("Requests".to_owned(), "2.31.0".to_owned())]
        );
        let outdated = r#"[{"name":"requests","version":"2.31.0","latest_version":"2.32.3"},{"name":"same","version":"1.0","latest_version":"1.0"}]"#;
        let items = parse_outdated(outdated).expect("valid json");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "requests");
        assert_eq!(items[0].available, "2.32.3");
    }
}
