//! The Scoop provider.
//!
//! Scoop has no JSON status output, so `scoop status` is parsed as a table:
//! name, installed version, latest version and an optional note column.

#[cfg(windows)]
use std::time::Duration;

use crate::model::{AppUpdate, InstalledApp};
#[cfg(windows)]
use crate::providers::update_for_package;
use crate::providers::{Provider, ProviderCheck, ProviderError};

/// Timeout for read-only queries.
#[cfg(windows)]
const CHECK_TIMEOUT: Duration = Duration::from_secs(120);

/// Timeout for updating one package.
#[cfg(windows)]
const UPDATE_TIMEOUT: Duration = Duration::from_mins(15);

/// The Scoop provider.
#[derive(Debug, Clone, Copy, Default)]
pub struct Scoop;

/// One outdated Scoop package.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg(any(windows, test))]
struct Outdated {
    name: String,
    installed: String,
    available: String,
}

/// Parses `scoop status` output into outdated packages.
#[cfg(any(windows, test))]
fn parse_status(text: &str) -> Vec<Outdated> {
    let mut items = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty()
            || line.starts_with("Name")
            || line.starts_with('-')
            || line.starts_with("Everything")
            || line.starts_with("Scoop")
            || line.starts_with("WARN")
            || line.starts_with("INFO")
            || line.starts_with("WARN ")
        {
            continue;
        }
        let columns: Vec<&str> = line
            .split("  ")
            .map(str::trim)
            .filter(|column| !column.is_empty())
            .collect();
        if columns.len() < 3 {
            continue;
        }
        let name = columns[0];
        let installed = columns[1];
        let available = columns[2];
        if name.contains(' ') || installed == "Version" || available == "Version" {
            continue;
        }
        if looks_like_divider(line) {
            continue;
        }
        items.push(Outdated {
            name: name.to_owned(),
            installed: installed.to_owned(),
            available: available.to_owned(),
        });
    }
    items
}

/// Whether a line consists only of dashes and spaces.
#[cfg(any(windows, test))]
fn looks_like_divider(line: &str) -> bool {
    line.chars()
        .all(|character| character == '-' || character.is_whitespace())
}

#[cfg(windows)]
fn run_scoop(args: &[&str], timeout: Duration) -> Result<std::process::Output, ProviderError> {
    use std::process::Command;

    let mut command = Command::new("cmd");
    command.args(["/C", "scoop"]).args(args);
    crate::providers::process::run(command, timeout)
}

impl Provider for Scoop {
    fn id(&self) -> &'static str {
        "scoop"
    }

    fn check(&self, apps: &[InstalledApp]) -> ProviderCheck {
        #[cfg(windows)]
        {
            let output = match run_scoop(&["status"], CHECK_TIMEOUT) {
                Ok(output) => output,
                Err(_) => return ProviderCheck::default(),
            };
            let text = String::from_utf8_lossy(&output.stdout);
            let updates = parse_status(&text)
                .into_iter()
                .map(|item| {
                    update_for_package(
                        "scoop",
                        &item.name,
                        Some(&item.installed),
                        &item.name,
                        &item.available,
                        apps,
                    )
                })
                .collect();
            ProviderCheck {
                updates,
                errors: Vec::new(),
                leftovers: Vec::new(),
            }
        }
        #[cfg(not(windows))]
        {
            let _ = apps;
            ProviderCheck::default()
        }
    }

    fn update(&self, update: &AppUpdate) -> Result<(), ProviderError> {
        #[cfg(windows)]
        {
            let output = run_scoop(&["update", update.package.as_str()], UPDATE_TIMEOUT)?;
            if output.status.success() {
                Ok(())
            } else {
                Err(ProviderError::CommandFailed {
                    program: "scoop".to_owned(),
                    status: output.status.to_string(),
                    stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
                })
            }
        }
        #[cfg(not(windows))]
        {
            let _ = update;
            Err(ProviderError::Unsupported)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse_status;

    #[test]
    fn parses_scoop_status_table() {
        let text = "\
Name      Installed Version Latest Version Info
----      ----------------- -------------- ----
7zip      24.09             25.01
ripgrep   14.1.0            14.1.1
Everything is up to date.
";
        let items = parse_status(text);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "7zip");
        assert_eq!(items[0].installed, "24.09");
        assert_eq!(items[0].available, "25.01");
        assert_eq!(items[1].name, "ripgrep");
    }
}
