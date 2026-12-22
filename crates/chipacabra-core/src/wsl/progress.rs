//! Streaming progress for updates running inside WSL2 distributions.
//!
//! Update commands are wrapped in a small shell monitor that prints cache
//! growth markers while the real package manager runs. The observer converts
//! those markers and the command's own output lines into `ProgressEvent`s so
//! the GUI can show download size and transfer speed.

use std::process::{Command, Output};
use std::time::{Duration, Instant};

use crate::progress::{DownloadSample, InstallStage, ProgressEvent, ProgressSink, SpeedTracker};
use crate::providers::ProviderError;
use crate::providers::process::ProcessEvent;

/// Prefix printed by the in-WSL download cache monitor.
pub(crate) const DOWNLOAD_MARKER: &str = "@@chipacabra-download ";

/// Shell helpers used by [`monitored_script`].
const MONITOR_HELPERS: &str = r#"__cpc_cache_kb() {
  __cpc_total=0
  for __cpc_dir in "$@"; do
    [ -d "$__cpc_dir" ] || continue
    __cpc_n=$(du -sk "$__cpc_dir" 2>/dev/null | awk '{print $1}')
    case "$__cpc_n" in ''|*[!0-9]*) continue ;; esac
    __cpc_total=$((__cpc_total + __cpc_n))
  done
  printf '%s\n' "$__cpc_total"
}
"#;

/// Wraps `command` with a cache monitor and prints download progress markers.
///
/// `cache_dirs` is a shell expression listing quoted cache directory paths.
pub(crate) fn monitored_script(cache_dirs: &str, command: &str) -> String {
    format!(
        "{MONITOR_HELPERS}__cpc_base=$(__cpc_cache_kb {cache_dirs})\n\
         {command} &\n\
         __cpc_child=$!\n\
         while kill -0 \"$__cpc_child\" 2>/dev/null; do\n\
           __cpc_now=$(__cpc_cache_kb {cache_dirs})\n\
           __cpc_delta=$((__cpc_now - __cpc_base))\n\
           if [ \"$__cpc_delta\" -lt 0 ]; then __cpc_delta=0; fi\n\
           printf '{DOWNLOAD_MARKER}%s\\n' \"$((__cpc_delta * 1024))\"\n\
           sleep 0.5\n\
         done\n\
         wait \"$__cpc_child\"\n\
         exit $?\n"
    )
}

/// Runs an observed command and strips monitor marker lines from its output.
pub(crate) fn run_observed_command(
    command: Command,
    timeout: Duration,
    observer: &mut UpdateObserver<'_>,
) -> Result<Output, ProviderError> {
    let mut output = {
        let observer = &mut *observer;
        crate::providers::process::run_observed(command, timeout, |event| {
            observer.observe(event);
        })?
    };
    let succeeded = output.status.success();
    output.stdout = strip_markers(&output.stdout);
    output.stderr = strip_markers(&output.stderr);
    if succeeded {
        observer.finish();
    }
    Ok(output)
}

/// Removes monitor marker lines from captured command output.
fn strip_markers(bytes: &[u8]) -> Vec<u8> {
    let mut cleaned = Vec::with_capacity(bytes.len());
    for line in bytes.split_inclusive(|byte| *byte == b'\n') {
        let body = line.strip_suffix(b"\n").unwrap_or(line);
        let body = body.strip_suffix(b"\r").unwrap_or(body);
        if body.starts_with(DOWNLOAD_MARKER.as_bytes()) {
            continue;
        }
        cleaned.extend_from_slice(line);
    }
    cleaned
}

/// Converts streamed update output into stage and download progress events.
pub(crate) struct UpdateObserver<'a> {
    sink: ProgressSink<'a>,
    started: Instant,
    stage: InstallStage,
    tracker: SpeedTracker,
    total: Option<u64>,
    line_buffer: Vec<u8>,
    last_heartbeat: Instant,
}

impl<'a> UpdateObserver<'a> {
    /// Creates an observer emitting to `sink`.
    pub(crate) fn new(sink: ProgressSink<'a>) -> Self {
        let now = Instant::now();
        Self {
            sink,
            started: now,
            stage: InstallStage::Preparing,
            tracker: SpeedTracker::new(Duration::from_secs(2)),
            total: None,
            line_buffer: Vec::new(),
            last_heartbeat: now,
        }
    }

    /// Consumes one process event from the observed command.
    pub(crate) fn observe(&mut self, event: ProcessEvent<'_>) {
        match event {
            ProcessEvent::Output { bytes } => self.push_bytes(bytes),
            ProcessEvent::Tick => {
                if self.stage != InstallStage::Preparing
                    && self.last_heartbeat.elapsed() >= Duration::from_secs(2)
                {
                    self.last_heartbeat = Instant::now();
                    (self.sink)(ProgressEvent::stage(self.stage));
                }
            }
        }
    }

