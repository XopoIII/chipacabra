//! The `winget` provider.
//!
//! `winget` has no JSON output for its upgrade list, so the provider parses
//! the table printed by `winget upgrade --include-unknown`. Columns are padded
//! with at least two spaces, which is what the parser splits on; it anchors on
//! the last four columns so a name containing double spaces cannot shift them.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use crate::config::Profile;
use crate::model::{
    AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions,
};
use crate::providers::process::run_command;
use crate::providers::{Provider, ProviderCheck, ProviderError};
use crate::scan::normalize;
use crate::version::AppVersion;

/// Timeout for read-only queries.
const CHECK_TIMEOUT: Duration = Duration::from_secs(120);

/// Timeout for one installation; installers can be slow.
const UPDATE_TIMEOUT: Duration = Duration::from_mins(15);

/// The Windows Package Manager provider.
///
/// Profile rules with `provider = "winget"` apply their `pin`: pinned
/// packages are left out of the update list until the pin is removed.
#[derive(Debug, Clone, Default)]
pub struct Winget {
    pinned: BTreeSet<String>,
}

impl Winget {
    /// Creates the provider with the pinned package ids from the profile.
    pub fn new(profile: &Profile) -> Self {
        let pinned = profile
            .apps
            .iter()
            .filter(|rule| rule.provider == "winget" && rule.pin.is_some())
            .map(|rule| rule.id.to_lowercase())
            .collect();
        Self { pinned }
    }

    /// Whether a package may be offered; pinned packages are withheld.
    fn allows(&self, id: &str) -> bool {
        !self.pinned.contains(&id.to_lowercase())
    }
}

impl Provider for Winget {
    fn id(&self) -> &'static str {
        "winget"
    }

    fn check(&self, apps: &[InstalledApp]) -> ProviderCheck {
        let output = match run_command(
            "winget",
            &["upgrade", "--include-unknown", "--disable-interactivity"],
            CHECK_TIMEOUT,
        ) {
            Ok(output) => output,
            Err(error) => return ProviderCheck::failed(error),
        };
        let text = String::from_utf8_lossy(&output.stdout);
        let rows = parse_upgrade_table(&text)
            .into_iter()
            .filter(|row| self.allows(&row.id))
            .collect();
        ProviderCheck {
            updates: match_inventory(rows, apps),
            errors: Vec::new(),
        }
    }

    fn update(&self, update: &AppUpdate) -> Result<(), ProviderError> {
        let args = upgrade_args(update);
        let output = run_command("winget", &args, UPDATE_TIMEOUT)?;
        if output.status.success() {
            Ok(())
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            let detail = if stderr.is_empty() {
                String::from_utf8_lossy(&output.stdout).trim().to_owned()
            } else {
                stderr
            };
            Err(ProviderError::CommandFailed {
                program: "winget".to_owned(),
                status: output.status.to_string(),
                stderr: detail,
            })
        }
    }
}

/// Builds the `winget upgrade` arguments for one update.
fn upgrade_args(update: &AppUpdate) -> Vec<&str> {
    let mut args = vec!["upgrade", "--id", update.package.as_str(), "--exact"];
    if let Some(source) = update.source.as_deref() {
        // Without the source winget may match a same-named package from another source.
        args.push("--source");
        args.push(source);
    }
    args.extend([
        "--silent",
        "--accept-package-agreements",
        "--accept-source-agreements",
        "--disable-interactivity",
    ]);
    args
}

/// One row of the `winget upgrade` table.
#[derive(Debug, Clone, PartialEq, Eq)]
struct WingetRow {
    /// Display name as winget reports it.
    name: String,
    /// Package identifier, for example `7zip.7zip`.
    id: String,
    /// Installed version, when winget can determine it.
    installed: Option<String>,
    /// Version winget offers.
    available: String,
    /// Source the package comes from (`winget` or `msstore`).
    source: String,
}

/// Parses the upgrade table, skipping headers, separators and footers.
fn parse_upgrade_table(text: &str) -> Vec<WingetRow> {
    text.lines().filter_map(parse_row).collect()
}

/// Parses one table line, anchoring on the four trailing columns.
fn parse_row(line: &str) -> Option<WingetRow> {
    let columns: Vec<&str> = line
        .split("  ")
        .map(str::trim)
        .filter(|column| !column.is_empty())
        .collect();
    if columns.len() < 5 {
        return None;
    }
    let len = columns.len();
    let source = columns[len - 1];
    if !matches!(source, "winget" | "msstore") {
        return None;
    }
    let id = columns[len - 4];
    if !id.contains('.') || id.contains(' ') {
        return None;
    }
    let installed = columns[len - 3]
        .trim_start_matches(['<', '>'])
        .trim()
        .to_owned();

    Some(WingetRow {
        name: columns[..len - 4].join("  "),
        id: id.to_owned(),
        installed: (!installed.is_empty()).then_some(installed),
        available: columns[len - 2].to_owned(),
        source: source.to_owned(),
    })
}

