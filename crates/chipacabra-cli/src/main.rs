//! `chipacabra` command line interface.

use anyhow::{Result, bail};
use clap::{CommandFactory, Parser, Subcommand};

/// Personal-first software updater.
#[derive(Debug, Parser)]
#[command(version, about)]
struct Cli {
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
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Some(Command::Scan { json }) => scan(json)?,
        Some(Command::Check) => check()?,
        Some(Command::Upgrade { id, all }) => upgrade(id.as_deref(), all)?,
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
            let version = app
                .version
                .as_ref()
                .map_or("unknown", chipacabra_core::version::AppVersion::as_str);
            println!("{}\t{version}\t{}", app.name, app.entry_id);
        }
    }
    Ok(())
}

/// Checks the winget provider against the scanned inventory.
#[cfg(windows)]
fn check() -> Result<()> {
    let updates = updates()?;
    if updates.is_empty() {
        println!("everything is up to date");
    }
    for update in &updates {
        let installed = update
            .app
            .version
            .as_ref()
            .map_or("unknown", chipacabra_core::version::AppVersion::as_str);
        println!(
            "{}\t{installed} -> {}\t{}",
            update.app.name, update.available, update.package
        );
    }
    Ok(())
}

/// The updates the winget provider reports for this machine.
#[cfg(windows)]
fn updates() -> Result<Vec<chipacabra_core::model::AppUpdate>> {
    use chipacabra_core::providers::Provider as _;

    let provider = chipacabra_core::providers::winget::Winget;
    let apps = chipacabra_core::scan::installed_apps();
    Ok(provider.check(&apps)?)
}

/// Installs selected updates.
#[cfg(windows)]
fn upgrade(id: Option<&str>, all: bool) -> Result<()> {
    use chipacabra_core::providers::Provider as _;

    if !all && id.is_none() {
        bail!("pass --id <package> or --all");
    }
    let provider = chipacabra_core::providers::winget::Winget;
    let updates = updates()?;
    let selected: Vec<_> = updates
        .iter()
        .filter(|update| all || id == Some(update.package.as_str()))
        .collect();
    if selected.is_empty() {
        println!("nothing to upgrade");
        return Ok(());
    }
    for update in selected {
        println!("upgrading {} ({})", update.app.name, update.package);
        provider.update(update)?;
        println!("done: {}", update.package);
    }
    Ok(())
}

/// No providers exist on this platform yet.
#[cfg(not(windows))]
fn check() -> Result<()> {
    println!("no providers are implemented on this platform yet");
    Ok(())
}

/// No providers exist on this platform yet.
#[cfg(not(windows))]
fn upgrade(_id: Option<&str>, _all: bool) -> Result<()> {
    check()
}
