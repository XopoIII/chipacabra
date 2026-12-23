//! systemd user timer used for the scheduled run on Linux.

#![cfg_attr(
    not(any(target_os = "linux", test)),
    expect(
        dead_code,
        reason = "the systemd scheduler is only used on Linux hosts"
    )
)]

use std::path::{Path, PathBuf};

use super::ScheduleMode;
#[cfg(target_os = "linux")]
use super::ScheduleStatus;

/// systemd user timer installed by the Linux scheduler.
#[cfg_attr(
    not(target_os = "linux"),
    expect(dead_code, reason = "used only by the Linux scheduler")
)]
const SYSTEMD_TIMER: &str = "chipacabra.timer";

/// systemd user service run by the timer.
const SYSTEMD_SERVICE: &str = "chipacabra.service";

/// Directory holding per-user systemd units.
#[cfg_attr(
    not(target_os = "linux"),
    expect(dead_code, reason = "used only by the Linux scheduler")
)]
fn systemd_user_dir() -> Option<PathBuf> {
    if let Some(config) = std::env::var_os("XDG_CONFIG_HOME")
        && !config.is_empty()
    {
        return Some(PathBuf::from(config).join("systemd/user"));
    }
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config/systemd/user"))
}

/// Quotes one `ExecStart` argument for a systemd unit file.
fn systemd_arg(value: &str) -> String {
    let escaped = value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('%', "%%");
    format!("\"{escaped}\"")
}

/// Builds the systemd user service that runs the scheduled check.
fn systemd_service(exe: &Path, profile: &Path, mode: ScheduleMode) -> String {
    format!(
        "[Unit]\n\
         Description=chipacabra scheduled update check\n\
         \n\
         [Service]\n\
         Type=oneshot\n\
         ExecStart={} --profile {} auto --mode {}\n",
        systemd_arg(&exe.to_string_lossy()),
        systemd_arg(&profile.to_string_lossy()),
        mode.as_str(),
    )
}

/// Builds the daily systemd user timer.
fn systemd_timer(time: &str) -> String {
    let (hour, minute) = super::validate_time(time).unwrap_or((0, 0));
    format!(
        "[Unit]\n\
         Description=Run chipacabra daily\n\
         \n\
         [Timer]\n\
         OnCalendar=*-*-* {hour:02}:{minute:02}:00\n\
         Persistent=true\n\
         Unit={SYSTEMD_SERVICE}\n\
         \n\
         [Install]\n\
         WantedBy=timers.target\n"
    )
}

/// Installs and enables the systemd user timer.
#[cfg(target_os = "linux")]
pub(super) fn enable(
    exe: &Path,
    profile: &Path,
    time: &str,
    mode: ScheduleMode,
) -> Result<String, String> {
    let dir = systemd_user_dir().ok_or_else(|| "HOME is not set".to_owned())?;
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let service_path = dir.join(SYSTEMD_SERVICE);
    let timer_path = dir.join(SYSTEMD_TIMER);
    std::fs::write(&service_path, systemd_service(exe, profile, mode))
        .map_err(|error| error.to_string())?;
    std::fs::write(&timer_path, systemd_timer(time)).map_err(|error| error.to_string())?;
    super::run_helper("systemctl", &["--user", "daemon-reload"]).map_err(|error| {
        format!("systemd user session is not available (systemctl --user failed: {error})")
    })?;
    super::run_helper("systemctl", &["--user", "enable", "--now", SYSTEMD_TIMER])
        .map_err(|error| format!("systemctl --user enable failed: {error}"))?;
    Ok(timer_path.to_string_lossy().into_owned())
}

/// Disables and removes the systemd user timer.
#[cfg(target_os = "linux")]
pub(super) fn disable() -> Result<(), String> {
    let dir = systemd_user_dir().ok_or_else(|| "HOME is not set".to_owned())?;
    let service_path = dir.join(SYSTEMD_SERVICE);
    let timer_path = dir.join(SYSTEMD_TIMER);
    if timer_path.exists() {
        let _ = super::run_helper("systemctl", &["--user", "disable", "--now", SYSTEMD_TIMER]);
    }
    for path in [service_path, timer_path] {
        if path.exists() {
            std::fs::remove_file(&path).map_err(|error| error.to_string())?;
        }
    }
    let _ = super::run_helper("systemctl", &["--user", "daemon-reload"]);
    Ok(())
}

/// Reports whether the timer unit exists and the user manager is reachable.
#[cfg(target_os = "linux")]
pub(super) fn status() -> ScheduleStatus {
    let path = systemd_user_dir().map(|dir| dir.join(SYSTEMD_TIMER));
    let exists = path.as_ref().is_some_and(|path| path.exists());
    let systemd_up = crate::providers::process::run_command(
        "systemctl",
        &["--user", "is-system-running"],
        std::time::Duration::from_secs(15),
    )
    .is_ok_and(|output| {
        let text = crate::text::decode_console(&output.stdout);
        let text = text.trim();
        output.status.success() || matches!(text, "degraded" | "starting" | "running")
    });
    match path {
        Some(path) => ScheduleStatus {
            enabled: exists && systemd_up,
            detail: if exists && !systemd_up {
                format!(
                    "{} exists but the systemd user session is not available",
                    path.display()
                )
            } else if exists {
                path.to_string_lossy().into_owned()
            } else {
                "no systemd user timer is installed".to_owned()
            },
        },
        None => ScheduleStatus {
            enabled: false,
            detail: "HOME is not set".to_owned(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{systemd_arg, systemd_service, systemd_timer};
    use crate::automation::ScheduleMode;
    use std::path::Path;

    #[test]
    fn builds_systemd_units() {
        let service = systemd_service(
            Path::new("/usr/local/bin/cpc"),
            Path::new("/home/me/my apps.toml"),
            ScheduleMode::Auto,
        );
        assert!(service.contains(
            "ExecStart=\"/usr/local/bin/cpc\" --profile \"/home/me/my apps.toml\" auto --mode auto"
        ));
        let timer = systemd_timer("03:05");
        assert!(timer.contains("OnCalendar=*-*-* 03:05:00"));
        assert!(timer.contains("Unit=chipacabra.service"));
        assert_eq!(systemd_arg("100%"), "\"100%%\"");
    }
}
