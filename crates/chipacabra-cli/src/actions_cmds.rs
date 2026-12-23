//! Cleanup, maintenance, uninstall, quarantine and doctor-fix commands.

use std::io::{IsTerminal as _, Write as _};
use std::path::Path;

use anyhow::{Result, anyhow, bail};
use chipacabra_app::{AppEvent, OperationContext, cleanup::LeftoverChoice};
use chipacabra_core::leftovers::{Leftover, LeftoverRisk};
use chipacabra_core::maintenance::MaintenanceAction;
use chipacabra_core::storage::human_bytes;

use crate::tools::leftover_kind_label;

/// Asks for confirmation on an interactive terminal unless `--yes` was given.
pub(crate) fn ensure_confirmed(yes: bool, prompt: &str) -> Result<()> {
    if yes {
        return Ok(());
    }
    if !std::io::stdin().is_terminal() {
        bail!("refusing to change the system without --yes in a non-interactive terminal");
    }
    eprint!("{prompt} [y/N] ");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    std::io::stdin()
        .read_line(&mut line)
        .map_err(|error| anyhow!("cannot read confirmation: {error}"))?;
    if matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
        Ok(())
    } else {
        bail!("cancelled")
    }
}

/// Risk label used by human-readable output.
fn risk_label(risk: LeftoverRisk) -> &'static str {
    match risk {
        LeftoverRisk::Safe => "safe",
        LeftoverRisk::Review => "review",
        LeftoverRisk::Risky => "risky",
    }
}

/// Prints one leftover row in the tabular CLI format.
fn print_leftover(item: &Leftover) {
    println!(
        "{}\t{}\t{}\t{}\t{}\t{}\t{}",
        item.id,
        item.name,
        leftover_kind_label(item.kind),
        risk_label(item.risk),
        item.size_bytes,
        item.reason,
        item.detail
    );
}

/// Prints a compact plan of leftovers.
fn print_leftover_plan(items: &[&Leftover]) {
    for item in items {
        print_leftover(item);
    }
    let total: u64 = items.iter().map(|item| item.size_bytes).sum();
    println!(
        "selected\t{}\t{}\t{} bytes",
        items.len(),
        human_bytes(total),
        total
    );
}

/// Selects leftovers for `cpc clean`.
fn select_leftovers(
    plan: &[Leftover],
    ids: &[String],
    all: bool,
    include_review: bool,
) -> Result<Vec<Leftover>> {
    if !ids.is_empty() {
        let mut selected = Vec::new();
        for id in ids {
            let item = plan
                .iter()
                .find(|item| item.id == *id)
                .ok_or_else(|| anyhow!("leftover {id:?} was not found"))?;
            if !selected
                .iter()
                .any(|existing: &Leftover| existing.id == item.id)
            {
                selected.push(item.clone());
            }
        }
        return Ok(selected);
    }
    if all {
        return Ok(plan
            .iter()
            .filter(|item| {
                item.risk == LeftoverRisk::Safe
                    || (include_review && item.risk == LeftoverRisk::Review)
            })
            .cloned()
            .collect());
    }
    Ok(Vec::new())
}

/// How `cpc clean` selects leftovers.
pub(crate) enum CleanSelection {
    /// Print the preview only.
    None,
    /// Select explicit leftover ids.
    Ids(Vec<String>),
    /// Select safe leftovers; optionally include review-risk ones.
    All {
        /// Include review-risk leftovers.
        include_review: bool,
    },
}

/// Options for `cpc clean`.
pub(crate) struct CleanOptions {
    /// Selection strategy.
    pub(crate) selection: CleanSelection,
    /// Only show the plan.
    pub(crate) dry_run: bool,
    /// Skip confirmation.
    pub(crate) yes: bool,
    /// Print JSON.
    pub(crate) json: bool,
}

/// Prints one leftover cleanup result in human-readable form.
fn print_clean_result(result: &chipacabra_app::LeftoverBatchResult) {
    if !result.ok {
        eprintln!(
            "failed: {}: {}",
            result.name,
            result.error.as_deref().unwrap_or("unknown error")
        );
        return;
    }
    let Some(item) = &result.summary else {
        return;
    };
    for warning in &item.warnings {
        eprintln!("warning: {warning}");
    }
    for note in &item.notes {
        println!("note: {note}");
    }
    println!("cleaned: {} ({} item(s))", result.name, item.removed.len());
}

