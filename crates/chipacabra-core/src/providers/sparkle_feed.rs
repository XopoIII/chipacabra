//! Fetching Sparkle appcast feeds with `ETag` caching, retries and stale
//! cache fallback so a flaky developer server does not fail a provider check.

use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest as _, Sha256};

use crate::cache::{self, HttpCacheEntry};
use crate::providers::ProviderError;

/// Number of attempts for one feed.
const ATTEMPTS: usize = 3;

/// Delay between retry attempts.
const RETRY_DELAY: Duration = Duration::from_millis(300);

/// Fetches an appcast, revalidating a cached copy with `ETag`.
pub(super) fn fetch_feed(
    agent: &ureq::Agent,
    cache_dir: &Path,
    feed_url: &str,
) -> Result<String, ProviderError> {
    let cache_path = cache_path(cache_dir, feed_url);
    let cached = cache::load(&cache_path);
    let mut last_error = None;
    for attempt in 0..ATTEMPTS {
        if attempt > 0 {
            std::thread::sleep(RETRY_DELAY);
        }
        match fetch_once(agent, &cache_path, feed_url, cached.as_ref(), attempt == 0) {
            Ok(body) => return Ok(body),
            Err(error) => last_error = Some(error),
        }
    }
    // A transient server/CDN breakage should not hide updates we already
    // fetched successfully before; fall back to the stale cached document.
    if let Some(entry) = cached {
        return Ok(entry.body);
    }
    match last_error {
        Some(error) => Err(error),
        None => Err(ProviderError::Unavailable(format!(
            "sparkle {feed_url}: request failed"
        ))),
    }
}

/// Performs one conditional request and stores a fresh body in the cache.
fn fetch_once(
    agent: &ureq::Agent,
    cache_path: &Path,
    feed_url: &str,
    cached: Option<&HttpCacheEntry>,
    allow_etag: bool,
) -> Result<String, ProviderError> {
    let mut request = agent.get(feed_url).header("User-Agent", "chipacabra");
    if allow_etag && let Some(etag) = cached.and_then(|entry| entry.etag.as_deref()) {
        request = request.header("If-None-Match", etag);
    }
    let mut response = request
        .call()
        .map_err(|error| ProviderError::Unavailable(format!("sparkle {feed_url}: {error}")))?;
    if response.status() == ureq::http::StatusCode::NOT_MODIFIED {
        return cached.map(|entry| entry.body.clone()).ok_or_else(|| {
            ProviderError::Unavailable(format!("sparkle {feed_url}: 304 without a cached body"))
        });
    }
    let etag = response
        .headers()
        .get("etag")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|error| ProviderError::Unavailable(format!("sparkle {feed_url}: {error}")))?;
    let _ = cache::store(
        cache_path,
        &HttpCacheEntry {
            etag,
            body: body.clone(),
        },
    );
    Ok(body)
}

/// Cache file path for one appcast URL.
fn cache_path(cache_dir: &Path, feed_url: &str) -> PathBuf {
    let digest = Sha256::digest(feed_url.as_bytes());
    let key: String = digest.iter().take(16).fold(String::new(), |mut out, byte| {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
        out
    });
    cache_dir.join("sparkle").join(format!("{key}.xml"))
}
