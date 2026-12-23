//! Native notifications and the per-user scheduled auto run.

use std::path::Path;
#[cfg(target_os = "macos")]
use std::path::PathBuf;
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
use std::time::Duration;

use serde::{Deserialize, Serialize};

#[cfg(any(target_os = "linux", test))]
mod systemd;

/// Timeout for notification and scheduler helper commands.
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
const COMMAND_TIMEOUT: Duration = Duration::from_secs(15);

/// `LaunchAgent` label and plist name on macOS.
#[cfg(any(target_os = "macos", test))]
const MACOS_LABEL: &str = "dev.chipacabra.schedule";

/// Task Scheduler task name on Windows.
#[cfg(any(windows, test))]
const WINDOWS_TASK: &str = "chipacabra\\auto";

/// How a scheduled run behaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScheduleMode {
    /// Only check and notify when updates are available.
    Notify,
    /// Check, install allowlisted updates, and notify about the result.
    Auto,
}

impl ScheduleMode {
    /// Parses `notify` or `auto`.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "notify" => Some(Self::Notify),
            "auto" => Some(Self::Auto),
            _ => None,
        }
    }

    /// Lowercase name used on the command line.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Notify => "notify",
            Self::Auto => "auto",
        }
    }
}

/// Current state of the per-user schedule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleStatus {
    /// Whether the scheduled job is installed.
    pub enabled: bool,
    /// Where the job lives or how to inspect it.
    pub detail: String,
}

/// Validates `HH:MM` and returns `(hour, minute)`.
///
/// # Errors
/// Returns a message when the value is not a valid 24-hour time.
pub fn validate_time(value: &str) -> Result<(u8, u8), String> {
    let Some((hours, minutes)) = value.trim().split_once(':') else {
        return Err(format!("time {value:?} must be HH:MM"));
    };
    if hours.is_empty()
        || hours.len() > 2
        || minutes.len() != 2
        || !hours.bytes().all(|byte| byte.is_ascii_digit())
        || !minutes.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(format!("time {value:?} must be HH:MM"));
    }
    let hours: u8 = hours
        .parse()
        .map_err(|_| format!("invalid hour in {value:?}"))?;
    let minutes: u8 = minutes
        .parse()
        .map_err(|_| format!("invalid minute in {value:?}"))?;
    if hours > 23 || minutes > 59 {
        return Err(format!("time {value:?} is out of range"));
    }
    Ok((hours, minutes))
}

/// Arguments the scheduled job runs: `<exe> --profile <profile> auto --mode <mode>`.
pub fn scheduled_command(exe: &Path, profile: &Path, mode: ScheduleMode) -> Vec<String> {
    vec![
        exe.to_string_lossy().into_owned(),
        "--profile".to_owned(),
        profile.to_string_lossy().into_owned(),
        "auto".to_owned(),
        "--mode".to_owned(),
        mode.as_str().to_owned(),
    ]
}

/// Shows a native desktop notification, best effort.
///
/// # Errors
/// Returns a message when the platform has no notification helper or the
/// helper command fails.
pub fn notify(title: &str, body: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let script = format!(
            "display notification \"{}\" with title \"{}\"",
            applescript_escape(body),
            applescript_escape(title)
        );
        run_helper("osascript", &["-e", &script])
    }
    #[cfg(windows)]
    {
        use base64::Engine as _;

        let script = format!(
            "[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] > $null\n\
             [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] > $null\n\
             $template = [Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent([Windows.UI.Notifications.ToastTemplateType]::ToastText02)\n\
             $texts = $template.GetElementsByTagName('text')\n\
             $null = $texts.Item(0).AppendChild($template.CreateTextNode('{title}'))\n\
             $null = $texts.Item(1).AppendChild($template.CreateTextNode('{body}'))\n\
             $toast = [Windows.UI.Notifications.ToastNotification]::new($template)\n\
             [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('chipacabra').Show($toast)\n",
            title = ps_escape(title),
            body = ps_escape(body),
        );
        let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
        run_helper(
            "powershell",
            &["-NoProfile", "-NonInteractive", "-EncodedCommand", &encoded],
        )
    }
    #[cfg(target_os = "linux")]
    {
        if crate::ecosystems::command::find_program("notify-send").is_none() {
            return Err("notify-send is not installed".to_owned());
        }
        run_helper("notify-send", &[title, body])
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        let _ = (title, body);
        Err("desktop notifications are not supported on this platform".to_owned())
    }
}

/// Escapes a string for an `AppleScript` double-quoted literal.
#[cfg(any(target_os = "macos", test))]
fn applescript_escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Escapes a string for a PowerShell single-quoted literal.
#[cfg(any(windows, test))]
fn ps_escape(value: &str) -> String {
    value.replace('\'', "''")
}

