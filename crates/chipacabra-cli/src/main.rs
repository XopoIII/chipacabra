//! `chipacabra` command line interface.

mod tui;

use std::path::Path;

use anyhow::{Result, anyhow, bail};
use chipacabra_core::automation::{self, ScheduleMode};
use chipacabra_core::config::Profile;
use chipacabra_core::model::{AppUpdate, InstalledApp};
use chipacabra_core::oplog::OperationLog;
use chipacabra_core::state::{self, HistoryEntry};
use chipacabra_core::version::AppVersion;
use chipacabra_core::{doctor, ops};
use clap::{CommandFactory, Parser, Subcommand};

/// Personal-first software updater.
#[derive(Debug, Parser)]
#[command(name = "cpc", version, about)]
struct Cli {
    /// Profile file with per-application rules.
    #[arg(long, global = true, default_value = "apps.toml")]
    profile: std::path::PathBuf,
    /// Subcommand to run.
    #[command(subcommand)]
    command: Option<Command>,
}

/// Top level commands.
#[derive(Debug, Subcommand)]
enum Command {
    /// Lists installed applications.
    Scan {
        /// Print machine-readable JSON instead of a table.
        #[arg(long)]
        json: bool,
        /// List only applications no provider or profile rule can update.
        #[arg(long)]
        unmanaged: bool,
    },
    /// Checks configured providers for updates.
    Check {
        /// Print the check result as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Shows release details and notes for an offered update.
    Show {
        /// Package id to show, as printed by `check`.
        package: String,
        /// Print the update as JSON instead of text.
        #[arg(long)]
        json: bool,
    },
    /// Skips the offered version of an update until a newer one appears.
    Skip {
        /// Package id to skip, as printed by `check`.
        package: String,
    },
    /// Clears skipped versions for a package.
    Unskip {
        /// Package id whose skip list should be cleared.
        package: String,
    },
    /// Installs available updates.
    Upgrade {
        /// Package id to upgrade, as printed by `check`.
        #[arg(long)]
        id: Option<String>,
        /// Upgrade everything that has an update.
        #[arg(long)]
        all: bool,
        /// Upgrade only updates whose profile rule has `auto = true`.
        #[arg(long)]
        auto: bool,
        /// Close processes blocking the update and retry once.
        #[arg(long)]
        close_blockers: bool,
    },
    /// Runs a scheduled check: notify or install allowlisted updates.
    Auto {
        /// `notify` (default) only reports updates; `auto` installs `auto = true` rules.
        #[arg(long, default_value = "notify")]
        mode: String,
    },
    /// Diagnoses provider tools, tokens, cache, last check and scheduler.
    Doctor {
        /// Print the diagnostics as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Lists cleanup leftovers without running provider checks.
    Leftovers {
        /// Print leftovers as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Restores the latest (or a named) quarantined cleanup operation.
    Undo {
        /// Quarantine operation id; omitted, the newest operation is restored.
        id: Option<String>,
    },
    /// Shows recorded operation history.
    History {
        /// Print the history as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Manages the per-user scheduled check and auto-update run.
    Schedule {
        /// Action to perform.
        #[command(subcommand)]
        action: ScheduleAction,
    },
    /// Opens the interactive terminal UI.
    Tui,
    /// Synchronises the profile with a shared copy in a synced folder.
    Sync {
        /// Path to the shared `apps.toml`. Defaults to `CHIPACABRA_SYNC_PATH`.
        #[arg(long)]
        remote: Option<std::path::PathBuf>,
    },
    /// Remembers how to update one application.
    Learn {
        /// Installed application name, as printed by `scan`.
        name: String,
        /// GitHub repository, owner/name. Omitted, the repository is searched for.
        repo: Option<String>,
        /// Substring of the release asset to install, for example `-setup.exe`.
        #[arg(long)]
        asset: Option<String>,
        /// Arguments for a silent install.
        #[arg(long)]
        silent_args: Option<String>,
    },
}

/// Subcommands of `cpc schedule`.
#[derive(Debug, Subcommand)]
enum ScheduleAction {
    /// Installs the per-user daily scheduled run.
    Enable {
        /// Time of day, HH:MM (24-hour local time).
        #[arg(long)]
        at: String,
        /// `notify` or `auto`.
        #[arg(long, default_value = "notify")]
        mode: String,
    },
    /// Removes the scheduled run.
    Disable,
    /// Shows whether the scheduled run is installed.
    Status,
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Some(Command::Scan { json, unmanaged }) => scan(json, unmanaged, &cli.profile)?,
        Some(Command::Check { json }) => check(&cli.profile, json)?,
        Some(Command::Show { package, json }) => show(&cli.profile, &package, json)?,
        Some(Command::Skip { package }) => skip(&cli.profile, &package)?,
        Some(Command::Unskip { package }) => unskip(&cli.profile, &package)?,
        Some(Command::Upgrade {
            id,
            all,
            auto,
            close_blockers,
        }) => upgrade(&cli.profile, id.as_deref(), all, auto, close_blockers)?,
        Some(Command::Auto { mode }) => auto_mode(&cli.profile, &mode)?,
        Some(Command::Doctor { json }) => run_doctor(json)?,
        Some(Command::Leftovers { json }) => list_leftovers(json)?,
        Some(Command::Undo { id }) => run_undo(id)?,
        Some(Command::History { json }) => run_history(json)?,
        Some(Command::Schedule { action }) => schedule(&cli.profile, action)?,
        Some(Command::Tui) => tui::run(&cli.profile, Profile::load_or_default(&cli.profile)?)?,
        Some(Command::Sync { remote }) => sync_profile(&cli.profile, remote)?,
        Some(Command::Learn {
            name,
            repo,
            asset,
            silent_args,
        }) => learn(&cli.profile, name, repo, asset, silent_args)?,
        None => Cli::command().print_help()?,
    }

    Ok(())
}

fn scan(json: bool, unmanaged: bool, profile_path: &Path) -> Result<()> {
    let mut apps = chipacabra_core::scan::installed_apps();
    if unmanaged {
        let profile = Profile::load_or_default(profile_path)?;
        apps = ops::unmanaged_apps(&profile, &apps);
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&apps)?);
    } else {
        for app in &apps {
            let version = app.version.as_ref().map_or("unknown", AppVersion::as_str);
            let source = source_label(app);
            let detail = app
                .meta
                .bundle_id
                .as_deref()
                .or(app.meta.cask_token.as_deref())
                .or(app.meta.formula.as_deref())
                .map_or_else(|| app.entry_id.to_string(), str::to_owned);
            println!("{}\t{version}\t{source}\t{detail}", app.name);
        }
    }
    Ok(())
}

/// Short label for how an application was discovered.
fn source_label(app: &InstalledApp) -> &'static str {
    use chipacabra_core::model::InstallSource;
    match app.source {
        InstallSource::MacApplication => "app",
        InstallSource::MacAppStore => "appstore",
        InstallSource::HomebrewCask => "cask",
        InstallSource::PkgInstaller => "pkg",
        InstallSource::PackageManager => {
            if app.meta.cask_token.is_some() {
                "cask"
            } else if app.meta.formula.is_some() {
                "brew"
            } else {
                "package"
            }
        }
        InstallSource::WindowsRegistry => "registry",
        InstallSource::ProgramFiles => "dir",
        InstallSource::LocalAppData => "local",
        InstallSource::AppxPackage => "appx",
        InstallSource::WslPackage => "wsl",
        InstallSource::Driver => "driver",
        _ => "other",
    }
}

