//! Running provider commands with a timeout.
//!
//! Output is captured through pipes, so this is meant for commands that print
//! a bounded amount of text; a child flooding a pipe could block until the
//! timeout kills it.

use std::io::Read;
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use wait_timeout::ChildExt;

use super::ProviderError;

/// `CREATE_NO_WINDOW`: keeps child processes from flashing a console.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Event delivered to an observed command while it is running.
pub(crate) enum ProcessEvent<'a> {
    /// A chunk arrived from stdout or stderr.
    Output {
        /// Raw bytes as read from the pipe.
        bytes: &'a [u8],
    },
    /// The process produced no output for one polling interval.
    Tick,
}

/// Runs a command while reporting output chunks and idle ticks.
///
/// `timeout` still bounds the whole run, exactly like [`run`].
///
/// # Errors
/// Returns [`ProviderError`] when the command cannot be started or times out.
pub(crate) fn run_observed<F>(
    mut command: Command,
    timeout: Duration,
    mut observer: F,
) -> Result<Output, ProviderError>
where
    F: FnMut(ProcessEvent<'_>),
{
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
    let (sender, receiver) = mpsc::channel::<(bool, Vec<u8>)>();
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let stdout_sender = sender.clone();
    let stdout_thread = thread::spawn(move || pump(stdout_pipe, false, stdout_sender));
    let stderr_thread = thread::spawn(move || pump(stderr_pipe, true, sender));
    let started = Instant::now();
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let mut status = None;
    loop {
        if crate::cancel::is_requested() {
            terminate(&mut child);
            let _ = stdout_thread.join();
            let _ = stderr_thread.join();
            return Err(ProviderError::Cancelled);
        }
        let elapsed = started.elapsed();
        if elapsed >= timeout {
            terminate(&mut child);
            let _ = stdout_thread.join();
            let _ = stderr_thread.join();
            return Err(ProviderError::Timeout);
        }
        let wait = Duration::from_millis(100).min(timeout.saturating_sub(elapsed));
        match receiver.recv_timeout(wait) {
            Ok((is_stderr, bytes)) => {
                if is_stderr {
                    stderr.extend_from_slice(&bytes);
                } else {
                    stdout.extend_from_slice(&bytes);
                }
                observer(ProcessEvent::Output { bytes: &bytes });
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                observer(ProcessEvent::Tick);
                if status.is_none()
                    && let Ok(Some(exited)) = child.try_wait()
                {
                    status = Some(exited);
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let status = match status {
        Some(status) => status,
        None => child.wait().map_err(|error| {
            ProviderError::Unavailable(format!("{program}: waiting failed: {error}"))
        })?,
    };
    let _ = stdout_thread.join();
    let _ = stderr_thread.join();
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

/// Kills a child process and its process tree, then reaps it.
fn terminate(child: &mut std::process::Child) {
    #[cfg(windows)]
    {
        let pid = child.id().to_string();
        let _ = Command::new("taskkill")
            .args(["/PID", &pid, "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Copies one pipe into the observation channel until it closes.
fn pump<R: Read>(pipe: Option<R>, stderr: bool, sender: mpsc::Sender<(bool, Vec<u8>)>) {
    let Some(mut pipe) = pipe else {
        return;
    };
    let mut buffer = [0u8; 8192];
    loop {
        match pipe.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(read) => {
                if sender.send((stderr, buffer[..read].to_vec())).is_err() {
                    break;
                }
            }
        }
    }
}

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
    let started = Instant::now();
    let status = loop {
        if crate::cancel::is_requested() {
            terminate(&mut child);
            let _ = stdout_reader.join();
            let _ = stderr_reader.join();
            return Err(ProviderError::Cancelled);
        }
        let elapsed = started.elapsed();
        if elapsed >= timeout {
            terminate(&mut child);
            let _ = stdout_reader.join();
            let _ = stderr_reader.join();
            return Err(ProviderError::Timeout);
        }
        let wait = Duration::from_millis(100).min(timeout.saturating_sub(elapsed));
        match child.wait_timeout(wait) {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(error) => {
                terminate(&mut child);
                let _ = stdout_reader.join();
                let _ = stderr_reader.join();
                return Err(ProviderError::Unavailable(error.to_string()));
            }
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
