//! Blocking GitHub API client with an `ETag` cache.

use std::path::PathBuf;
use std::time::Duration;

use serde::Deserialize;

use crate::cache::{self, HttpCacheEntry};
use crate::matching::RepoCandidate;
use crate::providers::ProviderError;

/// Timeout for one API call.
const TIMEOUT: Duration = Duration::from_secs(60);

/// Sent to the API, which rejects requests without one.
const USER_AGENT: &str = "chipacabra";

/// A GitHub release, reduced to what the updater needs.
#[derive(Debug, Clone, Deserialize)]
pub struct Release {
    /// Tag name, usually the version.
    pub tag_name: String,
    /// Release assets.
    #[serde(default)]
    pub assets: Vec<Asset>,
    /// Publication timestamp, ISO 8601 (`YYYY-MM-DDTHH:MM:SSZ`).
    #[serde(default)]
    pub published_at: Option<String>,
    /// Release notes body (Markdown), when the release has notes.
    #[serde(default)]
    pub body: Option<String>,
    /// API/HTML URL of the release.
    #[serde(default)]
    pub html_url: Option<String>,
}

/// One downloadable asset of a release.
#[derive(Debug, Clone, Deserialize)]
pub struct Asset {
    /// File name of the asset.
    pub name: String,
    /// Direct download URL.
    pub browser_download_url: String,
    /// `sha256:...` digest published by GitHub, when present.
    #[serde(default)]
    pub digest: Option<String>,
}

/// Repository metadata returned by the GitHub API.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RepoInfo {
    /// Canonical `owner/name`.
    pub full_name: String,
    /// Repository description.
    #[serde(default)]
    pub description: Option<String>,
    /// Star count.
    #[serde(default, rename = "stargazers_count")]
    pub stars: u64,
    /// HTML URL.
    #[serde(default, rename = "html_url")]
    pub html_url: Option<String>,
    /// Primary language.
    #[serde(default)]
    pub language: Option<String>,
    /// Last push timestamp.
    #[serde(default, rename = "pushed_at")]
    pub pushed_at: Option<String>,
    /// Whether the repository is archived.
    #[serde(default)]
    pub archived: bool,
    /// Whether the repository is a fork.
    #[serde(default)]
    pub fork: bool,
}

/// Blocking GitHub API client with an `ETag` cache.
#[derive(Debug)]
pub struct GithubClient {
    agent: ureq::Agent,
    token: Option<String>,
    cache_dir: PathBuf,
}

