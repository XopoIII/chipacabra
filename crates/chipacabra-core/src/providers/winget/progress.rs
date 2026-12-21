//! Streaming winget upgrades with phase detection and download-rate sampling.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use crate::model::AppUpdate;
use crate::progress::{DownloadSample, InstallStage, ProgressEvent, ProgressSink, SpeedTracker};
use crate::providers::ProviderError;
use crate::providers::process::{ProcessEvent, run_observed};

use super::{UPDATE_TIMEOUT, install_args, upgrade_args};

/// How often the winget staging directory is sampled for download speed.
const SAMPLE_INTERVAL: Duration = Duration::from_millis(150);

/// How often a stage heartbeat is emitted while winget waits on an installer.
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(2);

/// Runs one `winget upgrade` attempt, streaming phase changes to `sink`.
pub(super) fn run_attempt(
    update: &AppUpdate,
    sink: ProgressSink<'_>,
) -> Result<Output, ProviderError> {
    let args = upgrade_args(update);
    run_with_args(&args, update, sink)
}

/// Runs one `winget install` attempt through the same progress pipeline.
pub(super) fn run_install(
    update: &AppUpdate,
    force: bool,
    sink: ProgressSink<'_>,
) -> Result<Output, ProviderError> {
    let args = install_args(update, force);
    run_with_args(&args, update, sink)
}

/// Runs `winget` with the given arguments and streams phase changes.
fn run_with_args(
    args: &[&str],
    update: &AppUpdate,
    sink: ProgressSink<'_>,
) -> Result<Output, ProviderError> {
    let mut command = Command::new("winget");
    command.args(args.iter().copied());
    let download_dir = export_dir(update);
    let started = Instant::now();
    let mut stage = InstallStage::Preparing;
    let mut speed = SpeedTracker::new(Duration::from_secs(2));
    let mut last_emit = Instant::now();
    let mut last_heartbeat = Instant::now();
    let mut tail: Vec<u8> = Vec::new();
    let output = run_observed(command, UPDATE_TIMEOUT, |event| match event {
        ProcessEvent::Output { bytes } => {
            tail.extend_from_slice(bytes);
            if tail.len() > 1024 {
                let drain = tail.len() - 512;
                tail.drain(..drain);
            }
            let detected = detect_stage(&tail);
            if stage_rank(detected) > stage_rank(stage) {
                stage = detected;
                last_emit = Instant::now();
                last_heartbeat = Instant::now();
                sink(ProgressEvent::stage(stage));
            }
        }
        ProcessEvent::Tick => {
            if stage == InstallStage::Downloading
                && last_emit.elapsed() >= SAMPLE_INTERVAL
                && let Some(downloaded) = directory_size(&download_dir)
            {
                let rate = speed.record(started.elapsed(), downloaded);
                last_emit = Instant::now();
                last_heartbeat = Instant::now();
                sink(ProgressEvent::downloading(DownloadSample {
                    downloaded,
                    total: None,
                    bytes_per_second: rate,
                }));
            } else if stage != InstallStage::Preparing
                && last_heartbeat.elapsed() >= HEARTBEAT_INTERVAL
            {
                last_heartbeat = Instant::now();
                sink(ProgressEvent::stage(stage));
            }
        }
    })?;
    Ok(output)
}

/// Detects the latest phase mentioned in recent winget output.
fn detect_stage(tail: &[u8]) -> InstallStage {
    if contains_ascii_case_insensitive(tail, b"starting package install")
        || contains_ascii_case_insensitive(tail, b"starting: ")
    {
        InstallStage::Installing
    } else if contains_ascii_case_insensitive(tail, b"successfully verified installer hash")
        || contains_ascii_case_insensitive(tail, b"installer hash verified")
    {
        InstallStage::Verifying
    } else if contains_ascii_case_insensitive(tail, b"downloading ") {
        InstallStage::Downloading
    } else {
        InstallStage::Preparing
    }
}

/// Rank of a stage so later phases are never replaced by earlier ones.
fn stage_rank(stage: InstallStage) -> u8 {
    match stage {
        InstallStage::Preparing => 0,
        InstallStage::Downloading => 1,
        InstallStage::Verifying => 2,
        InstallStage::Installing => 3,
    }
}

/// Checks for an ASCII marker ignoring case.
fn contains_ascii_case_insensitive(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || needle.len() > haystack.len() {
        return false;
    }
    haystack.windows(needle.len()).any(|window| {
        window
            .iter()
            .zip(needle)
            .all(|(left, right)| left.eq_ignore_ascii_case(right))
    })
}

/// Staging directory winget uses for one package version.
fn export_dir(update: &AppUpdate) -> PathBuf {
    std::env::temp_dir()
        .join("WinGet")
        .join(format!("{}.{}", update.package, update.available))
}

/// Sums sizes of files below `root`, or `None` when nothing exists yet.
fn directory_size(root: &Path) -> Option<u64> {
    if !root.is_dir() {
        return None;
    }
    let mut total = 0u64;
    let mut pending = vec![(root.to_path_buf(), 0u8)];
    let mut found = false;
    while let Some((dir, depth)) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(metadata) = fs_metadata(&path) else {
                continue;
            };
            if metadata.is_file() {
                total = total.saturating_add(metadata.len());
                found = true;
            } else if metadata.is_dir() && depth < 2 {
                pending.push((path, depth + 1));
            }
        }
    }
    found.then_some(total)
}

/// Reads metadata, following symlinks only when the target is a regular file.
fn fs_metadata(path: &Path) -> std::io::Result<std::fs::Metadata> {
    std::fs::metadata(path)
}

#[cfg(test)]
mod tests {
    use super::{contains_ascii_case_insensitive, detect_stage, directory_size};
    use crate::progress::InstallStage;

    #[test]
    fn detects_winget_phases_from_output() {
        assert_eq!(
            detect_stage(b"Downloading https://example.invalid/setup.exe\r\n"),
            InstallStage::Downloading
        );
        assert_eq!(
            detect_stage(b"Successfully verified installer hash\r\nStarting package install..."),
            InstallStage::Installing
        );
        assert_eq!(
            detect_stage(b"installer hash verified\r\n"),
            InstallStage::Verifying
        );
        assert_eq!(detect_stage(b"Found package"), InstallStage::Preparing);
    }

    #[test]
    fn matches_markers_case_insensitively() {
        assert!(contains_ascii_case_insensitive(
            b"xDownloading y",
            b"downloading"
        ));
        assert!(!contains_ascii_case_insensitive(b"short", b"downloading"));
    }

    #[test]
    fn sums_nested_directory_sizes() {
        let root =
            std::env::temp_dir().join(format!("chipacabra-winget-size-{}", std::process::id()));
        assert_eq!(directory_size(&root), None);
        let nested = root.join("inner");
        std::fs::create_dir_all(&nested).expect("dirs");
        std::fs::write(root.join("a.bin"), vec![0u8; 10]).expect("file");
        std::fs::write(nested.join("b.bin"), vec![0u8; 20]).expect("file");
        assert_eq!(directory_size(&root), Some(30));
        let _ = std::fs::remove_dir_all(root);
    }
}
