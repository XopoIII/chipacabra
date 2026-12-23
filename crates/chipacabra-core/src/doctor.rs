//! Environment diagnostics shown by `cpc doctor` and the GUI.

use std::time::Duration;

use serde::Serialize;

use crate::automation;
use crate::cache;
use crate::state;

/// Timeout for one diagnostic tool call.
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
const TOOL_TIMEOUT: Duration = Duration::from_secs(8);

/// One diagnostic row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    /// Stable identifier.
    pub id: String,
    /// Human-readable label.
    pub label: String,
    /// `ok`, `warn` or `fail`.
    pub status: String,
    /// What was found or what to fix.
    pub detail: String,
}

impl Check {
    fn new(id: &str, label: &str, status: &str, detail: impl Into<String>) -> Self {
        Self {
            id: id.to_owned(),
            label: label.to_owned(),
            status: status.to_owned(),
            detail: detail.into(),
        }
    }
}

/// Inspects tools, tokens, cache, last check and scheduler.
pub fn inspect() -> Vec<Check> {
    let mut checks = vec![check_cache(), check_github_token()];
    checks.extend(platform_tools());
    checks.push(check_last_check());
    checks.push(check_scheduler());
    checks
}

/// Whether the cache directory can be created and written.
fn check_cache() -> Check {
    let dir = cache::cache_dir();
    let probe = dir.join(format!(".doctor-{}", std::process::id()));
    let result = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&probe, b"ok"));
    let _ = std::fs::remove_file(&probe);
    match result {
        Ok(()) => Check::new("cache", "Cache directory", "ok", dir.to_string_lossy()),
        Err(error) => Check::new(
            "cache",
            "Cache directory",
            "fail",
            format!("{}: {error}", dir.display()),
        ),
    }
}

/// Whether a GitHub account or token is configured and accepted.
fn check_github_token() -> Check {
    if crate::github_auth::resolve_token().is_none() {
        return Check::new(
            "github-token",
            "GitHub account",
            "warn",
            "not signed in; run cpc auth login or set GITHUB_TOKEN / GH_TOKEN for higher API limits",
        );
    }
    let status = crate::github_device::status_with_timeout(Duration::from_secs(5));
    if status.authenticated {
        let login = status.login.as_deref().unwrap_or("unknown");
        let source = status.source.as_deref().unwrap_or("token");
        let quota = match (status.remaining, status.rate_limit) {
            (Some(remaining), Some(limit)) => {
                let reset = status.reset_at.map_or_else(String::new, |epoch| {
                    format!(
                        ", resets at {}",
                        crate::providers::github::client::format_reset(epoch)
                    )
                });
                format!("; {remaining}/{limit} API requests left{reset}")
            }
            _ => String::new(),
        };
        Check::new(
            "github-token",
            "GitHub account",
            "ok",
            format!("signed in as @{login} ({source}){quota}"),
        )
    } else {
        Check::new(
            "github-token",
            "GitHub account",
            "fail",
            format!(
                "token from {} rejected: {}",
                status.source.as_deref().unwrap_or("environment"),
                status.error.as_deref().unwrap_or("unknown error")
            ),
        )
    }
}

/// Checks an executable by asking for its version.
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
fn check_tool(id: &str, label: &str, program: &str, args: &[&str], missing_warn: bool) -> Check {
    match crate::providers::process::run_command(program, args, TOOL_TIMEOUT) {
        Ok(output) if output.status.success() => {
            let text = crate::text::decode_console(&output.stdout);
            let version = text
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .unwrap_or("available");
            Check::new(id, label, "ok", version.to_owned())
        }
        Ok(output) => {
            let error = crate::text::decode_console(&output.stderr)
                .trim()
                .to_owned();
            Check::new(
                id,
                label,
                if missing_warn { "warn" } else { "fail" },
                if error.is_empty() {
                    "command failed".to_owned()
                } else {
                    error
                },
            )
        }
        Err(error) => Check::new(
            id,
            label,
            if missing_warn { "warn" } else { "fail" },
            error.to_string(),
        ),
    }
}

