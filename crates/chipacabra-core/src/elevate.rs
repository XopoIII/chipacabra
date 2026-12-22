//! Running a PowerShell script elevated through one UAC prompt.
//!
//! The elevated script writes its captured output to a temporary result file;
//! cancellation of the UAC prompt is reported as an error.

use std::time::Duration;

#[cfg(windows)]
use base64::Engine as _;

/// Runs `script` in an elevated PowerShell process and returns its stdout.
///
/// The script is wrapped so uncaught exceptions become an error string. On
/// non-Windows platforms this always fails.
///
/// # Errors
/// Returns a message when elevation is unavailable or cancelled, the script
/// times out or it throws.
#[cfg(any(windows, test))]
pub(crate) fn run_script(script: &str, timeout: Duration) -> Result<String, String> {
    #[cfg(windows)]
    {
        run_script_windows(script, timeout)
    }
    #[cfg(not(windows))]
    {
        let _ = (script, timeout);
        Err("elevation is only available on Windows".to_owned())
    }
}

/// Windows implementation of [`run_script`].
#[cfg(windows)]
fn run_script_windows(script: &str, timeout: Duration) -> Result<String, String> {
    let dir = unique_dir()?;
    let result_path = dir.join("result.json");
    let result_literal = ps_literal(&result_path);
    let wrapped = [
        "$ProgressPreference = 'SilentlyContinue'",
        &format!("$resultPath = '{result_literal}'"),
        "$result = [ordered]@{ ok = $true; output = ''; error = '' }",
        "try {",
        "  $result.output = (& {",
        script,
        "  } 2>&1 | Out-String)",
        "} catch {",
        "  $result.ok = $false",
        "  $result.error = $_.Exception.Message",
        "}",
        "$json = $result | ConvertTo-Json -Depth 5",
        "[IO.File]::WriteAllText($resultPath, $json, (New-Object System.Text.UTF8Encoding($false)))",
        "if ($result.ok) { exit 0 } else { exit 1 }",
        "",
    ]
    .join("\n");
    let encoded = encode_utf16le(&wrapped);
    let outer = elevated_start_command(&encoded);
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
        crate::providers::ProviderError::Timeout => "elevated helper timed out".to_owned(),
        other => format!("cannot start elevated helper: {other}"),
    })?;
    let parsed = std::fs::read_to_string(&result_path)
        .ok()
        .and_then(|text| serde_json::from_str::<ScriptResult>(&text).ok());
    let _ = std::fs::remove_dir_all(&dir);
    if let Some(result) = parsed {
        if result.ok {
            return Ok(result.output);
        }
        return Err(result.error);
    }
    let detail = crate::text::decode_console(&output.stderr)
        .trim()
        .to_owned();
    if output.status.code() == Some(1223) {
        Err("administrator authorisation was cancelled".to_owned())
    } else if detail.is_empty() {
        Err("the elevated helper did not return a result".to_owned())
    } else {
        Err(format!("the elevated helper failed: {detail}"))
    }
}

/// Builds the outer PowerShell command that launches an encoded script elevated
/// and hidden.
#[cfg(windows)]
pub(crate) fn elevated_start_command(encoded_script: &str) -> String {
    format!(
        "try {{ $p = Start-Process -FilePath 'powershell.exe' -ArgumentList @('-WindowStyle','Hidden','-NoProfile','-NonInteractive','-ExecutionPolicy','Bypass','-EncodedCommand','{encoded_script}') -Verb RunAs -WindowStyle Hidden -Wait -PassThru; exit $p.ExitCode }} catch {{ Write-Error $_.Exception.Message; exit 1223 }}"
    )
}

/// Failure while starting an elevated helper process.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ElevateError {
    /// The user declined the UAC prompt.
    #[error("administrator authorisation was cancelled")]
    Cancelled,
    /// The elevated process did not finish in time.
    #[error("elevated process timed out")]
    Timeout,
    /// The elevated process could not be started or the helper failed.
    #[error("{0}")]
    Failed(String),
}

