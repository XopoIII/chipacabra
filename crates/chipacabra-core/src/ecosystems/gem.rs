//! Ruby gems installed through `RubyGems`.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::model::AppUpdate;
use crate::providers::ProviderError;
use crate::version::AppVersion;

use super::command::{
    CHECK_TIMEOUT, QUERY_TIMEOUT, UPDATE_TIMEOUT, find_program, run_tool, stdout,
};
use super::{EcosystemCheck, InstalledPackage, OutdatedPackage, package_entry_id};

/// Directories reported by `gem env` that determine how updates are written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_field_names,
    reason = "field names mirror the gem env keys"
)]
pub(crate) struct GemEnvironment {
    /// System-wide installation directory.
    pub(crate) install_dir: Option<PathBuf>,
    /// Per-user installation directory used by `--user-install`.
    pub(crate) user_install_dir: Option<PathBuf>,
    /// Directory where gem executables are written.
    pub(crate) executable_dir: Option<PathBuf>,
}

/// How one `gem update` invocation writes its result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GemUpdateMode {
    /// The installation directory is writable; update in place.
    Standard,
    /// The installation directory is protected; install into the user directory.
    UserInstall,
}

/// One outdated gem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GemOutdated {
    /// Gem name.
    pub(crate) name: String,
    /// Installed version.
    pub(crate) installed: String,
    /// Latest version `RubyGems` offers.
    pub(crate) available: String,
}

/// Parses the installation directories from `gem env` output.
pub(crate) fn parse_gem_env(text: &str) -> GemEnvironment {
    let mut env = GemEnvironment::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        let key = key.trim_start_matches(['-', ' ']).trim();
        match key {
            "INSTALLATION DIRECTORY" => env.install_dir = Some(PathBuf::from(value)),
            "USER INSTALLATION DIRECTORY" => env.user_install_dir = Some(PathBuf::from(value)),
            "EXECUTABLE DIRECTORY" => env.executable_dir = Some(PathBuf::from(value)),
            _ => {}
        }
    }
    env
}

/// Reads and caches `gem env` for the current process.
pub(crate) fn gem_environment() -> &'static GemEnvironment {
    static ENVIRONMENT: OnceLock<GemEnvironment> = OnceLock::new();
    ENVIRONMENT.get_or_init(|| {
        run_gem(&["env"], QUERY_TIMEOUT)
            .ok()
            .flatten()
            .filter(|output| output.status.success())
            .map_or_else(GemEnvironment::default, |output| {
                parse_gem_env(&stdout(&output))
            })
    })
}

