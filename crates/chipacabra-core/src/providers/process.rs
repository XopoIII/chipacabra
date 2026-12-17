//! Running provider commands with a timeout.
//!
//! Output is captured through pipes, so this is meant for commands that print
//! a bounded amount of text; a child flooding a pipe could block until the
//! timeout kills it.

use std::io::Read as _;
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::Duration;

use wait_timeout::ChildExt;

use super::ProviderError;

/// `CREATE_NO_WINDOW`: keeps child processes from flashing a console.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Runs a command with a timeout, capturing its output.
///
/// # Errors
/// Returns [`ProviderError`] when the command cannot be started or times out.
pub(crate) fn run_command(
    program: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<Output, ProviderError> {
    let mut command = Command::new(program);
    command.args(args);
    run(command, timeout)
}

/// Runs a prepared command with a timeout, capturing its output.
///
/// # Errors
/// Returns [`ProviderError`] when the command cannot be started or times out.
pub(crate) fn run(mut command: Command, timeout: Duration) -> Result<Output, ProviderError> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let program = command.get_program().to_string_lossy().into_owned();
    let mut child = command
        .spawn()
        .map_err(|error| ProviderError::Unavailable(format!("{program}: {error}")))?;
    // Drain both pipes on threads: commands such as `system_profiler -json`
    // or `brew info --json` print far more than a pipe buffer, and waiting
    // without reading would deadlock until the timeout kills them.
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let stdout_reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(pipe) = stdout_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut bytes);
        }
        bytes
    });
    let stderr_reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(pipe) = stderr_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut bytes);
        }
        bytes
    });
    let status = match child.wait_timeout(timeout) {
        Ok(Some(status)) => status,
        Ok(None) => {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stdout_reader.join();
            let _ = stderr_reader.join();
            return Err(ProviderError::Timeout);
        }
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stdout_reader.join();
            let _ = stderr_reader.join();
            return Err(ProviderError::Unavailable(error.to_string()));
        }
    };
    let stdout = stdout_reader.join().unwrap_or_default();
    let stderr = stderr_reader.join().unwrap_or_default();
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

/// Splits a profile argument string into arguments, honoring double quotes.
///
/// Whitespace outside quotes separates arguments. Inside quotes it is kept;
/// runs of backslashes before a quote follow the Windows rules (pairs become
/// literal backslashes, an odd trailing one escapes the quote).
pub(crate) fn split_args(input: &str) -> Vec<String> {
    let chars: Vec<char> = input.chars().collect();
    let mut args = Vec::new();
    let mut current = String::new();
    let mut started = false;
    let mut quoted = false;
    let mut index = 0;
    while index < chars.len() {
        let character = chars[index];
        if character == '\\' {
            let mut backslashes = 0;
            while index + backslashes < chars.len() && chars[index + backslashes] == '\\' {
                backslashes += 1;
            }
            if index + backslashes < chars.len() && chars[index + backslashes] == '"' {
                for _ in 0..backslashes / 2 {
                    current.push('\\');
                }
                if backslashes % 2 == 0 {
                    quoted = !quoted;
                } else {
                    current.push('"');
                }
                started = true;
                index += backslashes + 1;
                continue;
            }
            for _ in 0..backslashes {
                current.push('\\');
            }
            started = true;
            index += backslashes;
            continue;
        }
        if character == '"' {
            quoted = !quoted;
            started = true;
        } else if character.is_whitespace() && !quoted {
            if started {
                args.push(std::mem::take(&mut current));
                started = false;
            }
        } else {
            current.push(character);
            started = true;
        }
        index += 1;
    }
    if started {
        args.push(current);
    }
    args
}

#[cfg(test)]
mod tests {
    use super::split_args;

    fn split(input: &str) -> Vec<String> {
        split_args(input)
    }

    #[test]
    fn splits_plain_arguments_on_whitespace() {
        assert_eq!(split("/S  /NORESTART"), ["/S", "/NORESTART"]);
        assert_eq!(split("   "), Vec::<String>::new());
    }

    #[test]
    fn keeps_quoted_spaces_in_one_argument() {
        assert_eq!(
            split(r#"/DIR="C:\Program Files\App" /S"#),
            [r"/DIR=C:\Program Files\App", "/S"]
        );
    }

    #[test]
    fn handles_escaped_quotes_and_backslashes() {
        assert_eq!(split(r#"/name="a \"b\"" /S"#), [r#"/name=a "b""#, "/S"]);
        assert_eq!(
            split(r#"/DIR="C:\Program Files\App\\""#),
            [r"/DIR=C:\Program Files\App\"]
        );
        assert_eq!(split(r"a\\b"), [r"a\\b"]);
    }
}
