//! `chipacabra` command line interface.

use std::path::Path;

use anyhow::{Result, bail};
use chipacabra_core::config::{AppRule, Profile};
use chipacabra_core::model::AppUpdate;
use chipacabra_core::version::AppVersion;
use clap::{CommandFactory, Parser, Subcommand};

/// Personal-first software updater.
#[derive(Debug, Parser)]
#[command(version, about)]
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
    /// Remembers how to update one application.
    Learn {
        /// Installed application name, as printed by `scan`.
        name: String,
        /// GitHub repository, owner/name.
        repo: String,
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
            println!("{}\t{version}\t{}", app.name, app.entry_id);
        }
    }
    Ok(())
}

/// Checks every configured provider against the scanned inventory.
fn check(profile_path: &Path) -> Result<()> {
    let profile = Profile::load_or_default(profile_path)?;
    let updates = updates(&profile)?;
    if updates.is_empty() {
        println!("everything is up to date");
    }
    for update in &updates {
        let installed = update
            .app
            .version
            .as_ref()
            .map_or("unknown", AppVersion::as_str);
        println!(
            "{}\t{installed} -> {}\t{}\t[{}]",
            update.app.name, update.available, update.package, update.provider
        );
    }
    Ok(())
}

/// Installs selected updates.
fn upgrade(profile_path: &Path, id: Option<&str>, all: bool) -> Result<()> {
    if !all && id.is_none() {
        bail!("pass --id <package> or --all");
    }
    let profile = Profile::load_or_default(profile_path)?;
    let updates = updates(&profile)?;
    let selected: Vec<&AppUpdate> = updates
        .iter()
        .filter(|update| all || id == Some(update.package.as_str()))
        .collect();
    if selected.is_empty() {
        println!("nothing to upgrade");
        return Ok(());
    }
    for update in selected {
        println!("upgrading {} ({})", update.app.name, update.package);
        install(&profile, update)?;
        println!("done: {}", update.package);
    }
    Ok(())
}

/// Runs the provider that owns an update.
fn install(profile: &Profile, update: &AppUpdate) -> Result<()> {
    use chipacabra_core::providers::Provider as _;

    match update.provider.as_str() {
        #[cfg(windows)]
        "winget" => chipacabra_core::providers::winget::Winget.update(update)?,
        "github" => github_provider(profile).update(update)?,
        other => bail!("unknown provider {other}"),
    }
    Ok(())
}

/// Remembers an application-to-repository mapping in the profile.
fn learn(
    profile_path: &Path,
    name: String,
    repo: String,
    asset: Option<String>,
    silent_args: Option<String>,
) -> Result<()> {
    let mut profile = Profile::load_or_default(profile_path)?;
    profile.upsert(AppRule {
        name: name.clone(),
        provider: "github".to_owned(),
        id: repo.clone(),
        pin: None,
        asset,
        silent_args,
        sha256: None,
    });
    profile.save(profile_path)?;
    println!("learned: {name} -> github {repo}");
    Ok(())
}

/// Updates from every configured provider.
fn updates(profile: &Profile) -> Result<Vec<AppUpdate>> {
    use chipacabra_core::providers::Provider as _;

    let apps = chipacabra_core::scan::installed_apps();
    let mut updates = Vec::new();
    #[cfg(windows)]
    {
        let winget = chipacabra_core::providers::winget::Winget;
        updates.extend(winget.check(&apps)?);
    }
    if has_github_rules(profile) {
        updates.extend(github_provider(profile).check(&apps)?);
    }
    Ok(updates)
}

/// Whether the profile has any GitHub rule.
fn has_github_rules(profile: &Profile) -> bool {
    profile.apps.iter().any(|rule| rule.provider == "github")
}

/// The GitHub provider configured from the profile.
fn github_provider(profile: &Profile) -> chipacabra_core::providers::github::Github {
    let rules = profile
        .apps
        .iter()
        .filter(|rule| rule.provider == "github")
        .cloned()
        .collect();
    let token = std::env::var("GITHUB_TOKEN")
        .ok()
        .or_else(|| std::env::var("GH_TOKEN").ok());
    chipacabra_core::providers::github::Github::new(
        rules,
        chipacabra_core::cache::cache_dir(),
        token,
    )
}
