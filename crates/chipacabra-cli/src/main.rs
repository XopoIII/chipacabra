//! `chipacabra` command line interface.

mod tui;

use std::path::Path;

use anyhow::{Result, bail};
use chipacabra_core::config::Profile;
use chipacabra_core::model::{AppUpdate, InstalledApp};
use chipacabra_core::oplog::OperationLog;
use chipacabra_core::version::AppVersion;
use chipacabra_core::ops;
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
    Check,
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
        /// Close processes blocking the update and retry once.
        #[arg(long)]
        close_blockers: bool,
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

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Some(Command::Scan { json, unmanaged }) => scan(json, unmanaged, &cli.profile)?,
        Some(Command::Check) => check(&cli.profile)?,
        Some(Command::Show { package, json }) => show(&cli.profile, &package, json)?,
        Some(Command::Skip { package }) => skip(&cli.profile, &package)?,
        Some(Command::Unskip { package }) => unskip(&cli.profile, &package)?,
        Some(Command::Upgrade {
            id,
            all,
            close_blockers,
        }) => upgrade(&cli.profile, id.as_deref(), all, close_blockers)?,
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
fn check(profile_path: &Path) -> Result<()> {
    let profile = Profile::load_or_default(profile_path)?;
    let report = ops::check(&profile);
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
        let kind = match leftover.kind {
            chipacabra_core::leftovers::LeftoverKind::OrphanedApp => "app",
            chipacabra_core::leftovers::LeftoverKind::BrokenShortcut => "shortcut",
            chipacabra_core::leftovers::LeftoverKind::WslResidualConfig => "wsl-config",
            chipacabra_core::leftovers::LeftoverKind::WslOrphanedPackage => "wsl-orphan",
        };
        println!("leftover\t{}\t{kind}\t{}", leftover.name, leftover.detail);
    }
    for error in &report.errors {
        eprintln!("error: {error}");
    }
    if report.errors.is_empty() {
        Ok(())
    } else {
        bail!("{} provider(s) failed", report.errors.len())
    }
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
    close_blockers: bool,
) -> Result<()> {
    if !all && id.is_none() {
        bail!("pass --id <package> or --all");
    }
    let profile = Profile::load_or_default(profile_path)?;
    let report = ops::check(&profile);
    for error in &report.errors {
        eprintln!("error: {error}");
    }
    let selected: Vec<&AppUpdate> = report
        .updates
        .iter()
        .filter(|update| all || id == Some(update.package.as_str()))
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
            }
            Err(error) => {
                failures += 1;
                eprintln!("failed: {label}: {error}");
                if let Some(log) = &mut log {
                    log.record(&format!("failed {label}: {error}"));
                }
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
