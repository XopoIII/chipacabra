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
    let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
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

    #[cfg(not(windows))]
    #[test]
    fn fails_on_non_windows() {
        let error = super::run_script("Write-Output ok", std::time::Duration::from_secs(1))
            .expect_err("elevation is unavailable");
        assert!(error.contains("only available on Windows"));
    }
}