    /// Finishes the observation after a successful command.
    pub(crate) fn finish(&mut self) {
        if !self.line_buffer.is_empty() {
            let line = String::from_utf8_lossy(&self.line_buffer).into_owned();
            self.line_buffer.clear();
            self.handle_line(line.trim());
        }
        if self.stage != InstallStage::Installing {
            self.stage = InstallStage::Installing;
            (self.sink)(ProgressEvent::stage(InstallStage::Installing));
        }
    }

    /// Appends streamed bytes and processes complete lines.
    fn push_bytes(&mut self, bytes: &[u8]) {
        self.line_buffer.extend_from_slice(bytes);
        while let Some(index) = self
            .line_buffer
            .iter()
            .position(|byte| matches!(*byte, b'\n' | b'\r'))
        {
            let line: Vec<u8> = self.line_buffer.drain(..=index).collect();
            let body = &line[..line.len().saturating_sub(1)];
            let line = String::from_utf8_lossy(body).into_owned();
            self.handle_line(line.trim());
        }
        if self.line_buffer.len() > 8192 {
            let line = String::from_utf8_lossy(&self.line_buffer).into_owned();
            self.line_buffer.clear();
            self.handle_line(line.trim());
        }
    }

    /// Handles one output line or monitor marker.
    fn handle_line(&mut self, line: &str) {
        if line.is_empty() {
            return;
        }
        if let Some(raw) = line.strip_prefix(DOWNLOAD_MARKER) {
            if let Ok(downloaded) = raw.trim().parse::<u64>() {
                self.handle_download(downloaded);
            }
            return;
        }
        if self.total.is_none() {
            self.total = parse_total_size(line);
        }
        if let Some(next) = detect_stage_line(line) {
            self.set_stage(next);
        }
    }

    /// Handles a cache growth sample from the in-WSL monitor.
    fn handle_download(&mut self, downloaded: u64) {
        if downloaded == 0 || stage_rank(self.stage) >= stage_rank(InstallStage::Installing) {
            return;
        }
        let elapsed = self.started.elapsed();
        let mut rate = self.tracker.record(elapsed, downloaded);
        if rate == 0 && elapsed >= Duration::from_millis(100) {
            let seconds = elapsed.as_secs_f64();
            if seconds > 0.0 {
                let estimate = (downloaded as f64 / seconds).round();
                if estimate.is_finite() && estimate > 0.0 {
                    rate = estimate as u64;
                }
            }
        }
        self.stage = InstallStage::Downloading;
        (self.sink)(ProgressEvent::downloading(DownloadSample {
            downloaded,
            total: self.total,
            bytes_per_second: rate,
        }));
    }

    /// Advances the reported stage monotonically.
    fn set_stage(&mut self, next: InstallStage) {
        if stage_rank(next) <= stage_rank(self.stage) {
            return;
        }
        self.stage = next;
        self.last_heartbeat = Instant::now();
        (self.sink)(ProgressEvent::stage(next));
    }
}

/// Monotonic ordering of update stages.
fn stage_rank(stage: InstallStage) -> u8 {
    match stage {
        InstallStage::Preparing => 0,
        InstallStage::Downloading => 1,
        InstallStage::Verifying => 2,
        InstallStage::Installing => 3,
    }
}

/// Detects a download or installation phase from one output line.
fn detect_stage_line(line: &str) -> Option<InstallStage> {
    let lower = line.to_ascii_lowercase();
    if is_installing_line(&lower) {
        Some(InstallStage::Installing)
    } else if is_downloading_line(&lower) {
        Some(InstallStage::Downloading)
    } else {
        None
    }
}

/// Whether a line marks package unpacking or installation.
fn is_installing_line(lower: &str) -> bool {
    const PREFIXES: [&str; 15] = [
        "preparing to unpack",
        "unpacking ",
        "setting up ",
        "processing triggers",
        "installing ",
        "upgrading ",
        "reinstalling ",
        "purging ",
        "removing ",
        "building wheel",
        "compiling ",
        "linking ",
        "running transaction",
        "successfully installed",
        "added ",
    ];
    PREFIXES.iter().any(|prefix| lower.starts_with(prefix))
        || lower.starts_with("changed ")
        || lower.contains("installing collected packages")
        || lower.contains(") installing ")
        || lower.contains(") upgrading ")
        || lower.contains("installing package")
        || lower.contains("upgrading package")
}

/// Whether a line marks package downloading.
fn is_downloading_line(lower: &str) -> bool {
    const PREFIXES: [&str; 12] = [
        "get:",
        "need to get",
        "downloading",
        "fetching",
        "fetched ",
        "collecting ",
        "using cached",
        "retrieving",
        ":: retrieving",
        "total download size",
        "updating crates.io index",
        "go: downloading",
    ];
    PREFIXES.iter().any(|prefix| lower.starts_with(prefix)) || lower.contains("downloading ")
}