/// Whether the current user can create files in `directory`.
fn directory_writable(directory: &Path) -> bool {
    if !directory.is_dir() {
        return false;
    }
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let probe = directory.join(format!(
        ".chipacabra-write-test-{}-{nonce}",
        std::process::id()
    ));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(file) => {
            drop(file);
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// Chooses standard or per-user installation for the current `RubyGems` setup.
pub(crate) fn update_mode(environment: &GemEnvironment) -> GemUpdateMode {
    match environment.install_dir.as_deref() {
        Some(install_dir) if directory_writable(install_dir) => GemUpdateMode::Standard,
        _ => GemUpdateMode::UserInstall,
    }
}

/// Builds the arguments for updating one gem in the selected mode.
pub(crate) fn update_args(name: &str, mode: GemUpdateMode, bindir: Option<&Path>) -> Vec<String> {
    let mut args = vec!["update".to_owned()];
    if mode == GemUpdateMode::UserInstall {
        args.push("--user-install".to_owned());
        if let Some(bindir) = bindir {
            args.push("--bindir".to_owned());
            args.push(bindir.display().to_string());
        }
    }
    args.push("--no-document".to_owned());
    args.push(name.to_owned());
    args
}

/// Strips `RubyGems` warnings that do not explain a command failure.
pub(crate) fn clean_gem_output(text: &str) -> String {
    text.lines()
        .filter(|line| {
            let trimmed = line.trim();
            !(trimmed.starts_with("Ignoring ")
                && trimmed.contains("because its extensions are not built"))
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

/// Finds the preferred `gem` executable.
///
/// Homebrew Ruby is keg-only, so its `gem` is not always on `PATH`; prefer it
/// over macOS's old system Ruby when it is installed.
pub(crate) fn gem_program() -> Option<PathBuf> {
    let candidates = [
        "/opt/homebrew/opt/ruby/bin/gem",
        "/opt/homebrew/bin/gem",
        "/usr/local/opt/ruby/bin/gem",
        "/usr/local/bin/gem",
    ];
    for candidate in candidates {
        let path = PathBuf::from(candidate);
        if path.is_file() {
            return Some(path);
        }
    }
    find_program("gem")
}

/// Runs `RubyGems` arguments when `gem` is available.
fn run_gem(
    args: &[&str],
    timeout: Duration,
) -> Result<Option<std::process::Output>, ProviderError> {
    let Some(program) = gem_program() else {
        return Ok(None);
    };
    run_tool(&program, args, timeout)
}

/// Runs `gem update` with owned arguments.
fn run_gem_update(
    args: &[String],
    timeout: Duration,
) -> Result<Option<std::process::Output>, ProviderError> {
    let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
    run_gem(&borrowed, timeout)
}

/// Formats a gem command failure with `RubyGems` warnings removed.
fn gem_failed(program: &str, output: &std::process::Output) -> ProviderError {
    let detail = gem_failure_detail(output);
    if detail.contains("Gem::FilePermissionError") {
        return ProviderError::Unavailable(format!(
            "{program}: permission denied while writing Ruby gems. Use a writable Ruby installation or enable user install. {detail}"
        ));
    }
    if detail.contains("compatible with your Ruby")
        || detail.contains("requires Ruby version")
        || detail.contains("is not compatible with the current Ruby")
        || detail.contains("There are no versions of")
    {
        return ProviderError::Unavailable(format!(
            "{program}: the latest gem requires a newer Ruby than the installed one. Install a newer Ruby (for example with Homebrew) or keep the compatible version. {detail}"
        ));
    }
    if detail.contains("Failed to build gem native extension") {
        return ProviderError::Unavailable(format!(
            "{program}: a native extension could not be built with the current Ruby. Install a newer Ruby with its development headers (for example with Homebrew). {detail}"
        ));
    }
    ProviderError::CommandFailed {
        program: program.to_owned(),
        status: output.status.to_string(),
        stderr: detail,
    }
}

/// Combines stdout and stderr for `RubyGems` diagnostics.
fn combined_output(output: &std::process::Output) -> String {
    let stdout = crate::text::decode_console(&output.stdout).into_owned();
    let stderr = crate::text::decode_console(&output.stderr).into_owned();
    let stdout = stdout.trim();
    let stderr = stderr.trim();
    match (stdout.is_empty(), stderr.is_empty()) {
        (true, true) => String::new(),
        (false, true) => stdout.to_owned(),
        (true, false) => stderr.to_owned(),
        (false, false) => format!("{stdout}\n{stderr}"),
    }
}

/// Cleaned combined output and diagnostics from one `RubyGems` command.
fn gem_failure_detail(output: &std::process::Output) -> String {
    clean_gem_output(&combined_output(output))
}

/// Whether `RubyGems` reported an error even though its exit status was zero.
///
/// `RubyGems` 3.0 exits with status 0 after `ERROR: Error installing ...`,
/// which otherwise makes failed updates look successful.
fn gem_output_failed(output: &std::process::Output) -> bool {
    gem_output_failed_text(&gem_failure_detail(output))
}

/// Text-only error detection used by [`gem_output_failed`] and tests.
fn gem_output_failed_text(text: &str) -> bool {
    text.contains("ERROR:")
        || text.contains("Failed to build gem native extension")
        || text.contains("There are no versions of")
}

/// Checks that `gem list --local` now reports at least the offered version.
fn verify_gem_version(name: &str, available: &str) -> Result<(), ProviderError> {
    let Some(output) = run_gem(&["list", "--local", name], QUERY_TIMEOUT)? else {
        return Err(ProviderError::Unavailable(
            "gem is not available".to_owned(),
        ));
    };
    let installed = parse_installed(&stdout(&output))
        .into_iter()
        .find(|(installed, _)| installed.eq_ignore_ascii_case(name))
        .map(|(_, version)| version);
    let updated = installed
        .as_deref()
        .is_some_and(|version| AppVersion::parse(version) >= AppVersion::parse(available));
    if updated {
        Ok(())
    } else {
        Err(ProviderError::Unavailable(format!(
            "gem {name} is still not version {available}; the installed Ruby may not support this release"
        )))
    }
}

/// Updates one gem with elevated privileges when user installation is unavailable.
#[cfg(target_os = "macos")]
fn update_elevated(name: &str) -> Result<bool, ProviderError> {
    let Some(program) = gem_program() else {
        return Ok(false);
    };
    let command = format!(
        "{} update --no-document {}",
        crate::privilege::shell_quote(&program.to_string_lossy()),
        crate::privilege::shell_quote(name)
    );
    let output = crate::privilege::run_admin_command(&command, UPDATE_TIMEOUT)?;
    if output.status.success() && !gem_output_failed(&output) {
        return Ok(true);
    }
    let detail = gem_failure_detail(&output);
    Err(ProviderError::Unavailable(format!(
        "gem update (administrator): {detail}"
    )))
}

/// Whether a gem name is safe to pass as one argument.
pub(crate) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 200
        && !name.starts_with('-')
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-')
        })
}

/// Parses `gem list --local` lines (`name (version, ...)`).
pub(crate) fn parse_installed(text: &str) -> Vec<(String, String)> {
    let mut gems = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let Some((name, rest)) = line.split_once('(') else {
            continue;
        };
        let name = name.trim();
        let Some(versions) = rest.strip_suffix(')') else {
            continue;
        };
        if !valid_name(name) {
            continue;
        }
        let best = versions
            .split(',')
            .map(clean_version_token)
            .filter(|version| !version.is_empty())
            .max_by(|left, right| AppVersion::parse(left).cmp(&AppVersion::parse(right)));
        if let Some(version) = best {
            gems.push((name.to_owned(), version.to_owned()));
        }
    }
    gems.sort_by(|left, right| left.0.cmp(&right.0));
    gems
}

/// Strips the `default:` marker `RubyGems` adds to bundled default gems.
fn clean_version_token(version: &str) -> &str {
    let version = version.trim();
    version.strip_prefix("default:").map_or(version, str::trim)
}

/// Parses `gem outdated` lines (`name (installed < available)`).
pub(crate) fn parse_outdated(text: &str) -> Vec<GemOutdated> {
    let mut items = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let Some((name, rest)) = line.split_once('(') else {
            continue;
        };
        let name = name.trim();
        let Some(versions) = rest.strip_suffix(')') else {
            continue;
        };
        let Some((installed, available)) = versions.split_once('<') else {
            continue;
        };
        let installed = clean_version_token(installed);
        let available = clean_version_token(available.split_whitespace().next().unwrap_or(""));
        if !valid_name(name)
            || installed.is_empty()
            || available.is_empty()
            || AppVersion::parse(installed) >= AppVersion::parse(available)
        {
            continue;
        }
        items.push(GemOutdated {
            name: name.to_owned(),
            installed: installed.to_owned(),
            available: available.to_owned(),
        });
    }
    items.sort_by(|left, right| left.name.cmp(&right.name));
    items
}

