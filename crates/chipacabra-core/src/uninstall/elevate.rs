//! Elevated Windows uninstall/cleanup helper.
//!
//! Machine-wide MSI products and files under `Program Files` need administrator
//! rights. Instead of calling Win32 APIs directly (the crate denies `unsafe`),
//! one PowerShell script is started through `Start-Process -Verb RunAs`, which
//! shows a single UAC prompt. The script runs the uninstaller, deletes the
//! machine-wide registry key and directories, and writes a JSON result that is
//! read back by the caller.

use std::path::PathBuf;
#[cfg(windows)]
use std::time::Duration;

#[cfg(any(windows, test))]
use base64::Engine as _;
use serde::{Deserialize, Serialize};

use super::UninstallError;

/// Work handed to the elevated helper.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct ElevatedJob {
    /// Uninstaller program, when one should run.
    pub program: Option<String>,
    /// Arguments for the uninstaller.
    pub args: Vec<String>,
    /// Whether the program is `msiexec` (unknown-product fallback applies).
    pub msi: bool,
    /// Machine-wide registry key to delete after the uninstaller.
    pub registry_key: Option<String>,
    /// Paths that require administrator rights to delete.
    pub paths: Vec<String>,
}

/// Structured result written by the elevated helper.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ElevatedOutcome {
    /// Whether the uninstaller succeeded (or the MSI unknown-product fallback
    /// applied and cleanup could run).
    pub success: bool,
    /// Exit code of the uninstaller, when one ran.
    pub code: Option<i32>,
    /// Error text captured from the uninstaller when it failed.
    #[serde(default)]
    pub error: String,
    /// Paths that the helper deleted.
    #[serde(default)]
    pub removed_paths: Vec<String>,
    /// Registry keys that the helper deleted.
    #[serde(default)]
    pub removed_registry_keys: Vec<String>,
    /// Best-effort cleanup warnings.
    #[serde(default)]
    pub warnings: Vec<String>,
}

/// PowerShell body that runs elevated and writes the JSON result.
#[cfg(windows)]
const SCRIPT: &str = r#"function Remove-PathWithRetry {
  param([string]$Path)
  $deadline = (Get-Date).AddSeconds(12)
  while ($true) {
    if (-not (Test-Path -LiteralPath $Path)) { return $false }
    try {
      Remove-Item -LiteralPath $Path -Recurse -Force -ErrorAction Stop
      return $true
    } catch {
      if ((Get-Date) -ge $deadline) { throw }
      Start-Sleep -Milliseconds 500
    }
  }
}
$ErrorActionPreference = 'Stop'
$jobPath = '__JOB__'
$resultPath = '__RESULT__'
$job = Get-Content -Raw -LiteralPath $jobPath | ConvertFrom-Json
$result = [ordered]@{
  success = $true
  code = $null
  error = ''
  removed_paths = @()
  removed_registry_keys = @()
  warnings = @()
}
try {
  if ($job.program) {
    $arguments = @($job.args | ForEach-Object { [string]$_ })
    $code = $null
    $previousPreference = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
      $output = & $job.program @arguments 2>&1 | Out-String
      $code = $LASTEXITCODE
    } finally {
      $ErrorActionPreference = $previousPreference
    }
    if ($null -ne $code) { $result.code = [int]$code }
    if ($null -eq $code -or $code -ne 0) {
      if ($job.msi -and $code -eq 1605) {
        $result.warnings += 'Windows Installer did not find the registered product; removed the files and uninstall entry directly'
      } elseif ($code -eq 3010) {
        $result.warnings += 'A restart is required to finish the uninstall'
      } else {
        $result.success = $false
        if ($null -eq $code) {
          $result.error = 'program did not return an exit code'
        } else {
          $result.error = "exit code $code"
        }
        if ($output.Trim()) { $result.error += ': ' + $output.Trim() }
      }
    }
  }
  if ($result.success) {
    if ($job.registry_key) {
      & reg.exe query $job.registry_key *> $null
      if ($LASTEXITCODE -eq 0) {
        & reg.exe delete $job.registry_key /f *> $null
        if ($LASTEXITCODE -eq 0) {
          $result.removed_registry_keys += $job.registry_key
        } else {
          $result.warnings += "cannot delete registry key $($job.registry_key)"
        }
      }
    }
    foreach ($path in @($job.paths)) {
      if ($path -and (Test-Path -LiteralPath $path)) {
        try {
          if (Remove-PathWithRetry -Path $path) {
            $result.removed_paths += $path
          }
        } catch {
          $result.warnings += "cannot remove ${path}: $($_.Exception.Message)"
        }
      }
    }
  }
} catch {
  $result.success = $false
  $result.error = $_.Exception.Message
}
$json = $result | ConvertTo-Json -Depth 5
[IO.File]::WriteAllText($resultPath, $json, (New-Object System.Text.UTF8Encoding($false)))
if ($result.success) { exit 0 } else { exit 1 }
"#;

