//! Uninstalling applications on Linux hosts.
//!
//! Applications are mapped to the package that owns their desktop entry or
//! executable, then removed with that package manager. Flatpak and Snap
//! applications use their own commands. Desktop entries installed by the user
//! under `~/.local` are quarantined together with their executable.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Duration;

use crate::model::InstalledApp;
use crate::providers::ProviderError;
use crate::system::{self, PackageManager, Target};

use super::{UninstallError, UninstallOutcome};

/// Timeout for package ownership queries.
const QUERY_TIMEOUT: Duration = Duration::from_secs(30);

/// Concrete removal action for a Linux application.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Action {
    /// Remove a Flatpak application.
    Flatpak(String),
    /// Remove a Snap package.
    Snap(String),
    /// Remove a distribution package.
    Package(PackageManager, String),
    /// Quarantine user-local desktop entry files.
    UserFiles(Vec<PathBuf>),
}

/// Uninstall plan for one Linux application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// Human-readable removal method.
    pub method: String,
    /// Command shown in the preview, when a command runs.
    pub command: Option<String>,
    /// Whether administrator authorisation is required.
    pub admin_required: bool,
    /// Action to execute.
    action: Action,
}

/// Builds the removal plan for an installed Linux application.
pub fn plan(app: &InstalledApp) -> Option<Plan> {
    if let Some(id) = app.meta.flatpak_id.as_deref()
        && crate::providers::flatpak::valid_app_id(id)
    {
        return Some(Plan {
            method: "Flatpak application".to_owned(),
            command: Some(crate::providers::flatpak::uninstall_preview(id)),
            admin_required: false,
            action: Action::Flatpak(id.to_owned()),
        });
    }
    if let Some(name) = app.meta.snap_name.as_deref()
        && crate::providers::snap::valid_name(name)
    {
        return Some(Plan {
            method: "Snap package".to_owned(),
            command: Some(crate::providers::snap::uninstall_preview(name)),
            admin_required: true,
            action: Action::Snap(name.to_owned()),
        });
    }
    if let Some((manager, package)) = owner_package(app) {
        return Some(Plan {
            method: format!("Linux package ({})", manager.as_str()),
            command: Some(format!("sudo {}", manager.uninstall_display(&package))),
            admin_required: true,
            action: Action::Package(manager, package),
        });
    }
    let files = user_local_files(app);
    if !files.is_empty() {
        return Some(Plan {
            method: "Desktop entry cleanup".to_owned(),
            command: None,
            admin_required: false,
            action: Action::UserFiles(files),
        });
    }
    None
}

/// Executes a previously planned removal.
///
/// # Errors
/// Returns [`UninstallError`] when the package manager command fails.
pub fn execute(app: &InstalledApp, plan: &Plan) -> Result<UninstallOutcome, UninstallError> {
    let mut outcome = UninstallOutcome {
        command: plan.command.clone(),
        ..UninstallOutcome::default()
    };
    match &plan.action {
        Action::Flatpak(id) => {
            crate::providers::flatpak::uninstall(id).map_err(provider_error)?;
        }
        Action::Snap(name) => {
            crate::providers::snap::uninstall(name).map_err(provider_error)?;
        }
        Action::Package(manager, package) => {
            manager
                .uninstall(&Target::Host, package)
                .map_err(provider_error)?;
        }
        Action::UserFiles(paths) => {
            let mut session = crate::quarantine::Session::new(&app.name).ok();
            for path in paths {
                if let Some(session) = session.as_mut()
                    && session.quarantine_path(path).is_ok()
                {
                    outcome.removed_paths.push(path.clone());
                } else if std::fs::remove_file(path).is_ok() {
                    outcome.removed_paths.push(path.clone());
                }
            }
            if let Some(session) = session
                && let Err(error) = session.finish()
            {
                outcome.warnings.push(error.to_string());
            }
        }
    }
    Ok(outcome)
}

/// Maps a provider error to an uninstall error.
fn provider_error(error: ProviderError) -> UninstallError {
    match error {
        ProviderError::Timeout => UninstallError::Timeout,
        other => UninstallError::Unavailable(other.to_string()),
    }
}

