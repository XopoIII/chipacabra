//! macOS administrator authorisation, using Touch ID when `sudo` is set up for it.
//!
//! `osascript ... with administrator privileges` uses Authorization Services,
//! which ignores `/etc/pam.d/sudo_local`. When Touch ID for `sudo` is enabled we
//! run the privileged command through `sudo` in a pseudo-terminal instead, so
//! `pam_tid.so` can authenticate the user. If that path is unavailable or the
//! user cancels it before the command starts, the password prompt remains as a
//! fallback.

use std::fs;
use std::io::Read;
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use wait_timeout::ChildExt as _;

use crate::providers::ProviderError;
use crate::providers::process::{run, run_command};

/// Path to the local `sudo` PAM override.
const SUDO_LOCAL: &str = "/etc/pam.d/sudo_local";
/// Path to Apple's template for the local `sudo` PAM override.
const SUDO_LOCAL_TEMPLATE: &str = "/etc/pam.d/sudo_local.template";

/// Availability of Touch ID and whether `sudo` is configured to use it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TouchIdStatus {
    /// Whether this Mac has enrolled Touch ID hardware.
    pub available: bool,
    /// Whether `pam_tid.so` is active in `/etc/pam.d/sudo_local`.
    pub enabled: bool,
}

/// Whether macOS currently grants this process Full Disk Access.
///
/// Protected TCC paths such as the TCC databases are rejected with
/// `Operation not permitted` until the responsible app is allowed in
/// System Settings, so probing one of them avoids a pointless admin prompt.
pub fn has_full_disk_access() -> bool {
    const PROTECTED_PATHS: [&str; 2] = [
        "/Library/Preferences/com.apple.TimeMachine.plist",
        "/Library/Application Support/com.apple.TCC/TCC.db",
    ];
    PROTECTED_PATHS
        .iter()
        .any(|path| fs::File::open(path).is_ok())
}

/// Reports Touch ID availability and `sudo` configuration.
pub fn touch_id_status() -> TouchIdStatus {
    let available = touch_id_available();
    let enabled = fs::read_to_string(SUDO_LOCAL).is_ok_and(|contents| has_touch_id_line(&contents));
    TouchIdStatus {
        available,
        enabled: available && enabled,
    }
}

/// Enables `pam_tid.so` in `/etc/pam.d/sudo_local` with one administrator prompt.
///
/// # Errors
/// Returns [`ProviderError`] when Touch ID is unavailable, the prompt is
/// cancelled, or the PAM file cannot be updated.
pub fn enable_touch_id() -> Result<TouchIdStatus, ProviderError> {
    if !touch_id_available() {
        return Err(ProviderError::Unavailable(
            "Touch ID is not available on this Mac".to_owned(),
        ));
    }
    if touch_id_status().enabled {
        return Ok(touch_id_status());
    }
    if !has_full_disk_access() {
        return Err(ProviderError::Unavailable(
            "full disk access required to write /etc/pam.d/sudo_local".to_owned(),
        ));
    }
    let script = format!(
        r#"file={SUDO_LOCAL}
template={SUDO_LOCAL_TEMPLATE}
line='auth       sufficient     pam_tid.so'
if [ -f "$file" ]; then
    if ! /usr/bin/grep -Eq '^[[:space:]]*auth[[:space:]]+sufficient[[:space:]]+pam_tid\.so' "$file"; then
        printf '\n%s\n' "$line" >> "$file"
    fi
else
    /usr/bin/sed -E 's/^#[[:space:]]*auth[[:space:]]+sufficient[[:space:]]+pam_tid\.so.*/auth       sufficient     pam_tid.so/' "$template" > "$file"
fi
/bin/chmod 0444 "$file"
/usr/sbin/chown root:wheel "$file"
"#
    );
    let output = run_osascript(&script, Duration::from_mins(2))?;
    if !output.status.success() {
        let raw = String::from_utf8_lossy(&output.stderr);
        return Err(ProviderError::CommandFailed {
            program: "enable Touch ID for sudo".to_owned(),
            status: output.status.to_string(),
            stderr: clean_osascript_error(&raw),
        });
    }
    Ok(touch_id_status())
}

/// Runs a shell command as root, preferring Touch ID when configured.
pub(crate) fn run_admin_command(command: &str, timeout: Duration) -> Result<Output, ProviderError> {
    let started = Instant::now();
    let status = touch_id_status();
    if status.available && status.enabled {
        if let Some(output) = try_sudo(command, timeout)? {
            return Ok(output);
        }
        let elapsed = started.elapsed();
        let remaining = timeout.checked_sub(elapsed).unwrap_or_default();
        return run_osascript(command, remaining);
    }
    run_osascript(command, timeout)
}

