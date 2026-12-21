//! Processes that keep an application's files busy during an update.
//!
//! When an installation fails, the frontend can ask [`detect`] which running
//! processes belong to the application and offer to close them and retry.

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::model::AppUpdate;

/// Timeout for the process listing command.
#[cfg(any(windows, target_os = "macos"))]
const LIST_TIMEOUT: Duration = Duration::from_secs(10);

/// Timeout for closing one process.
#[cfg(any(windows, target_os = "macos"))]
const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);

/// Pause after closing processes so they can release their files.
const CLOSE_GRACE: Duration = Duration::from_millis(600);

/// One process that keeps the application's files busy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blocker {
    /// Process name as reported by the operating system.
    pub name: String,
    /// Process identifier.
    pub pid: u32,
}

impl fmt::Display for Blocker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (pid {})", self.name, self.pid)
    }
}

/// Formats a list of blockers for a message.
pub fn describe(blockers: &[Blocker]) -> String {
    blockers
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Path whose contents belong to the application: bundle, executable directory
/// or install location.
fn app_root(update: &AppUpdate) -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    if let Some(bundle) = update.app.meta.bundle_path.as_ref() {
        return Some(bundle.clone());
    }
    if let Some(executable) = update.app.install.executable.as_ref()
        && let Some(parent) = executable.parent()
        && !parent.as_os_str().is_empty()
    {
        return Some(parent.to_path_buf());
    }
    update.app.install.location.clone()
}

/// Finds running processes whose executable lives inside the application.
pub fn detect(update: &AppUpdate) -> Vec<Blocker> {
    let Some(root) = app_root(update) else {
        return Vec::new();
    };
    detect_in(&root)
}

#[cfg(target_os = "macos")]
fn detect_in(root: &Path) -> Vec<Blocker> {
    use crate::providers::process::run_command;

    let output = match run_command("ps", &["-axo", "pid=,comm="], LIST_TIMEOUT) {
        Ok(output) if output.status.success() => output,
        _ => return Vec::new(),
    };
    let text = crate::text::decode_console(&output.stdout);
    parse_ps_output(&text, root, std::process::id())
}

/// Builds the PowerShell script that asks the Restart Manager which processes
/// use files below `root`.
#[cfg(windows)]
fn restart_manager_script(root: &Path, self_pid: u32) -> String {
    let escaped = root.to_string_lossy().replace('\'', "''");
    format!(
        r#"$ErrorActionPreference = 'SilentlyContinue'
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class ChipRm {{
  [StructLayout(LayoutKind.Sequential)]
  public struct FILETIME {{ public uint dwLowDateTime; public uint dwHighDateTime; }}
  [StructLayout(LayoutKind.Sequential)]
  public struct RM_UNIQUE_PROCESS {{ public int dwProcessId; public FILETIME ProcessStartTime; }}
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
  public struct RM_PROCESS_INFO {{
    public RM_UNIQUE_PROCESS Process;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst=256)] public string strAppName;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst=64)] public string strServiceShortName;
    public int ApplicationType; public uint AppStatus; public uint TSSessionId;
    [MarshalAs(UnmanagedType.Bool)] public bool bRestartable;
  }}
  [DllImport("rstrtmgr.dll", CharSet=CharSet.Unicode)]
  public static extern int RmStartSession(out uint handle, int flags, System.Text.StringBuilder key);
  [DllImport("rstrtmgr.dll")]
  public static extern int RmEndSession(uint handle);
  [DllImport("rstrtmgr.dll", CharSet=CharSet.Unicode)]
  public static extern int RmRegisterResources(uint handle, uint files, string[] paths, uint apps, RM_UNIQUE_PROCESS[] appList, uint services, string[] serviceNames);
  [DllImport("rstrtmgr.dll")]
  public static extern int RmGetList(uint handle, out uint needed, ref uint count, [In, Out] RM_PROCESS_INFO[] info, ref uint reasons);
}}
"@
$root = '{escaped}'
$selfPid = {self_pid}
$files = @(Get-ChildItem -LiteralPath $root -Recurse -File -Include *.exe,*.dll -ErrorAction SilentlyContinue | Select-Object -First 128 -ExpandProperty FullName)
if ($files.Count -eq 0) {{ exit 1 }}
$session = [uint32]0
$key = New-Object System.Text.StringBuilder 256
if ([ChipRm]::RmStartSession([ref]$session, 0, $key) -ne 0) {{ exit 1 }}
try {{
  if ([ChipRm]::RmRegisterResources($session, [uint32]$files.Count, $files, 0, $null, 0, $null) -ne 0) {{ exit 1 }}
  $needed = [uint32]0
  $count = [uint32]0
  $reasons = [uint32]0
  $rc = [ChipRm]::RmGetList($session, [ref]$needed, [ref]$count, $null, [ref]$reasons)
  if ($rc -eq 234) {{
    $count = $needed
    $apps = New-Object 'ChipRm+RM_PROCESS_INFO[]' $count
    $rc = [ChipRm]::RmGetList($session, [ref]$needed, [ref]$count, $apps, [ref]$reasons)
  }} else {{ $apps = @() }}
  if ($rc -ne 0) {{ exit 1 }}
  foreach ($app in $apps) {{
    $pidValue = $app.Process.dwProcessId
    if ($pidValue -ne $selfPid) {{
      $name = try {{ (Get-Process -Id $pidValue -ErrorAction Stop).ProcessName }} catch {{ $app.strAppName }}
      Write-Output ("{{0}}|{{1}}" -f $pidValue, $name)
    }}
  }}
}} finally {{ [void][ChipRm]::RmEndSession($session) }}
"#
    )
}

