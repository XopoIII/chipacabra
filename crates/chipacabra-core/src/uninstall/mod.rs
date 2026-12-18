//! Full uninstall of an application: run its uninstaller, then clean leftovers.
//!
//! Cleanup is deliberately scoped: the original uninstall registry key, the
//! install directory (only while strictly inside a known install root), top-level
//! temp entries matching the application name, and matching shortcuts. Anything
//! outside those rules is reported in [`UninstallOutcome::kept_paths`] instead of
//! being deleted.

mod elevate;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod plan;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use thiserror::Error;

use self::elevate::{
    ElevatedJob, ElevatedOutcome, cleanup_location, is_msiexec, needs_elevation, registry_key_for,
    uninstall_elevated_in,
};
use crate::model::{InstallSource, InstalledApp};
use crate::providers::ProviderError;

/// Timeout for the uninstaller itself.
const UNINSTALL_TIMEOUT: Duration = Duration::from_mins(15);

/// Timeout for registry queries and deletes.
const TOOL_TIMEOUT: Duration = Duration::from_secs(30);

/// Directory levels searched below each shortcut directory.
const SHORTCUT_DEPTH: usize = 2;

/// Error returned by an uninstall attempt.
#[derive(Debug, Error)]
pub enum UninstallError {
    /// The application has neither an uninstall command nor a removable location.
    #[error("no uninstall method is known for {0}")]
    Unsupported(String),
    /// The stored command line is empty or malformed.
    #[error("invalid uninstall command: {0}")]
    InvalidCommand(String),
    /// The uninstaller did not finish in time and was killed.
    #[error("uninstall command timed out")]
    Timeout,
    /// The uninstaller exited with an error.
    #[error("uninstall command failed: {program} ({status}){detail}")]
    CommandFailed {
        /// Program that was run.
        program: String,
        /// Exit status text, for example `exit code 1605`.
        status: String,
        /// Optional explanation and captured error output, already prefixed
        /// with `: `.
        detail: String,
    },
    /// The backend needed to remove the application is not available.
    #[error("uninstall backend is unavailable: {0}")]
    Unavailable(String),
}

/// What an uninstall removed or intentionally left behind.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UninstallOutcome {
    /// Command line that was run, when there was one.
    pub command: Option<String>,
    /// Files and directories that were deleted.
    pub removed_paths: Vec<PathBuf>,
    /// Registry keys that were deleted.
    pub removed_registry_keys: Vec<String>,
    /// Paths left in place because they were outside safe install roots.
    pub kept_paths: Vec<PathBuf>,
    /// Best-effort cleanup failures; the uninstaller itself still succeeded.
    pub warnings: Vec<String>,
}

/// Result of running one external command.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CommandOutcome {
    /// Whether the command exited with success.
    success: bool,
    /// Numeric exit code, when the platform reported one.
    code: Option<i32>,
    /// Trimmed standard error, or standard output when stderr is empty.
    stderr: String,
}

/// Platform command runner, replaceable in tests.
trait System {
    /// Runs a command with a timeout and captures its outcome.
    fn run(
        &mut self,
        program: &str,
        args: &[&str],
        timeout: Duration,
    ) -> Result<CommandOutcome, UninstallError>;

    /// Runs an uninstaller and machine-wide cleanup elevated in one UAC prompt.
    fn run_elevated(
        &mut self,
        job: &ElevatedJob,
        timeout: Duration,
    ) -> Result<ElevatedOutcome, UninstallError>;
}

/// Real system runner backed by the shared process helper.
struct RealSystem;

impl System for RealSystem {
    fn run(
        &mut self,
        program: &str,
        args: &[&str],
        timeout: Duration,
    ) -> Result<CommandOutcome, UninstallError> {
        let output =
            crate::providers::process::run_command(program, args, timeout).map_err(|error| {
                match error {
                    ProviderError::Timeout => UninstallError::Timeout,
                    other => UninstallError::Unavailable(other.to_string()),
                }
            })?;
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        let stderr = if stderr.is_empty() {
            String::from_utf8_lossy(&output.stdout).trim().to_owned()
        } else {
            stderr
        };
        Ok(CommandOutcome {
            success: output.status.success(),
            code: output.status.code(),
            stderr,
        })
    }

    fn run_elevated(
        &mut self,
        job: &ElevatedJob,
        timeout: Duration,
    ) -> Result<ElevatedOutcome, UninstallError> {
        #[cfg(windows)]
        {
            elevate::run(job, timeout)
        }
        #[cfg(not(windows))]
        {
            let _ = (job, timeout);
            Err(UninstallError::Unavailable(
                "elevation is only available on Windows".to_owned(),
            ))
        }
    }
}

