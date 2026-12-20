//! Heuristic matching of installed applications to GitHub repositories.
//!
//! GitHub search returns candidates by text; this module scores them against
//! what the scanner knows about the application: its display names,
//! executable metadata, publisher and install paths. A match is only accepted
//! automatically when it is clearly ahead of the runner-up.

use std::collections::BTreeSet;

use serde::Deserialize;

use crate::model::InstalledApp;
use crate::scan::normalize;

/// Minimum score for an automatic match.
const ACCEPT_SCORE: i32 = 55;

/// Minimum lead over the runner-up for an automatic match.
const ACCEPT_LEAD: i32 = 20;

/// Legal suffixes ignored when comparing a publisher with a repository owner.
const LEGAL_SUFFIXES: [&str; 8] = [
    "inc",
    "llc",
    "ltd",
    "corp",
    "corporation",
    "gmbh",
    "limited",
    "co",
];

/// A repository returned by GitHub search.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RepoCandidate {
    /// Repository full name, `owner/name`.
    pub full_name: String,
    /// Repository description, when present.
    #[serde(default)]
    pub description: Option<String>,
    /// Star count, used only as a tie-breaker.
    #[serde(default, rename = "stargazers_count")]
    pub stars: u64,
    /// Whether the repository is archived.
    #[serde(default)]
    pub archived: bool,
    /// Whether the repository is a fork.
    #[serde(default)]
    pub fork: bool,
    /// Primary programming language reported by GitHub.
    #[serde(default)]
    pub language: Option<String>,
    /// Last push timestamp, ISO 8601.
    #[serde(default, rename = "pushed_at")]
    pub pushed_at: Option<String>,
    /// Last update timestamp, ISO 8601.
    #[serde(default, rename = "updated_at")]
    pub updated_at: Option<String>,
    /// HTML URL of the repository.
    #[serde(default, rename = "html_url")]
    pub html_url: Option<String>,
}

/// A repository candidate with its heuristic score.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoMatch {
    /// Scored candidate.
    pub candidate: RepoCandidate,
    /// Score between 0 and 100; higher is a better match.
    pub score: i32,
}

/// Builds the primary GitHub repository search query for an application.
pub fn search_query(app: &InstalledApp) -> String {
    search_queries(app).into_iter().next().unwrap_or_default()
}

/// Builds one or more search queries, adding CamelCase word-split fallbacks.
///
/// GitHub search matches repository text literally; names such as `AmneziaVPN`
/// are expanded into `amnezia vpn` and a shorter name-only query when the raw
/// name has CamelCase boundaries.
pub fn search_queries(app: &InstalledApp) -> Vec<String> {
    let raw = raw_primary_name(app);
    let base = search_base_name(app, raw);
    let mut queries = vec![format!("{base} in:name,description")];
    if raw.is_some_and(has_camel_case) {
        let words = raw.map_or_else(Vec::new, split_words);
        if words.len() > 1 {
            let joined = words.join(" ");
            let split = format!("{joined} in:name,description");
            if !queries.contains(&split) {
                queries.push(split);
            }
            if let Some(longest) = words.iter().max_by_key(|word| word.chars().count())
                && longest.chars().count() >= 4
                && *longest != base
            {
                let short = format!("{longest} in:name");
                if !queries.contains(&short) {
                    queries.push(short);
                }
            }
        }
    }
    queries
}

/// Raw application name used for word splitting, if non-empty.
fn raw_primary_name(app: &InstalledApp) -> Option<&str> {
    let product = app
        .install
        .exe
        .as_ref()
        .and_then(|exe| exe.product_name.as_deref())
        .filter(|name| !name.trim().is_empty());
    Some(product.unwrap_or(app.name.as_str())).filter(|name| !name.trim().is_empty())
}

/// Normalized base name for the literal GitHub query.
fn search_base_name(app: &InstalledApp, raw: Option<&str>) -> String {
    let normalized = raw
        .map(normalize::name)
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| normalize::name(&app.name));
    if normalized.is_empty() {
        raw.unwrap_or(&app.name).to_owned()
    } else {
        normalized
    }
}

/// Whether the raw name contains a lower-to-upper CamelCase boundary.
fn has_camel_case(raw: &str) -> bool {
    let mut previous_lower = false;
    for character in raw.chars() {
        if character.is_uppercase() && previous_lower {
            return true;
        }
        previous_lower = character.is_lowercase() || character.is_ascii_digit();
    }
    false
}

