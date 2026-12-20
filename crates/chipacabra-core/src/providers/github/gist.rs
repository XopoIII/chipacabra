//! Minimal GitHub Gist API client for private profile synchronisation.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::providers::ProviderError;

use super::client::status_error;

/// File stored in the profile Gist.
pub const GIST_FILENAME: &str = "chipacabra-apps.toml";
/// Human-readable Gist description used when creating and finding it.
pub const GIST_DESCRIPTION: &str = "chipacabra profile";
/// GitHub API base URL.
const API: &str = "https://api.github.com";
/// Timeout for one Gist API request.
const TIMEOUT: Duration = Duration::from_secs(25);

/// One file inside a Gist.
#[derive(Debug, Clone, Deserialize)]
struct GistFile {
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    truncated: bool,
    #[serde(default, rename = "raw_url")]
    raw_url: Option<String>,
}

/// Gist metadata returned by the API.
#[derive(Debug, Clone, Deserialize)]
struct GistInfo {
    id: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    public: bool,
    #[serde(default)]
    files: BTreeMap<String, GistFile>,
}

/// Authenticated Gist API client.
#[derive(Debug)]
pub struct GistClient {
    agent: ureq::Agent,
    token: String,
}

impl GistClient {
    /// Creates a client using the given GitHub token.
    pub fn new(token: String) -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .http_status_as_error(false)
            .build();
        Self {
            agent: ureq::Agent::new_with_config(config),
            token,
        }
    }

    /// Adds GitHub API headers and the bearer token to a request.
    fn headers<B>(&self, request: ureq::RequestBuilder<B>) -> ureq::RequestBuilder<B> {
        request
            .header("User-Agent", "chipacabra")
            .header("Accept", "application/vnd.github+json")
            .header("Authorization", format!("Bearer {}", self.token))
    }

    /// Finds an existing private profile Gist, preferring the description.
    pub fn find_gist(&self) -> Result<Option<String>, ProviderError> {
        let url = format!("{API}/gists?per_page=100");
        let response = self
            .headers(self.agent.get(&url))
            .call()
            .map_err(|error| ProviderError::Unavailable(format!("github gists: {error}")))?;
        let list: Vec<GistInfo> = read_json(response, "github gists")?;
        let mut fallback = None;
        for gist in list {
            if gist.public || !gist.files.contains_key(GIST_FILENAME) {
                continue;
            }
            if gist.description.as_deref() == Some(GIST_DESCRIPTION) {
                return Ok(Some(gist.id));
            }
            if fallback.is_none() {
                fallback = Some(gist.id);
            }
        }
        Ok(fallback)
    }

    /// Reads the profile file from one Gist.
    pub fn get_file(&self, id: &str) -> Result<String, ProviderError> {
        let url = format!("{API}/gists/{id}");
        let response = self
            .headers(self.agent.get(&url))
            .call()
            .map_err(|error| ProviderError::Unavailable(format!("github gist {id}: {error}")))?;
        let gist: GistInfo = read_json(response, &format!("github gist {id}"))?;
        let file = gist.files.get(GIST_FILENAME).ok_or_else(|| {
            ProviderError::Unavailable(format!("github gist {id} does not contain {GIST_FILENAME}"))
        })?;
        if let Some(content) = &file.content
            && !file.truncated
        {
            return Ok(content.clone());
        }
        let raw_url = file.raw_url.as_deref().ok_or_else(|| {
            ProviderError::Unavailable(format!(
                "github gist {id} has a truncated file without a raw URL"
            ))
        })?;
        let mut response = self
            .agent
            .get(raw_url)
            .header("User-Agent", "chipacabra")
            .call()
            .map_err(|error| {
                ProviderError::Unavailable(format!("github gist {id} raw file: {error}"))
            })?;
        let status = response.status();
        if !status.is_success() {
            return Err(status_error(
                status.as_u16(),
                response.headers(),
                &format!("github gist {id} raw file"),
            ));
        }
        response.body_mut().read_to_string().map_err(|error| {
            ProviderError::Unavailable(format!("github gist {id} raw file: {error}"))
        })
    }

    /// Creates a private Gist and returns its id.
    pub fn create_gist(&self, content: &str) -> Result<String, ProviderError> {
        let files = serde_json::Map::from_iter([(
            GIST_FILENAME.to_owned(),
            serde_json::json!({ "content": content }),
        )]);
        let body = serde_json::json!({
            "description": GIST_DESCRIPTION,
            "public": false,
            "files": files,
        });
        let response = self
            .headers(self.agent.post(format!("{API}/gists")))
            .header("Content-Type", "application/json")
            .send(body.to_string())
            .map_err(|error| ProviderError::Unavailable(format!("github gist create: {error}")))?;
        let gist: GistInfo = read_json(response, "github gist create")?;
        Ok(gist.id)
    }

    /// Deletes a Gist owned by the signed-in user.
    pub fn delete_gist(&self, id: &str) -> Result<(), ProviderError> {
        let response = self
            .headers(self.agent.delete(format!("{API}/gists/{id}")))
            .call()
            .map_err(|error| {
                ProviderError::Unavailable(format!("github gist {id} delete: {error}"))
            })?;
        let status = response.status();
        if status.is_success() {
            Ok(())
        } else {
            Err(status_error(
                status.as_u16(),
                response.headers(),
                &format!("github gist {id} delete"),
            ))
        }
    }

    /// Updates the profile file in an existing Gist.
    pub fn update_file(&self, id: &str, content: &str) -> Result<(), ProviderError> {
        let files = serde_json::Map::from_iter([(
            GIST_FILENAME.to_owned(),
            serde_json::json!({ "content": content }),
        )]);
        let body = serde_json::json!({ "files": files });
        let response = self
            .headers(self.agent.patch(format!("{API}/gists/{id}")))
            .header("Content-Type", "application/json")
            .send(body.to_string())
            .map_err(|error| {
                ProviderError::Unavailable(format!("github gist {id} update: {error}"))
            })?;
        let _: serde_json::Value = read_json(response, &format!("github gist {id} update"))?;
        Ok(())
    }
}

/// Checks the HTTP status and parses a JSON response body.
fn read_json<T: DeserializeOwned>(
    mut response: ureq::http::Response<ureq::Body>,
    context: &str,
) -> Result<T, ProviderError> {
    let status = response.status();
    if !status.is_success() {
        return Err(status_error(status.as_u16(), response.headers(), context));
    }
    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|error| ProviderError::Unavailable(format!("{context}: {error}")))?;
    serde_json::from_str(&body).map_err(|error| {
        ProviderError::Unavailable(format!("{context}: invalid response: {error}"))
    })
}

#[cfg(test)]
mod tests {
    use super::{GIST_FILENAME, GistInfo};

    #[test]
    fn parses_gist_files_and_metadata() {
        let gist: GistInfo = serde_json::from_str(
            r#"{"id":"abc","description":"chipacabra profile","public":false,"files":{"chipacabra-apps.toml":{"content":"[[apps]]","truncated":false}}}"#,
        )
        .expect("gist parses");
        assert_eq!(gist.id, "abc");
        assert!(!gist.public);
        assert_eq!(
            gist.files
                .get(GIST_FILENAME)
                .and_then(|file| file.content.as_deref()),
            Some("[[apps]]")
        );
    }
}