/// Runs the elevated helper on Windows.
///
/// # Errors
/// Returns [`UninstallError`] when the elevation prompt is cancelled, the
/// helper times out or its result cannot be read.
#[cfg(windows)]
pub(crate) fn run(job: &ElevatedJob, timeout: Duration) -> Result<ElevatedOutcome, UninstallError> {
    let dir = unique_dir()?;
    let job_path = dir.join("job.json");
    let result_path = dir.join("result.json");
    let job_json = serde_json::to_vec(job).map_err(|error| {
        UninstallError::Unavailable(format!("cannot serialize elevation job: {error}"))
    })?;
    std::fs::write(&job_path, job_json).map_err(|error| {
        UninstallError::Unavailable(format!("cannot write elevation job: {error}"))
    })?;
    let script = SCRIPT
        .replace("__JOB__", &ps_literal(&job_path))
        .replace("__RESULT__", &ps_literal(&result_path));
    let script_encoded = encode_utf16le(&script);
    let outer = format!(
        "try {{ $p = Start-Process -FilePath 'powershell.exe' -ArgumentList @('-NoProfile','-NonInteractive','-ExecutionPolicy','Bypass','-EncodedCommand','{script_encoded}') -Verb RunAs -Wait -PassThru; exit $p.ExitCode }} catch {{ Write-Error $_.Exception.Message; exit 1223 }}"
    );
    let outer_encoded = encode_utf16le(&outer);
    let output = crate::providers::process::run_command(
        "powershell.exe",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-EncodedCommand",
            &outer_encoded,
        ],
        timeout,
    )
    .map_err(|error| match error {
        crate::providers::ProviderError::Timeout => UninstallError::Timeout,
        other => UninstallError::Unavailable(format!("cannot start elevated helper: {other}")),
    })?;
    let result = std::fs::read_to_string(&result_path)
        .ok()
        .and_then(|text| serde_json::from_str::<ElevatedOutcome>(&text).ok());
    let _ = std::fs::remove_dir_all(&dir);
    if let Some(outcome) = result {
        return Ok(outcome);
    }
    let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    let detail = if detail.is_empty() {
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    } else {
        detail
    };
    let reason = if output.status.code() == Some(1223) {
        "administrator authorisation was cancelled".to_owned()
    } else if detail.is_empty() {
        "the elevated helper did not return a result".to_owned()
    } else {
        format!("the elevated helper failed: {detail}")
    };
    Err(UninstallError::Unavailable(reason))
}

/// A unique temporary directory for one elevated helper run.
#[cfg(windows)]
fn unique_dir() -> Result<PathBuf, UninstallError> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let dir =
        std::env::temp_dir().join(format!("chipacabra-elevate-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&dir)
        .map_err(|error| UninstallError::Unavailable(format!("cannot create temp dir: {error}")))?;
    Ok(dir)
}

/// Encodes text as UTF-16LE base64 for PowerShell `-EncodedCommand`.
#[cfg(any(windows, test))]
fn encode_utf16le(text: &str) -> String {
    let bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// Quotes a path for use inside a PowerShell single-quoted string.
#[cfg(windows)]
fn ps_literal(path: &Path) -> String {
    path.to_string_lossy().replace('\'', "''")
}

/// Appends a human-readable explanation for an uninstaller failure.
pub(crate) fn explain_msi_code(code: i32) -> Option<&'static str> {
    match code {
        1602 => Some("the user cancelled the installation"),
        1605 => Some("the product is not registered with Windows Installer"),
        1618 => Some("another installation is already in progress"),
        1603 => Some("a fatal error occurred during installation"),
        _ => None,
    }
}

use std::path::Path;

use super::{
    Environment, System, UNINSTALL_TIMEOUT, cleanup_shortcuts, cleanup_temp, command_failed, plan,
};
use crate::model::{InstallSource, InstalledApp};

/// Whether a program is `msiexec`.
pub(super) fn is_msiexec(program: &str) -> bool {
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program);
    name.eq_ignore_ascii_case("msiexec") || name.eq_ignore_ascii_case("msiexec.exe")
}