/// Checks every configured provider against the scanned inventory.
fn check(profile_path: &Path, json: bool) -> Result<()> {
    let profile = Profile::load_or_default(profile_path)?;
    let report = ops::check(&profile);
    let snapshot = state::CheckSnapshot::from_report(&report);
    let _ = snapshot.save();
    if json {
        println!("{}", serde_json::to_string_pretty(&snapshot)?);
    } else {
        if report.updates.is_empty() {
            println!("everything is up to date");
        }
        for update in &report.updates {
            let installed = update
                .app
                .version
                .as_ref()
                .map_or("unknown", AppVersion::as_str);
            let provider = update.scope.wsl_distro().map_or_else(
                || update.provider.clone(),
                |distro| format!("{}:{distro}", update.provider),
            );
            println!(
                "{}\t{installed} -> {}\t{}\t[{provider}]",
                update.app.name, update.available, update.package
            );
        }
        for leftover in &report.leftovers {
            let kind = leftover_kind_label(leftover.kind);
            println!("leftover\t{}\t{kind}\t{}", leftover.name, leftover.detail);
        }
    }
    for error in &report.errors {
        eprintln!("error: {error}");
    }
    if !report.errors.is_empty() {
        bail!("{} provider(s) failed", report.errors.len());
    }
    if !report.updates.is_empty() {
        // Script-friendly: 10 means updates are available.
        std::process::exit(10);
    }
    Ok(())
}