impl GithubClient {
    /// Creates a client caching responses under `cache_dir`.
    pub fn new(cache_dir: PathBuf, token: Option<String>) -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .build();
        Self {
            agent: ureq::Agent::new_with_config(config),
            token,
            cache_dir,
        }
    }

    /// Fetches repository metadata for `owner/repo`.
    pub fn repo(&self, package: &str) -> Result<RepoInfo, ProviderError> {
        let url = format!("https://api.github.com/repos/{package}");
        let body = self.get_json(package, &url, "repo")?;
        serde_json::from_str(&body).map_err(|error| {
            ProviderError::Unavailable(format!("github {package} repository: {error}"))
        })
    }

    /// Fetches the latest release of `owner/repo`, honoring the `ETag` cache.
    pub fn latest_release(&self, package: &str) -> Result<Release, ProviderError> {
        let url = format!("https://api.github.com/repos/{package}/releases/latest");
        let body = self.get_json(package, &url, "latest")?;
        parse_release(package, &body)
    }

    /// Fetches one release by tag, honoring the `ETag` cache.
    pub fn release_by_tag(&self, package: &str, tag: &str) -> Result<Release, ProviderError> {
        let url = format!("https://api.github.com/repos/{package}/releases/tags/{tag}");
        let body = self.get_json(package, &url, &cache_variant(tag))?;
        parse_release(package, &body)
    }

    /// Searches repositories by text, most starred first.
    pub fn search_repositories(&self, query: &str) -> Result<Vec<RepoCandidate>, ProviderError> {
        #[derive(Deserialize)]
        struct SearchResponse {
            #[serde(default)]
            items: Vec<RepoCandidate>,
        }

        let mut request = self
            .agent
            .get("https://api.github.com/search/repositories")
            .header("User-Agent", USER_AGENT)
            .header("Accept", "application/vnd.github+json")
            .query("q", query)
            .query("sort", "stars")
            .query("order", "desc")
            .query("per_page", "10");
        if let Some(token) = &self.token {
            request = request.header("Authorization", format!("Bearer {token}"));
        }
        let mut response = request.call().map_err(|error| {
            ProviderError::Unavailable(format!("github search {query:?}: {error}"))
        })?;
        let body = response.body_mut().read_to_string().map_err(|error| {
            ProviderError::Unavailable(format!("github search {query:?}: {error}"))
        })?;
        let parsed: SearchResponse = serde_json::from_str(&body).map_err(|error| {
            ProviderError::Unavailable(format!(
                "github search {query:?}: invalid response: {error}"
            ))
        })?;
        Ok(parsed.items)
    }

    /// Downloads an asset into memory.
    pub fn download(&self, asset: &Asset) -> Result<Vec<u8>, ProviderError> {
        let mut response = self
            .agent
            .get(&asset.browser_download_url)
            .header("User-Agent", USER_AGENT)
            .call()
            .map_err(|error| {
                ProviderError::Unavailable(format!("github asset {}: {error}", asset.name))
            })?;
        response.body_mut().read_to_vec().map_err(|error| {
            ProviderError::Unavailable(format!("github asset {}: {error}", asset.name))
        })
    }

    /// Fetches a JSON document, revalidating a cached copy with `If-None-Match`.
    fn get_json(&self, package: &str, url: &str, variant: &str) -> Result<String, ProviderError> {
        let cache_path = self.cache_path(package, variant);
        let cached = cache::load(&cache_path);

        let mut request = self
            .agent
            .get(url)
            .header("User-Agent", USER_AGENT)
            .header("Accept", "application/vnd.github+json");
        if let Some(etag) = cached.as_ref().and_then(|entry| entry.etag.as_deref()) {
            request = request.header("If-None-Match", etag);
        }
        if let Some(token) = &self.token {
            request = request.header("Authorization", format!("Bearer {token}"));
        }

        match request.call() {
            Ok(response) => {
                // ureq only treats 4xx/5xx as errors, so a revalidated
                // response arrives here as a bodiless 304.
                if response.status() == ureq::http::StatusCode::NOT_MODIFIED {
                    return cached.map(|entry| entry.body).ok_or_else(|| {
                        ProviderError::Unavailable(format!(
                            "github {package}: 304 without a cached body"
                        ))
                    });
                }
                let mut response = response;
                let etag = response
                    .headers()
                    .get("etag")
                    .and_then(|value| value.to_str().ok())
                    .map(str::to_owned);
                let body = response.body_mut().read_to_string().map_err(|error| {
                    ProviderError::Unavailable(format!("github {package}: {error}"))
                })?;
                // A failed cache write only costs a revalidation later.
                let _ = cache::store(
                    &cache_path,
                    &HttpCacheEntry {
                        etag,
                        body: body.clone(),
                    },
                );
                Ok(body)
            }
            Err(error) => Err(ProviderError::Unavailable(format!(
                "github {package}: {error}"
            ))),
        }
    }

    /// Cache file for one repository response (`latest` or a tag variant).
    fn cache_path(&self, package: &str, variant: &str) -> PathBuf {
        let file = package.replace('/', "__").to_lowercase();
        self.cache_dir
            .join("github")
            .join(format!("{file}--{variant}.json"))
    }
}

/// Parses a release response, naming the package in errors.
fn parse_release(package: &str, body: &str) -> Result<Release, ProviderError> {
    serde_json::from_str(body).map_err(|error| {
        ProviderError::Unavailable(format!("github {package}: invalid response: {error}"))
    })
}

/// Safe, short cache-key variant for a release tag.
fn cache_variant(tag: &str) -> String {
    let cleaned: String = tag
        .chars()
        .take(80)
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '.' || character == '-' {
                character.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    format!("tag-{cleaned}")
}