/// Runs a helper command with a short timeout, returning stderr on failure.
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
fn run_helper(program: &str, args: &[&str]) -> Result<(), String> {
    let output = crate::providers::process::run_command(program, args, COMMAND_TIMEOUT)
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        let error = crate::text::decode_console(&output.stderr)
            .trim()
            .to_owned();
        let stdout = crate::text::decode_console(&output.stdout)
            .trim()
            .to_owned();
        Err(if error.is_empty() { stdout } else { error })
    }
}

/// Writes the macOS `LaunchAgent` plist for the schedule.
#[cfg(any(target_os = "macos", test))]
fn launch_agent_plist(exe: &Path, profile: &Path, time: &str, mode: ScheduleMode) -> String {
    use std::fmt::Write as _;

    let (hour, minute) = validate_time(time).unwrap_or((0, 0));
    let command = scheduled_command(exe, profile, mode);
    let mut arguments = String::new();
    for argument in &command {
        let _ = writeln!(arguments, "    <string>{}</string>", xml_escape(argument));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
         \t<key>Label</key>\n\
         \t<string>{MACOS_LABEL}</string>\n\
         \t<key>ProgramArguments</key>\n\
         \t<array>\n{arguments}\t</array>\n\
         \t<key>StartCalendarInterval</key>\n\
         \t<dict>\n\
         \t\t<key>Hour</key>\n\
         \t\t<integer>{hour}</integer>\n\
         \t\t<key>Minute</key>\n\
         \t\t<integer>{minute}</integer>\n\
         \t</dict>\n\
         \t<key>RunAtLoad</key>\n\
         \t<false/>\n\
         </dict>\n\
         </plist>\n"
    )
}

/// Escapes XML text content.
#[cfg(any(target_os = "macos", test))]
fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Path of the macOS `LaunchAgent` plist.
#[cfg(target_os = "macos")]
fn macos_plist_path() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| {
        PathBuf::from(home)
            .join("Library/LaunchAgents")
            .join(format!("{MACOS_LABEL}.plist"))
    })
}

/// Installs the per-user schedule and returns where it is stored.
///
/// # Errors
/// Returns a message when the time is invalid or the OS scheduler rejects the job.
pub fn enable_schedule(
    exe: &Path,
    profile: &Path,
    time: &str,
    mode: ScheduleMode,
) -> Result<String, String> {
    validate_time(time)?;
    #[cfg(target_os = "macos")]
    {
        let path = macos_plist_path().ok_or_else(|| "HOME is not set".to_owned())?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        std::fs::write(&path, launch_agent_plist(exe, profile, time, mode))
            .map_err(|error| error.to_string())?;
        let uid = crate::providers::process::run_command("id", &["-u"], COMMAND_TIMEOUT)
            .ok()
            .filter(|output| output.status.success())
            .map_or_else(
                || "501".to_owned(),
                |output| {
                    crate::text::decode_console(&output.stdout)
                        .trim()
                        .to_owned()
                },
            );
        let path_text = path.to_string_lossy().into_owned();
        let domain = format!("gui/{uid}");
        let _ = run_helper("launchctl", &["bootout", &domain, &path_text]);
        run_helper("launchctl", &["bootstrap", &domain, &path_text])
            .map_err(|error| format!("launchctl bootstrap failed: {error}"))?;
        Ok(path_text)
    }
    #[cfg(windows)]
    {
        let args = windows_create_args(exe, profile, time, mode);
        let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
        run_helper("schtasks", &borrowed).map_err(|error| format!("schtasks failed: {error}"))?;
        Ok(format!("Task Scheduler: {WINDOWS_TASK}"))
    }
    #[cfg(target_os = "linux")]
    {
        systemd::enable(exe, profile, time, mode)
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        let _ = (exe, profile, time, mode);
        Err("the scheduler is not supported on this platform".to_owned())
    }
}

/// Arguments for creating the Windows scheduled task.
#[cfg(any(windows, test))]
fn windows_create_args(exe: &Path, profile: &Path, time: &str, mode: ScheduleMode) -> Vec<String> {
    let command = format!(
        "\"{}\" --profile \"{}\" auto --mode {}",
        exe.to_string_lossy(),
        profile.to_string_lossy(),
        mode.as_str()
    );
    vec![
        "/Create".to_owned(),
        "/F".to_owned(),
        "/SC".to_owned(),
        "DAILY".to_owned(),
        "/ST".to_owned(),
        time.to_owned(),
        "/TN".to_owned(),
        WINDOWS_TASK.to_owned(),
        "/TR".to_owned(),
        command,
    ]
}