/// Prints release details and notes for one offered update.
fn show(profile_path: &Path, package: &str, json: bool) -> Result<()> {
    let profile = Profile::load_or_default(profile_path)?;
    let report = ops::check(&profile);
    for error in &report.errors {
        eprintln!("error: {error}");
    }
    let Some(update) = report
        .updates
        .iter()
        .find(|update| update.package == package)
    else {
        if !report.errors.is_empty() {
            bail!("cannot check every provider");
        }
        bail!("no update offered for package {package}");
    };
    if json {
        println!("{}", serde_json::to_string_pretty(update)?);
        return Ok(());
    }
    let installed = update
        .app
        .version
        .as_ref()
        .map_or("unknown", AppVersion::as_str);
    println!("{} ({})", update.app.name, update.provider);
    println!("installed: {installed}");
    println!("available: {}", update.available);
    if let Some(date) = &update.available_released {
        println!("released: {date}");
    }
    if let Some(url) = &update.release_url {
        println!("release: {url}");
    }
    if let Some(notes) = &update.release_notes {
        println!();
        println!("{notes}");
    }
    Ok(())
}

/// Skips the offered version of one update in the local profile.
fn skip(profile_path: &Path, package: &str) -> Result<()> {
    let mut profile = Profile::load_or_default(profile_path)?;
    let report = ops::check(&profile);
    for error in &report.errors {
        eprintln!("error: {error}");
    }
    let Some(update) = report
        .updates
        .iter()
        .find(|update| update.package == package)
    else {
        if !report.errors.is_empty() {
            bail!("cannot check every provider");
        }
        bail!("no update offered for package {package}");
    };
    profile.skip_update(update);
    profile.save(profile_path)?;
    println!("skipped {} {}", update.app.name, update.available);
    Ok(())
}

/// Clears the skipped versions for one package.
fn unskip(profile_path: &Path, package: &str) -> Result<()> {
    let mut profile = Profile::load_or_default(profile_path)?;
    let changed = profile.unskip_package(package);
    if changed == 0 {
        bail!("no skipped versions for package {package}");
    }
    profile.save(profile_path)?;
    println!("unskipped {package}");
    Ok(())
}

