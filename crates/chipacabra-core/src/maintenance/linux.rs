//! Linux host cache cleanup for distribution package managers and Flatpak.

use std::process::Command;

use crate::providers::ProviderError;
use crate::system::{PackageManager, Target};

use super::actions::action;
use super::output::{concise_failure_text, output_summary, truncate_tail};
use super::{COMMAND_TIMEOUT, MaintenanceAction, MaintenanceOutcome, MaintenanceProgress};

/// Existing desktop GUI cache directories on Linux.
pub(super) fn gui_cache_paths() -> Vec<std::path::PathBuf> {
    let Some(home) = super::actions::home_dir() else {
        return Vec::new();
    };
    [
        home.join(".cache/chipacabra-gui"),
        home.join(".cache/dev.chipacabra.gui"),
    ]
    .into_iter()
    .filter(|path| path.exists())
    .collect()
}

/// Builds cleanup actions for the `linux` and `flatpak` providers.
pub(super) fn provider_actions(provider: &str) -> Vec<MaintenanceAction> {
    if provider == "linux" {
        return linux_actions();
    }
    if provider == "flatpak" {
        return flatpak_actions();
    }
    Vec::new()
}

/// Detected Linux package-manager cleanup actions.
fn linux_actions() -> Vec<MaintenanceAction> {
    let Ok(managers) = crate::system::detect(&Target::Host) else {
        return Vec::new();
    };
    let mut actions = Vec::new();
    for manager in managers {
        match manager {
            PackageManager::Apt => {
                actions.push(action(
                    "linux.apt.cache",
                    "linux",
                    "cache",
                    Some("sudo apt-get clean"),
                    vec!["/var/cache/apt/archives".into()],
                    true,
                ));
                actions.push(action(
                    "linux.apt.autoremove",
                    "linux",
                    "old",
                    Some("sudo apt-get -y autoremove --purge"),
                    Vec::new(),
                    true,
                ));
            }
            PackageManager::Dnf => {
                actions.push(action(
                    "linux.dnf.cache",
                    "linux",
                    "cache",
                    Some("sudo dnf clean all"),
                    vec!["/var/cache/dnf".into()],
                    true,
                ));
                actions.push(action(
                    "linux.dnf.autoremove",
                    "linux",
                    "old",
                    Some("sudo dnf -y autoremove"),
                    Vec::new(),
                    true,
                ));
            }
            PackageManager::Pacman => {
                actions.push(action(
                    "linux.pacman.cache",
                    "linux",
                    "cache",
                    Some("sudo pacman -Sc --noconfirm"),
                    vec!["/var/cache/pacman/pkg".into()],
                    true,
                ));
            }
            PackageManager::Zypper => {
                actions.push(action(
                    "linux.zypper.cache",
                    "linux",
                    "cache",
                    Some("sudo zypper clean --all"),
                    vec!["/var/cache/zypp/packages".into()],
                    true,
                ));
            }
        }
    }
    actions
}

/// Flatpak cleanup actions.
fn flatpak_actions() -> Vec<MaintenanceAction> {
    if crate::ecosystems::command::find_program("flatpak").is_none() {
        return Vec::new();
    }
    vec![action(
        "flatpak.unused",
        "flatpak",
        "old",
        Some("flatpak uninstall --unused -y --noninteractive"),
        Vec::new(),
        false,
    )]
}

/// Runs one Linux maintenance command action.
pub(super) fn run_command_action(
    action: &MaintenanceAction,
    notify: &mut dyn FnMut(MaintenanceProgress),
) -> Result<MaintenanceOutcome, ProviderError> {
    notify(MaintenanceProgress {
        provider: action.provider.clone(),
        action_id: action.id.clone(),
        current: action.command.clone(),
        done: 0,
        total: None,
        bytes: 0,
    });
    let command = command_for(&action.id).ok_or_else(|| {
        ProviderError::Unavailable(format!("{}: cleanup tool is not available", action.id))
    })?;
    let output = crate::providers::process::run(command, COMMAND_TIMEOUT).map_err(|error| {
        if crate::cancel::is_requested() {
            ProviderError::Cancelled
        } else {
            error
        }
    })?;
    if crate::cancel::is_requested() {
        return Ok(MaintenanceOutcome {
            provider: action.provider.clone(),
            action_id: action.id.clone(),
            removed_items: 0,
            freed_bytes: Some(0),
            output: None,
            warnings: vec!["cleanup stopped by user".to_owned()],
            cancelled: true,
        });
    }
    if !output.status.success() {
        return Err(ProviderError::CommandFailed {
            program: action.command.clone().unwrap_or_else(|| action.id.clone()),
            status: output.status.to_string(),
            stderr: concise_failure_text(&output),
        });
    }
    let lines = crate::text::decode_console(&output.stdout)
        .lines()
        .filter(|line| !line.trim().is_empty())
        .count();
    let stderr = crate::text::decode_console(&output.stderr);
    let warnings: Vec<String> = {
        let stderr = stderr.trim();
        if stderr.is_empty() {
            Vec::new()
        } else {
            vec![truncate_tail(stderr, 800)]
        }
    };
    Ok(MaintenanceOutcome {
        provider: action.provider.clone(),
        action_id: action.id.clone(),
        removed_items: lines,
        freed_bytes: None,
        output: Some(output_summary(&output)),
        warnings,
        cancelled: false,
    })
}

/// One maintenance command specification: program, arguments, root flag and env.
type CommandSpec<'a> = (&'a str, Vec<&'a str>, bool, Vec<(&'a str, &'a str)>);

/// Builds the command for one Linux maintenance action.
fn command_for(action_id: &str) -> Option<Command> {
    let (program, args, root, env): CommandSpec<'_> = match action_id {
        "linux.apt.cache" => ("apt-get", vec!["clean"], true, Vec::new()),
        "linux.apt.autoremove" => (
            "apt-get",
            vec!["-y", "autoremove", "--purge"],
            true,
            vec![
                ("DEBIAN_FRONTEND", "noninteractive"),
                ("NEEDRESTART_MODE", "a"),
                ("APT_LISTCHANGES_FRONTEND", "none"),
            ],
        ),
        "linux.dnf.cache" => ("dnf", vec!["clean", "all"], true, Vec::new()),
        "linux.dnf.autoremove" => ("dnf", vec!["-y", "autoremove"], true, Vec::new()),
        "linux.pacman.cache" => ("pacman", vec!["-Sc", "--noconfirm"], true, Vec::new()),
        "linux.zypper.cache" => ("zypper", vec!["clean", "--all"], true, Vec::new()),
        "flatpak.unused" => (
            "flatpak",
            vec!["uninstall", "--unused", "-y", "--noninteractive"],
            false,
            Vec::new(),
        ),
        _ => return None,
    };
    if root {
        return crate::linux_privilege::root_command(program, &args, &env).ok();
    }
    let mut command = Command::new(program);
    command.args(&args).env("LC_ALL", "C");
    for (key, value) in env {
        command.env(key, value);
    }
    Some(command)
}
