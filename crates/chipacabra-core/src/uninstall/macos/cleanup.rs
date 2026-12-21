use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use super::helpers::launchd_identity;
use super::scan::MacEnv;
use super::{CleanupOutcome, TOOL_TIMEOUT, UNINSTALL_TIMEOUT, plan_in};
use crate::model::InstalledApp;
use crate::providers::process::run;
use crate::uninstall::UninstallError;

/// Executes an uninstall against a specific environment.
#[cfg(test)]
pub(super) fn execute_in(
    app: &InstalledApp,
    env: &MacEnv,
    selected_ids: &[String],
) -> Result<CleanupOutcome, UninstallError> {
    execute_in_with(app, env, selected_ids, &mut None)
}

/// Executes an uninstall with an optional quarantine session.
pub(super) fn execute_in_with(
    app: &InstalledApp,
    env: &MacEnv,
    selected_ids: &[String],
    session: &mut Option<crate::quarantine::Session>,
) -> Result<CleanupOutcome, UninstallError> {
    let plan = plan_in(app, env);
    let mut outcome = CleanupOutcome::default();
    quit_app(app);
    if let Some(bundle) = plan.bundle_path.as_deref() {
        unregister_bundle(bundle);
    }
    remove_native(app, &mut outcome)?;
    let mut admin = AdminBatch::default();
    if let Some(bundle) = plan.bundle_path.as_deref() {
        remove_bundle(bundle, env, &mut outcome, &mut admin, session);
    }
    for id in selected_ids {
        process_item(id, env, &mut outcome, &mut admin, session);
    }
    apply_admin(admin, &mut outcome);
    Ok(outcome)
}

/// Privileged commands collected for one authorization prompt.
#[derive(Default)]
struct AdminBatch {
    /// Shell commands to run as administrator.
    commands: Vec<String>,
    /// Paths removed by those commands.
    paths: Vec<PathBuf>,
    /// Receipt ids forgotten by those commands.
    receipts: Vec<String>,
}

impl AdminBatch {
    /// Queues administrator removal of a path.
    fn remove_path(&mut self, path: &Path) {
        self.commands.push(format!("rm -rf {}", shell_quote(path)));
        self.paths.push(path.to_path_buf());
    }
}

/// Runs Homebrew's native uninstall when the app came from a formula/cask.
fn remove_native(app: &InstalledApp, outcome: &mut CleanupOutcome) -> Result<(), UninstallError> {
    // Native package-manager removal first. Casks are removed without `--zap`
    // so unchecked preview items are not deleted behind the user's back; zap
    // paths were already added to the preview and are removed below.
    if let Some(formula) = app.meta.formula.as_deref() {
        outcome.command = Some(format!("brew uninstall {formula}"));
        run_brew(&["uninstall", formula])?;
    } else if let Some(token) = app.meta.cask_token.as_deref() {
        outcome.command = Some(format!("brew uninstall --cask {token}"));
        run_brew(&["uninstall", "--cask", token])?;
    }
    Ok(())
}

/// Removes the application bundle, falling back to admin rights if needed.
fn remove_bundle(
    bundle: &Path,
    env: &MacEnv,
    outcome: &mut CleanupOutcome,
    admin: &mut AdminBatch,
    session: &mut Option<crate::quarantine::Session>,
) {
    if !bundle.exists() {
        return;
    }
    if !is_safe_bundle_location(bundle, env) {
        outcome.kept_paths.push(bundle.to_path_buf());
        outcome.warnings.push(format!(
            "refusing to remove bundle outside application folders: {}",
            bundle.display()
        ));
        return;
    }
    if safe_remove(bundle, env, &bundle_roots(env), session).is_ok() {
        outcome.removed_paths.push(bundle.to_path_buf());
    } else {
        admin.remove_path(bundle);
    }
}

/// Processes one selected preview item.
fn process_item(
    id: &str,
    env: &MacEnv,
    outcome: &mut CleanupOutcome,
    admin: &mut AdminBatch,
    session: &mut Option<crate::quarantine::Session>,
) {
    if let Some(receipt) = id.strip_prefix("receipt:") {
        admin.receipts.push(receipt.to_owned());
        admin.commands.push(format!(
            "/usr/sbin/pkgutil --forget {}",
            shell_quote(Path::new(receipt))
        ));
        return;
    }
    if let Some(bundle_id) = id.strip_prefix("tcc:") {
        if reset_permissions(bundle_id) {
            outcome.reset_permissions = true;
        } else {
            outcome
                .warnings
                .push(format!("cannot reset privacy permissions for {bundle_id}"));
        }
        return;
    }
    let path = PathBuf::from(id);
    if !path.exists() && std::fs::symlink_metadata(&path).is_err() {
        return;
    }
    if !is_allowed_leftover(&path, env) {
        outcome.warnings.push(format!(
            "refusing to remove path outside cleanup locations: {}",
            path.display()
        ));
        outcome.kept_paths.push(path);
        return;
    }
    let service = launchd_label_for_path(&path);
    let is_system_path = env
        .system_library
        .as_ref()
        .is_some_and(|system| path.starts_with(system));
    if is_system_path || is_privileged_helper_path(&path) {
        if let Some(label) = service.as_deref() {
            admin.commands.push(format!(
                "/bin/launchctl bootout system/{}",
                shell_quote(Path::new(label))
            ));
        }
        admin.remove_path(&path);
        return;
    }
    if let Some(label) = service.as_deref()
        && bootout_user_service(label)
    {
        outcome.stopped_services.push(label.to_owned());
    }
    if safe_remove(&path, env, &[], session).is_ok() {
        outcome.removed_paths.push(path);
    } else {
        admin.remove_path(&path);
    }
}

