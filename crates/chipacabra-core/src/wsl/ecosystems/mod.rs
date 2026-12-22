//! Global language package ecosystems inside WSL2 distributions.

mod cargo;
mod gem;
mod go;
mod npm;
mod nvm;
mod pip;
mod pipx;

use std::process::{Command, Output};
use std::time::Duration;

use crate::ecosystems::command::shell_quote;
use crate::ecosystems::{EcosystemCheck, InstalledPackage, OutdatedPackage, package_entry_id};
use crate::model::{
    AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, Scope,
};
use crate::providers::ProviderError;
use crate::version::AppVersion;

use super::exec::{run_wsl_user_bash_script, run_wsl_user_script};

/// Ecosystem managers checked inside every WSL2 distribution.
pub(crate) const MANAGERS: [&str; 7] = ["npm", "nvm", "cargo", "pip", "pipx", "gem", "go"];

/// Common shell setup for WSL ecosystem scripts.
///
/// Scripts always start in the user's home directory, ignore Windows interop
/// binaries and project-local node modules, and drop project environment
/// overrides so only globally installed packages are inspected or changed.
const PREAMBLE: &str = r#"cd "${HOME:-/}" || exit 1
export PATH="$HOME/.local/bin:$HOME/.cargo/bin:$HOME/go/bin:$HOME/.npm-global/bin:/usr/local/go/bin:$PATH"
export NVM_DIR="${NVM_DIR:-$HOME/.nvm}"
export GOWORK=off
unset VIRTUAL_ENV CONDA_PREFIX CONDA_DEFAULT_ENV PYTHONPATH PYTHONHOME
unset BUNDLE_GEMFILE BUNDLE_PATH BUNDLE_APP_CONFIG RUBYOPT
pick_bin() {
  for name in "$@"; do
    path=$(command -v "$name" 2>/dev/null) || continue
    case "$path" in /mnt/*) continue ;; esac
    case "$path" in "$NVM_DIR"/versions/node/*) continue ;; esac
    case "$path" in */node_modules/*) continue ;; esac
    printf '%s\n' "$path"
    return 0
  done
  return 1
}
pick_global_python() {
  for name in python3 python; do
    found=$(
      printf '%s\n' "$PATH" | tr ':' '\n' | while IFS= read -r dir; do
        [ -n "$dir" ] || continue
        case "$dir" in /*) ;; *) continue ;; esac
        case "$dir" in /mnt/*|*/node_modules/*) continue ;; esac
        candidate="$dir/$name"
        [ -x "$candidate" ] || continue
        if "$candidate" -c 'import sys; raise SystemExit(0 if sys.prefix == sys.base_prefix else 1)' >/dev/null 2>&1; then
          printf '%s\n' "$candidate"
          break
        fi
      done
    )
    if [ -n "$found" ]; then
      printf '%s\n' "$found"
      return 0
    fi
  done
  return 1
}
"#;

/// Partial WSL ecosystem check result.
#[derive(Debug, Default)]
pub(crate) struct WslEcosystemCheck {
    /// Outdated packages found.
    pub(crate) updates: Vec<AppUpdate>,
    /// Non-fatal errors from the check.
    pub(crate) errors: Vec<ProviderError>,
}

/// Builds a shell command that runs a script body with the shared preamble.
pub(crate) fn user_script_command(distro: &str, body: &str) -> Command {
    let script = format!("{PREAMBLE}{body}");
    super::exec::script_command(distro, None, &script)
}

/// Runs a POSIX shell script inside `distro` as the default user.
pub(crate) fn run_script(
    distro: &str,
    body: &str,
    timeout: Duration,
) -> Result<Option<Output>, ProviderError> {
    let script = format!("{PREAMBLE}{body}");
    let output = run_wsl_user_script(distro, &script, timeout)?;
    Ok(missing_tool(output))
}

/// Runs a bash script inside `distro` as the default user.
pub(crate) fn run_bash_script(
    distro: &str,
    body: &str,
    timeout: Duration,
) -> Result<Option<Output>, ProviderError> {
    let script = format!("{PREAMBLE}{body}");
    let output = run_wsl_user_bash_script(distro, &script, timeout)?;
    Ok(missing_tool(output))
}

/// Runs an observed user shell script inside `distro`.
pub(crate) fn run_script_observed(
    distro: &str,
    body: &str,
    timeout: Duration,
    observer: &mut super::progress::UpdateObserver<'_>,
) -> Result<Option<Output>, ProviderError> {
    let script = format!("{PREAMBLE}{body}");
    let output = super::exec::run_observed_script(distro, None, "sh", &script, timeout, observer)?;
    Ok(missing_tool(output))
}

/// Runs an observed user bash script inside `distro`.
pub(crate) fn run_bash_script_observed(
    distro: &str,
    body: &str,
    timeout: Duration,
    observer: &mut super::progress::UpdateObserver<'_>,
) -> Result<Option<Output>, ProviderError> {
    let script = format!("{PREAMBLE}{body}");
    let output =
        super::exec::run_observed_script(distro, None, "bash", &script, timeout, observer)?;
    Ok(missing_tool(output))
}

/// Maps a script's exit status 127 to a missing tool.
fn missing_tool(output: Output) -> Option<Output> {
    if output.status.code() == Some(127) {
        None
    } else {
        Some(output)
    }
}

/// Formats a command failure error with a short label.
pub(crate) fn failed(program: &str, output: &Output) -> ProviderError {
    super::exec::failed(program, output)
}

/// Adds distribution and manager context to a provider error.
pub(crate) fn context_error(distro: &str, manager: &str, error: ProviderError) -> ProviderError {
    ProviderError::Unavailable(format!("wsl {distro}/{manager}: {error}"))
}

/// Checks every ecosystem inside one WSL2 distribution, reporting each manager.
pub(crate) fn check_with_progress<F>(distro: &str, mut progress: F) -> WslEcosystemCheck
where
    F: FnMut(&str),
{
    let mut found = WslEcosystemCheck::default();
    for manager in MANAGERS {
        progress(manager);
        let checked: EcosystemCheck = match manager {
            "npm" => npm::check(distro),
            "nvm" => nvm::check(distro),
            "cargo" => cargo::check(distro),
            "pip" => pip::check(distro),
            "pipx" => pipx::check(distro),
            "gem" => gem::check(distro),
            "go" => go::check(distro),
            _ => EcosystemCheck::default(),
        };
        for item in checked.updates {
            found.updates.push(build_update(distro, manager, item));
        }
        for error in checked.errors {
            found.errors.push(context_error(distro, manager, error));
        }
    }
    found
}

/// Builds one WSL update row from an outdated ecosystem package.
fn build_update(distro: &str, manager: &str, item: OutdatedPackage) -> AppUpdate {
    let installed = item.installed.clone();
    let app = InstalledApp {
        entry_id: EntryId::new(item.entry_id),
        name: item.name,
        publisher: None,
        version: installed.as_deref().map(AppVersion::parse),
        reported_versions: ReportedVersions {
            installer: installed,
            executable: None,
        },
        source: InstallSource::WslPackage,
        install: InstallInfo {
            location: item.location,
            executable: item.executable,
            exe: None,
        },
        uninstall: None,
        meta: AppMeta {
            ecosystem: Some(manager.to_owned()),
            ecosystem_package: Some(item.package.clone()),
            ecosystem_target: item.target,
            ..AppMeta::default()
        },
    };
    AppUpdate {
        app,
        package: item.package,
        available: item.available,
        provider: "wsl".to_owned(),
        source: Some(manager.to_owned()),
        current_released: None,
        available_released: None,
        release_notes: None,
        release_url: None,
        scope: Scope::Wsl {
            distro: distro.to_owned(),
        },
    }
}

/// Installed ecosystem packages inside one distribution, for GitHub rules.
pub(crate) fn installed_apps(distro: &str) -> Vec<InstalledApp> {
    let mut apps = Vec::new();
    for manager in MANAGERS {
        let items: Vec<InstalledPackage> = match manager {
            "npm" => npm::installed(distro),
            "nvm" => nvm::installed(distro),
            "cargo" => cargo::installed(distro),
            "pip" => pip::installed(distro),
            "pipx" => pipx::installed(distro),
            "gem" => gem::installed(distro),
            "go" => go::installed(distro),
            _ => Vec::new(),
        };
        for item in items {
            apps.push(installed_app(manager, item));
        }
    }
    apps
}

/// Builds an inventory row for one installed WSL ecosystem package.
fn installed_app(manager: &str, item: InstalledPackage) -> InstalledApp {
    InstalledApp {
        entry_id: EntryId::new(item.entry_id),
        name: item.name,
        publisher: None,
        version: item.version.as_deref().map(AppVersion::parse),
        reported_versions: ReportedVersions {
            installer: item.version,
            executable: None,
        },
        source: InstallSource::WslPackage,
        install: InstallInfo {
            location: item.location,
            executable: item.executable,
            exe: None,
        },
        uninstall: None,
        meta: AppMeta {
            ecosystem: Some(manager.to_owned()),
            ecosystem_package: Some(item.package),
            ecosystem_target: item.target,
            ..AppMeta::default()
        },
    }
}

/// Updates one package inside a WSL distribution, reporting progress.
pub(crate) fn update_with_progress(
    distro: &str,
    manager: &str,
    update: &AppUpdate,
    progress: crate::progress::ProgressSink<'_>,
) -> Result<(), ProviderError> {
    match manager {
        "npm" => npm::update_with_progress(distro, update, progress),
        "nvm" => nvm::update_with_progress(distro, update, progress),
        "cargo" => cargo::update_with_progress(distro, update, progress),
        "pip" => pip::update_with_progress(distro, update, progress),
        "pipx" => pipx::update_with_progress(distro, update, progress),
        "gem" => gem::update_with_progress(distro, update, progress),
        "go" => go::update_with_progress(distro, update, progress),
        other => Err(ProviderError::Unavailable(format!(
            "wsl {distro}: unknown ecosystem {other:?}"
        ))),
    }
}

/// Uninstalls one package inside a WSL distribution.
pub(crate) fn uninstall(
    distro: &str,
    manager: &str,
    update: &AppUpdate,
) -> Result<(), ProviderError> {
    match manager {
        "npm" => npm::uninstall(distro, update),
        "nvm" => nvm::uninstall(distro, update),
        "cargo" => cargo::uninstall(distro, update),
        "pip" => pip::uninstall(distro, update),
        "pipx" => pipx::uninstall(distro, update),
        "gem" => gem::uninstall(distro, update),
        "go" => go::uninstall(distro, update),
        other => Err(ProviderError::Unavailable(format!(
            "wsl {distro}: unknown ecosystem {other:?}"
        ))),
    }
}

/// Full uninstall command preview for one ecosystem package in WSL.
pub(crate) fn uninstall_preview(distro: &str, manager: &str, update: &AppUpdate) -> Option<String> {
    let inner = match manager {
        "npm" => npm::preview(update),
        "nvm" => nvm::preview(update),
        "cargo" => cargo::preview(update),
        "pip" => pip::preview(update),
        "pipx" => pipx::preview(update),
        "gem" => gem::preview(update),
        "go" => go::preview(update),
        _ => None,
    }?;
    Some(format!(
        "wsl.exe -d {distro} -- sh -c {}",
        shell_quote(&inner)
    ))
}

/// Builds a simple "pick tool or exit 127, then exec args" shell body.
pub(crate) fn tool_exec_script(tools: &str, args: &[String]) -> String {
    let quoted: Vec<String> = args.iter().map(|arg| shell_quote(arg)).collect();
    format!(
        "p=$(pick_bin {tools}) || exit 127\nexec \"$p\" {}\n",
        quoted.join(" ")
    )
}

/// Entry id helper shared by WSL submodules.
pub(crate) fn entry_id(manager: &str, target: Option<&str>, package: &str) -> String {
    package_entry_id(manager, target, package)
}

#[cfg(test)]
mod tests {
    use super::{MANAGERS, PREAMBLE, tool_exec_script};

    #[test]
    fn quotes_tool_arguments() {
        let script = tool_exec_script("npm", &["install".to_owned(), "a'b".to_owned()]);
        assert!(script.contains("p=$(pick_bin npm) || exit 127"));
        assert!(script.contains("'a'\\''b'"));
    }

    #[test]
    fn preamble_runs_from_home_and_drops_project_overrides() {
        assert!(PREAMBLE.contains("cd \"${HOME:-/}\""));
        assert!(PREAMBLE.contains("unset VIRTUAL_ENV"));
        assert!(PREAMBLE.contains("export GOWORK=off"));
        assert!(PREAMBLE.contains("pick_global_python"));
        assert!(!MANAGERS.contains(&"git"));
    }
}
