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
}

/// A repository candidate with its heuristic score.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoMatch {
    /// Scored candidate.
    pub candidate: RepoCandidate,
    /// Score between 0 and 100; higher is a better match.
    pub score: i32,
}

/// Builds a GitHub repository search query for an installed application.
pub fn search_query(app: &InstalledApp) -> String {
    let product = app
        .install
        .exe
        .as_ref()
        .and_then(|exe| exe.product_name.as_deref())
        .map(normalize::name)
        .filter(|name| !name.is_empty());
    let name = product.unwrap_or_else(|| normalize::name(&app.name));
    let name = if name.is_empty() {
        app.name.clone()
    } else {
        name
    };
    format!("{name} in:name,description")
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
    let mut score = score_name(&names, repo_name) + score_owner(&publishers, owner);
    if let Some(description) = &candidate.description {
        let description = compact(description);
        let mentioned = names.iter().any(|name| {
            let compact = compact(name);
            compact.len() >= 4 && description.contains(compact.as_str())
        });
        if mentioned {
            score += 10;
        }
    }
    if candidate.archived {
        score -= 100;
    }
    if candidate.fork {
        score -= 15;
    }
    score.clamp(0, 100)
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

/// Lowercase alphanumeric tokens of at least one character.
fn tokens(value: &str) -> BTreeSet<String> {
    value
        .split(|character: char| !character.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{RepoCandidate, pick, rank, score, search_query};
    use crate::model::{
        EntryId, ExeMeta, InstallInfo, InstallSource, InstalledApp, ReportedVersions,
    };

    fn app(name: &str, publisher: Option<&str>, exe: Option<&str>) -> InstalledApp {
        InstalledApp {
            entry_id: EntryId::new("test"),
            name: name.to_owned(),
            publisher: publisher.map(str::to_owned),
            version: None,
            reported_versions: ReportedVersions::default(),
            source: InstallSource::WindowsRegistry,
            install: InstallInfo {
                location: None,
                executable: exe.map(std::path::PathBuf::from),
                exe: None,
            },
            uninstall: None,

            meta: crate::model::AppMeta::default(),
        }
    }

    fn candidate(repo: &str, stars: u64) -> RepoCandidate {
        RepoCandidate {
            full_name: repo.to_owned(),
            description: None,
            stars,
            archived: false,
            fork: false,
        }
    }

    #[test]
    fn exact_name_wins_automatically() {
        let krita = app(
            "Krita",
            Some("KDE e.V."),
            Some(r"C:\Program Files\Krita (x64)\bin\krita.exe"),
        );
        let ranked = rank(
            &krita,
            &[
                candidate("KDE/krita", 100),
                candidate("someone/critique", 9000),
                candidate("other/krita-plugins", 50),
            ],
        );
        let best = pick(&ranked).expect("a confident match exists");
        assert_eq!(best.candidate.full_name, "KDE/krita");
        assert!(best.score >= 60);
    }

    #[test]
    fn archived_and_forked_repositories_are_penalized() {
        let app = app("Example", None, None);
        let mut archived = candidate("owner/example", 10);
        archived.archived = true;
        let mut fork = candidate("owner/example", 10);
        fork.fork = true;
        assert_eq!(score(&app, &archived), 0);
        assert_eq!(score(&app, &fork), 45);
    }

    #[test]
    fn ambiguous_candidates_are_not_picked() {
        let app = app("Tool", None, None);
        let ranked = rank(&app, &[candidate("a/tool", 5), candidate("b/tool", 5)]);
        assert_eq!(ranked.len(), 2);
        assert!(pick(&ranked).is_none());
    }

    #[test]
    fn uses_publisher_and_description_signals() {
        let app = app(
            "Visual Studio Code",
            Some("Microsoft Corporation"),
            Some(r"C:\Program Files\Microsoft VS Code\Code.exe"),
        );
        let mut repo = candidate("microsoft/vscode", 1000);
        repo.description = Some("Visual Studio Code".to_owned());
        assert!(score(&app, &repo) >= 55);
    }

    #[test]
    fn executable_metadata_expands_the_name_set() {
        let mut krita = app("Krita", None, None);
        krita.install.exe = Some(ExeMeta {
            product_name: Some("Krita (x64)".to_owned()),
            company_name: Some("KDE e.V.".to_owned()),
            ..ExeMeta::default()
        });
        let ranked = rank(&krita, &[candidate("KDE/krita", 10)]);
        assert_eq!(
            pick(&ranked).map(|m| m.candidate.full_name.as_str()),
            Some("KDE/krita")
        );
    }

    #[test]
    fn builds_a_search_query_from_the_normalized_name() {
        let app = app("7-Zip (x64)", None, None);
        assert_eq!(search_query(&app), "7-zip in:name,description");
    }
}