/// Cleans leftovers after showing a plan and asking for confirmation.
pub(crate) fn run_clean(options: CleanOptions) -> Result<()> {
    let CleanOptions {
        selection,
        dry_run,
        yes,
        json,
    } = options;
    let (ids, all, include_review) = match selection {
        CleanSelection::None => (Vec::new(), false, false),
        CleanSelection::Ids(ids) => (ids, false, false),
        CleanSelection::All { include_review } => (Vec::new(), true, include_review),
    };
    let plan = chipacabra_app::cleanup::plan_leftovers();
    let selected = select_leftovers(&plan, &ids, all, include_review)?;
    if selected.is_empty() {
        if ids.is_empty() && !all {
            if json {
                println!("{}", serde_json::to_string_pretty(&plan)?);
            } else {
                let refs: Vec<&Leftover> = plan.iter().collect();
                print_leftover_plan(&refs);
                if plan.is_empty() {
                    println!("no leftovers found");
                } else {
                    eprintln!("hint: pass --id <id>, --all, or --all --include-review");
                }
            }
            return Ok(());
        }
        bail!("no leftovers matched the selection");
    }
    let refs: Vec<&Leftover> = selected.iter().collect();
    if dry_run {
        if json {
            println!("{}", serde_json::to_string_pretty(&selected)?);
        } else {
            print_leftover_plan(&refs);
        }
        return Ok(());
    }
    if !json {
        print_leftover_plan(&refs);
    }
    ensure_confirmed(yes, &format!("clean {} leftover(s)?", selected.len()))?;
    let choices: Vec<LeftoverChoice> = selected
        .iter()
        .map(|item| LeftoverChoice {
            id: item.id.clone(),
            name: item.name.clone(),
            allow_risky: !all && item.risk == LeftoverRisk::Risky,
        })
        .collect();
    let context = OperationContext::new();
    let mut sink = |event: AppEvent| {
        if let AppEvent::CleanupProgress(progress) = event
            && let Some(current) = progress.current
        {
            eprintln!("cleaning: {current}");
        }
    };
    let summary = chipacabra_app::cleanup::clean_leftovers(&choices, &context, &mut sink);
    if json {
        println!("{}", serde_json::to_string_pretty(&summary)?);
    } else {
        for result in &summary.results {
            print_clean_result(result);
        }
    }
    let failed = summary.results.iter().filter(|result| !result.ok).count();
    if failed > 0 {
        bail!("{failed} leftover cleanup(s) failed");
    }
    Ok(())
}

/// Converts an action's command/paths into a readable preview line.
fn print_action(action: &MaintenanceAction) {
    let size = action
        .size_bytes
        .map_or_else(|| "unknown".to_owned(), human_bytes);
    let detail = action
        .command
        .clone()
        .or_else(|| (!action.paths.is_empty()).then(|| action.paths.join(", ")))
        .unwrap_or_default();
    println!(
        "{}\t{}\t{}\t{}\t{}",
        action.id, action.provider, action.kind, size, detail
    );
    if action.requires_admin {
        println!("{}\trequires administrator rights", action.id);
    }
}

/// Runs one maintenance action and prints its progress and result.
fn execute_maintenance(
    action: &MaintenanceAction,
    context: &OperationContext,
    json: bool,
) -> std::result::Result<chipacabra_app::MaintenanceSummary, String> {
    let mut sink = |event: AppEvent| {
        if let AppEvent::CleanupProgress(progress) = event {
            let current = progress
                .current
                .unwrap_or_else(|| format!("{} item(s)", progress.done));
            eprintln!(
                "{}: {current}",
                progress.action_id.as_deref().unwrap_or(&progress.label)
            );
        }
    };
    let summary = chipacabra_app::cleanup::run_maintenance(
        &action.provider,
        &action.id,
        None,
        context,
        &mut sink,
    )
    .map_err(|error| error.to_string())?;
    if !json {
        let freed = summary.freed_bytes.map_or_else(
            || format!("{} item(s)", summary.removed_items),
            |bytes| format!("{} item(s), {}", summary.removed_items, human_bytes(bytes)),
        );
        println!(
            "{}: {}",
            summary.action_id,
            if summary.cancelled {
                format!("cancelled ({freed})")
            } else {
                freed
            }
        );
    }
    Ok(summary)
}