/// Installed gems on the host.
pub(crate) fn installed() -> Vec<InstalledPackage> {
    let Ok(Some(output)) = run_gem(&["list", "--local"], QUERY_TIMEOUT) else {
        return Vec::new();
    };
    parse_installed(&stdout(&output))
        .into_iter()
        .map(|(name, version)| InstalledPackage {
            entry_id: package_entry_id("gem", None, &name),
            name: name.clone(),
            package: name,
            version: Some(version),
            target: None,
            location: None,
            executable: None,
        })
        .collect()
}

/// Checks outdated gems on the host.
pub(crate) fn check() -> EcosystemCheck {
    let output = match run_gem(&["outdated"], CHECK_TIMEOUT) {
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
    let items = parse_outdated(&text);
    if !output.status.success() && items.is_empty() {
        return EcosystemCheck {
            updates: Vec::new(),
            errors: vec![gem_failed("gem outdated", &output)],
        };
    }
    EcosystemCheck {
        updates: items
            .into_iter()
            .map(|item| OutdatedPackage {
                entry_id: package_entry_id("gem", None, &item.name),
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
    }
}

/// Updates one gem.
pub(crate) fn update(update: &AppUpdate) -> Result<(), ProviderError> {
    let name = update.package.as_str();
    if !valid_name(name) {
        return Err(ProviderError::Unavailable(format!(
            "gem: invalid gem name {name:?}"
        )));
    }
    let environment = gem_environment();
    let mode = update_mode(environment);
    let bindir = if mode == GemUpdateMode::UserInstall {
        environment
            .executable_dir
            .as_deref()
            .filter(|dir| directory_writable(dir))
    } else {
        None
    };
    let args = update_args(name, mode, bindir);
    let Some(output) = run_gem_update(&args, UPDATE_TIMEOUT)? else {
        return Err(ProviderError::Unavailable(
            "gem is not available".to_owned(),
        ));
    };
    if output.status.success() && !gem_output_failed(&output) {
        return verify_gem_version(name, &update.available);
    }
    if mode == GemUpdateMode::UserInstall
        && gem_failure_detail(&output).contains("Gem::FilePermissionError")
    {
        #[cfg(target_os = "macos")]
        if update_elevated(name)? {
            return verify_gem_version(name, &update.available);
        }
    }
    Err(gem_failed("gem update", &output))
}

/// Removes one gem and its executables.
pub(crate) fn uninstall(update: &AppUpdate) -> Result<(), ProviderError> {
    let name = update.package.as_str();
    if !valid_name(name) {
        return Err(ProviderError::Unavailable(format!(
            "gem: invalid gem name {name:?}"
        )));
    }
    let Some(output) = run_gem(&["uninstall", "-aIx", name], UPDATE_TIMEOUT)? else {
        return Err(ProviderError::Unavailable(
            "gem is not available".to_owned(),
        ));
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(gem_failed("gem uninstall", &output))
    }
}

/// Command preview for uninstalling one gem.
pub(crate) fn uninstall_preview(update: &AppUpdate) -> Option<String> {
    Some(format!("gem uninstall {} -a -x", update.package))
}

#[cfg(test)]
#[path = "gem_tests.rs"]
mod tests;
