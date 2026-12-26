//! Update, skip and auto-run commands backed by `chipacabra-app`.

use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Result, anyhow, bail};
use chipacabra_app::{AppEvent, CheckMode, CheckRequest, OperationContext};
use chipacabra_core::automation::{self, ScheduleMode};
use chipacabra_core::config::Profile;
use chipacabra_core::model::{AppUpdate, InstalledApp, update_key};
use chipacabra_core::policy;
use chipacabra_core::state::CheckSnapshot;
use chipacabra_core::version::AppVersion;

use crate::tools::leftover_kind_label;

pub(crate) fn scan(json: bool, unmanaged: bool, profile_path: &Path) -> Result<()> {
    let mut apps = chipacabra_app::updates::installed_apps();
    if unmanaged {
        let profile = Profile::load_or_default(profile_path)?;
        apps = chipacabra_app::updates::unmanaged_apps(&profile, &apps);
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

/// Prints a non-fatal profile sync warning.
fn print_sync_warning(error: Option<&str>) {
    if let Some(error) = error {
        eprintln!("warning: profile sync failed: {error}");
    }
}

/// Builds a legacy snapshot view from shared check results.
fn snapshot_from_results(results: &chipacabra_app::CheckResults) -> CheckSnapshot {
    CheckSnapshot {
        checked_at: results.checked_at,
        updates: results.updates.clone(),
        leftovers: results.leftovers.clone(),
        errors: results.errors.clone(),
        unmanaged: results.unmanaged.clone(),
        security: results.security.clone(),
        warnings: results.warnings.clone(),
    }
}

/// Checks every configured provider against the scanned inventory.
pub(crate) fn check(profile_path: &Path, json: bool) -> Result<()> {
    let context = OperationContext::new();
    let request = CheckRequest::all(profile_path.to_path_buf());
    let results =
        chipacabra_app::updates::check(&request, &context, &mut chipacabra_app::ignore_event)?;
    print_sync_warning(results.sync_error.as_deref());
    let snapshot = snapshot_from_results(&results);
    let _ = snapshot.save();
    if json {
        println!("{}", serde_json::to_string_pretty(&snapshot)?);
    } else {
        if results.updates.is_empty() {
            println!("everything is up to date");
        }
        for update in &results.updates {
            let installed = update
                .app
                .version
                .as_ref()
                .map_or("unknown", AppVersion::as_str);
            let provider = update.scope.wsl_distro().map_or_else(
                || update.provider.clone(),
                |distro| format!("{}:{distro}", update.provider),
            );
            let status = if update.is_pending_reboot() {
                " · restart pending"
            } else if update.requires_restart() {
                " · restart required"
            } else {
                ""
            };
            println!(
                "{}\t{installed} -> {}\t{}\t[{provider}{status}]",
                update.app.name, update.available, update.package
            );
        }
        for leftover in &results.leftovers {
            let kind = leftover_kind_label(leftover.kind);
            println!("leftover\t{}\t{kind}\t{}", leftover.name, leftover.detail);
        }
    }
    for warning in &results.warnings {
        eprintln!("warning: {warning}");
    }
    for error in &results.errors {
        eprintln!("error: {error}");
    }
    if !results.errors.is_empty() {
        bail!("{} provider(s) failed", results.errors.len());
    }
    if !results.updates.is_empty() {
        // Script-friendly: 10 means updates are available.
        std::process::exit(10);
    }
    Ok(())
}

/// Prints release details and notes for one offered update.
pub(crate) fn show(profile_path: &Path, package: &str, json: bool) -> Result<()> {
    let context = OperationContext::new();
    let results = chipacabra_app::updates::check_silent(profile_path, CheckMode::All, &context)?;
    for error in &results.errors {
        eprintln!("error: {error}");
    }
    let Some(update) = results
        .updates
        .iter()
        .find(|update| update.package == package)
    else {
        if !results.errors.is_empty() {
            bail!("cannot check every provider");
        }
        bail!("no update offered for package {package}");
    };
    let security = results.security.get(&update_key(update));
    if json {
        let mut value = serde_json::to_value(update)?;
        if let Some(info) = security
            && let Some(object) = value.as_object_mut()
        {
            object.insert("security".to_owned(), serde_json::to_value(info)?);
        }
        println!("{}", serde_json::to_string_pretty(&value)?);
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
    if let Some(info) = security {
        print_security_info(info);
    }
    Ok(())
}

/// Prints advisory comparison details for `cpc show`.
fn print_security_info(info: &chipacabra_core::osv::SecurityInfo) {
    for (label, items) in [
        ("fixes", &info.fixes),
        ("still affects", &info.remaining),
        ("introduces", &info.introduced),
    ] {
        if !items.is_empty() {
            let ids: Vec<&str> = items.iter().map(|item| item.id.as_str()).collect();
            println!("security {label}: {}", ids.join(", "));
        }
    }
}

/// Skips the offered version of one update in the local profile.
pub(crate) fn skip(profile_path: &Path, package: &str) -> Result<()> {
    let context = OperationContext::new();
    let results = chipacabra_app::updates::check_silent(profile_path, CheckMode::All, &context)?;
    for error in &results.errors {
        eprintln!("error: {error}");
    }
    let Some(update) = results
        .updates
        .iter()
        .find(|update| update.package == package)
    else {
        if !results.errors.is_empty() {
            bail!("cannot check every provider");
        }
        bail!("no update offered for package {package}");
    };
    chipacabra_app::updates::skip_update(profile_path, update)?;
    println!("skipped {} {}", update.app.name, update.available);
    Ok(())
}

/// Clears the skipped versions for one package.
pub(crate) fn unskip(profile_path: &Path, package: &str) -> Result<()> {
    let changed = chipacabra_app::updates::unskip_package(profile_path, package)?;
    if changed == 0 {
        bail!("no skipped versions for package {package}");
    }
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
    let context = OperationContext::new();
    let results = chipacabra_app::updates::check_silent(profile_path, CheckMode::All, &context)?;
    for error in &results.errors {
        eprintln!("error: {error}");
    }
    let today = policy::today_days();
    let mut selected = Vec::new();
    for update in &results.updates {
        let allowed_auto =
            profile.allows_auto_with(update, results.hints.get(&update_key(update)), today);
        let matched = all || (auto && allowed_auto) || id == Some(update.package.as_str());
        if !matched {
            continue;
        }
        if update.is_pending_reboot() {
            println!(
                "restart pending: {} ({}) is already installed — restart to finish",
                update.app.name, update.package
            );
            continue;
        }
        selected.push(update.clone());
    }
    if selected.is_empty() {
        if results.errors.is_empty() {
            println!("nothing to upgrade");
            return Ok(());
        }
        bail!("cannot check every provider");
    }
    let mut sink = |event: AppEvent| match event {
        AppEvent::InstallProgress(progress) => {
            println!("upgrading {} ({})", progress.name, progress.package);
        }
        AppEvent::InstallResult(result) => {
            if result.ok {
                println!("done: {}", result.package);
            } else {
                eprintln!(
                    "failed: {} ({}): {}",
                    result.name,
                    result.package,
                    result.error.as_deref().unwrap_or("unknown error")
                );
            }
        }
        _ => {}
    };
    let mut confirm_blockers = |blockers: &[chipacabra_core::blockers::Blocker]| {
        println!(
            "blocked by: {}",
            chipacabra_core::blockers::describe(blockers)
        );
        let should_close = close_blockers || confirm_close_blockers();
        if !should_close {
            eprintln!("hint: close the blocking process and retry, or pass --close-blockers");
        }
        should_close
    };
    let summary = chipacabra_app::install::install_batch_with_blockers(
        &profile,
        &selected,
        &context,
        &mut sink,
        &mut confirm_blockers,
    );
    if let Some(log) = &summary.log_path {
        println!("log: {log}");
    }
    if summary.failed > 0 {
        bail!("{} upgrade(s) failed", summary.failed);
    }
    Ok(())
}

/// Runs one unattended scheduled check (`notify` or `auto`).
pub(crate) fn auto_mode(profile_path: &Path, mode: &str) -> Result<()> {
    let mode = ScheduleMode::parse(mode).ok_or_else(|| anyhow!("mode must be notify or auto"))?;
    let sync_error = chipacabra_app::profile::auto_sync(profile_path);
    print_sync_warning(sync_error.as_deref());
    let profile = Profile::load_or_default(profile_path)?;
    let context = OperationContext::new();
    let results = chipacabra_app::updates::check_silent(profile_path, CheckMode::All, &context)?;
    let _ = snapshot_from_results(&results).save();
    for error in &results.errors {
        eprintln!("error: {error}");
    }
    if mode == ScheduleMode::Auto {
        let today = policy::today_days();
        let eligible: Vec<AppUpdate> = results
            .updates
            .iter()
            .filter(|update| {
                profile.allows_auto_with(update, results.hints.get(&update_key(update)), today)
            })
            .cloned()
            .collect();
        if eligible.is_empty() {
            return Ok(());
        }
        let mut sink = |event: AppEvent| {
            if let AppEvent::InstallResult(result) = event {
                if result.ok {
                    println!("done: {}", result.package);
                } else {
                    eprintln!(
                        "failed: {} ({}): {}",
                        result.name,
                        result.package,
                        result.error.as_deref().unwrap_or("unknown error")
                    );
                }
            }
        };
        let summary =
            chipacabra_app::install::install_batch(&profile, &eligible, &context, &mut sink);
        if let Some(log) = &summary.log_path {
            println!("log: {log}");
        }
        let body = if summary.failed == 0 {
            format!("Installed {} update(s)", summary.succeeded)
        } else if summary.succeeded == 0 {
            format!("Failed to install {} update(s)", summary.failed)
        } else {
            format!("Installed {}, failed {}", summary.succeeded, summary.failed)
        };
        let _ = automation::notify("chipacabra", &body);
        if summary.failed > 0 {
            bail!("{} upgrade(s) failed", summary.failed);
        }
        return Ok(());
    }
    if !results.updates.is_empty() {
        let count = results.updates.len();
        let names: Vec<&str> = results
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