/// Installs selected updates.
fn upgrade(
    profile_path: &Path,
    id: Option<&str>,
    all: bool,
    auto: bool,
    close_blockers: bool,
) -> Result<()> {
    if !all && !auto && id.is_none() {
        bail!("pass --id <package>, --all or --auto");
    }
    let profile = Profile::load_or_default(profile_path)?;
    let report = ops::check(&profile);
    let _ = state::CheckSnapshot::from_report(&report).save();
    for error in &report.errors {
        eprintln!("error: {error}");
    }
    let selected: Vec<&AppUpdate> = report
        .updates
        .iter()
        .filter(|update| {
            all || (auto && profile.allows_auto(update)) || id == Some(update.package.as_str())
        })
        .collect();
    if selected.is_empty() {
        if report.errors.is_empty() {
            println!("nothing to upgrade");
            return Ok(());
        }
        bail!("cannot check every provider");
    }

    let mut log = OperationLog::create().ok();
    let mut failures = 0usize;
    for update in &selected {
        let label = format!("{} ({})", update.app.name, update.package);
        println!("upgrading {} ({})", update.app.name, update.package);
        if let Some(log) = &mut log {
            log.record(&format!("installing {label}"));
        }
        let mut result = ops::install(&profile, update);
        if result.is_err() {
            let blockers = chipacabra_core::blockers::detect(update);
            if !blockers.is_empty() {
                println!(
                    "blocked by: {}",
                    chipacabra_core::blockers::describe(&blockers)
                );
                let should_close = close_blockers || confirm_close_blockers();
                if should_close {
                    match chipacabra_core::blockers::close(&blockers) {
                        Ok(()) => result = ops::install(&profile, update),
                        Err(error) => eprintln!("cannot close blockers: {error}"),
                    }
                } else {
                    eprintln!("hint: close the blocking process and retry, or pass --close-blockers");
                }
            }
        }
        match result {
            Ok(()) => {
                println!("done: {}", update.package);
                if let Some(log) = &mut log {
                    log.record(&format!("ok {label}"));
                }
                let entry = HistoryEntry::new(
                    "install",
                    &update.app.name,
                    Some(&update.package),
                    true,
                    format!("updated to {}", update.available),
                );
                let _ = state::append_history(&entry);
            }
            Err(error) => {
                failures += 1;
                eprintln!("failed: {label}: {error}");
                if let Some(log) = &mut log {
                    log.record(&format!("failed {label}: {error}"));
                }
                let entry = HistoryEntry::new(
                    "install",
                    &update.app.name,
                    Some(&update.package),
                    false,
                    error.to_string(),
                );
                let _ = state::append_history(&entry);
            }
        }
    }
    if let Some(log) = &log {
        println!("log: {}", log.path().display());
    }
    if failures > 0 {
        bail!("{failures} upgrade(s) failed");
    }
    Ok(())
}

/// Runs one unattended scheduled check (`notify` or `auto`).
fn auto_mode(profile_path: &Path, mode: &str) -> Result<()> {
    let mode = ScheduleMode::parse(mode).ok_or_else(|| anyhow!("mode must be notify or auto"))?;
    let profile = Profile::load_or_default(profile_path)?;
    let report = ops::check(&profile);
    let _ = state::CheckSnapshot::from_report(&report).save();
    for error in &report.errors {
        eprintln!("error: {error}");
    }
    if mode == ScheduleMode::Auto {
        let eligible: Vec<&AppUpdate> = report
            .updates
            .iter()
            .filter(|update| profile.allows_auto(update))
            .collect();
        if eligible.is_empty() {
            return Ok(());
        }
        let mut log = OperationLog::create().ok();
        let mut succeeded = 0usize;
        let mut failed = 0usize;
        for update in &eligible {
            let label = format!("{} ({})", update.app.name, update.package);
            if let Some(log) = &mut log {
                log.record(&format!("installing {label}"));
            }
            match ops::install(&profile, update) {
                Ok(()) => {
                    succeeded += 1;
                    println!("done: {}", update.package);
                    if let Some(log) = &mut log {
                        log.record(&format!("ok {label}"));
                    }
                    let entry = HistoryEntry::new(
                        "install",
                        &update.app.name,
                        Some(&update.package),
                        true,
                        format!("auto updated to {}", update.available),
                    );
                    let _ = state::append_history(&entry);
                }
                Err(error) => {
                    failed += 1;
                    eprintln!("failed: {label}: {error}");
                    if let Some(log) = &mut log {
                        log.record(&format!("failed {label}: {error}"));
                    }
                    let entry = HistoryEntry::new(
                        "install",
                        &update.app.name,
                        Some(&update.package),
                        false,
                        error.to_string(),
                    );
                    let _ = state::append_history(&entry);
                }
            }
        }
        if let Some(log) = &log {
            println!("log: {}", log.path().display());
        }
        let body = if failed == 0 {
            format!("Installed {succeeded} update(s)")
        } else if succeeded == 0 {
            format!("Failed to install {failed} update(s)")
        } else {
            format!("Installed {succeeded}, failed {failed}")
        };
        let _ = automation::notify("chipacabra", &body);
        if failed > 0 {
            bail!("{failed} upgrade(s) failed");
        }
        return Ok(());
    }
    if !report.updates.is_empty() {
        let count = report.updates.len();
        let names: Vec<&str> = report
            .updates
            .iter()
            .take(3)
            .map(|update| update.app.name.as_str())
            .collect();
        let mut body = names.join(", ");
        if count > 3 {
            body.push_str(&format!(" and {} more", count - 3));
        }
        let _ = automation::notify(
            &format!(
                "{count} update{} available",
                if count == 1 { "" } else { "s" }
            ),
            &body,
        );
    }
    Ok(())
}

