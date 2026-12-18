//! The Chocolatey provider backed by `choco outdated -r`.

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

/// The Chocolatey provider.
#[derive(Debug, Clone, Copy, Default)]
pub struct Chocolatey;

/// One outdated Chocolatey package.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg(any(windows, test))]
struct Outdated {
    name: String,
    installed: String,
    available: String,
}

/// Parses `choco outdated -r` output (`name|current|available|pinned`).
#[cfg(any(windows, test))]
fn parse_outdated(text: &str) -> Vec<Outdated> {
    let mut items = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let columns: Vec<&str> = line.split('|').map(str::trim).collect();
        if columns.len() < 3 {
            continue;
        }
        let name = columns[0];
        let installed = columns[1];
        let available = columns[2];
        let pinned = columns
            .get(3)
            .is_some_and(|value| value.eq_ignore_ascii_case("true"));
        if name.is_empty() || installed.is_empty() || available.is_empty() || pinned {
            continue;
        }
        if name.eq_ignore_ascii_case("name") {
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

impl Provider for Chocolatey {
    fn id(&self) -> &'static str {
        "chocolatey"
    }

    fn check(&self, apps: &[InstalledApp]) -> ProviderCheck {
        #[cfg(windows)]
        {
            let output = match crate::providers::process::run_command(
                "choco",
                &["outdated", "-r", "--no-progress"],
                CHECK_TIMEOUT,
            ) {
                Ok(output) => output,
                Err(_) => return ProviderCheck::default(),
            };
            let text = String::from_utf8_lossy(&output.stdout);
            let updates = parse_outdated(&text)
                .into_iter()
                .map(|item| {
                    update_for_package(
                        "chocolatey",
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
            let output = crate::providers::process::run_command(
                "choco",
                &[
                    "upgrade",
                    update.package.as_str(),
                    "-y",
                    "--no-progress",
                    "--limit-output",
                ],
                UPDATE_TIMEOUT,
            )?;
            if output.status.success() {
                Ok(())
            } else {
                Err(ProviderError::CommandFailed {
                    program: "choco".to_owned(),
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
    use super::parse_outdated;

    #[test]
    fn parses_choco_outdated_lines_and_skips_pinned() {
        let text = "\
7zip|24.09|25.01|false
git|2.40.0|2.45.0|false
pinned-tool|1.0|2.0|true
";
        let items = parse_outdated(text);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "7zip");
        assert_eq!(items[0].installed, "24.09");
        assert_eq!(items[0].available, "25.01");
        assert_eq!(items[1].name, "git");
    }
}