/// Removes the per-user schedule.
///
/// # Errors
/// Returns a message when the OS scheduler command fails.
pub fn disable_schedule() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let path = macos_plist_path().ok_or_else(|| "HOME is not set".to_owned())?;
        let path_text = path.to_string_lossy().into_owned();
        let uid = crate::providers::process::run_command("id", &["-u"], COMMAND_TIMEOUT)
            .ok()
            .filter(|output| output.status.success())
            .map_or_else(
                || "501".to_owned(),
                |output| {
                    crate::text::decode_console(&output.stdout)
                        .trim()
                        .to_owned()
                },
            );
        let domain = format!("gui/{uid}");
        let _ = run_helper("launchctl", &["bootout", &domain, &path_text]);
        if path.exists() {
            std::fs::remove_file(&path).map_err(|error| error.to_string())?;
        }
        Ok(())
    }
    #[cfg(windows)]
    {
        run_helper("schtasks", &["/Delete", "/F", "/TN", WINDOWS_TASK])
            .map_err(|error| format!("schtasks failed: {error}"))
    }
    #[cfg(target_os = "linux")]
    {
        systemd::disable()
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        Err("the scheduler is not supported on this platform".to_owned())
    }
}

/// Reports whether the per-user schedule is installed.
pub fn schedule_status() -> ScheduleStatus {
    #[cfg(target_os = "macos")]
    {
        match macos_plist_path() {
            Some(path) => ScheduleStatus {
                enabled: path.exists(),
                detail: path.to_string_lossy().into_owned(),
            },
            None => ScheduleStatus {
                enabled: false,
                detail: "HOME is not set".to_owned(),
            },
        }
    }
    #[cfg(windows)]
    {
        let enabled = crate::providers::process::run_command(
            "schtasks",
            &["/Query", "/TN", WINDOWS_TASK],
            COMMAND_TIMEOUT,
        )
        .is_ok_and(|output| output.status.success());
        ScheduleStatus {
            enabled,
            detail: format!("Task Scheduler: {WINDOWS_TASK}"),
        }
    }
    #[cfg(target_os = "linux")]
    {
        systemd::status()
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        ScheduleStatus {
            enabled: false,
            detail: "scheduler is not supported on this platform".to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ScheduleMode, applescript_escape, launch_agent_plist, ps_escape, scheduled_command,
        validate_time, windows_create_args,
    };
    use std::path::Path;

    #[test]
    fn validates_times() {
        assert_eq!(validate_time("03:05"), Ok((3, 5)));
        assert_eq!(validate_time("23:59"), Ok((23, 59)));
        assert!(validate_time("24:00").is_err());
        assert!(validate_time("3:5").is_err());
        assert!(validate_time("noon").is_err());
    }

    #[test]
    fn builds_scheduled_commands() {
        let command = scheduled_command(
            Path::new("/usr/local/bin/cpc"),
            Path::new("/Users/me/apps.toml"),
            ScheduleMode::Auto,
        );
        assert_eq!(
            command,
            vec![
                "/usr/local/bin/cpc",
                "--profile",
                "/Users/me/apps.toml",
                "auto",
                "--mode",
                "auto"
            ]
        );
    }

    #[test]
    fn plist_contains_time_and_escaped_paths() {
        let plist = launch_agent_plist(
            Path::new("/Applications/A&B/cpc"),
            Path::new("/Users/me/apps.toml"),
            "03:05",
            ScheduleMode::Notify,
        );
        assert!(plist.contains("<string>/Applications/A&amp;B/cpc</string>"));
        assert!(plist.contains("<integer>3</integer>"));
        assert!(plist.contains("<integer>5</integer>"));
        assert!(plist.contains("<string>notify</string>"));
    }

    #[test]
    fn windows_task_quotes_paths_and_time() {
        let args = windows_create_args(
            Path::new("C:\\Tools\\cpc.exe"),
            Path::new("C:\\Users\\me\\apps.toml"),
            "03:05",
            ScheduleMode::Auto,
        );
        assert!(args.contains(&"03:05".to_owned()));
        assert!(args.iter().any(|arg| arg.contains(
            "\"C:\\Tools\\cpc.exe\" --profile \"C:\\Users\\me\\apps.toml\" auto --mode auto"
        )));
    }

    #[test]
    fn escapes_script_literals() {
        assert_eq!(applescript_escape("a\"b\\c"), "a\\\"b\\\\c");
        assert_eq!(ps_escape("it's"), "it''s");
    }
}
