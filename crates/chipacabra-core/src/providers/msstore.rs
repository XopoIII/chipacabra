//! The Microsoft Store provider.
//!
//! Uses `winget --source msstore` (no UI automation): rows from the msstore
//! source are offered with provider `msstore`, and updating runs
//! `winget upgrade --id <id> --source msstore`.

#[cfg(windows)]
use std::time::Duration;

use crate::config::{AppRule, Profile};
#[cfg(windows)]
use crate::model::Scope;
use crate::model::{AppUpdate, InstalledApp};
#[cfg(windows)]
use crate::providers::update_for_package;
#[cfg(any(windows, test))]
use crate::providers::winget::parse_upgrade_table;
#[cfg(windows)]
use crate::providers::winget::winget_show_version;
use crate::providers::{Provider, ProviderCheck, ProviderError};
use crate::scan::normalize;
#[cfg(windows)]
use crate::version::AppVersion;

/// Timeout for read-only queries.
#[cfg(windows)]
const CHECK_TIMEOUT: Duration = Duration::from_secs(120);

/// Timeout for updating one package.
#[cfg(windows)]
const UPDATE_TIMEOUT: Duration = Duration::from_mins(15);

/// The Microsoft Store provider.
///
/// Explicit profile rules with `provider = "msstore"` map installed desktop
/// applications to a Store product id.
#[derive(Debug, Clone, Default)]
pub struct MsStore {
    rules: Vec<AppRule>,
}

impl MsStore {
    /// Creates the provider with explicit Store rules from the profile.
    pub fn new(profile: &Profile) -> Self {
        Self {
            rules: profile
                .apps
                .iter()
                .filter(|rule| rule.provider == "msstore" && !rule.id.trim().is_empty())
                .cloned()
                .collect(),
        }
    }

    /// Checks only explicit profile rules for one application name.
    pub fn check_for_app(&self, apps: &[InstalledApp], name: &str) -> ProviderCheck {
        let key = normalize::coverage_key(name);
        let rules: Vec<AppRule> = self
            .rules
            .iter()
            .filter(|rule| normalize::coverage_key(&rule.name) == key)
            .cloned()
            .collect();
        let mut found = ProviderCheck::default();
        append_rule_updates(apps, &rules, &mut found);
        found
    }
}

/// Finds the installed app an explicit rule refers to.
#[cfg(windows)]
fn find_rule_app<'a>(apps: &'a [InstalledApp], name: &str) -> Option<&'a InstalledApp> {
    let exact = normalize::name(name);
    let key = normalize::coverage_key(name);
    apps.iter()
        .find(|app| normalize::name(&app.name) == exact)
        .or_else(|| {
            apps.iter()
                .find(|app| normalize::coverage_key(&app.name) == key)
        })
}

/// Adds updates for explicit Store rules not already present in the table.
fn append_rule_updates(apps: &[InstalledApp], rules: &[AppRule], found: &mut ProviderCheck) {
    #[cfg(windows)]
    {
        use std::collections::BTreeSet;

        let existing: BTreeSet<String> = found
            .updates
            .iter()
            .map(|update| update.package.to_ascii_lowercase())
            .collect();
        for rule in rules {
            if rule.pin.is_some() || existing.contains(&rule.id.to_ascii_lowercase()) {
                continue;
            }
            let Some(app) = find_rule_app(apps, &rule.name) else {
                continue;
            };
            let Some((version, released)) = winget_show_version(&rule.id, Some("msstore")) else {
                continue;
            };
            let available = AppVersion::parse(&version);
            let newer = app
                .version
                .as_ref()
                .is_none_or(|installed| installed < &available);
            if !newer {
                continue;
            }
            found.updates.push(AppUpdate {
                app: app.clone(),
                package: rule.id.clone(),
                available: version,
                provider: "msstore".to_owned(),
                source: None,
                current_released: None,
                available_released: released,
                release_notes: None,
                release_url: None,
                scope: Scope::Host,
            });
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (apps, rules, found);
    }
}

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
            let Ok(output) = crate::providers::process::run_command(
                "winget",
                &[
                    "upgrade",
                    "--source",
                    "msstore",
                    "--include-unknown",
                    "--disable-interactivity",
                ],
                CHECK_TIMEOUT,
            ) else {
                return ProviderCheck::default();
            };
            let text = crate::text::decode_console(&output.stdout);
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
            let mut found = ProviderCheck {
                updates,
                errors: Vec::new(),
                leftovers: Vec::new(),
            };
            append_rule_updates(apps, &self.rules, &mut found);
            found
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
                    stderr: crate::text::decode_console(&output.stderr)
                        .trim()
                        .to_owned(),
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
