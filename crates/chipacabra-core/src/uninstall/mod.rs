//! Full uninstall of an application: run its uninstaller, then clean leftovers.
//!
//! Cleanup is deliberately scoped: the original uninstall registry key, the
//! install directory (only while strictly inside a known install root), top-level
//! temp entries matching the application name, and matching shortcuts. Anything
//! outside those rules is reported in [`UninstallOutcome::kept_paths`] instead of
//! being deleted.

mod cleanup;
mod elevate;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod plan;

use cleanup::{cleanup_shortcuts, cleanup_temp, remove_leftovers};

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Duration;

use thiserror::Error;

use self::elevate::{
    ElevatedJob, ElevatedOutcome, cleanup_location, is_msiexec, needs_elevation,
    uninstall_elevated_in,
};
use crate::model::InstalledApp;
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
        let stderr = crate::text::decode_console(&output.stderr)
            .trim()
            .to_owned();
        let stderr = if stderr.is_empty() {
            crate::text::decode_console(&output.stdout)
                .trim()
                .to_owned()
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
    #[cfg(target_os = "linux")]
    if let Some(plan) = linux::plan(app) {
        return linux::execute(app, &plan);
    }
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

/// Builds a temporary quarantine session for tests so cleanup exercises the
/// real undo path instead of deleting files directly.
#[cfg(test)]
fn test_session(env: &Environment) -> Option<crate::quarantine::Session> {
    crate::quarantine::Session::new_in(&env.temp_dir.join("quarantine"), "Test").ok()
}

/// Runs the uninstall flow with a temporary quarantine session (tests).
#[cfg(test)]
fn uninstall_in(
    app: &InstalledApp,
    env: &Environment,
    system: &mut dyn System,
) -> Result<UninstallOutcome, UninstallError> {
    let mut session = test_session(env);
    uninstall_in_with(app, env, system, &mut session)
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
#[cfg(test)]
fn cleanup_orphan_in(
    app: &InstalledApp,
    env: &Environment,
    system: &mut dyn System,
) -> Result<UninstallOutcome, UninstallError> {
    let mut session = test_session(env);
    cleanup_orphan_with(app, env, system, &mut session)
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

#[cfg(test)]
mod tests;