/// Machine paths the cleanup is allowed to touch.
#[derive(Debug, Clone)]
struct Environment {
    /// Directories applications may be installed into and removed from.
    install_roots: Vec<PathBuf>,
    /// Roots whose contents require administrator rights on Windows.
    admin_roots: Vec<PathBuf>,
    /// System temporary directory.
    temp_dir: PathBuf,
    /// Shortcut directories (Start menu, desktop).
    shortcut_dirs: Vec<PathBuf>,
    /// Whether Windows elevation is available on this machine.
    elevation: bool,
}

impl Environment {
    /// Paths of the current machine.
    fn current() -> Self {
        #[cfg_attr(
            not(any(windows, target_os = "macos")),
            expect(
                unused_mut,
                reason = "no install roots are populated on other platforms"
            )
        )]
        let mut install_roots = Vec::new();
        #[cfg_attr(
            not(windows),
            expect(unused_mut, reason = "admin roots are only populated on Windows")
        )]
        let mut admin_roots = Vec::new();
        #[cfg_attr(
            not(windows),
            expect(
                unused_mut,
                reason = "shortcut directories are only populated on Windows"
            )
        )]
        let mut shortcut_dirs = Vec::new();
        #[cfg(windows)]
        {
            for variable in ["ProgramFiles", "ProgramFiles(x86)"] {
                if let Some(path) = std::env::var_os(variable) {
                    let path = PathBuf::from(path);
                    install_roots.push(path.clone());
                    admin_roots.push(path);
                }
            }
            if let Some(local) = std::env::var_os("LOCALAPPDATA") {
                install_roots.push(PathBuf::from(local).join("Programs"));
            }
            if let Some(appdata) = std::env::var_os("APPDATA") {
                shortcut_dirs.push(
                    PathBuf::from(appdata)
                        .join("Microsoft")
                        .join("Windows")
                        .join("Start Menu")
                        .join("Programs"),
                );
            }
            if let Some(programdata) = std::env::var_os("PROGRAMDATA") {
                shortcut_dirs.push(
                    PathBuf::from(programdata)
                        .join("Microsoft")
                        .join("Windows")
                        .join("Start Menu")
                        .join("Programs"),
                );
            }
            if let Some(profile) = std::env::var_os("USERPROFILE") {
                shortcut_dirs.push(PathBuf::from(profile).join("Desktop"));
            }
            if let Some(public) = std::env::var_os("PUBLIC") {
                shortcut_dirs.push(PathBuf::from(public).join("Desktop"));
            }
        }
        #[cfg(target_os = "macos")]
        {
            install_roots.push(PathBuf::from("/Applications"));
            if let Some(home) = std::env::var_os("HOME") {
                install_roots.push(PathBuf::from(home).join("Applications"));
            }
        }
        Self {
            install_roots,
            admin_roots,
            temp_dir: std::env::temp_dir(),
            shortcut_dirs,
            elevation: cfg!(windows),
        }
    }
}

/// Uninstalls an application and cleans its leftovers.
///
/// # Errors
/// Returns [`UninstallError`] when the application cannot be uninstalled or its
/// uninstaller fails.
pub fn uninstall(app: &InstalledApp) -> Result<UninstallOutcome, UninstallError> {
    let mut session = crate::quarantine::Session::new(&app.name).ok();
    let result = uninstall_in_with(app, &Environment::current(), &mut RealSystem, &mut session);
    finish_session(session);
    result
}

/// Writes the quarantine manifest after a cleanup operation.
fn finish_session(session: Option<crate::quarantine::Session>) {
    if let Some(session) = session
        && let Err(error) = session.finish()
    {
        let _ = error;
    }
}

/// Runs the uninstall flow without a quarantine session (tests).
fn uninstall_in(
    app: &InstalledApp,
    env: &Environment,
    system: &mut dyn System,
) -> Result<UninstallOutcome, UninstallError> {
    uninstall_in_with(app, env, system, &mut None)
}

/// Runs the uninstall flow against a specific environment and command runner.
fn uninstall_in_with(
    app: &InstalledApp,
    env: &Environment,
    system: &mut dyn System,
    session: &mut Option<crate::quarantine::Session>,
) -> Result<UninstallOutcome, UninstallError> {
    let planned = plan::plan_command(app)?;
    let location = cleanup_location(app, planned.as_ref(), env);
    if planned.is_none() && location.is_none() {
        return Err(UninstallError::Unsupported(app.name.clone()));
    }
    if env.elevation && needs_elevation(app, planned.as_ref(), location.as_deref(), env) {
        return uninstall_elevated_in(app, env, planned.as_ref(), location, system);
    }

    let mut outcome = UninstallOutcome::default();
    if let Some(planned) = &planned {
        let args: Vec<&str> = planned.args.iter().map(String::as_str).collect();
        let result = system.run(&planned.program, &args, UNINSTALL_TIMEOUT)?;
        outcome.command = Some(planned.display());
        handle_command_result(planned, &result, &mut outcome)?;
    }

    remove_leftovers(app, env, location.as_deref(), system, &mut outcome, session);
    Ok(outcome)
}

