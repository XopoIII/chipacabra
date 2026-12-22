//! Python packages installed with pip inside WSL2 distributions.

use std::process::Output;
use std::time::Duration;

use crate::ecosystems::command::shell_quote;
use crate::ecosystems::pip as host_pip;
use crate::ecosystems::{EcosystemCheck, InstalledPackage, OutdatedPackage};
use crate::model::AppUpdate;
use crate::providers::ProviderError;

use super::super::exec::{CHECK_TIMEOUT, UPDATE_TIMEOUT};
use super::{entry_id, failed, run_script};

/// Builds a shell body that runs pip through a global Python interpreter.
///
/// Virtual environments and project environments are skipped so packages
/// inside a project checkout are never listed or upgraded.
fn pip_body(args: &[&str]) -> String {
    let quoted: Vec<String> = args.iter().map(|arg| shell_quote(arg)).collect();
    let args = quoted.join(" ");
    format!(
        "p=$(pick_global_python) || exit 127\n\
         exec \"$p\" -m pip {args}\n"
    )
}

/// Runs pip inside `distro` and maps a missing interpreter to `None`.
fn run_pip(
    distro: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<Option<Output>, ProviderError> {
    run_script(distro, &pip_body(args), timeout)
}

/// Runs a mutating pip command with PEP 668 support and old-pip fallback.
fn run_pip_mutating(
    distro: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<Option<Output>, ProviderError> {
    let flagged = host_pip::with_break_system_packages(args);
    let refs: Vec<&str> = flagged.iter().map(String::as_str).collect();
    let output = run_pip(distro, &refs, timeout)?;
    if output
        .as_ref()
        .is_some_and(|out| !out.status.success() && host_pip::unsupported_break_switch(out))
    {
        return run_pip(distro, args, timeout);
    }
    Ok(output)
}

/// Checks outdated pip distributions inside `distro`.
///
/// Python packages installed by the distribution's package manager (apt) live
/// under `/usr/lib/` and cannot be upgraded by pip (`RECORD file not found`).
/// They are managed by apt and are left out of pip's update list.
pub(crate) fn check(distro: &str) -> EcosystemCheck {
    let output = match run_script(distro, OUTDATED_SCRIPT, CHECK_TIMEOUT) {
        Ok(Some(output)) => output,
        Ok(None) => return EcosystemCheck::default(),
        Err(error) => {
            return EcosystemCheck {
                updates: Vec::new(),
                errors: vec![error],
            };
        }
    };
    let text = crate::text::decode_console(&output.stdout).into_owned();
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
                    entry_id: entry_id("pip", None, &item.name),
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

/// Lists outdated packages with their installed distribution path.
const OUTDATED_SCRIPT: &str = r#"p=$(pick_global_python) || exit 127
exec "$p" -c '
import importlib.metadata as metadata
import json
import subprocess
import sys

result = subprocess.run(
    [
        sys.executable,
        "-m",
        "pip",
        "list",
        "--outdated",
        "--format=json",
        "--disable-pip-version-check",
    ],
    capture_output=True,
    text=True,
)
if result.returncode != 0:
    sys.stderr.write(result.stderr)
    raise SystemExit(result.returncode)
try:
    items = json.loads(result.stdout)
except ValueError as error:
    sys.stderr.write(str(error))
    raise SystemExit(1)
for item in items:
    try:
        path = getattr(metadata.distribution(item.get("name", "")), "_path", "")
    except metadata.PackageNotFoundError:
        path = ""
    item["location"] = str(path)
print(json.dumps(items))
'
"#;

/// Parses outdated pip entries and drops distributions installed by the OS.
fn parse_outdated(text: &str) -> Result<Vec<host_pip::PipOutdated>, serde_json::Error> {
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
        let location = item
            .get("location")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        if is_system_distribution(location)
            || !host_pip::valid_name(name)
            || installed.trim().is_empty()
            || available.trim().is_empty()
            || crate::version::AppVersion::parse(installed)
                >= crate::version::AppVersion::parse(available)
        {
            continue;
        }
        packages.push(host_pip::PipOutdated {
            name: name.to_owned(),
            installed: installed.trim().to_owned(),
            available: available.trim().to_owned(),
        });
    }
    packages.sort_by_key(|left| left.name.to_lowercase());
    Ok(packages)
}

/// Whether a distribution metadata path belongs to the OS package manager.
fn is_system_distribution(location: &str) -> bool {
    location == "/usr/lib" || location.starts_with("/usr/lib/")
}

/// Installed pip distributions inside `distro`, excluding OS-owned packages.
pub(crate) fn installed(distro: &str) -> Vec<InstalledPackage> {
    let Ok(Some(output)) = run_script(distro, INSTALLED_SCRIPT, CHECK_TIMEOUT) else {
        return Vec::new();
    };
    let text = crate::text::decode_console(&output.stdout);
    host_pip::parse_installed(&text)
        .into_iter()
        .map(|(name, version)| InstalledPackage {
            entry_id: entry_id("pip", None, &name),
            name: name.clone(),
            package: name,
            version: Some(version),
            target: None,
            location: None,
            executable: None,
        })
        .collect()
}

/// Lists installed packages with their metadata path so OS packages can be skipped.
const INSTALLED_SCRIPT: &str = r#"p=$(pick_global_python) || exit 127
exec "$p" -c '
import importlib.metadata as metadata
import json
import subprocess
import sys

result = subprocess.run(
    [
        sys.executable,
        "-m",
        "pip",
        "list",
        "--format=json",
        "--disable-pip-version-check",
    ],
    capture_output=True,
    text=True,
)
if result.returncode != 0:
    sys.stderr.write(result.stderr)
    raise SystemExit(result.returncode)
try:
    items = json.loads(result.stdout)
except ValueError as error:
    sys.stderr.write(str(error))
    raise SystemExit(1)
kept = []
for item in items:
    try:
        path = str(getattr(metadata.distribution(item.get("name", "")), "_path", ""))
    except metadata.PackageNotFoundError:
        path = ""
    if path == "/usr/lib" or path.startswith("/usr/lib/"):
        continue
    kept.append(item)
print(json.dumps(kept))
'
"#;

/// Upgrades one pip distribution inside `distro`, reporting progress.
pub(crate) fn update_with_progress(
    distro: &str,
    update: &AppUpdate,
    progress: crate::progress::ProgressSink<'_>,
) -> Result<(), ProviderError> {
    let name = update.package.as_str();
    if !host_pip::valid_name(name) {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/pip: invalid distribution name {name:?}"
        )));
    }
    let args = ["install", "--upgrade", "--disable-pip-version-check", name];
    let mut observer = super::super::progress::UpdateObserver::new(progress);
    let Some(output) = run_pip_mutating_observed(distro, &args, UPDATE_TIMEOUT, &mut observer)?
    else {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/pip: pip is not available"
        )));
    };
    if output.status.success() {
        return Ok(());
    }
    if host_pip::needs_debian_ignore_installed(&output) {
        let retry_args = [
            "install",
            "--upgrade",
            "--ignore-installed",
            "--disable-pip-version-check",
            name,
        ];
        let Some(retry) =
            run_pip_mutating_observed(distro, &retry_args, UPDATE_TIMEOUT, &mut observer)?
        else {
            return Err(ProviderError::Unavailable(format!(
                "wsl {distro}/pip: pip is not available"
            )));
        };
        if retry.status.success() {
            return Ok(());
        }
        return Err(failed("pip install --ignore-installed", &retry));
    }
    Err(failed("pip install", &output))
}

