//! The Microsoft Store provider.
//!
//! Uses `winget --source msstore` (no UI automation): rows from the msstore
//! source are offered with provider `msstore`, and updating runs
//! `winget upgrade --id <id> --source msstore`.

#[cfg(windows)]
use std::time::Duration;

use crate::model::{AppUpdate, InstalledApp};
#[cfg(windows)]
use crate::providers::update_for_package;
#[cfg(any(windows, test))]
use crate::providers::winget::parse_upgrade_table;
use crate::providers::{Provider, ProviderCheck, ProviderError};

/// Timeout for read-only queries.
#[cfg(windows)]
const CHECK_TIMEOUT: Duration = Duration::from_secs(120);

/// Timeout for updating one package.
#[cfg(windows)]
const UPDATE_TIMEOUT: Duration = Duration::from_mins(15);

/// The Microsoft Store provider.
#[derive(Debug, Clone, Copy, Default)]
pub struct MsStore;

/// One row from the `msstore` source of a winget table.
#[cfg(any(windows, test))]
struct StoreRow {
    name: String,
    id: String,
    installed: Option<String>,
    available: String,
}

/// The msstore rows of a winget upgrade table.
#[cfg(any(windows, test))]
fn parse_rows(text: &str) -> Vec<StoreRow> {
    parse_upgrade_table(text)
        .into_iter()
        .filter(|row| row.source == "msstore")
        .map(|row| StoreRow {
            name: row.name,
            id: row.id,
            installed: row.installed,
            available: row.available,
        })
        .collect()
}

impl Provider for MsStore {
    fn id(&self) -> &'static str {
        "msstore"
    }

    fn check(&self, apps: &[InstalledApp]) -> ProviderCheck {
        #[cfg(windows)]
        {
            let output = match crate::providers::process::run_command(
                "winget",
                &[
                    "upgrade",
                    "--source",
                    "msstore",
                    "--include-unknown",
                    "--disable-interactivity",
                ],
                CHECK_TIMEOUT,
            ) {
                Ok(output) => output,
                Err(_) => return ProviderCheck::default(),
            };
            let text = String::from_utf8_lossy(&output.stdout);
            let updates = parse_rows(&text)
                .into_iter()
                .map(|row| {
                    update_for_package(
                        "msstore",
                        &row.name,
                        row.installed.as_deref(),
                        &row.id,
                        &row.available,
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
                "winget",
                &[
                    "upgrade",
                    "--id",
                    update.package.as_str(),
                    "--exact",
                    "--source",
                    "msstore",
                    "--silent",
                    "--accept-package-agreements",
                    "--accept-source-agreements",
                    "--disable-interactivity",
                ],
                UPDATE_TIMEOUT,
            )?;
            if output.status.success() {
                Ok(())
            } else {
                Err(ProviderError::CommandFailed {
                    program: "winget".to_owned(),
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
    use super::parse_rows;

    #[test]
    fn keeps_only_msstore_rows_from_winget_table() {
        let text = "\
Name              Id                  Version  Available  Source
-----------------------------------------------------------------
7-Zip             7zip.7zip           26.02    26.06      winget
Microsoft Edge    Microsoft.Edge      130.0    131.0      msstore
";
        let rows = parse_rows(text);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "Microsoft Edge");
        assert_eq!(rows[0].id, "Microsoft.Edge");
        assert_eq!(rows[0].installed.as_deref(), Some("130.0"));
        assert_eq!(rows[0].available, "131.0");
    }
}