/// The install directory to clean, including a parent derived from the
/// uninstaller path when `InstallLocation` is missing.
pub(super) fn cleanup_location(
    app: &InstalledApp,
    planned: Option<&plan::CommandPlan>,
    env: &Environment,
) -> Option<PathBuf> {
    if app.source == InstallSource::AppxPackage {
        return None;
    }
    if let Some(location) = &app.install.location
        && location.exists()
    {
        return Some(location.clone());
    }
    let mut candidates = Vec::new();
    if let Some(program) = planned {
        candidates.push(PathBuf::from(&program.program));
    }
    if let Some(executable) = &app.install.executable {
        candidates.push(executable.clone());
    }
    if let Some(info) = &app.uninstall {
        for command in [Some(info.command.as_str()), info.quiet_command.as_deref()]
            .into_iter()
            .flatten()
        {
            if let Some(program) = crate::providers::process::split_args(command)
                .into_iter()
                .next()
            {
                candidates.push(PathBuf::from(program));
            }
        }
    }
    for candidate in candidates {
        let Some(parent) = candidate.parent() else {
            continue;
        };
        if parent.is_dir() && plan::is_safe_install_location(parent, &env.install_roots) {
            return Some(parent.to_path_buf());
        }
    }
    None
}

/// Whether the flow touches machine-wide resources and should run elevated.
pub(super) fn needs_elevation(
    app: &InstalledApp,
    planned: Option<&plan::CommandPlan>,
    location: Option<&Path>,
    env: &Environment,
) -> bool {
    let machine_key = registry_key_for(app).is_some_and(|key| key_is_machine_wide(&key));
    let admin_location = location.is_some_and(|path| {
        !env.admin_roots.is_empty() && plan::is_safe_install_location(path, &env.admin_roots)
    });
    let admin_program = planned.is_some_and(|plan| {
        let program = Path::new(&plan.program);
        program.parent().is_some_and(|parent| {
            !env.admin_roots.is_empty() && plan::is_safe_install_location(parent, &env.admin_roots)
        })
    });
    machine_key || admin_location || admin_program
}

/// Whether a registry key lives in the machine-wide HKLM hive.
fn key_is_machine_wide(key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    upper.starts_with("HKLM\\") || upper.starts_with("HKEY_LOCAL_MACHINE\\")
}

/// Runs the uninstaller and privileged cleanup in one elevated helper call.
pub(super) fn uninstall_elevated_in(
    app: &InstalledApp,
    env: &Environment,
    planned: Option<&plan::CommandPlan>,
    location: Option<PathBuf>,
    system: &mut dyn System,
) -> Result<super::UninstallOutcome, UninstallError> {
    let registry_key = registry_key_for(app).filter(|key| key_is_machine_wide(key));
    let elevation_paths: Vec<String> = location
        .as_deref()
        .filter(|path| {
            !env.admin_roots.is_empty() && plan::is_safe_install_location(path, &env.admin_roots)
        })
        .map_or_else(Vec::new, |path| vec![path.display().to_string()]);
    let job = ElevatedJob {
        program: planned.map(|plan| plan.program.clone()),
        args: planned.map_or_else(Vec::new, |plan| plan.args.clone()),
        msi: planned.is_some_and(|plan| is_msiexec(&plan.program)),
        registry_key,
        paths: elevation_paths,
    };
    // A job with no program only removes leftovers (orphan cleanup).
    let result = system.run_elevated(&job, UNINSTALL_TIMEOUT)?;
    let mut outcome = super::UninstallOutcome {
        command: planned.map(plan::CommandPlan::display),
        removed_paths: result
            .removed_paths
            .into_iter()
            .map(PathBuf::from)
            .collect(),
        removed_registry_keys: result.removed_registry_keys,
        ..super::UninstallOutcome::default()
    };
    outcome.warnings.extend(result.warnings);
    if !result.success {
        let program = planned.map_or_else(|| "elevated helper".to_owned(), |p| p.program.clone());
        return Err(command_failed(&program, result.code, &result.error));
    }
    let candidates = plan::name_candidates(&app.name);
    cleanup_temp(env, &candidates, &mut outcome, &mut None);
    cleanup_shortcuts(env, &candidates, &mut outcome, &mut None);
    Ok(outcome)
}