/// Runs a monitored mutating pip command with PEP 668 and old-pip fallback.
fn run_pip_mutating_observed(
    distro: &str,
    args: &[&str],
    timeout: Duration,
    observer: &mut super::super::progress::UpdateObserver<'_>,
) -> Result<Option<Output>, ProviderError> {
    let flagged = host_pip::with_break_system_packages(args);
    let refs: Vec<&str> = flagged.iter().map(String::as_str).collect();
    let output = run_pip_observed(distro, &refs, timeout, observer)?;
    if output
        .as_ref()
        .is_some_and(|out| !out.status.success() && host_pip::unsupported_break_switch(out))
    {
        return run_pip_observed(distro, args, timeout, observer);
    }
    Ok(output)
}

/// Runs a monitored pip command inside `distro`.
fn run_pip_observed(
    distro: &str,
    args: &[&str],
    timeout: Duration,
    observer: &mut super::super::progress::UpdateObserver<'_>,
) -> Result<Option<Output>, ProviderError> {
    let quoted: Vec<String> = args.iter().map(|arg| shell_quote(arg)).collect();
    let command = format!("\"$p\" -m pip {}", quoted.join(" "));
    let body = format!(
        "p=$(pick_global_python) || exit 127\n{}",
        super::super::progress::monitored_script(r#""$HOME/.cache/pip""#, &command)
    );
    super::run_script_observed(distro, &body, timeout, observer)
}

/// Uninstalls one pip distribution inside `distro`.
pub(crate) fn uninstall(distro: &str, update: &AppUpdate) -> Result<(), ProviderError> {
    let name = update.package.as_str();
    if !host_pip::valid_name(name) {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/pip: invalid distribution name {name:?}"
        )));
    }
    let Some(output) = run_pip_mutating(distro, &["uninstall", "-y", name], UPDATE_TIMEOUT)? else {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/pip: pip is not available"
        )));
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("pip uninstall", &output))
    }
}