/// Runs queued administrator commands and records the result.
fn apply_admin(admin: AdminBatch, outcome: &mut CleanupOutcome) {
    if admin.commands.is_empty() {
        return;
    }
    match run_admin(&admin.commands) {
        Ok(()) => {
            for path in admin.paths {
                if path.exists() || std::fs::symlink_metadata(&path).is_ok() {
                    outcome.kept_paths.push(path.clone());
                    outcome.warnings.push(format!(
                        "administrator cleanup did not remove {}",
                        path.display()
                    ));
                } else {
                    outcome.removed_paths.push(path);
                }
            }
            outcome.forgotten_receipts = admin.receipts;
        }
        Err(error) => {
            outcome.kept_paths.extend(admin.paths);
            outcome
                .warnings
                .push(format!("administrator cleanup was not completed: {error}"));
        }
    }
}

/// Whether the app bundle sits in a folder the cleaner may remove from.
fn is_safe_bundle_location(bundle: &Path, env: &MacEnv) -> bool {
    bundle_roots(env)
        .iter()
        .any(|root| bundle.starts_with(root) && bundle != *root)
}

/// Folders an application bundle may be removed from.
fn bundle_roots(env: &MacEnv) -> Vec<PathBuf> {
    vec![
        PathBuf::from("/Applications"),
        env.home.join("Applications"),
        PathBuf::from("/opt/homebrew/Caskroom"),
        PathBuf::from("/usr/local/Caskroom"),
        PathBuf::from("/Library/Application Support"),
        env.home.join("Library").join("Application Support"),
    ]
}

/// Whether a leftover path is inside a location the cleaner is allowed to touch.
fn is_allowed_leftover(path: &Path, env: &MacEnv) -> bool {
    let user_roots = [
        "Caches",
        "Preferences",
        "Application Support",
        "Containers",
        "Group Containers",
        "Application Scripts",
        "Saved Application State",
        "HTTPStorages",
        "WebKit",
        "Cookies",
        "Logs",
        "LaunchAgents",
    ];
    let library = env.user_library();
    if user_roots
        .iter()
        .any(|folder| path.starts_with(library.join(folder)))
    {
        return true;
    }
    if path.starts_with(&env.temp_dir) {
        return true;
    }
    if let Some(system) = &env.system_library {
        let system_roots = [
            "Caches",
            "Preferences",
            "Application Support",
            "LaunchAgents",
            "LaunchDaemons",
            "PrivilegedHelperTools",
            "Logs",
        ];
        if system_roots
            .iter()
            .any(|folder| path.starts_with(system.join(folder)))
        {
            return true;
        }
    }
    false
}

/// Whether a path is inside a privileged helper directory.
fn is_privileged_helper_path(path: &Path) -> bool {
    path.starts_with("/Library/PrivilegedHelperTools")
}

/// Removes a file, symlink or directory without following symlinks outside.
fn safe_remove(
    path: &Path,
    env: &MacEnv,
    extra_roots: &[PathBuf],
    session: &mut Option<crate::quarantine::Session>,
) -> Result<(), String> {
    let metadata = std::fs::symlink_metadata(path).map_err(|error| error.to_string())?;
    if metadata.file_type().is_symlink() || metadata.is_file() {
        if let Some(session) = session.as_mut()
            && session.quarantine_path(path).is_ok()
        {
            return Ok(());
        }
        return std::fs::remove_file(path).map_err(|error| error.to_string());
    }
    if metadata.is_dir() {
        let canonical = std::fs::canonicalize(path).map_err(|error| error.to_string())?;
        let home_library = env
            .user_library()
            .canonicalize()
            .unwrap_or_else(|_| env.user_library());
        let temp = env
            .temp_dir
            .canonicalize()
            .unwrap_or_else(|_| env.temp_dir.clone());
        let system_ok = env
            .system_library
            .as_ref()
            .is_some_and(|system| canonical.starts_with(system));
        let extra_ok = extra_roots.iter().any(|root| {
            let root = root.canonicalize().unwrap_or_else(|_| root.clone());
            canonical.starts_with(root)
        });
        if !(canonical.starts_with(&home_library)
            || canonical.starts_with(&temp)
            || system_ok
            || extra_ok)
        {
            return Err("directory resolves outside cleanup locations".to_owned());
        }
        if let Some(session) = session.as_mut()
            && session.quarantine_path(&canonical).is_ok()
        {
            return Ok(());
        }
        return std::fs::remove_dir_all(&canonical).map_err(|error| error.to_string());
    }
    std::fs::remove_file(path).map_err(|error| error.to_string())
}