/// Attaches winget rows to the scanned inventory.
fn match_inventory(rows: Vec<WingetRow>, apps: &[InstalledApp]) -> Vec<AppUpdate> {
    let inventory: BTreeMap<String, &InstalledApp> = apps
        .iter()
        .map(|app| (normalize::name(&app.name), app))
        .collect();

    rows.into_iter()
        .map(|row| {
            let app = inventory
                .get(&normalize::name(&row.name))
                .map_or_else(|| synthesized(&row), |app| (*app).clone());
            AppUpdate {
                app,
                package: row.id,
                available: row.available,
                provider: "winget".to_owned(),
                source: Some(row.source),
            }
        })
        .collect()
}

/// An entry for a package winget knows but the scanner did not find.
fn synthesized(row: &WingetRow) -> InstalledApp {
    InstalledApp {
        entry_id: EntryId::new(format!("winget:{}", row.id.to_lowercase())),
        name: row.name.clone(),
        publisher: None,
        version: row.installed.as_deref().map(AppVersion::parse),
        reported_versions: ReportedVersions {
            installer: row.installed.clone(),
            executable: None,
        },
        source: InstallSource::PackageManager,
        install: InstallInfo::default(),
        uninstall: None,
    }
}

#[cfg(test)]
mod tests {
    use super::{WingetRow, match_inventory, parse_upgrade_table, synthesized, upgrade_args};
    use crate::config::{AppRule, Profile};
    use crate::model::{
        AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions,
    };

    const SAMPLE: &str = "\
Name                                     Id                        Version        Available      Source
-----------------------------------------------------------------------------------------------------------
7-Zip 26.02 (x64)                        7zip.7zip                 26.02          26.06          winget
Happ - Proxy Utility 4.1.1(602)           Happ.Happ                 < 4.1.3        4.8.17         winget
Some  Name With  Spaces                   Vendor.Package            1.0.0.0        2.0.0.0        winget
2 package(s) have version numbers that cannot be determined.
";

    fn row(name: &str, id: &str, installed: Option<&str>, available: &str) -> WingetRow {
        WingetRow {
            name: name.to_owned(),
            id: id.to_owned(),
            installed: installed.map(str::to_owned),
            available: available.to_owned(),
            source: "winget".to_owned(),
        }
    }

    #[test]
    fn parses_rows_and_skips_noise() {
        let rows = parse_upgrade_table(SAMPLE);
        assert_eq!(
            rows,
            vec![
                row("7-Zip 26.02 (x64)", "7zip.7zip", Some("26.02"), "26.06"),
                row(
                    "Happ - Proxy Utility 4.1.1(602)",
                    "Happ.Happ",
                    Some("4.1.3"),
                    "4.8.17"
                ),
                row(
                    "Some  Name With  Spaces",
                    "Vendor.Package",
                    Some("1.0.0.0"),
                    "2.0.0.0"
                ),
            ]
        );
    }

    #[test]
    fn matches_rows_to_the_inventory_by_normalized_name() {
        let apps = vec![InstalledApp {
            entry_id: EntryId::new("windows-registry:test"),
            name: "7-Zip 26.02 (x64)".to_owned(),
            publisher: None,
            version: None,
            reported_versions: ReportedVersions::default(),
            source: InstallSource::WindowsRegistry,
            install: InstallInfo::default(),
            uninstall: None,
        }];
        let updates = match_inventory(parse_upgrade_table(SAMPLE), &apps);
        assert_eq!(updates[0].app.entry_id.as_str(), "windows-registry:test");
        assert_eq!(updates[1].app.entry_id.as_str(), "winget:happ.happ");
        assert_eq!(updates[1].package, "Happ.Happ");
        assert_eq!(updates[0].source.as_deref(), Some("winget"));
    }

    #[test]
    fn pinned_winget_packages_are_skipped() {
        let mut profile = Profile::default();
        let rule = |id: &str, pin: Option<&str>| AppRule {
            name: id.to_owned(),
            provider: "winget".to_owned(),
            id: id.to_owned(),
            pin: pin.map(str::to_owned),
            asset: None,
            silent_args: None,
            sha256: None,
        };
        profile.upsert(rule("7zip.7zip", Some("26.02")));
        profile.upsert(rule("Happ.Happ", None));
        profile.upsert(rule("Vendor.Package", Some("1.0")));
        let provider = super::Winget::new(&profile);
        let rows: Vec<WingetRow> = parse_upgrade_table(SAMPLE)
            .into_iter()
            .filter(|row| provider.allows(&row.id))
            .collect();
        let updates = match_inventory(rows, &[]);
        assert_eq!(
            updates
                .iter()
                .map(|update| update.package.as_str())
                .collect::<Vec<_>>(),
            ["Happ.Happ"]
        );
    }

    #[test]
    fn passes_the_source_when_upgrading() {
        let update = AppUpdate {
            app: synthesized(&row("Store App", "9NBLGGH4NNS1", None, "2.0")),
            package: "9NBLGGH4NNS1".to_owned(),
            available: "2.0".to_owned(),
            provider: "winget".to_owned(),
            source: Some("msstore".to_owned()),
        };
        let args = upgrade_args(&update);
        assert!(args.windows(2).any(|pair| pair == ["--source", "msstore"]));
        assert!(args.contains(&"--exact"));

        let mut local = update.clone();
        local.source = None;
        assert!(!upgrade_args(&local).contains(&"--source"));
    }
}
