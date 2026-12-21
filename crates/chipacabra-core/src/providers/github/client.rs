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

/// Authenticated GitHub user returned by `GET /user`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct UserInfo {
    /// GitHub login name.
    pub login: String,
}

/// One GitHub API quota bucket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct RateLimitInfo {
    /// Hourly request limit.
    pub limit: u64,
    /// Requests remaining in the current window.
    pub remaining: u64,
    /// Unix timestamp when the window resets.
    pub reset: u64,
}

/// Response of `GET /rate_limit`.
#[derive(Debug, Deserialize)]
struct RateResponse {
    resources: RateResources,
}

#[derive(Debug, Deserialize)]
struct RateResources {
    core: RateLimitInfo,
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
        Self::new_with_timeout(cache_dir, token, TIMEOUT)
    }

    /// Creates a client with an explicit timeout for one request.
    pub fn new_with_timeout(cache_dir: PathBuf, token: Option<String>, timeout: Duration) -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .http_status_as_error(false)
            .build();
        Self {
            agent: ureq::Agent::new_with_config(config),
            token,
            cache_dir,
        }
    }

    /// Returns the authenticated GitHub user, validating the token.
    pub fn user(&self) -> Result<UserInfo, ProviderError> {
        let mut request = self
            .agent
            .get("https://api.github.com/user")
            .header("User-Agent", USER_AGENT)
            .header("Accept", "application/vnd.github+json");
        if let Some(token) = &self.token {
            request = request.header("Authorization", format!("Bearer {token}"));
        }
        let mut response = request
            .call()
            .map_err(|error| ProviderError::Unavailable(format!("github user: {error}")))?;
        let status = response.status();
        if !status.is_success() {
            return Err(status_error(
                status.as_u16(),
                response.headers(),
                "github user",
            ));
        }
        let body = response
            .body_mut()
            .read_to_string()
            .map_err(|error| ProviderError::Unavailable(format!("github user: {error}")))?;
        serde_json::from_str(&body).map_err(|error| {
            ProviderError::Unavailable(format!("github user: invalid response: {error}"))
        })
    }

    /// Returns the current core API quota.
    pub fn rate_limit(&self) -> Result<RateLimitInfo, ProviderError> {
        let mut request = self
            .agent
            .get("https://api.github.com/rate_limit")
            .header("User-Agent", USER_AGENT)
            .header("Accept", "application/vnd.github+json");
        if let Some(token) = &self.token {
            request = request.header("Authorization", format!("Bearer {token}"));
        }
        let mut response = request
            .call()
            .map_err(|error| ProviderError::Unavailable(format!("github rate limit: {error}")))?;
        let status = response.status();
        if !status.is_success() {
            return Err(status_error(
                status.as_u16(),
                response.headers(),
                "github rate limit",
            ));
        }
        let body = response
            .body_mut()
            .read_to_string()
            .map_err(|error| ProviderError::Unavailable(format!("github rate limit: {error}")))?;
        let parsed: RateResponse = serde_json::from_str(&body).map_err(|error| {
            ProviderError::Unavailable(format!("github rate limit: invalid response: {error}"))
        })?;
        Ok(parsed.resources.core)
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
        let body = self.get_json_maybe(package, &url, "latest")?;
        parse_latest_release(package, body)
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

        let cache_path = self.search_cache_path(query);
        let cached = cache::load(&cache_path);
        let mut request = self
            .agent
            .get("https://api.github.com/search/repositories")
            .header("User-Agent", USER_AGENT)
            .header("Accept", "application/vnd.github+json")
            .query("q", query)
            .query("sort", "stars")
            .query("order", "desc")
            .query("per_page", "10");
        if let Some(etag) = cached.as_ref().and_then(|entry| entry.etag.as_deref()) {
            request = request.header("If-None-Match", etag);
        }
        if let Some(token) = &self.token {
            request = request.header("Authorization", format!("Bearer {token}"));
        }
        let mut response = request.call().map_err(|error| {
            ProviderError::Unavailable(format!("github search {query:?}: {error}"))
        })?;
        let status = response.status();
        let body = if status == ureq::http::StatusCode::NOT_MODIFIED {
            cached.map(|entry| entry.body).ok_or_else(|| {
                ProviderError::Unavailable(format!(
                    "github search {query:?}: 304 without a cached body"
                ))
            })?
        } else {
            if !status.is_success() {
                return Err(status_error(
                    status.as_u16(),
                    response.headers(),
                    &format!("github search {query:?}"),
                ));
            }
            let etag = response
                .headers()
                .get("etag")
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned);
            let body = response.body_mut().read_to_string().map_err(|error| {
                ProviderError::Unavailable(format!("github search {query:?}: {error}"))
            })?;
            let _ = cache::store(
                &cache_path,
                &HttpCacheEntry {
                    etag,
                    body: body.clone(),
                },
            );
            body
        };
        let parsed: SearchResponse = serde_json::from_str(&body).map_err(|error| {
            ProviderError::Unavailable(format!(
                "github search {query:?}: invalid response: {error}"
            ))
        })?;
        Ok(parsed.items)
    }

    /// Downloads an asset into memory.
    pub fn download(&self, asset: &Asset) -> Result<Vec<u8>, ProviderError> {
        let mut ignore = |_event: crate::progress::ProgressEvent| {};
        self.download_with_progress(asset, &mut ignore)
    }

    /// Downloads an asset into memory, reporting transfer progress.
    pub fn download_with_progress(
        &self,
        asset: &Asset,
        progress: crate::progress::ProgressSink<'_>,
    ) -> Result<Vec<u8>, ProviderError> {
        let mut response = self
            .agent
            .get(&asset.browser_download_url)
            .header("User-Agent", USER_AGENT)
            .call()
            .map_err(|error| {
                ProviderError::Unavailable(format!("github asset {}: {error}", asset.name))
            })?;
        let status = response.status();
        if !status.is_success() {
            return Err(status_error(
                status.as_u16(),
                response.headers(),
                &format!("github asset {}", asset.name),
            ));
        }
        crate::download::read_body_with_progress(response.body_mut(), u64::MAX, &mut |sample| {
            progress(crate::progress::ProgressEvent::downloading(sample));
        })
        .map_err(|error| {
            ProviderError::Unavailable(format!("github asset {}: {error}", asset.name))
        })
    }

    /// Fetches a JSON document, revalidating a cached copy with `If-None-Match`.
    fn get_json(&self, package: &str, url: &str, variant: &str) -> Result<String, ProviderError> {
        self.get_json_maybe(package, url, variant)?
            .ok_or_else(|| ProviderError::NotFound(format!("github {package}")))
    }

    /// Like [`Self::get_json`], but returns `None` for HTTP 404.
    fn get_json_maybe(
        &self,
        package: &str,
        url: &str,
        variant: &str,
    ) -> Result<Option<String>, ProviderError> {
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
            Ok(mut response) => {
                let status = response.status();
                if status == ureq::http::StatusCode::NOT_MODIFIED {
                    return cached.map(|entry| Some(entry.body)).ok_or_else(|| {
                        ProviderError::Unavailable(format!(
                            "github {package}: 304 without a cached body"
                        ))
                    });
                }
                if status == ureq::http::StatusCode::NOT_FOUND {
                    return Ok(None);
                }
                if !status.is_success() {
                    return Err(status_error(
                        status.as_u16(),
                        response.headers(),
                        &format!("github {package}"),
                    ));
                }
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
                Ok(Some(body))
            }
            Err(error) => Err(ProviderError::Unavailable(format!(
                "github {package}: {error}"
            ))),
        }
    }

    /// Cache file for one repository search query.
    fn search_cache_path(&self, query: &str) -> PathBuf {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in query.as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        self.cache_dir
            .join("github")
            .join(format!("search--{hash:016x}.json"))
    }

    /// Cache file for one repository response (`latest` or a tag variant).
    fn cache_path(&self, package: &str, variant: &str) -> PathBuf {
        let file = package.replace('/', "__").to_lowercase();
        self.cache_dir
            .join("github")
            .join(format!("{file}--{variant}.json"))
    }
}

