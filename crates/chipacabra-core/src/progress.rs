//! Progress events reported while installing one update.

use std::collections::VecDeque;
use std::time::Duration;

/// Main phase of one installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallStage {
    /// Resolving the package or preparing the installer.
    Preparing,
    /// Downloading installer bytes.
    Downloading,
    /// Checking the downloaded installer.
    Verifying,
    /// Running the installer.
    Installing,
}

impl InstallStage {
    /// Stable identifier used in event payloads and logs.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Preparing => "preparing",
            Self::Downloading => "downloading",
            Self::Verifying => "verifying",
            Self::Installing => "installing",
        }
    }

    /// Human-readable label shown in the UI.
    pub fn label(self) -> &'static str {
        match self {
            Self::Preparing => "Preparing",
            Self::Downloading => "Downloading",
            Self::Verifying => "Verifying",
            Self::Installing => "Installing",
        }
    }
}

/// Progress of one download step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DownloadSample {
    /// Bytes received so far.
    pub downloaded: u64,
    /// Expected total bytes, when the server reported one.
    pub total: Option<u64>,
    /// Recent transfer rate in bytes per second.
    pub bytes_per_second: u64,
}

/// One progress event emitted while installing an update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgressEvent {
    /// Current phase.
    pub stage: InstallStage,
    /// Bytes received so far, for download phases.
    pub downloaded: Option<u64>,
    /// Total expected bytes, when known.
    pub total: Option<u64>,
    /// Transfer rate in bytes per second, when downloading.
    pub bytes_per_second: Option<u64>,
    /// Optional short status message (for example a retry notice).
    pub detail: Option<String>,
}

impl ProgressEvent {
    /// Events an update's installation entered `stage`.
    pub fn stage(stage: InstallStage) -> Self {
        Self {
            stage,
            downloaded: None,
            total: None,
            bytes_per_second: None,
            detail: None,
        }
    }

    /// Builds a download event from one sample.
    pub fn downloading(sample: DownloadSample) -> Self {
        Self {
            stage: InstallStage::Downloading,
            downloaded: Some(sample.downloaded),
            total: sample.total,
            bytes_per_second: Some(sample.bytes_per_second),
            detail: None,
        }
    }

    /// Adds a short status message to this event.
    #[must_use]
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

/// Receiver callback for progress events.
pub type ProgressSink<'a> = &'a mut dyn FnMut(ProgressEvent);

/// Discards every progress event; used by callers that do not need progress.
pub fn ignore(_event: ProgressEvent) {}

/// Rolling transfer-rate estimator over a sliding time window.
#[derive(Debug)]
pub struct SpeedTracker {
    window: VecDeque<(Duration, u64)>,
    span: Duration,
}

impl SpeedTracker {
    /// Creates a tracker averaging bytes over `span`.
    pub fn new(span: Duration) -> Self {
        Self {
            window: VecDeque::new(),
            span,
        }
    }

    /// Records `bytes` downloaded at `elapsed` since the transfer started and
    /// returns the current rate in bytes per second.
    pub fn record(&mut self, elapsed: Duration, bytes: u64) -> u64 {
        if let Some((_, previous)) = self.window.back()
            && bytes < *previous
        {
            self.window.clear();
        }
        self.window.push_back((elapsed, bytes));
        let cutoff = elapsed.saturating_sub(self.span);
        while self.window.len() > 2 {
            let Some((second_at, _)) = self.window.get(1) else {
                break;
            };
            if *second_at < cutoff {
                self.window.pop_front();
            } else {
                break;
            }
        }
        let Some((first_at, first_bytes)) = self.window.front().copied() else {
            return 0;
        };
        let delta_time = elapsed.saturating_sub(first_at).as_secs_f64();
        if delta_time < 0.05 {
            return 0;
        }
        let delta_bytes = bytes.saturating_sub(first_bytes);
        let rate = (delta_bytes as f64 / delta_time).round();
        if rate.is_finite() && rate > 0.0 {
            rate as u64
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{InstallStage, ProgressEvent, SpeedTracker};
    use std::time::Duration;

    #[test]
    fn stages_have_stable_names() {
        assert_eq!(InstallStage::Downloading.as_str(), "downloading");
        assert_eq!(InstallStage::Installing.label(), "Installing");
        let event = ProgressEvent::stage(InstallStage::Verifying).with_detail("checking");
        assert_eq!(event.detail.as_deref(), Some("checking"));
    }

    #[test]
    fn speed_tracker_uses_sliding_window() {
        let mut tracker = SpeedTracker::new(Duration::from_secs(2));
        assert_eq!(tracker.record(Duration::from_millis(0), 0), 0);
        assert_eq!(tracker.record(Duration::from_millis(500), 500), 1000);
        let rate = tracker.record(Duration::from_secs(1), 1000);
        assert!((900..=1100).contains(&rate), "rate was {rate}");
        let rate = tracker.record(Duration::from_secs(4), 4000);
        assert!((900..=1100).contains(&rate), "rate was {rate}");
    }

    #[test]
    fn speed_tracker_resets_when_bytes_shrink() {
        let mut tracker = SpeedTracker::new(Duration::from_secs(1));
        let _ = tracker.record(Duration::from_secs(1), 100);
        let rate = tracker.record(Duration::from_secs(2), 0);
        assert_eq!(rate, 0);
    }
}
