//! The `winget` provider.
//!
//! `winget` has no JSON output for its upgrade list, so the provider parses
//! the table printed by `winget upgrade --include-unknown`. Columns are padded
//! with at least two spaces, which is what the parser splits on; it anchors on
//! the last four columns so a name containing double spaces cannot shift them.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use crate::model::{
    AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, Scope,
};
use crate::providers::process::run_command;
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

mod classify;
mod progress;
mod provider;
pub use provider::Winget;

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

/// Builds the `winget install` arguments used when an upgrade cannot proceed.
fn install_args(update: &AppUpdate, force: bool) -> Vec<&str> {
    let mut args = vec!["install", "--id", update.package.as_str(), "--exact"];
    if let Some(source) = update.source.as_deref() {
        args.push("--source");
        args.push(source);
    }
    if force {
        args.push("--force");
    }
    args.extend([
        "--silent",
        "--accept-package-agreements",
        "--accept-source-agreements",
        "--disable-interactivity",
    ]);
    args
}

/// Builds the `winget uninstall` arguments for removing an incompatible version.
fn uninstall_args(update: &AppUpdate) -> Vec<&str> {
    vec![
        "uninstall",
        "--id",
        update.package.as_str(),
        "--exact",
        "--silent",
        "--accept-source-agreements",
        "--disable-interactivity",
    ]
}

/// Builds `winget uninstall` arguments that remove every installed version.
fn uninstall_all_args(update: &AppUpdate) -> Vec<&str> {
    let mut args = uninstall_args(update);
    args.insert(5, "--all-versions");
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

/// Parses one table line by anchoring on the trailing source, available,
/// installed and id tokens. Columns are normally padded with two spaces, but
/// long cell values can collapse the padding to a single space, so token
/// positions are more reliable than splitting on two spaces.
fn parse_row(line: &str) -> Option<WingetRow> {
    let spans = token_spans(line);
    let len = spans.len();
    if len < 5 {
        return None;
    }
    let source = spans[len - 1].2;
    if !matches!(source, "winget" | "msstore") {
        return None;
    }
    let available_idx = len - 2;
    let installed_idx = available_idx.checked_sub(1)?;
    let installed_start = if installed_idx >= 1 && matches!(spans[installed_idx - 1].2, "<" | ">") {
        installed_idx - 1
    } else {
        installed_idx
    };
    let id_idx = installed_start.checked_sub(1)?;
    let (id_start, id_end, id) = spans[id_idx];
    if id_idx == 0 {
        return None;
    }
    let valid_id = !id.is_empty()
        && !id.chars().any(char::is_whitespace)
        && (source == "msstore" || id.contains('.') || id.contains('\\'));
    if !valid_id {
        return None;
    }
    let name = line[..id_start].trim();
    if name.is_empty() {
        return None;
    }
    let installed = line[id_end..spans[available_idx].0]
        .trim()
        .trim_start_matches(['<', '>'])
        .trim();
    Some(WingetRow {
        name: name.to_owned(),
        id: id.to_owned(),
        installed: (!installed.is_empty()).then(|| installed.to_owned()),
        available: spans[available_idx].2.to_owned(),
        source: source.to_owned(),
    })
}

/// Non-whitespace token byte ranges in a table line.
fn token_spans(line: &str) -> Vec<(usize, usize, &str)> {
    let bytes = line.as_bytes();
    let mut spans = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let start = index;
        while index < bytes.len() && !bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index > start {
            spans.push((start, index, &line[start..index]));
        }
    }
    spans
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

/// Finds the installed app an explicit rule refers to, preferring an exact
/// normalized name before the broader version-insensitive key.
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

/// Reads the latest version and release date from `winget show`.
pub(crate) fn winget_show_version(
    id: &str,
    source: Option<&str>,
) -> Option<(String, Option<String>)> {
    let mut args = vec!["show", "--id", id, "--exact"];
    if let Some(source) = source {
        args.extend(["--source", source]);
    }
    args.extend(["--accept-source-agreements", "--disable-interactivity"]);
    let output = run_command("winget", &args, SHOW_TIMEOUT).ok()?;
    if !output.status.success() {
        return None;
    }
    let text = crate::text::decode_console(&output.stdout);
    let version = parse_show_version(&text)?;
    Some((version, parse_release_date(&text)))
}

/// Extracts the first non-placeholder `Version:` value from `winget show`.
fn parse_show_version(text: &str) -> Option<String> {
    text.lines()
        .filter_map(|line| line.trim().strip_prefix("Version:"))
        .map(str::trim)
        .find(|value| {
            !value.is_empty()
                && !value.eq_ignore_ascii_case("unknown")
                && !value.chars().any(char::is_whitespace)
        })
        .map(str::to_owned)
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
    parse_release_date(&crate::text::decode_console(&output.stdout))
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
    let names: BTreeSet<String> = parse_list_names(&crate::text::decode_console(&output.stdout))
        .into_iter()
        .map(|name| normalize::coverage_key(&name))
        .collect();
    apps.iter()
        .filter(|app| names.contains(&normalize::coverage_key(&app.name)))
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
    let mut columns: Vec<&str> = line
        .split("  ")
        .map(str::trim)
        .filter(|column| !column.is_empty())
        .collect();
    let mut has_source = false;
    if matches!(columns.last(), Some(&("winget" | "msstore"))) {
        columns.pop();
        has_source = true;
    } else if let Some(last) = columns.last_mut()
        && let Some(rest) = last
            .strip_suffix(" winget")
            .or_else(|| last.strip_suffix(" msstore"))
            .map(str::trim_end)
    {
        // A long Available cell can leave only one space before Source,
        // so the source is still attached to the previous column.
        *last = rest;
        has_source = true;
    }
    if !has_source {
        return None;
    }
    let len = columns.len();
    if len < 3 {
        return None;
    }
    // Rows with an available upgrade carry two trailing version columns;
    // rows without one carry only the installed version.
    let has_available =
        len >= 4 && looks_like_version(columns[len - 2]) && looks_like_version(columns[len - 1]);
    let id_index = if has_available { len - 3 } else { len - 2 };
    let id = columns[id_index];
    let valid_id = !id.is_empty() && !id.chars().any(char::is_whitespace) && id.contains('.');
    if !valid_id || id_index == 0 {
        return None;
    }
    Some(columns[..id_index].join("  "))
}

/// Whether a `winget list` cell looks like a version or `Unknown`.
#[cfg(any(windows, test))]
fn looks_like_version(value: &str) -> bool {
    let value = value.trim();
    if value.eq_ignore_ascii_case("unknown") {
        return true;
    }
    let value = value.trim_start_matches(['<', '>', '=']).trim();
    let mut has_digit = false;
    for character in value.chars() {
        if character.is_ascii_digit() {
            has_digit = true;
        } else if !matches!(character, '.' | '-' | '_' | '+') {
            return false;
        }
    }
    has_digit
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