/// Short label for a leftover kind.
fn leftover_kind_label(kind: chipacabra_core::leftovers::LeftoverKind) -> &'static str {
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
fn list_leftovers(json: bool) -> Result<()> {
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

/// Restores a quarantined cleanup operation.
fn run_undo(id: Option<String>) -> Result<()> {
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
fn run_doctor(json: bool) -> Result<()> {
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
fn run_history(json: bool) -> Result<()> {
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
fn schedule(profile_path: &Path, action: ScheduleAction) -> Result<()> {
    match action {
        ScheduleAction::Enable { at, mode } => {
            let mode = ScheduleMode::parse(&mode)
                .ok_or_else(|| anyhow!("mode must be notify or auto"))?;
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
                if status.enabled { "enabled" } else { "disabled" },
                status.detail
            );
        }
    }
    Ok(())
}

/// Asks on an interactive terminal whether blocking processes may be closed.
fn confirm_close_blockers() -> bool {
    use std::io::{IsTerminal as _, Write as _};

    if !std::io::stdin().is_terminal() {
        return false;
    }
    eprint!("close them and retry? [y/N] ");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line).is_err() {
        return false;
    }
    matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

/// Merges the local profile with a shared copy and writes both back.
fn sync_profile(profile_path: &Path, remote: Option<std::path::PathBuf>) -> Result<()> {
    let remote = remote
        .or_else(|| std::env::var_os("CHIPACABRA_SYNC_PATH").map(std::path::PathBuf::from))
        .ok_or_else(|| anyhow::anyhow!("pass --remote <path> or set CHIPACABRA_SYNC_PATH"))?;
    let report = chipacabra_core::sync::sync_profiles(profile_path, &remote)?;
    println!(
        "synced {} ({} added, {} updated, {} removed, {} rules){}",
        remote.display(),
        report.added,
        report.updated,
        report.removed,
        report.rules,
        if report.remote_created {
            " [created shared profile]"
        } else {
            ""
        }
    );
    Ok(())
}

/// Remembers an application-to-repository mapping in the profile.
fn learn(
    profile_path: &Path,
    name: String,
    repo: Option<String>,
    asset: Option<String>,
    silent_args: Option<String>,
) -> Result<()> {
    let mut profile = Profile::load_or_default(profile_path)?;
    let apps = chipacabra_core::scan::installed_apps();
    match ops::learn_github(
        &mut profile,
        &apps,
        &name,
        repo.as_deref(),
        asset.as_deref(),
        silent_args.as_deref(),
    ) {
        Ok(result) => {
            profile.save(profile_path)?;
            if result.matched {
                println!("matched {} -> {}", name, result.repo);
            }
            println!("learned: {name} -> github {}", result.repo);
            Ok(())
        }
        Err(ops::LearnError::Ambiguous(matches)) => {
            println!("ambiguous match for \"{name}\"; pass owner/repo explicitly:");
            for matched in matches.iter().take(5) {
                println!("  {:>3}  {}", matched.score, matched.candidate.full_name);
                if let Some(description) = &matched.candidate.description {
                    println!("       {description}");
                }
            }
            bail!("cannot pick a repository for \"{name}\" automatically")
        }
        Err(ops::LearnError::NoMatch) => {
            bail!("no GitHub repository looks like \"{name}\"; pass owner/repo explicitly")
        }
        Err(ops::LearnError::Provider(error)) => Err(error.into()),
    }
}