/// Label of a launchd plist, when the path is one.
fn launchd_label_for_path(path: &Path) -> Option<String> {
    let text = path.to_string_lossy();
    if !text.contains("/LaunchAgents/") && !text.contains("/LaunchDaemons/") {
        return None;
    }
    launchd_identity(path)
        .map(|identity| identity.label)
        .filter(|label| !label.is_empty())
}

/// Boots out a user launch agent, ignoring errors when it is not loaded.
fn bootout_user_service(label: &str) -> bool {
    let Some(uid) = current_uid() else {
        return false;
    };
    run_command(
        "/bin/launchctl",
        &["bootout", &format!("gui/{uid}/{label}")],
        TOOL_TIMEOUT,
    )
    .is_ok_and(|output| output.status.success())
}

/// Current numeric user id.
fn current_uid() -> Option<String> {
    let output = run_command("/usr/bin/id", &["-u"], TOOL_TIMEOUT).ok()?;
    if !output.status.success() {
        return None;
    }
    let uid = crate::text::decode_console(&output.stdout)
        .trim()
        .to_owned();
    (!uid.is_empty()).then_some(uid)
}

/// Resets all privacy permissions for one bundle id.
fn reset_permissions(bundle_id: &str) -> bool {
    run_command(
        "/usr/bin/tccutil",
        &["reset", "All", bundle_id],
        TOOL_TIMEOUT,
    )
    .is_ok_and(|output| output.status.success())
}

/// Unregisters a bundle from `LaunchServices` (best effort).
fn unregister_bundle(bundle: &Path) {
    let lsregister = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";
    if !Path::new(lsregister).is_file() {
        return;
    }
    if let Some(path) = bundle.to_str() {
        let _ = run_command(lsregister, &["-u", path], Duration::from_secs(3));
    }
}

/// Asks a running app to quit before its files are removed.
fn quit_app(app: &InstalledApp) {
    let Some(bundle_id) = app.meta.bundle_id.as_deref() else {
        return;
    };
    let script = format!(
        "tell application id \"{}\" to quit",
        bundle_id.replace('\\', "\\\\").replace('"', "\\\"")
    );
    let mut command = Command::new("/usr/bin/osascript");
    command.arg("-e").arg(script);
    let _ = run(command, Duration::from_secs(2));
    std::thread::sleep(Duration::from_millis(300));
}

/// Runs `brew` with the usual quiet environment.
fn run_brew(args: &[&str]) -> Result<(), UninstallError> {
    let mut command = Command::new("brew");
    command
        .args(args)
        .env("HOMEBREW_NO_AUTO_UPDATE", "1")
        .env("HOMEBREW_NO_ENV_HINTS", "1")
        .env("HOMEBREW_NO_ANALYTICS", "1")
        .env("NONINTERACTIVE", "1");
    let output = run(command, UNINSTALL_TIMEOUT).map_err(to_uninstall_error)?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = crate::text::decode_console(&output.stderr)
            .trim()
            .to_owned();
        Err(UninstallError::CommandFailed {
            program: "brew".to_owned(),
            status: output.status.to_string(),
            detail: if stderr.is_empty() {
                String::new()
            } else {
                format!(": {stderr}")
            },
        })
    }
}

/// Runs one command with a timeout, mapping provider errors.
fn run_command(
    program: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<std::process::Output, UninstallError> {
    crate::providers::process::run_command(program, args, timeout).map_err(to_uninstall_error)
}

/// Converts a provider error into an uninstall error.
fn to_uninstall_error(error: crate::providers::ProviderError) -> UninstallError {
    match error {
        crate::providers::ProviderError::Timeout => UninstallError::Timeout,
        crate::providers::ProviderError::CommandFailed {
            program,
            status,
            stderr,
        } => UninstallError::CommandFailed {
            program,
            status,
            detail: if stderr.is_empty() {
                String::new()
            } else {
                format!(": {stderr}")
            },
        },
        other => UninstallError::Unavailable(other.to_string()),
    }
}

/// Runs privileged cleanup commands in one authorization prompt.
fn run_admin(commands: &[String]) -> Result<(), String> {
    let script = commands.join("; ");
    let escaped = script.replace('\\', "\\\\").replace('"', "\\\"");
    let apple_script = format!("do shell script \"{escaped}\" with administrator privileges");
    let mut command = Command::new("/usr/bin/osascript");
    command.arg("-e").arg(apple_script);
    let output = run(command, UNINSTALL_TIMEOUT).map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = crate::text::decode_console(&output.stderr)
            .trim()
            .to_owned();
        Err(if stderr.is_empty() {
            format!("osascript exited with {}", output.status)
        } else {
            stderr
        })
    }
}

/// Quotes a path for a POSIX shell script.
fn shell_quote(path: &Path) -> String {
    let value = path.to_string_lossy();
    format!("'{}'", value.replace('\'', "'\\''"))
}
