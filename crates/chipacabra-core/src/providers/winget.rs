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
    AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, Scope,
};
use crate::providers::process::run_command;
use crate::providers::{Provider, ProviderCheck, ProviderError};
use crate::scan::normalize;
use crate::version::AppVersion;

/// Timeout for read-only queries.
const CHECK_TIMEOUT: Duration = Duration::from_secs(120);

/// Timeout for one `winget show` release-date lookup.
const SHOW_TIMEOUT: Duration = Duration::from_secs(60);

/// How many `winget show` lookups run in parallel.
const DATE_WORKERS: usize = 8;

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
        let rows: Vec<WingetRow> = parse_upgrade_table(&text)
            .into_iter()
            .filter(|row| self.allows(&row.id))
            .collect();
        let dates = release_dates(&rows);
        let updates = match_inventory(rows, apps)
            .into_iter()
            .zip(dates)
            .map(|(mut update, (current, available))| {
                update.current_released = current;
                update.available_released = available;
                update
            })
            .collect();
        ProviderCheck {
            updates,
            errors: Vec::new(),
            leftovers: Vec::new(),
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
pub(crate) struct WingetRow {
    /// Display name as winget reports it.
    pub(crate) name: String,
    /// Package identifier, for example `7zip.7zip`.
    pub(crate) id: String,
    /// Installed version, when winget can determine it.
    pub(crate) installed: Option<String>,
    /// Version winget offers.
    pub(crate) available: String,
    /// Source the package comes from (`winget` or `msstore`).
    pub(crate) source: String,
}

/// Parses the upgrade table, skipping headers, separators and footers.
pub(crate) fn parse_upgrade_table(text: &str) -> Vec<WingetRow> {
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

/// Release dates of the installed and offered versions.
type ReleaseDates = (Option<String>, Option<String>);

/// Looks up the release date of every offered and installed winget version.
///
/// `winget show --version` is the only winget surface that exposes
/// `Release Date`. Lookups run in a small worker pool; a failed or timed-out
/// lookup leaves the date absent instead of failing the check.
fn release_dates(rows: &[WingetRow]) -> Vec<ReleaseDates> {
    let mut unique: BTreeSet<(String, String)> = BTreeSet::new();
    for row in rows.iter().filter(|row| row.source == "winget") {
        if let Some(installed) = &row.installed {
            unique.insert((row.id.clone(), installed.clone()));
        }
        unique.insert((row.id.clone(), row.available.clone()));
    }
    let requests: Vec<(String, String)> = unique.into_iter().collect();
    let found = fetch_dates(&requests);
    let lookup: BTreeMap<(String, String), Option<String>> =
        requests.into_iter().zip(found).collect();
    rows.iter()
        .map(|row| {
            if row.source != "winget" {
                return (None, None);
            }
            let current = row.installed.as_ref().and_then(|version| {
                lookup
                    .get(&(row.id.clone(), version.clone()))
                    .cloned()
                    .flatten()
            });
            let available = lookup
                .get(&(row.id.clone(), row.available.clone()))
                .cloned()
                .flatten();
            (current, available)
        })
        .collect()
}

/// Fetches dates for unique `(id, version)` pairs, preserving their order.
fn fetch_dates(requests: &[(String, String)]) -> Vec<Option<String>> {
    if requests.is_empty() {
        return Vec::new();
    }
    let workers = requests.len().min(DATE_WORKERS);
    let chunk_size = requests.len().div_ceil(workers);
    let chunks: Vec<&[(String, String)]> = requests.chunks(chunk_size).collect();
    std::thread::scope(|scope| {
        let handles: Vec<_> = chunks
            .iter()
            .map(|chunk| {
                let slice: &[(String, String)] = chunk;
                scope.spawn(move || {
                    slice
                        .iter()
                        .map(|(id, version)| winget_release_date(id, version))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        let mut results = Vec::with_capacity(requests.len());
        for (handle, chunk) in handles.into_iter().zip(chunks) {
            match handle.join() {
                Ok(part) => results.extend(part),
                Err(_) => results.extend(std::iter::repeat_n(None, chunk.len())),
            }
        }
        results
    })
}

/// Reads the release date of one package version from `winget show`.
fn winget_release_date(id: &str, version: &str) -> Option<String> {
    let output = run_command(
        "winget",
        &[
            "show",
            "--id",
            id,
            "--exact",
            "--version",
            version,
            "--disable-interactivity",
        ],
        SHOW_TIMEOUT,
    )
    .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_release_date(&String::from_utf8_lossy(&output.stdout))
}

/// Extracts the latest valid `Release Date: YYYY-MM-DD` line from `winget show`.
fn parse_release_date(text: &str) -> Option<String> {
    text.lines()
        .filter_map(|line| line.trim().strip_prefix("Release Date:"))
        .map(str::trim)
        .filter(|date| is_iso_date(date))
        .max()
        .map(str::to_owned)
}

/// Whether the string is an ISO calendar date (`YYYY-MM-DD`).
fn is_iso_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 10
        && bytes.get(4) == Some(&b'-')
        && bytes.get(7) == Some(&b'-')
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit())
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
                current_released: None,
                available_released: None,
                release_notes: None,
                release_url: None,
                scope: Scope::Host,
            }
        })
        .collect()
}

#[cfg(windows)]
/// Entry ids of scanned applications that `winget list` reports as packages.
///
/// Used to tell which installed applications winget can manage. A failed or
/// missing winget simply reports no managed entries.
pub(crate) fn managed_entry_ids(apps: &[InstalledApp]) -> BTreeSet<EntryId> {
    let output = match run_command(
        "winget",
        &["list", "--disable-interactivity"],
        CHECK_TIMEOUT,
    ) {
        Ok(output) if output.status.success() => output,
        _ => return BTreeSet::new(),
    };
    let names: BTreeSet<String> = parse_list_names(&String::from_utf8_lossy(&output.stdout))
        .into_iter()
        .map(|name| normalize::name(&name))
        .collect();
    apps.iter()
        .filter(|app| names.contains(&normalize::name(&app.name)))
        .map(|app| app.entry_id.clone())
        .collect()
}

/// Application names in the `winget list` table that have a package id.
#[cfg(any(windows, test))]
fn parse_list_names(text: &str) -> Vec<String> {
    text.lines().filter_map(parse_list_row).collect()
}

/// Parses one `winget list` line into its display name.
#[cfg(any(windows, test))]
fn parse_list_row(line: &str) -> Option<String> {
    let columns: Vec<&str> = line
        .split("  ")
        .map(str::trim)
        .filter(|column| !column.is_empty())
        .collect();
    let columns = match columns.last() {
        Some(&source) if source == "winget" || source == "msstore" => &columns[..columns.len() - 1],
        _ => columns.as_slice(),
    };
    if columns.len() < 3 {
        return None;
    }
    let id = columns[columns.len() - 2];
    if !id.contains('.') || id.contains(' ') {
        return None;
    }
    Some(columns[..columns.len() - 2].join("  "))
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

        meta: crate::model::AppMeta::default(),
    }
}

#[cfg(test)]
mod tests;