/// Finds the distribution package owning the desktop entry or executable.
fn owner_package(app: &InstalledApp) -> Option<(PackageManager, String)> {
    let mut paths = Vec::new();
    if let Some(desktop) = &app.meta.desktop_file {
        paths.push(desktop.clone());
    }
    if let Some(executable) = &app.install.executable
        && executable.is_absolute()
    {
        paths.push(executable.clone());
    }
    let managers = system::detect(&Target::Host).ok()?;
    for manager in managers {
        for path in &paths {
            if let Some(package) = package_owner(manager, path) {
                return Some((manager, package));
            }
        }
    }
    None
}

/// Asks one package manager which package owns `path`.
fn package_owner(manager: PackageManager, path: &Path) -> Option<String> {
    let path_text = path.to_string_lossy();
    let (program, args): (&str, Vec<&str>) = match manager {
        PackageManager::Apt => ("dpkg-query", vec!["-S", &path_text]),
        PackageManager::Pacman => ("pacman", vec!["-Qo", &path_text]),
        PackageManager::Dnf | PackageManager::Zypper => {
            ("rpm", vec!["-qf", "--qf", "%{NAME}\n", &path_text])
        }
    };
    let output = run_query(program, &args)?;
    if !output.status.success() {
        return None;
    }
    let text = crate::text::decode_console(&output.stdout);
    let package = match manager {
        PackageManager::Apt => parse_dpkg_owner(&text),
        PackageManager::Pacman => parse_pacman_owner(&text),
        PackageManager::Dnf | PackageManager::Zypper => parse_rpm_owner(&text),
    }?;
    system::valid_package_name(&package).then_some(package)
}

/// Runs a read-only ownership query with `LC_ALL=C`.
fn run_query(program: &str, args: &[&str]) -> Option<Output> {
    let mut command = Command::new(program);
    command.args(args).env("LC_ALL", "C");
    crate::providers::process::run(command, QUERY_TIMEOUT).ok()
}

/// Parses `dpkg-query -S` output (`package: /path`).
fn parse_dpkg_owner(text: &str) -> Option<String> {
    let line = text.lines().next()?.trim();
    let (package, _) = line.split_once(": ").or_else(|| line.split_once(":  "))?;
    let package = package.trim();
    (!package.is_empty()).then(|| package.to_owned())
}

/// Parses `pacman -Qo` output (`/path is owned by package version`).
fn parse_pacman_owner(text: &str) -> Option<String> {
    let (_, rest) = text.split_once(" is owned by ")?;
    let package = rest.split_whitespace().next()?;
    (!package.is_empty()).then(|| package.to_owned())
}

/// Parses `rpm -qf --qf %{NAME}\n` output.
fn parse_rpm_owner(text: &str) -> Option<String> {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty())?;
    (!line.contains(' ')).then(|| line.to_owned())
}

/// Desktop-entry files the user owns under `~/.local`.
fn user_local_files(app: &InstalledApp) -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };
    let local_apps = home.join(".local/share/applications");
    let mut files = Vec::new();
    if let Some(desktop) = &app.meta.desktop_file
        && desktop.starts_with(&local_apps)
        && desktop.is_file()
    {
        files.push(desktop.clone());
    }
    let local_bin = home.join(".local/bin");
    if let Some(executable) = &app.install.executable
        && executable.starts_with(&local_bin)
        && executable.is_file()
    {
        files.push(executable.clone());
    }
    files
}

#[cfg(test)]
mod tests {
    use super::{parse_dpkg_owner, parse_pacman_owner, parse_rpm_owner};

    #[test]
    fn parses_ownership_query_outputs() {
        assert_eq!(
            parse_dpkg_owner("firefox: /usr/share/applications/firefox.desktop\n"),
            Some("firefox".to_owned())
        );
        assert_eq!(
            parse_dpkg_owner("libc6:amd64: /usr/lib/x86_64-linux-gnu/libc.so.6\n"),
            Some("libc6:amd64".to_owned())
        );
        assert_eq!(
            parse_pacman_owner("/usr/bin/bash is owned by bash 5.2.037-1\n"),
            Some("bash".to_owned())
        );
        assert_eq!(parse_rpm_owner("bash\n"), Some("bash".to_owned()));
        assert_eq!(
            parse_rpm_owner("file /x is not owned by any package\n"),
            None
        );
    }
}
