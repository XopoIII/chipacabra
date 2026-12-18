//! `chipacabra` command line interface.

mod tui;

use std::path::Path;

use anyhow::{Result, bail};
use chipacabra_core::config::{AppRule, Profile};
use chipacabra_core::model::{
    AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions,
};
use chipacabra_core::oplog::OperationLog;
use chipacabra_core::scan::normalize;
use chipacabra_core::version::AppVersion;
use chipacabra_core::{matching, ops};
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
    },
    /// Checks configured providers for updates.
    Check,
    /// Installs available updates.
    Upgrade {
        /// Package id to upgrade, as printed by `check`.
        #[arg(long)]
        id: Option<String>,
        /// Upgrade everything that has an update.
        #[arg(long)]
        all: bool,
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
        Some(Command::Scan { json }) => scan(json)?,
        Some(Command::Check) => check(&cli.profile)?,
        Some(Command::Upgrade { id, all }) => upgrade(&cli.profile, id.as_deref(), all)?,
        Some(Command::Tui) => tui::run(Profile::load_or_default(&cli.profile)?)?,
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

fn scan(json: bool) -> Result<()> {
    let apps = chipacabra_core::scan::installed_apps();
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

/// Installs selected updates.
fn upgrade(profile_path: &Path, id: Option<&str>, all: bool) -> Result<()> {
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
        match ops::install(&profile, update) {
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
    let repo = match repo {
        Some(repo) => repo,
        None => auto_repo(&profile, &name)?,
    };
    let existing = profile.find(&name, "github").cloned();
    let rule = AppRule {
        name: name.clone(),
        provider: "github".to_owned(),
        id: repo.clone(),
        pin: existing.as_ref().and_then(|rule| rule.pin.clone()),
        asset: asset.or_else(|| existing.as_ref().and_then(|rule| rule.asset.clone())),
        silent_args: silent_args
            .or_else(|| existing.as_ref().and_then(|rule| rule.silent_args.clone())),
        sha256: existing.as_ref().and_then(|rule| rule.sha256.clone()),
    };
    profile.upsert(rule);
    profile.save(profile_path)?;
    println!("learned: {name} -> github {repo}");
    Ok(())
}

/// Searches GitHub for the repository of an application and picks a confident match.
fn auto_repo(profile: &Profile, name: &str) -> Result<String> {
    let apps = chipacabra_core::scan::installed_apps();
    let normalized = normalize::name(name);
    let app = apps
        .iter()
        .find(|app| normalize::name(&app.name) == normalized)
        .cloned()
        .unwrap_or_else(|| synthetic_app(name));
    let matches = ops::github_provider(profile).suggest(&app)?;
    if let Some(best) = matching::pick(&matches) {
        println!(
            "matched {} -> {} (score {})",
            app.name, best.candidate.full_name, best.score
        );
        return Ok(best.candidate.full_name.clone());
    }
    if matches.is_empty() {
        bail!("no GitHub repository looks like \"{name}\"; pass owner/repo explicitly");
    }
    println!("ambiguous match for \"{name}\"; pass owner/repo explicitly:");
    for matched in matches.iter().take(5) {
        println!("  {:>3}  {}", matched.score, matched.candidate.full_name);
        if let Some(description) = &matched.candidate.description {
            println!("       {description}");
        }
    }
    bail!("cannot pick a repository for \"{name}\" automatically")
}

/// An entry standing in for an application that is not installed here.
fn synthetic_app(name: &str) -> InstalledApp {
    InstalledApp {
        entry_id: EntryId::new("learn"),
        name: name.to_owned(),
        publisher: None,
        version: None,
        reported_versions: ReportedVersions::default(),
        source: InstallSource::PackageManager,
        install: InstallInfo::default(),
        uninstall: None,

        meta: chipacabra_core::model::AppMeta::default(),
    }
}