/// Starts `program` elevated with `args`, hidden, and waits for it to exit.
///
/// The whole call is one UAC prompt. The returned output belongs to the outer
/// PowerShell process; the helper reports its own progress through files.
///
/// # Errors
/// Returns [`ElevateError::Cancelled`] when UAC is declined,
/// [`ElevateError::Timeout`] when the process outlives `timeout`, and
/// [`ElevateError::Failed`] for other launch failures.
pub fn run_program_elevated(
    program: &std::path::Path,
    args: &[String],
    timeout: Duration,
) -> Result<std::process::Output, ElevateError> {
    #[cfg(windows)]
    {
        let outer = program_start_command(program, args);
        let encoded = encode_utf16le(&outer);
        let output = crate::providers::process::run_command(
            "powershell.exe",
            &[
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-EncodedCommand",
                &encoded,
            ],
            timeout,
        )
        .map_err(|error| match error {
            crate::providers::ProviderError::Timeout => ElevateError::Timeout,
            other => ElevateError::Failed(format!("cannot start elevated helper: {other}")),
        })?;
        if output.status.code() == Some(1223) {
            return Err(ElevateError::Cancelled);
        }
        Ok(output)
    }
    #[cfg(not(windows))]
    {
        let _ = (program, args, timeout);
        Err(ElevateError::Failed(
            "elevation is only available on Windows".to_owned(),
        ))
    }
}

/// Builds the PowerShell command that starts `program` elevated with quoted
/// arguments and waits for its exit code.
#[cfg(windows)]
fn program_start_command(program: &std::path::Path, args: &[String]) -> String {
    let program_literal = program.to_string_lossy().replace('\'', "''");
    let argument_list = args
        .iter()
        .map(|arg| quote_windows_arg(arg))
        .collect::<Vec<_>>()
        .join(" ");
    let argument_literal = argument_list.replace('\'', "''");
    format!(
        "try {{ $p = Start-Process -FilePath '{program_literal}' -ArgumentList '{argument_literal}' -Verb RunAs -WindowStyle Hidden -Wait -PassThru; exit $p.ExitCode }} catch {{ Write-Error $_.Exception.Message; exit 1223 }}"
    )
}

/// Quotes one argument for a Windows command line inside PowerShell.
#[cfg(windows)]
fn quote_windows_arg(arg: &str) -> String {
    let mut quoted = String::with_capacity(arg.len() + 2);
    quoted.push('"');
    let mut backslashes = 0usize;
    for character in arg.chars() {
        match character {
            '\\' => backslashes += 1,
            '"' => {
                for _ in 0..=backslashes {
                    quoted.push('\\');
                }
                backslashes = 0;
                quoted.push('"');
            }
            other => {
                while backslashes > 0 {
                    quoted.push('\\');
                    backslashes -= 1;
                }
                quoted.push(other);
            }
        }
    }
    while backslashes > 0 {
        quoted.push('\\');
        backslashes -= 1;
    }
    quoted.push('"');
    quoted
}

/// Result JSON written by the elevated wrapper.
#[cfg(windows)]
#[derive(Debug, serde::Deserialize)]
struct ScriptResult {
    ok: bool,
    #[serde(default)]
    output: String,
    #[serde(default)]
    error: String,
}

/// A unique temporary directory for one elevated run.
#[cfg(windows)]
fn unique_dir() -> Result<std::path::PathBuf, String> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let dir = std::env::temp_dir().join(format!(
        "chipacabra-elevated-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).map_err(|error| format!("cannot create temp dir: {error}"))?;
    Ok(dir)
}

/// Quotes a path for a PowerShell single-quoted string.
#[cfg(windows)]
fn ps_literal(path: &std::path::Path) -> String {
    path.to_string_lossy().replace('\'', "''")
}

/// Encodes text as UTF-16LE base64 for PowerShell `-EncodedCommand`.
#[cfg(windows)]
fn encode_utf16le(text: &str) -> String {
    let bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

#[cfg(test)]
mod tests {
    #[cfg(windows)]
    #[test]
    fn elevated_start_command_hides_powershell_window() {
        let command = super::elevated_start_command("AAAA");
        assert!(command.contains("-Verb RunAs -WindowStyle Hidden"));
        assert!(command.contains("'-WindowStyle','Hidden','-NoProfile'"));
    }

    #[cfg(windows)]
    #[test]
    fn program_start_command_quotes_program_and_arguments() {
        use super::{program_start_command, quote_windows_arg};
        let command = program_start_command(
            std::path::Path::new(r"C:\Program Files\App\app.exe"),
            &[
                "--elevated-install".to_owned(),
                r"C:\Temp with spaces\job.json".to_owned(),
            ],
        );
        assert!(command.contains("-Verb RunAs -WindowStyle Hidden"));
        assert!(command.contains(r"-FilePath 'C:\Program Files\App\app.exe'"));
        assert!(command.contains(r#""--elevated-install" "C:\Temp with spaces\job.json""#));
        assert_eq!(quote_windows_arg(r"C:\a b"), r#""C:\a b""#);
    }

    #[cfg(not(windows))]
    #[test]
    fn fails_on_non_windows() {
        let error = super::run_script("Write-Output ok", std::time::Duration::from_secs(1))
            .expect_err("elevation is unavailable");
        assert!(error.contains("only available on Windows"));
    }
}
