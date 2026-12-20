//! Update, skip and auto-run commands.

use std::path::Path;

use anyhow::{Result, anyhow, bail};
use chipacabra_core::automation::{self, ScheduleMode};
use chipacabra_core::config::Profile;
use chipacabra_core::model::{AppUpdate, InstalledApp};
use chipacabra_core::oplog::OperationLog;
use chipacabra_core::ops;

use crate::tools::leftover_kind_label;
use chipacabra_core::state::{self, HistoryEntry};
use chipacabra_core::version::AppVersion;

pub(crate) fn scan(json: bool, unmanaged: bool, profile_path: &Path) -> Result<()> {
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
pub(crate) fn source_label(app: &InstalledApp) -> &'static str {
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
pub(crate) fn check(profile_path: &Path, json: bool) -> Result<()> {
    crate::profile_cmds::auto_sync(profile_path);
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
pub(crate) fn show(profile_path: &Path, package: &str, json: bool) -> Result<()> {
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
pub(crate) fn skip(profile_path: &Path, package: &str) -> Result<()> {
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
    crate::profile_cmds::auto_sync(profile_path);
    println!("skipped {} {}", update.app.name, update.available);
    Ok(())
}

/// Clears the skipped versions for one package.
pub(crate) fn unskip(profile_path: &Path, package: &str) -> Result<()> {
    let mut profile = Profile::load_or_default(profile_path)?;
    let changed = profile.unskip_package(package);
    if changed == 0 {
        bail!("no skipped versions for package {package}");
    }
    profile.save(profile_path)?;
    crate::profile_cmds::auto_sync(profile_path);
    println!("unskipped {package}");
    Ok(())
}

/// Installs selected updates.
pub(crate) fn upgrade(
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
                    eprintln!(
                        "hint: close the blocking process and retry, or pass --close-blockers"
                    );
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
pub(crate) fn auto_mode(profile_path: &Path, mode: &str) -> Result<()> {
    use std::fmt::Write as _;

    let mode = ScheduleMode::parse(mode).ok_or_else(|| anyhow!("mode must be notify or auto"))?;
    crate::profile_cmds::auto_sync(profile_path);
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
            let _ = write!(body, " and {} more", count - 3);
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

/// Asks on an interactive terminal whether blocking processes may be closed.
pub(crate) fn confirm_close_blockers() -> bool {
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
