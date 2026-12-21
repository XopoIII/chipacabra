//! Environment diagnostics and automated remediation for the desktop GUI.

use std::path::PathBuf;
#[cfg(target_os = "macos")]
use std::process::Command;

use chipacabra_core::automation::{self, ScheduleMode};
use chipacabra_core::i18n::TextMessage;
use chipacabra_core::{cache, doctor};
use serde::Serialize;

use crate::messages::{DoctorCheckView, doctor_check_view};
use crate::resolve_profile;

/// Result of attempting to automatically fix one or more doctor findings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DoctorFixReport {
    /// Checks that were fixed automatically.
    pub(crate) fixed: Vec<String>,
    /// Keyed translations of [`Self::fixed`].
    pub(crate) fixed_messages: Vec<TextMessage>,
    /// Checks that require user action (for example signing in to GitHub).
    pub(crate) manual: Vec<String>,
    /// Keyed translations of [`Self::manual`].
    pub(crate) manual_messages: Vec<TextMessage>,
    /// Checks whose automatic fix failed.
    pub(crate) failed: Vec<String>,
    /// Keyed translations of [`Self::failed`].
    pub(crate) failed_messages: Vec<TextMessage>,
    /// Whether the GUI should run a fresh update check (for `last-check`).
    pub(crate) should_recheck: bool,
    /// Whether the GUI should open Settings for GitHub authentication.
    pub(crate) open_settings: bool,
    /// Fresh doctor results after running fixes.
    pub(crate) checks: Vec<DoctorCheckView>,
}

impl DoctorFixReport {
    /// Records one automatically fixed finding.
    fn push_fixed(&mut self, message: TextMessage) {
        self.fixed.push(message.fallback.clone());
        self.fixed_messages.push(message);
    }

    /// Records one manual follow-up.
    fn push_manual(&mut self, message: TextMessage) {
        self.manual.push(message.fallback.clone());
        self.manual_messages.push(message);
    }

    /// Records one failed fix.
    fn push_failed(&mut self, message: TextMessage) {
        self.failed.push(message.fallback.clone());
        self.failed_messages.push(message);
    }
}

/// Locates the `cpc` CLI executable for scheduled runs, falling back to current exe.
fn schedule_binary() -> PathBuf {
    if let Ok(current) = std::env::current_exe()
        && let Some(dir) = current.parent()
    {
        let sibling = dir.join(if cfg!(windows) { "cpc.exe" } else { "cpc" });
        if sibling.is_file() {
            return sibling;
        }
    }
    PathBuf::from(if cfg!(windows) { "cpc.exe" } else { "cpc" })
}

