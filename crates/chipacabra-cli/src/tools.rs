//! Diagnostics, history, leftovers and scheduler commands.

use std::path::Path;

use anyhow::{Result, anyhow, bail};
use chipacabra_core::automation::{self, ScheduleMode};
use chipacabra_core::{doctor, state};

use crate::ScheduleAction;

/// Short label for a leftover kind.
pub(crate) fn leftover_kind_label(kind: chipacabra_core::leftovers::LeftoverKind) -> &'static str {
    use chipacabra_core::leftovers::LeftoverKind;
    match kind {
        LeftoverKind::OrphanedApp => "app",
        LeftoverKind::BrokenShortcut => "shortcut",
        LeftoverKind::WslResidualConfig => "wsl-config",
        LeftoverKind::WslOrphanedPackage => "wsl-orphan",
        LeftoverKind::OrphanedAutostart => "autostart",
        LeftoverKind::OrphanedData => "orphan-data",
    }
}

/// Prints cleanup leftovers with their reasons, sizes and risk.
pub(crate) fn list_leftovers(json: bool) -> Result<()> {
    let apps = chipacabra_core::scan::installed_apps();
    let items = chipacabra_core::leftovers::scan(&apps);
    if json {
        println!("{}", serde_json::to_string_pretty(&items)?);
        return Ok(());
    }
    for item in &items {
        let risk = match item.risk {
            chipacabra_core::leftovers::LeftoverRisk::Safe => "safe",
            chipacabra_core::leftovers::LeftoverRisk::Review => "review",
            chipacabra_core::leftovers::LeftoverRisk::Risky => "risky",
        };
        println!(
            "{}\t{}\t{}\t{}\t{}\t{}",
            item.name,
            leftover_kind_label(item.kind),
            risk,
            item.size_bytes,
            item.reason,
            item.id
        );
    }
    let total: u64 = items.iter().map(|item| item.size_bytes).sum();
    if total > 0 {
        println!("total\t{total}");
    }
    Ok(())
}

/// Prints review-only orphaned application data with evidence and sizes.
pub(crate) fn list_orphans(json: bool) -> Result<()> {
    use chipacabra_core::leftovers::{LeftoverKind, scan};
    let apps = chipacabra_core::scan::installed_apps();
    let items: Vec<_> = scan(&apps)
        .into_iter()
        .filter(|item| item.kind == LeftoverKind::OrphanedData)
        .collect();
    if json {
        println!("{}", serde_json::to_string_pretty(&items)?);
        return Ok(());
    }
    for item in &items {
        println!(
            "{}\t{}\t{}\t{}\t{}",
            item.name, item.risk as u8, item.size_bytes, item.reason, item.id
        );
    }
    Ok(())
}

/// Restores a quarantined cleanup operation.
pub(crate) fn run_undo(id: Option<String>) -> Result<()> {
    match chipacabra_core::quarantine::undo(id.as_deref()) {
        Ok(report) => {
            println!(
                "restored {} operation: {} path(s), {} registry key(s)",
                report.id,
                report.restored_paths.len(),
                report.restored_registry_keys.len()
            );
            for path in &report.restored_paths {
                println!("restored: {}", path.display());
            }
            for warning in &report.warnings {
                eprintln!("warning: {warning}");
            }
            Ok(())
        }
        Err(error) => bail!(error),
    }
}

/// Prints diagnostics from tools, tokens, cache, last check and scheduler.
pub(crate) fn run_doctor(json: bool) -> Result<()> {
    let checks = doctor::inspect();
    if json {
        println!("{}", serde_json::to_string_pretty(&checks)?);
    } else {
        for check in &checks {
            let mark = match check.status.as_str() {
                "ok" => "ok",
                "warn" => "warn",
                _ => "fail",
            };
            println!("[{mark}] {}: {}", check.label, check.detail);
        }
    }
    if checks.iter().any(|check| check.status == "fail") {
        std::process::exit(1);
    }
    Ok(())
}

/// Prints recorded operation history.
pub(crate) fn run_history(json: bool) -> Result<()> {
    let entries = state::load_history();
    if json {
        println!("{}", serde_json::to_string_pretty(&entries)?);
    } else {
        for entry in &entries {
            println!(
                "{}\t{}\t{}\t{}\t{}",
                entry.timestamp,
                entry.action,
                if entry.ok { "ok" } else { "failed" },
                entry.name,
                entry.detail
            );
        }
    }
    Ok(())
}

/// Manages the per-user scheduled run.
pub(crate) fn schedule(profile_path: &Path, action: ScheduleAction) -> Result<()> {
    match action {
        ScheduleAction::Enable { at, mode } => {
            let mode =
                ScheduleMode::parse(&mode).ok_or_else(|| anyhow!("mode must be notify or auto"))?;
            automation::validate_time(&at).map_err(|error| anyhow!(error))?;
            let exe = std::env::current_exe()
                .map_err(|error| anyhow!("cannot locate cpc executable: {error}"))?;
            let profile = std::fs::canonicalize(profile_path).unwrap_or_else(|_| {
                std::env::current_dir()
                    .unwrap_or_default()
                    .join(profile_path)
            });
            let detail = automation::enable_schedule(&exe, &profile, &at, mode)
                .map_err(|error| anyhow!(error))?;
            println!(
                "scheduled {} at {} daily at {at}: {detail}",
                mode.as_str(),
                profile.display()
            );
        }
        ScheduleAction::Disable => {
            automation::disable_schedule().map_err(|error| anyhow!(error))?;
            println!("schedule disabled");
        }
        ScheduleAction::Status => {
            let status = automation::schedule_status();
            println!(
                "{}: {}",
                if status.enabled {
                    "enabled"
                } else {
                    "disabled"
                },
                status.detail
            );
        }
    }
    Ok(())
}
