//! Diagnostics, history, leftovers and scheduler commands.

use std::io::IsTerminal as _;
use std::path::Path;

use anyhow::{Result, anyhow, bail};
use chipacabra_app::OperationContext;
use chipacabra_core::automation::{self, ScheduleMode};
use chipacabra_core::brand::{IconColor, render_ansi_banner};
use chipacabra_core::storage::{self, human_bytes};

use crate::ScheduleAction;

/// Prints the pixel-art Chupacabra banner using the saved icon color preference.
pub(crate) fn print_brand_banner(subtitle: &str) {
    let color = chipacabra_core::gui_settings::load()
        .icon_color
        .as_deref()
        .map_or(IconColor::Auto, IconColor::from_key);
    let allow_color = std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    print!(
        "{}",
        render_ansi_banner(env!("CARGO_PKG_VERSION"), subtitle, color, allow_color)
    );
}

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
        LeftoverKind::LinuxResidualConfig => "linux-config",
        LeftoverKind::LinuxOrphanedPackage => "linux-orphan",
    }
}

/// Prints cleanup leftovers with their reasons, sizes and risk.
pub(crate) fn list_leftovers(json: bool) -> Result<()> {
    let items = chipacabra_app::cleanup::plan_leftovers();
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
    let items = chipacabra_app::cleanup::plan_orphans();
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
    let context = OperationContext::new();
    match chipacabra_app::cleanup::undo_quarantine(id.as_deref(), &context) {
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
        Err(error) => bail!(error.to_string()),
    }
}

/// Prints diagnostics from tools, tokens, cache, last check and scheduler.
pub(crate) fn run_doctor(json: bool) -> Result<()> {
    let checks = chipacabra_app::diagnostics::doctor_checks();
    if json {
        println!("{}", serde_json::to_string_pretty(&checks)?);
    } else {
        print_brand_banner("System & provider diagnostics");
        println!();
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
    let entries = chipacabra_app::activity::history();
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
            let detail = chipacabra_app::settings::schedule_enable(&exe, &profile, &at, mode)
                .map_err(|error| anyhow!(error.to_string()))?;
            println!(
                "scheduled {} at {} daily at {at}: {detail}",
                mode.as_str(),
                profile.display()
            );
        }
        ScheduleAction::Disable => {
            chipacabra_app::settings::schedule_disable()
                .map_err(|error| anyhow!(error.to_string()))?;
            println!("schedule disabled");
        }
        ScheduleAction::Status => {
            let status = chipacabra_app::settings::schedule_status();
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

/// Prints the largest direct children and optional large files under a path.
pub(crate) fn run_storage(
    path: Option<&Path>,
    limit: usize,
    files_mb: Option<u64>,
    json: bool,
) -> Result<()> {
    let root = path
        .map(Path::to_path_buf)
        .or_else(default_usage_root)
        .ok_or_else(|| anyhow!("cannot determine the home directory; pass --path"))?;
    if !root.is_dir() {
        bail!("{} is not a directory", root.display());
    }
    let limit = limit.max(1);
    let children = storage::top_children(&root, limit);
    let files = files_mb.map(|megabytes| {
        let min_bytes = megabytes.saturating_mul(1024 * 1024);
        storage::largest_files(&root, min_bytes, limit)
    });
    if json {
        let mut value = serde_json::json!({ "root": root, "children": children });
        if let Some(files) = &files {
            value["files"] = serde_json::json!(files);
        }
        println!("{}", serde_json::to_string_pretty(&value)?);
        return Ok(());
    }
    println!("Largest entries in {}", root.display());
    for entry in &children {
        println!(
            "{:>10}  {}{}",
            human_bytes(entry.bytes),
            entry.path.display(),
            if entry.is_dir { "/" } else { "" }
        );
    }
    if let Some(files) = files {
        println!("\nLargest files");
        for entry in &files {
            println!("{:>10}  {}", human_bytes(entry.bytes), entry.path.display());
        }
    }
    Ok(())
}

/// Home directory used when `cpc storage` gets no explicit path.
fn default_usage_root() -> Option<std::path::PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_dir())
}