/// Previews and optionally runs maintenance actions.
pub(crate) fn run_maintenance(
    providers: &[String],
    ids: &[String],
    dry_run: bool,
    yes: bool,
    json: bool,
) -> Result<()> {
    let providers = if providers.is_empty() {
        chipacabra_app::cleanup::default_maintenance_providers()
    } else {
        providers
            .iter()
            .map(|provider| provider.trim().to_ascii_lowercase())
            .filter(|provider| !provider.is_empty())
            .collect()
    };
    let mut actions = chipacabra_app::cleanup::maintenance_plan(&providers);
    if !ids.is_empty() {
        let wanted: Vec<&str> = ids.iter().map(String::as_str).collect();
        actions.retain(|action| wanted.contains(&action.id.as_str()));
        if actions.is_empty() {
            bail!("no maintenance action matched --id");
        }
    }
    if actions.is_empty() {
        bail!("no maintenance actions available for the selected providers");
    }
    if dry_run {
        if json {
            println!("{}", serde_json::to_string_pretty(&actions)?);
        } else {
            for action in &actions {
                print_action(action);
            }
        }
        return Ok(());
    }
    if !json {
        for action in &actions {
            print_action(action);
        }
    }
    ensure_confirmed(yes, &format!("run {} cleanup action(s)?", actions.len()))?;
    let context = OperationContext::new();
    let mut summaries = Vec::new();
    let mut errors = Vec::new();
    for action in &actions {
        match execute_maintenance(action, &context, json) {
            Ok(summary) => summaries.push(summary),
            Err(error) => {
                if !json {
                    eprintln!("failed: {}/{}: {error}", action.provider, action.id);
                }
                errors.push(serde_json::json!({
                    "provider": action.provider,
                    "actionId": action.id,
                    "error": error,
                }));
            }
        }
    }
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "results": summaries,
                "errors": errors,
            }))?
        );
    }
    if !errors.is_empty() {
        bail!("{} maintenance action(s) failed", errors.len());
    }
    Ok(())
}

/// Finds an uninstall target, prints the plan, confirms and removes it.
pub(crate) fn run_uninstall(
    profile_path: &Path,
    target: &str,
    leftovers: &[String],
    dry_run: bool,
    yes: bool,
    json: bool,
) -> Result<()> {
    let context = OperationContext::new();
    let results = chipacabra_app::updates::check_silent(
        profile_path,
        chipacabra_app::CheckMode::All,
        &context,
    )?;
    let update = chipacabra_app::removal::find_uninstall_target(&results, target)?;
    let plan = chipacabra_app::removal::plan_uninstall(&update)?;
    if dry_run {
        if json {
            println!("{}", serde_json::to_string_pretty(&plan)?);
        } else {
            print_uninstall_plan(&plan);
        }
        return Ok(());
    }
    if !json {
        print_uninstall_plan(&plan);
    }
    ensure_confirmed(yes, &format!("uninstall {}?", plan.name))?;
    let selected = if leftovers.is_empty() {
        None
    } else {
        Some(leftovers.to_vec())
    };
    let summary = chipacabra_app::removal::uninstall_one(&update, selected, &context)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&summary)?);
    } else {
        println!("uninstalled: {}", summary.name);
        for warning in &summary.warnings {
            eprintln!("warning: {warning}");
        }
        if let Some(log) = &summary.log_path {
            println!("log: {log}");
        }
    }
    Ok(())
}

/// Prints an uninstall preview in human-readable form.
fn print_uninstall_plan(plan: &chipacabra_app::UninstallPlan) {
    println!("{}: {}", plan.name, plan.method);
    if let Some(bundle) = &plan.bundle_path {
        println!("path: {bundle}");
    }
    if let Some(bundle_id) = &plan.bundle_id {
        println!("bundle id: {bundle_id}");
    }
    if let Some(command) = &plan.command {
        println!("command: {command}");
    }
    for note in &plan.notes {
        println!("note: {note}");
    }
    for item in &plan.items {
        println!(
            "item\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            item.id,
            item.label,
            item.size,
            if item.enabled { "default" } else { "off" },
            if item.risky { "risky" } else { "safe" },
            if item.requires_admin { "admin" } else { "user" },
            item.note.as_deref().unwrap_or("")
        );
    }
}

/// Lists quarantined cleanup operations.
pub(crate) fn run_quarantine(json: bool) -> Result<()> {
    let manifests = chipacabra_app::cleanup::quarantine_list();
    if json {
        println!("{}", serde_json::to_string_pretty(&manifests)?);
        return Ok(());
    }
    for manifest in &manifests {
        println!(
            "{}\t{}\t{}\t{}",
            manifest.id,
            manifest.created_at,
            manifest.label,
            manifest.items.len()
        );
    }
    Ok(())
}

/// Applies safe doctor fixes and prints the result.
pub(crate) fn run_doctor_fix(profile_path: &Path, json: bool) -> Result<()> {
    let context = OperationContext::new();
    let report = chipacabra_app::diagnostics::doctor_fix(profile_path, &context)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        for fixed in &report.fixed {
            println!("fixed: {fixed}");
        }
        for manual in &report.manual {
            println!("manual: {manual}");
        }
        for failed in &report.failed {
            eprintln!("failed: {failed}");
        }
        for check in &report.checks {
            let mark = match check.status.as_str() {
                "ok" => "ok",
                "warn" => "warn",
                _ => "fail",
            };
            println!("[{mark}] {}: {}", check.label, check.detail);
        }
    }
    if report.checks.iter().any(|check| check.status == "fail") {
        std::process::exit(1);
    }
    Ok(())
}

#[cfg(test)]
#[path = "actions_cmds_tests.rs"]
mod tests;
