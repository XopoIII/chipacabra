//! Package-candidate search and explicit winget/MS Store rule learning.

use serde::Serialize;

use super::LearnError;
use crate::config::{AppRule, Profile};
#[cfg(windows)]
use crate::scan::normalize;

/// One winget or Microsoft Store package candidate for an installed app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageCandidate {
    /// Display name reported by `winget search`.
    pub name: String,
    /// Package or Store product id.
    pub id: String,
    /// Version reported by the catalog, when known.
    pub version: Option<String>,
    /// Source id (`winget` or `msstore`).
    pub source: String,
}

/// Searches winget's configured sources for package candidates.
///
/// # Errors
/// Returns [`LearnError::Provider`] when the winget command fails.
pub fn search_winget(name: &str) -> Result<Vec<PackageCandidate>, LearnError> {
    let query = name.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    #[cfg(windows)]
    {
        let output = crate::providers::process::run_command(
            "winget",
            &[
                "search",
                "--name",
                query,
                "--accept-source-agreements",
                "--disable-interactivity",
            ],
            std::time::Duration::from_secs(120),
        )
        .map_err(LearnError::Provider)?;
        let text = crate::text::decode_console(&output.stdout);
        let mut candidates = parse_search_table(&text);
        candidates.sort_by(|left, right| {
            package_score(query, right)
                .cmp(&package_score(query, left))
                .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
                .then_with(|| left.id.cmp(&right.id))
        });
        candidates.truncate(20);
        Ok(candidates)
    }
    #[cfg(not(windows))]
    {
        let _ = query;
        Ok(Vec::new())
    }
}

/// Parses the `winget search` table into package candidates.
#[cfg(any(windows, test))]
pub(crate) fn parse_search_table(text: &str) -> Vec<PackageCandidate> {
    text.lines()
        .filter_map(|line| {
            let tokens: Vec<&str> = line.split_whitespace().collect();
            if tokens.len() < 4 {
                return None;
            }
            let source = tokens[tokens.len() - 1];
            if !matches!(source, "winget" | "msstore") {
                return None;
            }
            let id = tokens[tokens.len() - 3];
            if !valid_package_id(id) {
                return None;
            }
            let version = tokens[tokens.len() - 2];
            let name = tokens[..tokens.len() - 3].join(" ");
            if name.is_empty() {
                return None;
            }
            Some(PackageCandidate {
                name,
                id: id.to_owned(),
                version: (!version.eq_ignore_ascii_case("unknown")).then(|| version.to_owned()),
                source: source.to_owned(),
            })
        })
        .collect()
}

/// Relevance score used to order package search results.
#[cfg(windows)]
fn package_score(query: &str, candidate: &PackageCandidate) -> i32 {
    let wanted = normalize::name(query);
    let wanted_key = normalize::coverage_key(query);
    let name = normalize::name(&candidate.name);
    let key = normalize::coverage_key(&candidate.name);
    let mut score = if name == wanted || candidate.id.eq_ignore_ascii_case(query) {
        100
    } else if key == wanted_key {
        90
    } else if name.starts_with(&wanted) || name.contains(&wanted) {
        60
    } else if candidate
        .id
        .to_lowercase()
        .contains(&wanted.replace(' ', ""))
    {
        40
    } else {
        10
    };
    if candidate.source == "winget" {
        score += 5;
    }
    score
}

/// Whether a package id uses only safe identifier characters.
fn valid_package_id(id: &str) -> bool {
    !id.is_empty()
        && !id.chars().any(char::is_whitespace)
        && id.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_' | '+')
        })
}

/// Saves an explicit winget or Microsoft Store package rule in `profile`.
///
/// Existing skip, pin and auto fields for the same name and provider are
/// preserved.
///
/// # Errors
/// Returns [`LearnError::InvalidRepo`] when the provider or package id is not
/// supported.
pub fn learn_package(
    profile: &mut Profile,
    name: &str,
    provider: &str,
    id: &str,
) -> Result<String, LearnError> {
    let id = id.trim();
    if !matches!(provider, "winget" | "msstore") || !valid_package_id(id) {
        return Err(LearnError::InvalidRepo(id.to_owned()));
    }
    let existing = profile.find(name, provider).cloned();
    let rule = AppRule {
        name: name.to_owned(),
        provider: provider.to_owned(),
        id: id.to_owned(),
        pin: existing.as_ref().and_then(|rule| rule.pin.clone()),
        asset: existing.as_ref().and_then(|rule| rule.asset.clone()),
        silent_args: existing.as_ref().and_then(|rule| rule.silent_args.clone()),
        sha256: existing.as_ref().and_then(|rule| rule.sha256.clone()),
        skip: existing
            .as_ref()
            .map_or_else(Vec::new, |rule| rule.skip.clone()),
        auto: existing.as_ref().is_some_and(|rule| rule.auto),
        assets: existing
            .as_ref()
            .map_or_else(std::collections::BTreeMap::new, |rule| rule.assets.clone()),
        distro: None,
    };
    profile.upsert(rule);
    Ok(id.to_owned())
}