/// Platform-specific provider tools.
#[cfg(target_os = "macos")]
fn platform_tools() -> Vec<Check> {
    vec![
        check_tool("brew", "Homebrew", "brew", &["--version"], false),
        check_tool("mas", "Mac App Store CLI (mas)", "mas", &["version"], true),
    ]
}

/// Platform-specific provider tools.
#[cfg(windows)]
fn platform_tools() -> Vec<Check> {
    vec![
        check_tool("winget", "winget", "winget", &["--version"], false),
        check_tool("wsl", "WSL", "wsl", &["--status"], true),
        check_tool(
            "powershell",
            "PowerShell",
            "powershell",
            &[
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "$PSVersionTable.PSVersion.Major",
            ],
            false,
        ),
        check_tool(
            "drivers",
            "Windows Update drivers",
            "powershell",
            &[
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "if (New-Object -ComObject Microsoft.Update.Session) { 'Windows Update Agent available' } else { exit 1 }",
            ],
            true,
        ),
    ]
}

/// Platform-specific provider tools.
#[cfg(target_os = "linux")]
fn platform_tools() -> Vec<Check> {
    vec![
        check_tool("apt", "APT", "apt-get", &["--version"], true),
        check_tool("dnf", "DNF", "dnf", &["--version"], true),
        check_tool("pacman", "Pacman", "pacman", &["--version"], true),
        check_tool("zypper", "Zypper", "zypper", &["--version"], true),
        check_tool("flatpak", "Flatpak", "flatpak", &["--version"], true),
        check_tool("snap", "Snap", "snap", &["version"], true),
        check_privileges(),
    ]
}

/// Reports whether privileged commands can be authorised from this process.
#[cfg(target_os = "linux")]
fn check_privileges() -> Check {
    if crate::linux_privilege::is_root() {
        return Check::new(
            "privileges",
            "Administrator authorisation",
            "fail",
            "chipacabra is running as root; run it as a regular user instead",
        );
    }
    if crate::linux_privilege::sudo_cached() {
        return Check::new(
            "privileges",
            "Administrator authorisation",
            "ok",
            "sudo credentials are available",
        );
    }
    if crate::linux_privilege::pkexec_available() {
        return Check::new(
            "privileges",
            "Administrator authorisation",
            "ok",
            "polkit (pkexec) is available; sudo prompts in a terminal",
        );
    }
    Check::new(
        "privileges",
        "Administrator authorisation",
        "warn",
        "neither sudo nor polkit (pkexec) is available; privileged updates will fail",
    )
}

/// Platform-specific provider tools.
#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn platform_tools() -> Vec<Check> {
    Vec::new()
}

/// Reports the last stored check snapshot and its errors.
fn check_last_check() -> Check {
    let Some(snapshot) = state::CheckSnapshot::load() else {
        return Check::new(
            "last-check",
            "Last check",
            "warn",
            "no check result has been recorded yet; run cpc check",
        );
    };
    let last_error = snapshot
        .errors
        .last()
        .map_or_else(String::new, |error| format!("; last error: {error}"));
    let detail = format!(
        "checked at {} ({} update(s), {} leftover(s), {} error(s)){last_error}",
        snapshot.checked_at,
        snapshot.updates.len(),
        snapshot.leftovers.len(),
        snapshot.errors.len(),
    );
    let status = if snapshot.errors.is_empty() {
        "ok"
    } else {
        "warn"
    };
    Check::new("last-check", "Last check", status, detail)
}

/// Reports whether the per-user scheduler is installed.
fn check_scheduler() -> Check {
    let status = automation::schedule_status();
    Check::new(
        "scheduler",
        "Scheduled run",
        if status.enabled { "ok" } else { "warn" },
        status.detail,
    )
}

#[cfg(test)]
mod tests {
    use super::inspect;

    #[test]
    fn reports_cache_and_token_rows() {
        let checks = inspect();
        assert!(checks.iter().any(|check| check.id == "cache"));
        assert!(checks.iter().any(|check| check.id == "github-token"));
        assert!(checks.iter().any(|check| check.id == "last-check"));
        assert!(checks.iter().any(|check| check.id == "scheduler"));
        assert!(
            checks
                .iter()
                .all(|check| matches!(check.status.as_str(), "ok" | "warn" | "fail"))
        );
    }
}
