//! `chipacabra` command line interface.

mod actions_cmds;
mod auth_cmds;
mod commands;
mod profile_cmds;
mod self_update_cmd;
mod tools;
mod tui;

use anyhow::Result;
use chipacabra_core::config::Profile;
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
    #[command(alias = "apps")]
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
        /// Confirm an update whose publisher identity changed.
        #[arg(long)]
        allow_publisher_change: bool,
        /// Confirm an update with weaker evidence than the previous release.
        #[arg(long)]
        allow_weaker_evidence: bool,
    },
    /// Checks for or installs updates of the cpc CLI itself.
    SelfUpdate {
        /// Only report whether a newer version is available (exit 10 if yes).
        #[arg(long)]
        check: bool,
        /// Skip the confirmation prompt.
        #[arg(long, short = 'y')]
        yes: bool,
        /// Print machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Runs a scheduled check: notify or install allowlisted updates.
    Auto {
        /// `notify` (default) only reports updates; `auto` installs `auto = true` rules.
        #[arg(long, default_value = "notify")]
        mode: String,
    },
    /// Signs in to GitHub or shows the current GitHub account.
    Auth {
        /// Action to perform.
        #[command(subcommand)]
        action: AuthAction,
    },
    /// Diagnoses provider tools, tokens, cache, last check and scheduler.
    Doctor {
        /// Apply safe automatic fixes for failing or warning checks.
        #[arg(long)]
        fix: bool,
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
    /// Cleans leftovers after showing a plan and confirmation.
    #[command(alias = "cleanup")]
    Clean {
        /// Clean only these leftover ids (repeatable).
        #[arg(long = "id")]
        ids: Vec<String>,
        /// Select every safe leftover.
        #[arg(long)]
        all: bool,
        /// Also select review-risk leftovers when used with --all.
        #[arg(long)]
        include_review: bool,
        /// Show the plan without removing anything.
        #[arg(long)]
        dry_run: bool,
        /// Skip the interactive confirmation prompt.
        #[arg(long, short = 'y')]
        yes: bool,
        /// Print machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Previews and runs source cache cleanup actions.
    Maintenance {
        /// Limit to these providers (repeatable); defaults to all known sources.
        #[arg(long = "provider")]
        providers: Vec<String>,
        /// Limit to these action ids, for example brew.cleanup (repeatable).
        #[arg(long = "id")]
        ids: Vec<String>,
        /// Show the plan without removing anything.
        #[arg(long)]
        dry_run: bool,
        /// Skip the interactive confirmation prompt.
        #[arg(long, short = 'y')]
        yes: bool,
        /// Print machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Previews and removes one installed application.
    Uninstall {
        /// Application name, package id or update key to remove.
        target: String,
        /// Select specific leftover item ids (macOS).
        #[arg(long = "leftover")]
        leftovers: Vec<String>,
        /// Show the plan without removing anything.
        #[arg(long)]
        dry_run: bool,
        /// Skip the interactive confirmation prompt.
        #[arg(long, short = 'y')]
        yes: bool,
        /// Print machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Lists review-only orphaned application data under Library/AppData.
    Orphans {
        /// Print orphaned data candidates as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Lists quarantined cleanup operations.
    Quarantine {
        /// Print quarantined operations as JSON.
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
    /// Shows the largest directories and files under a path.
    Storage {
        /// Directory to scan; defaults to the home directory.
        #[arg(long)]
        path: Option<std::path::PathBuf>,
        /// Number of entries to show.
        #[arg(long, default_value_t = 15)]
        limit: usize,
        /// Also list files at least this many megabytes large.
        #[arg(long)]
        files: Option<u64>,
        /// Print the result as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Opens the interactive terminal UI.
    Tui,
    /// Synchronises the profile with a shared folder or private GitHub Gist.
    Sync {
        /// Path to the shared `apps.toml`. Defaults to `CHIPACABRA_SYNC_PATH`.
        #[arg(long)]
        remote: Option<std::path::PathBuf>,
        /// Use the private GitHub Gist configured in settings (or find/create one).
        #[arg(long)]
        gist: bool,
        /// Link a specific GitHub Gist id or URL.
        #[arg(long)]
        id: Option<String>,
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

/// Subcommands of `cpc auth`.
#[derive(Debug, Subcommand)]
enum AuthAction {
    /// Starts GitHub Device Flow or reads a personal access token from stdin.
    Login {
        /// Read a personal access token from standard input instead of Device Flow.
        #[arg(long)]
        token_stdin: bool,
    },
    /// Shows the signed-in GitHub account and API quota.
    Status,
    /// Removes the stored GitHub token.
    Logout,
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

/// Applies explicit trust overrides for one manual upgrade process and runs it.
#[expect(
    clippy::fn_params_excessive_bools,
    reason = "CLI upgrade flags mirror the command line"
)]
fn run_upgrade(
    profile: &std::path::Path,
    id: Option<&str>,
    all: bool,
    auto: bool,
    close_blockers: bool,
    allow_publisher_change: bool,
    allow_weaker_evidence: bool,
) -> Result<()> {
    chipacabra_core::trust::set_allow_publisher_change(allow_publisher_change);
    chipacabra_core::trust::set_allow_weaker_evidence(allow_weaker_evidence);
    commands::upgrade(profile, id, all, auto, close_blockers)
}

#[expect(clippy::too_many_lines, reason = "top-level command dispatch")]
fn main() -> Result<()> {
    let cli = Cli::parse();
    chipacabra_core::quarantine::prune_defaults();

    match cli.command {
        Some(Command::Scan { json, unmanaged }) => commands::scan(json, unmanaged, &cli.profile)?,
        Some(Command::Check { json }) => commands::check(&cli.profile, json)?,
        Some(Command::Show { package, json }) => commands::show(&cli.profile, &package, json)?,
        Some(Command::Skip { package }) => commands::skip(&cli.profile, &package)?,
        Some(Command::Unskip { package }) => commands::unskip(&cli.profile, &package)?,
        Some(Command::Upgrade {
            id,
            all,
            auto,
            close_blockers,
            allow_publisher_change,
            allow_weaker_evidence,
        }) => run_upgrade(
            &cli.profile,
            id.as_deref(),
            all,
            auto,
            close_blockers,
            allow_publisher_change,
            allow_weaker_evidence,
        )?,
        Some(Command::SelfUpdate { check, yes, json }) => self_update_cmd::run(check, yes, json)?,
        Some(Command::Auto { mode }) => commands::auto_mode(&cli.profile, &mode)?,
        Some(Command::Auth { action }) => match action {
            AuthAction::Login { token_stdin } => auth_cmds::login(token_stdin)?,
            AuthAction::Status => auth_cmds::status()?,
            AuthAction::Logout => auth_cmds::logout()?,
        },
        Some(Command::Doctor { fix, json }) => {
            if fix {
                actions_cmds::run_doctor_fix(&cli.profile, json)?;
            } else {
                tools::run_doctor(json)?;
            }
        }
        Some(Command::Leftovers { json }) => tools::list_leftovers(json)?,
        Some(Command::Clean {
            ids,
            all,
            include_review,
            dry_run,
            yes,
            json,
        }) => {
            let selection = if ids.is_empty() {
                if all {
                    actions_cmds::CleanSelection::All { include_review }
                } else {
                    actions_cmds::CleanSelection::None
                }
            } else {
                actions_cmds::CleanSelection::Ids(ids)
            };
            actions_cmds::run_clean(actions_cmds::CleanOptions {
                selection,
                dry_run,
                yes,
                json,
            })?;
        }
        Some(Command::Maintenance {
            providers,
            ids,
            dry_run,
            yes,
            json,
        }) => actions_cmds::run_maintenance(&providers, &ids, dry_run, yes, json)?,
        Some(Command::Uninstall {
            target,
            leftovers,
            dry_run,
            yes,
            json,
        }) => actions_cmds::run_uninstall(&cli.profile, &target, &leftovers, dry_run, yes, json)?,
        Some(Command::Orphans { json }) => tools::list_orphans(json)?,
        Some(Command::Quarantine { json }) => actions_cmds::run_quarantine(json)?,
        Some(Command::Undo { id }) => tools::run_undo(id)?,
        Some(Command::History { json }) => tools::run_history(json)?,
        Some(Command::Schedule { action }) => tools::schedule(&cli.profile, action)?,
        Some(Command::Storage {
            path,
            limit,
            files,
            json,
        }) => tools::run_storage(path.as_deref(), limit, files, json)?,
        Some(Command::Tui) => {
            let sync_error = chipacabra_core::gist_sync::auto_sync(&cli.profile)
                .err()
                .map(|error| error.to_string());
            let profile = Profile::load_or_default(&cli.profile)?;
            tui::run(&cli.profile, profile, sync_error)?;
        }
        Some(Command::Sync { remote, gist, id }) => {
            profile_cmds::sync_profile(&cli.profile, remote, gist, id)?;
        }
        Some(Command::Learn {
            name,
            repo,
            asset,
            silent_args,
        }) => profile_cmds::learn(&cli.profile, name, repo, asset, silent_args)?,
        None => {
            tools::print_brand_banner("Personal-first software updater");
            println!();
            Cli::command().print_help()?;
        }
    }

    Ok(())
}

#[cfg(test)]
#[path = "main_tests.rs"]
mod tests;
