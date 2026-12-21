//! Host command execution, executable lookup and HTTP helpers for ecosystems.

#[cfg(windows)]
use std::path::Path;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::Duration;

use crate::providers::ProviderError;
use crate::providers::process::{run, run_command};

/// Timeout for read-only ecosystem queries.
pub(crate) const CHECK_TIMEOUT: Duration = Duration::from_secs(120);

/// Timeout for local inventory commands.
pub(crate) const QUERY_TIMEOUT: Duration = Duration::from_secs(30);

/// Timeout for updating one ecosystem package.
pub(crate) const UPDATE_TIMEOUT: Duration = Duration::from_mins(15);

/// Timeout for one metadata HTTP request.
pub(crate) const HTTP_TIMEOUT: Duration = Duration::from_secs(20);

/// Runs `program` directly, treating a missing executable as `None`.
pub(crate) fn run_optional(
    program: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<Option<Output>, ProviderError> {
    match run_command(program, args, timeout) {
        Ok(output) => Ok(Some(output)),
        Err(ProviderError::Unavailable(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Runs a resolved tool path, using `cmd /C` for Windows script shims.
pub(crate) fn run_tool(
    program: &Path,
    args: &[&str],
    timeout: Duration,
) -> Result<Option<Output>, ProviderError> {
    #[cfg(windows)]
    let mut command = {
        let mut command = Command::new("cmd");
        command.arg("/C").arg(program);
        command
    };
    #[cfg(not(windows))]
    let mut command = {
        let mut command = Command::new(program);
        command.args(args);
        command
    };
    #[cfg(windows)]
    command.args(args);
    match run(command, timeout) {
        Ok(output) => Ok(Some(output)),
        Err(ProviderError::Unavailable(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Builds a command failure error with stderr preferred over stdout.
pub(crate) fn failed(program: &str, output: &Output) -> ProviderError {
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    let detail = if stderr.is_empty() {
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    } else {
        stderr
    };
    ProviderError::CommandFailed {
        program: program.to_owned(),
        status: output.status.to_string(),
        stderr: detail,
    }
}

/// Captures stdout as text.
pub(crate) fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// Finds an executable on `PATH`, honoring `PATHEXT` on Windows.
pub(crate) fn find_program(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    #[cfg(windows)]
    let names: Vec<String> = if Path::new(name).extension().is_some() {
        vec![name.to_owned()]
    } else {
        let pathext = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_owned());
        let mut extensions: Vec<String> = pathext
            .split(';')
            .filter(|extension| !extension.is_empty())
            .map(str::to_ascii_lowercase)
            .collect();
        if !extensions.iter().any(|extension| extension == ".cmd") {
            extensions.push(".cmd".to_owned());
        }
        extensions
            .into_iter()
            .map(|extension| format!("{name}{extension}"))
            .collect()
    };
    #[cfg(not(windows))]
    let names: Vec<String> = vec![name.to_owned()];
    for dir in std::env::split_paths(&path) {
        for candidate in &names {
            let path = dir.join(candidate);
            if path.is_file() {
                return Some(path);
            }
        }
    }
    None
}

/// Fetches a UTF-8 HTTP document with a bounded timeout.
pub(crate) fn get_text(url: &str, timeout: Duration) -> Result<String, String> {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let mut response = agent
        .get(url)
        .header("User-Agent", "chipacabra")
        .call()
        .map_err(|error| error.to_string())?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("HTTP {}", status.as_u16()));
    }
    response
        .body_mut()
        .read_to_string()
        .map_err(|error| error.to_string())
}

/// Quotes a value as one POSIX shell word.
pub(crate) fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::shell_quote;

    #[test]
    fn quotes_shell_words() {
        assert_eq!(shell_quote("plain"), "'plain'");
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
    }
}