/// Command preview for one pip uninstall.
pub(crate) fn preview(update: &AppUpdate) -> Option<String> {
    Some(format!(
        "pip uninstall -y --break-system-packages {}",
        update.package
    ))
}

#[cfg(test)]
mod tests {
    use super::{OUTDATED_SCRIPT, is_system_distribution, parse_outdated, pip_body};
    use crate::ecosystems::pip::needs_debian_ignore_installed_text;

    #[test]
    fn retries_debian_owned_dependency_conflicts() {
        assert!(needs_debian_ignore_installed_text(
            "ERROR: Cannot uninstall SciPy 1.11.4, RECORD file not found. Hint: The package was installed by debian."
        ));
        assert!(!needs_debian_ignore_installed_text(
            "ERROR: Cannot uninstall foo 1.0, RECORD file not found. Hint: The package was installed by brew."
        ));
        assert!(!needs_debian_ignore_installed_text(
            "Successfully installed scikit-learn"
        ));
    }

    #[test]
    fn selects_a_global_python_for_pip() {
        let body = pip_body(&["list", "--outdated"]);
        assert!(body.contains("pick_global_python"));
        assert!(body.contains("-m pip 'list' '--outdated'"));
        assert!(!body.contains("pick_bin pip3"));
    }

    #[test]
    fn drops_distributions_owned_by_the_os_package_manager() {
        let text = r#"[
            {"name":"beautifulsoup4","version":"4.12.3","latest_version":"4.15.0","location":"/usr/lib/python3/dist-packages/beautifulsoup4-4.12.3.dist-info"},
            {"name":"aiohttp","version":"3.13.5","latest_version":"3.14.5","location":"/usr/local/lib/python3.12/dist-packages/aiohttp-3.13.5.dist-info"},
            {"name":"localpkg","version":"1.0.0","latest_version":"1.1.0","location":"/home/me/.local/lib/python3.12/site-packages/localpkg-1.0.0.dist-info"}
        ]"#;
        let items = parse_outdated(text).expect("valid json");
        let names: Vec<&str> = items.iter().map(|item| item.name.as_str()).collect();
        assert_eq!(names, ["aiohttp", "localpkg"]);
        assert!(is_system_distribution("/usr/lib/python3/dist-packages/x"));
        assert!(!is_system_distribution(
            "/usr/local/lib/python3/dist-packages/x"
        ));
        assert!(OUTDATED_SCRIPT.contains("location"));
        assert!(super::INSTALLED_SCRIPT.contains("/usr/lib/"));
    }
}