/// Maps a non-success GitHub HTTP status to a user-facing error.
pub(crate) fn status_error(
    status: u16,
    headers: &ureq::http::HeaderMap,
    context: &str,
) -> ProviderError {
    if status == 401 {
        return ProviderError::Unauthorized(format!(
            "{context}: GitHub token is missing, invalid or expired"
        ));
    }
    let remaining = header_number(headers, "x-ratelimit-remaining");
    let reset = header_number(headers, "x-ratelimit-reset");
    let retry_after = header_number(headers, "retry-after");
    if status == 429 || (status == 403 && (remaining == Some(0) || retry_after.is_some())) {
        let suffix = reset.map_or_else(String::new, |epoch| {
            format!("; resets at {}", format_reset(epoch))
        });
        return ProviderError::RateLimited(format!("{context}{suffix}"));
    }
    if status == 404 {
        return ProviderError::NotFound(context.to_owned());
    }
    ProviderError::Unavailable(format!("{context}: HTTP {status}"))
}

/// Reads a numeric response header.
fn header_number(headers: &ureq::http::HeaderMap, name: &str) -> Option<u64> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse().ok())
}

/// Formats a Unix timestamp as UTC `HH:MM`.
pub fn format_reset(epoch: u64) -> String {
    let seconds = epoch % 86_400;
    format!("{:02}:{:02} UTC", seconds / 3600, (seconds % 3600) / 60)
}

/// Parses a latest-release response; a missing endpoint means no published release.
pub(super) fn parse_latest_release(
    package: &str,
    body: Option<String>,
) -> Result<Release, ProviderError> {
    match body {
        Some(body) => parse_release(package, &body),
        None => Err(ProviderError::NoRelease(format!(
            "github {package} has no published releases"
        ))),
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
