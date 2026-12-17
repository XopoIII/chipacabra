//! `chipacabra` command line interface.

use anyhow::Result;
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
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Some(Command::Scan { json }) => scan(json)?,
        Some(Command::Check) => check(),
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
                .map_or("unknown", |version| version.as_str());
            println!("{}\t{version}\t{}", app.name, app.entry_id);
        }
    }
    Ok(())
}

fn check() {
    println!("no providers are implemented yet");
}