/// Scores one candidate against an installed application.
///
/// The score is clamped to `0..=100`; archived repositories always score zero.
pub fn score(app: &InstalledApp, candidate: &RepoCandidate) -> i32 {
    let Some((owner, repo_name)) = candidate.full_name.split_once('/') else {
        return 0;
    };
    let names = identity_names(app);
    let publishers = publisher_names(app);
    let name_score = score_name(&names, repo_name);
    let mut score = name_score + score_owner(&publishers, owner);
    if name_score < 60 {
        let app_tokens = raw_name_tokens(app);
        let repo_overlap = overlap_len(&app_tokens, &tokens(repo_name));
        let owner_overlap = overlap_len(&app_tokens, &tokens(owner));
        score += (repo_overlap as i32 * 10).min(20);
        score += (owner_overlap as i32 * 20).min(40);
    }
    if let Some(description) = &candidate.description {
        let compact_description = compact(description);
        let mentioned = names.iter().any(|name| {
            let compact = compact(name);
            compact.len() >= 4 && compact_description.contains(compact.as_str())
        });
        if mentioned {
            score += 10;
        }
        score += platform_bonus(description);
    }
    if candidate.language.is_some() {
        // Metadata only: a known language is a tiny tie-breaker, never a match.
        score += 1;
    }
    if candidate.archived {
        score -= 100;
    }
    if candidate.fork {
        score -= 15;
    }
    score.clamp(0, 100)
}

/// Small bonus when the description mentions the current platform or desktop apps.
fn platform_bonus(description: &str) -> i32 {
    let lower = description.to_ascii_lowercase();
    let mut bonus = 0;
    if lower.contains("desktop") {
        bonus += 2;
    }
    let platform_words: &[&str] = if cfg!(target_os = "macos") {
        &["macos", "mac os", "osx", "os x"]
    } else if cfg!(windows) {
        &["windows", "win64", "win32"]
    } else {
        &["linux"]
    };
    if platform_words.iter().any(|word| lower.contains(word)) {
        bonus += 3;
    }
    bonus
}

/// Scores all candidates, best first, dropping zero-score candidates.
pub fn rank(app: &InstalledApp, candidates: &[RepoCandidate]) -> Vec<RepoMatch> {
    let mut ranked: Vec<RepoMatch> = candidates
        .iter()
        .map(|candidate| RepoMatch {
            score: score(app, candidate),
            candidate: candidate.clone(),
        })
        .filter(|matched| matched.score > 0)
        .collect();
    ranked.sort_by(|left, right| {
        right
            .score
            .cmp(&left.score)
            .then_with(|| right.candidate.stars.cmp(&left.candidate.stars))
            .then_with(|| left.candidate.full_name.cmp(&right.candidate.full_name))
    });
    ranked
}

/// Picks the best match when it is confident and clearly ahead of the runner-up.
pub fn pick(ranked: &[RepoMatch]) -> Option<&RepoMatch> {
    let first = ranked.first()?;
    if first.score < ACCEPT_SCORE {
        return None;
    }
    let clear_lead = ranked
        .get(1)
        .is_none_or(|second| first.score - second.score >= ACCEPT_LEAD);
    clear_lead.then_some(first)
}

/// Normalized names an application is known by.
fn identity_names(app: &InstalledApp) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    push_name(&mut names, &app.name);
    if let Some(exe) = &app.install.exe {
        if let Some(product) = &exe.product_name {
            push_name(&mut names, product);
        }
        if let Some(description) = &exe.file_description {
            push_name(&mut names, description);
        }
    }
    if let Some(stem) = app
        .install
        .executable
        .as_ref()
        .and_then(|path| path.file_stem())
        .and_then(|stem| stem.to_str())
    {
        push_name(&mut names, stem);
    }
    if let Some(dir) = app
        .install
        .location
        .as_ref()
        .and_then(|path| path.file_name())
        .and_then(|name| name.to_str())
    {
        push_name(&mut names, dir);
    }
    names
}

/// Inserts a normalized display name when it is not empty.
fn push_name(names: &mut BTreeSet<String>, raw: &str) {
    let normalized = normalize::name(raw);
    if !normalized.is_empty() {
        names.insert(normalized);
    }
}

/// Normalized publisher names with legal suffixes stripped.
fn publisher_names(app: &InstalledApp) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    if let Some(publisher) = &app.publisher {
        push_publisher(&mut names, publisher);
    }
    if let Some(company) = app
        .install
        .exe
        .as_ref()
        .and_then(|exe| exe.company_name.as_deref())
    {
        push_publisher(&mut names, company);
    }
    names
}

/// Normalizes a publisher and drops common legal suffixes.
fn push_publisher(names: &mut BTreeSet<String>, raw: &str) {
    let normalized = normalize::publisher(raw);
    let kept: Vec<&str> = normalized
        .split_whitespace()
        .filter(|token| !LEGAL_SUFFIXES.contains(token))
        .collect();
    if kept.is_empty() {
        if !normalized.is_empty() {
            names.insert(normalized);
        }
    } else {
        names.insert(kept.join(" "));
    }
}