/// Fixes a single non-ok check where safe automatic remediation exists.
fn apply_fix(check: &doctor::Check, profile_path: &std::path::Path, report: &mut DoctorFixReport) {
    match check.id.as_str() {
        "cache" => {
            let dir = cache::cache_dir();
            match std::fs::create_dir_all(&dir) {
                Ok(()) => report.push_fixed(
                    TextMessage::new(
                        "doctor.fix.createdCache",
                        format!("Created cache directory {}", dir.display()),
                    )
                    .with_param("path", dir.display().to_string()),
                ),
                Err(error) => report.push_failed(
                    TextMessage::new(
                        "doctor.fix.cacheFailed",
                        format!("Cache directory: {error}"),
                    )
                    .with_param("error", error.to_string()),
                ),
            }
        }
        "scheduler" => {
            let exe = schedule_binary();
            match automation::enable_schedule(&exe, profile_path, "09:00", ScheduleMode::Notify) {
                Ok(dest) => report.push_fixed(
                    TextMessage::new(
                        "doctor.fix.enabledSchedule",
                        format!("Enabled daily notification check ({dest})"),
                    )
                    .with_param("path", dest),
                ),
                Err(error) => report.push_failed(
                    TextMessage::new(
                        "doctor.fix.scheduleFailed",
                        format!("Scheduled run: {error}"),
                    )
                    .with_param("error", error),
                ),
            }
        }
        "last-check" => {
            report.should_recheck = true;
            report.push_fixed(TextMessage::new(
                "doctor.fix.triggeredCheck",
                "Triggered a fresh update check",
            ));
        }
        "github-token" => {
            report.open_settings = true;
            report.push_manual(TextMessage::new(
                "doctor.fix.githubManual",
                "GitHub account: sign in or save a personal access token in Settings",
            ));
        }
        #[cfg(target_os = "macos")]
        "mas" => match Command::new("brew").args(["install", "mas"]).output() {
            Ok(output) if output.status.success() => {
                report.push_fixed(TextMessage::new(
                    "doctor.fix.installedMas",
                    "Installed Mac App Store CLI (mas)",
                ));
            }
            Ok(output) => {
                let err = chipacabra_core::text::decode_console(&output.stderr)
                    .trim()
                    .to_owned();
                let error = if err.is_empty() {
                    "brew install mas failed".to_owned()
                } else {
                    err
                };
                report.push_failed(
                    TextMessage::new(
                        "doctor.fix.masFailed",
                        format!("Mac App Store CLI (mas): {error}"),
                    )
                    .with_param("error", error),
                );
            }
            Err(error) => report.push_failed(
                TextMessage::new(
                    "doctor.fix.masFailed",
                    format!("Mac App Store CLI (mas): {error}"),
                )
                .with_param("error", error.to_string()),
            ),
        },
        _ => {
            report.push_manual(
                TextMessage::new(
                    "doctor.fix.manualCheck",
                    format!("{}: {}", check.label, check.detail),
                )
                .with_param("label", check.label.clone())
                .with_param("detail", check.detail.clone()),
            );
        }
    }
}

/// Attempts to automatically remediate all warning/failing doctor checks.
#[tauri::command]
pub(crate) async fn doctor_fix(profile_path: Option<String>) -> Result<DoctorFixReport, String> {
    let profile = resolve_profile(profile_path);
    tauri::async_runtime::spawn_blocking(move || {
        let initial = doctor::inspect();
        let mut report = DoctorFixReport {
            fixed: Vec::new(),
            fixed_messages: Vec::new(),
            manual: Vec::new(),
            manual_messages: Vec::new(),
            failed: Vec::new(),
            failed_messages: Vec::new(),
            should_recheck: false,
            open_settings: false,
            checks: Vec::new(),
        };
        for check in &initial {
            if check.status != "ok" {
                apply_fix(check, &profile, &mut report);
            }
        }
        report.checks = doctor::inspect().iter().map(doctor_check_view).collect();
        report
    })
    .await
    .map_err(|error| format!("doctor fix task failed: {error}"))
}

#[cfg(test)]
mod tests {
    use super::{DoctorFixReport, apply_fix};
    use chipacabra_core::doctor::Check;
    use std::path::Path;

    #[test]
    fn routes_github_last_check_and_unknown_checks_cleanly() {
        let mut report = DoctorFixReport {
            fixed: Vec::new(),
            fixed_messages: Vec::new(),
            manual: Vec::new(),
            manual_messages: Vec::new(),
            failed: Vec::new(),
            failed_messages: Vec::new(),
            should_recheck: false,
            open_settings: false,
            checks: Vec::new(),
        };
        let profile = Path::new("apps.toml");
        apply_fix(
            &Check {
                id: "last-check".to_owned(),
                label: "Last check".to_owned(),
                status: "warn".to_owned(),
                detail: "none".to_owned(),
            },
            profile,
            &mut report,
        );
        apply_fix(
            &Check {
                id: "github-token".to_owned(),
                label: "GitHub account".to_owned(),
                status: "warn".to_owned(),
                detail: "not signed in".to_owned(),
            },
            profile,
            &mut report,
        );
        apply_fix(
            &Check {
                id: "custom-tool".to_owned(),
                label: "Custom tool".to_owned(),
                status: "fail".to_owned(),
                detail: "install manually".to_owned(),
            },
            profile,
            &mut report,
        );

        assert!(report.should_recheck);
        assert!(report.open_settings);
        assert_eq!(report.fixed.len(), 1);
        assert_eq!(report.manual.len(), 2);
        assert_eq!(report.failed.len(), 0);
    }
}