/// Handles a non-elevated uninstaller result, including the broken-MSI
/// fallback when Windows Installer does not know the product.
fn handle_command_result(
    planned: &plan::CommandPlan,
    result: &CommandOutcome,
    outcome: &mut UninstallOutcome,
) -> Result<(), UninstallError> {
    if result.success {
        if result.code == Some(3010) {
            outcome
                .warnings
                .push("A restart is required to finish the uninstall".to_owned());
        }
        return Ok(());
    }
    if is_msiexec(&planned.program) && result.code == Some(1605) {
        outcome.warnings.push(
            "Windows Installer did not find the registered product; removed the files and uninstall entry directly"
                .to_owned(),
        );
        return Ok(());
    }
    Err(command_failed(
        &planned.program,
        result.code,
        &result.stderr,
    ))
}

/// Builds a detailed uninstaller failure error.
fn command_failed(program: &str, code: Option<i32>, stderr: &str) -> UninstallError {
    let status = code.map_or_else(|| "failed".to_owned(), |code| format!("exit code {code}"));
    let mut detail = String::new();
    if let Some(explanation) = code.and_then(elevate::explain_msi_code) {
        let _ = write!(detail, ": {explanation}");
    }
    if !stderr.trim().is_empty() {
        if detail.is_empty() {
            detail.push_str(": ");
        } else {
            detail.push_str("; ");
        }
        detail.push_str(stderr.trim());
    }
    UninstallError::CommandFailed {
        program: program.to_owned(),
        status,
        detail,
    }
}

/// Removes a leftover uninstall entry and its files without running an uninstaller.
///
/// # Errors
/// Currently this never fails; cleanup problems are recorded as warnings in the
/// returned outcome.
pub fn cleanup_orphan(app: &InstalledApp) -> Result<UninstallOutcome, UninstallError> {
    let mut session = crate::quarantine::Session::new(&app.name).ok();
    let result = cleanup_orphan_with(app, &Environment::current(), &mut RealSystem, &mut session);
    finish_session(session);
    result
}

/// Runs orphan cleanup against a specific environment and command runner.
fn cleanup_orphan_in(
    app: &InstalledApp,
    env: &Environment,
    system: &mut dyn System,
) -> Result<UninstallOutcome, UninstallError> {
    cleanup_orphan_with(app, env, system, &mut None)
}

/// Runs orphan cleanup with an optional quarantine session.
fn cleanup_orphan_with(
    app: &InstalledApp,
    env: &Environment,
    system: &mut dyn System,
    session: &mut Option<crate::quarantine::Session>,
) -> Result<UninstallOutcome, UninstallError> {
    let location = cleanup_location(app, None, env);
    if env.elevation && needs_elevation(app, None, location.as_deref(), env) {
        return uninstall_elevated_in(app, env, None, location, system);
    }
    let mut outcome = UninstallOutcome::default();
    remove_leftovers(app, env, location.as_deref(), system, &mut outcome, session);
    Ok(outcome)
}

/// Removes the uninstall registry key, install location, temp files and shortcuts.
fn remove_leftovers(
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
    if let Some(session) = session.as_mut() {
        let (export_path, stored) = session.registry_export_path();
        let export_text = export_path.to_string_lossy().into_owned();
        let exported = system
            .run("reg", &["export", key, &export_text, "/y"], TOOL_TIMEOUT)
            .is_ok_and(|result| result.success);
        if exported {
            session.record_registry(key, stored);
        } else {
            let _ = std::fs::remove_file(&export_path);
        }
    }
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
    if let Some(session) = session.as_mut()
        && session.quarantine_path(path).is_ok()
    {
        outcome.removed_paths.push(path.to_path_buf());
        return;
    }
    let result = if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
    match result {
        Ok(()) => outcome.removed_paths.push(path.to_path_buf()),
        Err(error) => outcome
            .warnings
            .push(format!("cannot remove {}: {error}", path.display())),
    }
}

/// Removes top-level temp entries whose names match the application.
fn cleanup_temp(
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
fn cleanup_shortcuts(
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

#[cfg(test)]
mod tests;