/// Runs the command through `sudo` so `pam_tid.so` can show its Touch ID dialog.
///
/// Returns `None` when sudo exited before running the command (for example the
/// Touch ID dialog was cancelled), so the caller can fall back to a password.
fn try_sudo(command: &str, timeout: Duration) -> Result<Option<Output>, ProviderError> {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let marker =
        std::env::temp_dir().join(format!("chipacabra-sudo-{}-{nonce}.ok", std::process::id()));
    let _ = fs::remove_file(&marker);
    let marker_text = marker.to_string_lossy();
    let wrapped = format!("printf ok > {}; {}", shell_quote(&marker_text), command);
    let mut process = Command::new("/usr/bin/script");
    process
        .args([
            "-q",
            "/dev/null",
            "/usr/bin/sudo",
            "-p",
            "CHIPACABRA_PASSWORD:",
            "/bin/sh",
            "-c",
            &wrapped,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let (mut output, saw_password_prompt) = match run_sudo_pty(process, timeout) {
        Ok(result) => result,
        Err(error) => {
            let _ = fs::remove_file(&marker);
            return Err(error);
        }
    };
    if saw_password_prompt {
        let _ = fs::remove_file(&marker);
        return Ok(None);
    }
    if marker.is_file() {
        let _ = fs::remove_file(&marker);
        output.stdout = clean_pty_output(&output.stdout);
        output.stderr = clean_pty_output(&output.stderr);
        if output.stderr.is_empty() {
            output.stderr.clone_from(&output.stdout);
        }
        Ok(Some(output))
    } else {
        let _ = fs::remove_file(&marker);
        Ok(None)
    }
}

/// Runs `sudo` through a PTY, stopping as soon as it falls back to a password.
fn run_sudo_pty(mut process: Command, timeout: Duration) -> Result<(Output, bool), ProviderError> {
    let mut child = process
        .spawn()
        .map_err(|error| unavailable(&format!("cannot start Touch ID sudo: {error}")))?;
    let stdout = Arc::new(Mutex::new(Vec::new()));
    let stderr = Arc::new(Mutex::new(Vec::new()));
    let stdout_reader = spawn_reader(child.stdout.take(), Arc::clone(&stdout));
    let stderr_reader = spawn_reader(child.stderr.take(), Arc::clone(&stderr));
    let deadline = Instant::now() + timeout;
    let (status, saw_password_prompt) = loop {
        if output_contains(&stdout, b"CHIPACABRA_PASSWORD:") {
            let _ = child.kill();
            break (child.wait().ok(), true);
        }
        match child.wait_timeout(Duration::from_millis(50)) {
            Ok(Some(finished)) => break (Some(finished), false),
            Ok(None) => {}
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(unavailable(&format!(
                    "cannot wait for Touch ID sudo: {error}"
                )));
            }
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(ProviderError::Timeout);
        }
    };
    drop(child.stdin.take());
    let _ = stdout_reader.join();
    let _ = stderr_reader.join();
    let Some(status) = status else {
        return Err(unavailable("Touch ID sudo exited without a status"));
    };
    let stdout = take_buffer(&stdout);
    let stderr = take_buffer(&stderr);
    Ok((
        Output {
            status,
            stdout,
            stderr,
        },
        saw_password_prompt,
    ))
}

/// Starts a thread that drains one child pipe into a shared buffer.
fn spawn_reader<R>(pipe: Option<R>, buffer: Arc<Mutex<Vec<u8>>>) -> thread::JoinHandle<()>
where
    R: Read + Send + 'static,
{
    thread::spawn(move || {
        let Some(mut pipe) = pipe else {
            return;
        };
        let mut chunk = [0_u8; 4096];
        while let Ok(read) = pipe.read(&mut chunk) {
            if read == 0 {
                break;
            }
            if let Ok(mut bytes) = buffer.lock() {
                bytes.extend_from_slice(&chunk[..read]);
            }
        }
    })
}

/// Whether a shared output buffer contains a byte marker.
fn output_contains(buffer: &Arc<Mutex<Vec<u8>>>, marker: &[u8]) -> bool {
    buffer
        .lock()
        .is_ok_and(|bytes| bytes.windows(marker.len()).any(|window| window == marker))
}

/// Extracts the bytes collected by a reader thread.
fn take_buffer(buffer: &Arc<Mutex<Vec<u8>>>) -> Vec<u8> {
    buffer
        .lock()
        .map_or_else(|_| Vec::new(), |bytes| bytes.clone())
}

/// Removes terminal echo artifacts and normalizes CRLF from a PTY session.
fn clean_pty_output(bytes: &[u8]) -> Vec<u8> {
    let mut cleaned = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'\r' {
            if bytes.get(index + 1) == Some(&b'\n') {
                cleaned.push(b'\n');
                index += 2;
                continue;
            }
            cleaned.push(b'\n');
        } else if byte == b'\n' || byte == b'\t' || byte >= 0x20 {
            cleaned.push(byte);
        }
        index += 1;
    }
    cleaned
}