#[cfg(windows)]
fn detect_in(root: &Path) -> Vec<Blocker> {
    use base64::Engine as _;

    use crate::providers::process::run_command;

    let script = restart_manager_script(root, std::process::id());
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    let output = match run_command(
        "powershell",
        &["-NoProfile", "-NonInteractive", "-EncodedCommand", &encoded],
        LIST_TIMEOUT,
    ) {
        Ok(output) if output.status.success() => output,
        _ => return Vec::new(),
    };
    let text = crate::text::decode_console(&output.stdout);
    parse_ps_lines(&text, std::process::id())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn detect_in(_root: &Path) -> Vec<Blocker> {
    Vec::new()
}

/// Parses `ps -axo pid=,comm=` output, keeping processes inside `root`.
#[cfg(target_os = "macos")]
fn parse_ps_output(text: &str, root: &Path, self_pid: u32) -> Vec<Blocker> {
    let root = root.to_string_lossy();
    let root = root.trim_end_matches('/');
    if root.is_empty() {
        return Vec::new();
    }
    let mut blockers = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let Some((pid, comm)) = line.split_once(char::is_whitespace) else {
            continue;
        };
        let Ok(pid) = pid.parse::<u32>() else {
            continue;
        };
        if pid == self_pid {
            continue;
        }
        let comm = comm.trim();
        if comm.contains("/Contents/PlugIns/") || comm.contains("/Contents/XPCServices/") {
            continue;
        }
        let inside = comm
            .strip_prefix(root)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
        if !inside {
            continue;
        }
        let name = Path::new(comm).file_name().map_or_else(
            || comm.to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        if blockers
            .iter()
            .any(|blocker: &Blocker| blocker.pid == pid && blocker.name == name)
        {
            continue;
        }
        blockers.push(Blocker { name, pid });
    }
    blockers
}

/// Parses PowerShell `pid|name` lines produced by the Windows helper.
#[cfg(any(windows, test))]
fn parse_ps_lines(text: &str, self_pid: u32) -> Vec<Blocker> {
    let mut blockers = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let Some((pid, name)) = line.split_once('|') else {
            continue;
        };
        let Ok(pid) = pid.trim().parse::<u32>() else {
            continue;
        };
        if pid == self_pid || name.trim().is_empty() {
            continue;
        }
        blockers.push(Blocker {
            name: name.trim().to_owned(),
            pid,
        });
    }
    blockers
}

/// Asks the processes to close gracefully.
///
/// # Errors
/// Returns a description of processes that could not be signalled.
pub fn close(blockers: &[Blocker]) -> Result<(), String> {
    if blockers.is_empty() {
        return Ok(());
    }
    let mut errors = Vec::new();
    for blocker in blockers {
        let pid = blocker.pid.to_string();
        let result = close_one(&pid);
        if let Err(error) = result {
            errors.push(format!("{}: {error}", blocker.name));
        }
    }
    std::thread::sleep(CLOSE_GRACE);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

/// Signals one process by its decimal pid string.
#[cfg(target_os = "macos")]
fn close_one(pid: &str) -> Result<(), String> {
    use crate::providers::process::run_command;
    let output = run_command("/bin/kill", &["-TERM", pid], CLOSE_TIMEOUT)
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(crate::text::decode_console(&output.stderr)
            .trim()
            .to_owned())
    }
}

/// Signals one process by its decimal pid string.
#[cfg(windows)]
fn close_one(pid: &str) -> Result<(), String> {
    use crate::providers::process::run_command;
    let output = run_command("taskkill", &["/PID", pid, "/T"], CLOSE_TIMEOUT)
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(crate::text::decode_console(&output.stderr)
            .trim()
            .to_owned())
    }
}

/// Signals one process by its decimal pid string.
#[cfg(not(any(windows, target_os = "macos")))]
fn close_one(_pid: &str) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::parse_ps_lines;
    #[cfg(target_os = "macos")]
    use super::parse_ps_output;
    #[cfg(windows)]
    use super::restart_manager_script;

    #[cfg(target_os = "macos")]
    #[test]
    fn keeps_processes_inside_the_application_bundle() {
        let text = "\
  100 /Applications/Krita.app/Contents/MacOS/krita
  101 /Applications/Krita.app/Contents/Frameworks/helper
  102 /Applications/KritaOther.app/Contents/MacOS/krita
  103 /usr/bin/other
  104 /Applications/Krita.app
  105 /Applications/Krita.app/Contents/PlugIns/Finder.appex/Contents/MacOS/Finder
  106 /Applications/Krita.app/Contents/XPCServices/Helper.xpc/Contents/MacOS/Helper
";
        let blockers = parse_ps_output(text, std::path::Path::new("/Applications/Krita.app"), 100);
        assert_eq!(
            blockers
                .iter()
                .map(|blocker| (blocker.pid, blocker.name.as_str()))
                .collect::<Vec<_>>(),
            vec![(101, "helper"), (104, "Krita.app")]
        );
    }

    #[cfg(windows)]
    #[test]
    fn builds_a_restart_manager_script() {
        let script = restart_manager_script(std::path::Path::new(r"C:\Program Files\Krita"), 42);
        assert!(script.contains("RmStartSession"));
        assert!(script.contains("RmRegisterResources"));
        assert!(script.contains(r"C:\Program Files\Krita"));
        assert!(script.contains("$selfPid = 42"));
    }

    #[test]
    fn parses_windows_pid_name_lines() {
        let blockers = parse_ps_lines("123|krita\r\n456|explorer\r\n", 456);
        assert_eq!(blockers.len(), 1);
        assert_eq!(blockers[0].pid, 123);
        assert_eq!(blockers[0].name, "krita");
    }
}
