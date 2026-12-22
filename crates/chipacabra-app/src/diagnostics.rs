//! Environment diagnostics and safe automatic remediation.

use std::path::{Path, PathBuf};

use chipacabra_core::automation::{self, ScheduleMode};
use chipacabra_core::doctor::{self, Check};
use chipacabra_core::i18n::TextMessage;

use crate::context::OperationContext;
use crate::error::AppResult;
use crate::types::DoctorFixReport;

/// Runs all environment diagnostics.
pub fn doctor_checks() -> Vec<Check> {
    doctor::inspect()
}

/// Applies safe automatic fixes for warning/failing checks.
pub fn doctor_fix(profile_path: &Path, context: &OperationContext) -> AppResult<DoctorFixReport> {
    context.scope(|| doctor_fix_scoped(profile_path))
}

/// Applies doctor fixes inside an active cancellation scope.
fn doctor_fix_scoped(profile_path: &Path) -> AppResult<DoctorFixReport> {
    let initial = doctor::inspect();
    let mut report = DoctorFixReport::default();
    for check in &initial {
        if check.status != "ok" {
            apply_fix(check, profile_path, &mut report);
        }
    }
    report.checks = doctor::inspect();
    Ok(report)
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

/// Applies a single safe fix for one failing check.
fn apply_fix(check: &Check, profile_path: &Path, report: &mut DoctorFixReport) {
    match check.id.as_str() {
        "cache" => {
            let dir = chipacabra_core::cache::cache_dir();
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
        "mas" => fix_mas(report),
        _ => report.push_manual(
            TextMessage::new(
                "doctor.fix.manualCheck",
                format!("{}: {}", check.label, check.detail),
            )
            .with_param("label", check.label.clone())
            .with_param("detail", check.detail.clone()),
        ),
    }
}

/// Installs the Mac App Store CLI through Homebrew.
#[cfg(target_os = "macos")]
fn fix_mas(report: &mut DoctorFixReport) {
    use std::process::Command;

    match Command::new("brew").args(["install", "mas"]).output() {
        Ok(output) if output.status.success() => report.push_fixed(TextMessage::new(
            "doctor.fix.installedMas",
            "Installed Mac App Store CLI (mas)",
        )),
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
    }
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

#[cfg(test)]
mod tests {
    use super::{DoctorFixReport, apply_fix};
    use chipacabra_core::doctor::Check;
    use std::path::Path;

    #[test]
    fn routes_github_last_check_and_unknown_checks_cleanly() {
        let mut report = DoctorFixReport::default();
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