/// Runs a command through the traditional `AppleScript` administrator prompt.
fn run_osascript(command: &str, timeout: Duration) -> Result<Output, ProviderError> {
    let apple_script = format!(
        "do shell script \"{}\" with administrator privileges",
        apple_script_escape(command)
    );
    let mut process = Command::new("/usr/bin/osascript");
    process.args(["-e", &apple_script]).stdin(Stdio::null());
    run(process, timeout)
}

/// Whether this Mac has enrolled Touch ID hardware.
fn touch_id_available() -> bool {
    let Ok(output) = run_command("/usr/bin/bioutil", &["-r"], Duration::from_secs(5)) else {
        return false;
    };
    if !output.status.success() {
        return false;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines().any(|line| {
        let line = line.trim();
        line == "Effective biometrics for unlock: 1" || line == "Biometrics for unlock: 1"
    })
}

/// Extracts the failing command's message from an `osascript` error.
///
/// `do shell script` wraps failures as `<line>:<char>: execution error: ... (1)`.
/// Users only need the command's own diagnostic without that wrapper.
pub(crate) fn clean_osascript_error(raw: &str) -> String {
    let trimmed = raw.trim();
    let detail = trimmed
        .rsplit_once("execution error: ")
        .map_or(trimmed, |(_, rest)| rest.trim());
    strip_exit_code(detail).trim().to_owned()
}

/// Removes a trailing ` (<exit code>)` appended by `osascript`.
fn strip_exit_code(text: &str) -> &str {
    if let Some(before) = text.strip_suffix(')')
        && let Some((head, code)) = before.rsplit_once(" (")
        && !code.is_empty()
        && code.chars().all(|character| character.is_ascii_digit())
    {
        return head;
    }
    text
}

/// Whether a `sudo_local` file activates `pam_tid.so`.
fn has_touch_id_line(contents: &str) -> bool {
    contents.lines().any(|line| {
        let line = line.trim();
        !line.starts_with('#') && line.split_whitespace().any(|token| token == "pam_tid.so")
    })
}

/// Builds an unavailable-provider error.
fn unavailable(message: &str) -> ProviderError {
    ProviderError::Unavailable(message.to_owned())
}

/// Quotes a string for a POSIX shell command line.
pub(crate) fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// Escapes a command for an `AppleScript` string literal.
fn apple_script_escape(script: &str) -> String {
    let mut escaped = String::with_capacity(script.len());
    for character in script.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            other => escaped.push(other),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::{
        apple_script_escape, clean_osascript_error, clean_pty_output, has_touch_id_line,
        run_sudo_pty, shell_quote,
    };
    use std::process::{Command, Stdio};
    use std::time::Duration;

    #[test]
    fn stops_when_sudo_falls_back_to_a_password_prompt() {
        let mut command = Command::new("/bin/sh");
        command
            .args(["-c", "printf CHIPACABRA_PASSWORD:; exec /bin/sleep 5"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let (output, prompted) =
            run_sudo_pty(command, Duration::from_secs(2)).expect("pty runner completes");
        assert!(prompted);
        assert!(!output.status.success());
    }

    #[test]
    fn cleans_terminal_control_characters() {
        assert_eq!(
            clean_pty_output(b"^\x04\x08\x08failed\r\nline\rnext\x1b[0m"),
            b"^failed\nline\nnext[0m"
        );
    }

    #[test]
    fn cleans_osascript_error_wrapper() {
        assert_eq!(
            clean_osascript_error(
                "0:550: execution error: cat: /etc/pam.d/sudo_local: Permission denied (1)\n"
            ),
            "cat: /etc/pam.d/sudo_local: Permission denied"
        );
        assert_eq!(clean_osascript_error("plain failure"), "plain failure");
    }

    #[test]
    fn detects_active_touch_id_pam_line() {
        assert!(has_touch_id_line(
            "# comment\n# auth sufficient pam_tid.so\nauth sufficient pam_tid.so\n"
        ));
        assert!(!has_touch_id_line(
            "#auth sufficient pam_tid.so\naccount required pam_opendirectory.so\n"
        ));
    }

    #[test]
    fn quotes_shell_arguments_with_spaces_and_quotes() {
        assert_eq!(
            shell_quote("/Applications/My App.app"),
            "'/Applications/My App.app'"
        );
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
    }

    #[test]
    fn escapes_applescript_string_literals() {
        assert_eq!(
            apple_script_escape(r#"/bin/sh "/tmp/a b" 'x'"#),
            r#"/bin/sh \"/tmp/a b\" 'x'"#
        );
        assert_eq!(apple_script_escape("a\\b\nc"), "a\\\\b\\nc");
    }
}