/// Scores the repository name against the application's known names.
fn score_name(names: &BTreeSet<String>, repo_name: &str) -> i32 {
    let repo = normalize::name(repo_name);
    let repo_compact = compact(&repo);
    if repo_compact.is_empty() {
        return 0;
    }
    let mut best = 0;
    for name in names {
        let name_compact = compact(name);
        if name_compact == repo_compact {
            return 60;
        }
        best = best.max(partial_name_score(
            name,
            &name_compact,
            &repo,
            &repo_compact,
        ));
    }
    best
}

/// Scores a non-exact name similarity.
fn partial_name_score(name: &str, name_compact: &str, repo: &str, repo_compact: &str) -> i32 {
    let name_tokens = tokens(name);
    let repo_tokens = tokens(repo);
    let shared = repo_tokens
        .intersection(&name_tokens)
        .filter(|token| token.chars().count() >= 3)
        .count();
    let mut score = (shared as i32 * 15).min(30);
    let contains = (repo_compact.len() >= 4 && name_compact.contains(repo_compact))
        || (name_compact.len() >= 4 && repo_compact.contains(name_compact));
    if contains || token_containment(&name_tokens, &repo_tokens) {
        score += 25;
    }
    score
}

/// Whether any token of one side contains a token of the other side.
fn token_containment(left: &BTreeSet<String>, right: &BTreeSet<String>) -> bool {
    let contains = |outer: &BTreeSet<String>, inner: &BTreeSet<String>| {
        outer.iter().any(|outer| {
            inner
                .iter()
                .any(|inner| inner.chars().count() >= 3 && outer.contains(&**inner))
        })
    };
    contains(left, right) || contains(right, left)
}

/// Scores the repository owner against the application's publishers.
fn score_owner(publishers: &BTreeSet<String>, owner: &str) -> i32 {
    let owner_compact = compact(owner);
    if owner_compact.is_empty() {
        return 0;
    }
    let mut best = 0;
    for publisher in publishers {
        let publisher_compact = compact(publisher);
        if publisher_compact == owner_compact {
            return 30;
        }
        let related = (owner_compact.len() >= 3
            && publisher_compact.contains(owner_compact.as_str()))
            || (publisher_compact.len() >= 3 && owner_compact.contains(publisher_compact.as_str()));
        if related {
            best = best.max(20);
        }
    }
    best
}

/// Lowercase alphanumeric characters only.
fn compact(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Lowercase alphanumeric words, splitting CamelCase and separators.
fn tokens(value: &str) -> BTreeSet<String> {
    split_words(value).into_iter().collect()
}

/// Splits a raw name into lowercase words at separators and CamelCase edges.
fn split_words(value: &str) -> Vec<String> {
    let characters: Vec<char> = value.chars().collect();
    let mut words = Vec::new();
    let mut current = String::new();
    for (index, character) in characters.iter().copied().enumerate() {
        if !character.is_alphanumeric() {
            flush_word(&mut words, &mut current);
            continue;
        }
        let previous = index
            .checked_sub(1)
            .and_then(|i| characters.get(i))
            .copied();
        let next = characters.get(index + 1).copied();
        let boundary = !current.is_empty()
            && character.is_uppercase()
            && (previous.is_some_and(|c| c.is_lowercase() || c.is_ascii_digit())
                || (previous.is_some_and(char::is_uppercase)
                    && next.is_some_and(char::is_lowercase)));
        if boundary {
            flush_word(&mut words, &mut current);
        }
        current.extend(character.to_lowercase());
    }
    flush_word(&mut words, &mut current);
    words
}

/// Pushes the current word and clears the builder.
fn flush_word(words: &mut Vec<String>, current: &mut String) {
    if !current.is_empty() {
        words.push(std::mem::take(current));
    }
}

/// Meaningful raw tokens from the application name and executable metadata.
fn raw_name_tokens(app: &InstalledApp) -> BTreeSet<String> {
    let mut tokens_set = BTreeSet::new();
    let mut collect = |raw: &str| {
        for word in split_words(raw) {
            if word.chars().count() >= 3 {
                tokens_set.insert(word);
            }
        }
    };
    collect(&app.name);
    if let Some(exe) = &app.install.exe {
        if let Some(product) = &exe.product_name {
            collect(product);
        }
        if let Some(description) = &exe.file_description {
            collect(description);
        }
    }
    if let Some(stem) = app
        .install
        .executable
        .as_ref()
        .and_then(|path| path.file_stem())
        .and_then(|stem| stem.to_str())
    {
        collect(stem);
    }
    if let Some(dir) = app
        .install
        .location
        .as_ref()
        .and_then(|path| path.file_name())
        .and_then(|name| name.to_str())
    {
        collect(dir);
    }
    tokens_set
}

/// Counts shared meaningful tokens.
fn overlap_len(left: &BTreeSet<String>, right: &BTreeSet<String>) -> usize {
    left.intersection(right)
        .filter(|token| token.chars().count() >= 3)
        .count()
}

#[cfg(test)]
mod tests;