/// Parses a total download size from common package manager output lines.
fn parse_total_size(line: &str) -> Option<u64> {
    let lower = line.to_ascii_lowercase();
    if let Some(index) = lower.find("need to get ") {
        return parse_human_size(&line[index + "need to get ".len()..]);
    }
    if let Some(index) = lower.find("total download size:") {
        return parse_human_size(&line[index + "total download size:".len()..]);
    }
    if (lower.contains("downloading") || lower.contains("retrieving"))
        && let Some((_, inside)) = line.rsplit_once('(')
    {
        let inside = inside.split_once(')').map_or(inside, |(value, _)| value);
        return parse_human_size(inside);
    }
    None
}

/// Parses the first `<number> <unit>` size from `text`.
fn parse_human_size(text: &str) -> Option<u64> {
    let bytes = text.as_bytes();
    let start = bytes.iter().position(u8::is_ascii_digit)?;
    let mut end = start;
    while end < bytes.len() && (bytes[end].is_ascii_digit() || matches!(bytes[end], b'.' | b',')) {
        end += 1;
    }
    let number: String = text[start..end]
        .chars()
        .filter(|character| *character != ',')
        .collect();
    let value = number.parse::<f64>().ok()?;
    let rest = text[end..].trim_start();
    let unit_end = rest
        .find(|character: char| !character.is_ascii_alphabetic())
        .unwrap_or(rest.len());
    let unit = rest[..unit_end].to_ascii_lowercase();
    let multiplier = match unit.as_str() {
        "" | "b" | "byte" | "bytes" => 1.0,
        "k" | "kb" | "kib" => 1024.0,
        "m" | "mb" | "mib" => 1024.0 * 1024.0,
        "g" | "gb" | "gib" => 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    let total = value * multiplier;
    (total.is_finite() && total >= 0.0).then(|| total.round() as u64)
}

#[cfg(test)]
mod tests {
    use super::{
        DOWNLOAD_MARKER, InstallStage, detect_stage_line, monitored_script, parse_total_size,
        strip_markers,
    };
    use crate::progress::ProgressEvent;

    #[test]
    fn detects_download_and_install_lines() {
        assert_eq!(
            detect_stage_line(
                "Get:1 http://archive.ubuntu.com/ubuntu noble/main amd64 curl [187 kB]"
            ),
            Some(InstallStage::Downloading)
        );
        assert_eq!(
            detect_stage_line("Downloading pkg-1.0-py3-none-any.whl (123 kB)"),
            Some(InstallStage::Downloading)
        );
        assert_eq!(
            detect_stage_line("Installing collected packages: requests"),
            Some(InstallStage::Installing)
        );
        assert_eq!(
            detect_stage_line("Unpacking curl (8.5.0-2ubuntu10.6) ..."),
            Some(InstallStage::Installing)
        );
        assert_eq!(detect_stage_line("Reading package lists..."), None);
    }

    #[test]
    fn parses_download_totals() {
        assert_eq!(
            parse_total_size("Need to get 1,234 kB of archives."),
            Some(1_234 * 1024)
        );
        assert_eq!(
            parse_total_size("Total download size: 12 M"),
            Some(12 * 1024 * 1024)
        );
        assert_eq!(
            parse_total_size("Downloading pkg-1.0.whl (2.5 MB)"),
            Some(2_621_440)
        );
        assert_eq!(parse_total_size("Installing packages"), None);
    }

    #[test]
    fn wraps_commands_with_cache_monitor() {
        let script = monitored_script("\"$HOME/.cache/pip\"", "\"$p\" -m pip install x");
        assert!(script.contains("__cpc_cache_kb"));
        assert!(script.contains(DOWNLOAD_MARKER));
        assert!(script.contains("\"$p\" -m pip install x &"));
    }

    #[test]
    fn strips_marker_lines_from_output() {
        let bytes = format!("hello\r\n{DOWNLOAD_MARKER}1024\nworld\n").into_bytes();
        assert_eq!(strip_markers(&bytes), b"hello\r\nworld\n");
    }

    #[test]
    fn emits_download_events_with_speed() {
        let mut events: Vec<ProgressEvent> = Vec::new();
        let mut sink = |event: ProgressEvent| events.push(event);
        let mut observer = super::UpdateObserver::new(&mut sink);
        observer.observe(crate::providers::process::ProcessEvent::Output {
            bytes: b"Need to get 2,048 kB of archives.\n",
        });
        std::thread::sleep(std::time::Duration::from_millis(120));
        observer.observe(crate::providers::process::ProcessEvent::Output {
            bytes: format!("{DOWNLOAD_MARKER}{}\n", 1024 * 1024).as_bytes(),
        });
        assert!(events.iter().any(|event| {
            event.stage == InstallStage::Downloading
                && event.downloaded == Some(1024 * 1024)
                && event.total == Some(2_048 * 1024)
        }));
        assert!(
            events
                .iter()
                .any(|event| event.bytes_per_second.is_some_and(|rate| rate > 0))
        );
    }
}