/// The uninstall registry key recorded on the application.
pub(super) fn registry_key_for(app: &InstalledApp) -> Option<String> {
    app.uninstall
        .as_ref()
        .map(|info| info.key.as_str())
        .filter(|key| !key.is_empty())
        .or_else(|| app.entry_id.as_str().strip_prefix("windows-registry:"))
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::{ElevatedJob, ElevatedOutcome, encode_utf16le, explain_msi_code};

    #[test]
    fn encodes_utf16le_for_powershell() {
        assert_eq!(encode_utf16le("A"), "QQA=");
    }

    #[test]
    fn round_trips_job_and_outcome_json() {
        let job = ElevatedJob {
            program: Some("msiexec".to_owned()),
            args: vec!["/x".to_owned(), "{X}".to_owned()],
            msi: true,
            registry_key: Some(r"HKLM\Software\Vendor\App".to_owned()),
            paths: vec![r"C:\Program Files\App".to_owned()],
        };
        let text = serde_json::to_string(&job).expect("job serializes");
        let parsed: ElevatedJob = serde_json::from_str(&text).expect("job parses");
        assert_eq!(parsed.program.as_deref(), Some("msiexec"));
        let outcome: ElevatedOutcome =
            serde_json::from_str(r#"{"success":true,"code":0}"#).expect("outcome parses");
        assert!(outcome.success);
        assert_eq!(outcome.code, Some(0));
    }

    #[test]
    fn explains_common_msi_codes() {
        assert!(explain_msi_code(1605).is_some_and(|text| text.contains("not registered")));
        assert!(explain_msi_code(9999).is_none());
    }

    #[cfg(windows)]
    fn run_script_direct(name: &str, job: &ElevatedJob) -> ElevatedOutcome {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let dir = std::env::temp_dir().join(format!(
            "chipacabra-elevate-test-{name}-{}-{stamp}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("temp dir creates");
        let job_path = dir.join("job.json");
        let result_path = dir.join("result.json");
        std::fs::write(&job_path, serde_json::to_vec(job).expect("job serializes"))
            .expect("job writes");
        let script = super::SCRIPT
            .replace("__JOB__", &super::ps_literal(&job_path))
            .replace("__RESULT__", &super::ps_literal(&result_path));
        let encoded = encode_utf16le(&script);
        crate::providers::process::run_command(
            "powershell.exe",
            &[
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-EncodedCommand",
                &encoded,
            ],
            std::time::Duration::from_secs(30),
        )
        .expect("powershell runs");
        let text = std::fs::read_to_string(&result_path).expect("result writes");
        let outcome: ElevatedOutcome = serde_json::from_str(&text).expect("result parses");
        let _ = std::fs::remove_dir_all(&dir);
        outcome
    }

    #[cfg(windows)]
    #[test]
    fn elevated_script_ignores_stderr_when_uninstaller_succeeds() {
        let job = ElevatedJob {
            program: Some("cmd.exe".to_owned()),
            args: vec![
                "/d".to_owned(),
                "/c".to_owned(),
                "echo oops 1>&2 & exit /b 0".to_owned(),
            ],
            ..ElevatedJob::default()
        };
        let outcome = run_script_direct("stderr-zero", &job);
        assert!(
            outcome.success,
            "stderr with exit code 0 must succeed: {outcome:?}"
        );
        assert_eq!(outcome.code, Some(0));
        assert_eq!(outcome.error, "");
    }

    #[cfg(windows)]
    #[test]
    fn elevated_script_reports_nonzero_exit_code_and_output() {
        let job = ElevatedJob {
            program: Some("cmd.exe".to_owned()),
            args: vec![
                "/d".to_owned(),
                "/c".to_owned(),
                "echo boom 1>&2 & exit /b 5".to_owned(),
            ],
            ..ElevatedJob::default()
        };
        let outcome = run_script_direct("stderr-error", &job);
        assert!(!outcome.success);
        assert_eq!(outcome.code, Some(5));
        assert!(outcome.error.contains("exit code 5"));
        assert!(outcome.error.contains("boom"));
    }
}
