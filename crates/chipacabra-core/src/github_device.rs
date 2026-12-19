//! GitHub OAuth Device Flow and authenticated status helpers.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::cache;
use crate::providers::github::client::GithubClient;

use super::github_auth;

/// Device flow authorization endpoint.
const DEVICE_CODE_URL: &str = "https://github.com/login/device/code";
/// Device flow token endpoint (also token polling).
const ACCESS_TOKEN_URL: &str = "https://github.com/login/oauth/access_token";
/// Requested OAuth scopes: private Gists for sync and user profile lookup.
const SCOPE: &str = "gist read:user";

/// One pending Device Flow login shown to the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceLogin {
    /// One-time code the user enters on GitHub.
    pub user_code: String,
    /// URL where the code is entered.
    pub verification_uri: String,
    /// Seconds until the code expires.
    pub expires_in: u64,
    /// Minimum polling interval in seconds.
    pub interval: u64,
    /// Opaque device code used only for polling.
    #[serde(skip)]
    pub device_code: String,
}

/// One poll result from the access-token endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PollOutcome {
    /// The user has not approved the code yet.
    Pending,
    /// Polling should slow down.
    SlowDown,
    /// The user approved the login; carries the access token.
    Complete(String),
    /// The device code expired.
    Expired,
    /// The user denied the request.
    Denied,
}

/// Current GitHub authentication and rate-limit summary.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubStatus {
    /// Whether the token was accepted by GitHub.
    pub authenticated: bool,
    /// GitHub login name, when authenticated.
    pub login: Option<String>,
    /// Where the token came from (`Keychain`, `Credential Manager`,
    /// `GITHUB_TOKEN`, ...).
    pub source: Option<String>,
    /// Hourly API limit.
    pub rate_limit: Option<u64>,
    /// Remaining API requests.
    pub remaining: Option<u64>,
    /// Unix timestamp when the quota resets.
    pub reset_at: Option<u64>,
    /// Message when a configured token could not be used.
    pub error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DeviceResponse {
    #[serde(default)]
    device_code: Option<String>,
    #[serde(default)]
    user_code: Option<String>,
    #[serde(default)]
    verification_uri: Option<String>,
    #[serde(default)]
    expires_in: Option<u64>,
    #[serde(default)]
    interval: Option<u64>,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    error_description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    #[serde(default)]
    access_token: Option<String>,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    error_description: Option<String>,
}

/// Parses the device-code response body.
fn parse_device_response(status: u16, body: &str) -> Result<DeviceLogin, String> {
    let parsed: DeviceResponse = serde_json::from_str(body)
        .map_err(|error| format!("invalid GitHub device response: {error}"))?;
    if status != 200 {
        let message = parsed
            .error_description
            .or(parsed.error)
            .unwrap_or_else(|| format!("GitHub device login returned HTTP {status}"));
        return Err(message);
    }
    let device_code = parsed
        .device_code
        .ok_or_else(|| "GitHub device response has no device_code".to_owned())?;
    let user_code = parsed
        .user_code
        .ok_or_else(|| "GitHub device response has no user code".to_owned())?;
    let verification_uri = parsed
        .verification_uri
        .ok_or_else(|| "GitHub device response has no verification URI".to_owned())?;
    Ok(DeviceLogin {
        user_code,
        verification_uri,
        expires_in: parsed.expires_in.unwrap_or(900),
        interval: parsed.interval.unwrap_or(5),
        device_code,
    })
}

/// Parses one access-token poll response.
fn parse_token_response(body: &str) -> Result<PollOutcome, String> {
    let parsed: TokenResponse = serde_json::from_str(body)
        .map_err(|error| format!("invalid GitHub token response: {error}"))?;
    if let Some(token) = parsed.access_token.filter(|token| !token.is_empty()) {
        return Ok(PollOutcome::Complete(token));
    }
    match parsed.error.as_deref() {
        Some("authorization_pending") => Ok(PollOutcome::Pending),
        Some("slow_down") => Ok(PollOutcome::SlowDown),
        Some("expired_token") => Ok(PollOutcome::Expired),
        Some("access_denied") => Ok(PollOutcome::Denied),
        Some(error) => Err(parsed
            .error_description
            .unwrap_or_else(|| format!("GitHub login failed: {error}"))),
        None => Err("GitHub login returned neither a token nor an error".to_owned()),
    }
}

/// Starts a Device Flow login and returns the one-time user code.
///
/// # Errors
/// Returns a message when the request fails or Device Flow is not configured.
pub fn request_device_code(client_id: &str) -> Result<DeviceLogin, String> {
    let agent = flow_agent();
    let mut response = agent
        .post(DEVICE_CODE_URL)
        .header("User-Agent", "chipacabra")
        .header("Accept", "application/json")
        .send_form([("client_id", client_id), ("scope", SCOPE)])
        .map_err(|error| format!("cannot start GitHub login: {error}"))?;
    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|error| format!("cannot read GitHub login response: {error}"))?;
    parse_device_response(status, &body)
}

/// Polls the access-token endpoint once.
///
/// # Errors
/// Returns a message for network failures or unexpected OAuth errors.
pub fn poll_device_token(client_id: &str, device_code: &str) -> Result<PollOutcome, String> {
    let agent = flow_agent();
    let mut response = agent
        .post(ACCESS_TOKEN_URL)
        .header("User-Agent", "chipacabra")
        .header("Accept", "application/json")
        .send_form([
            ("client_id", client_id),
            ("device_code", device_code),
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
        ])
        .map_err(|error| format!("cannot poll GitHub login: {error}"))?;
    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|error| format!("cannot read GitHub login response: {error}"))?;
    parse_token_response(&body)
}

/// Polls until login completes, expires, fails or is cancelled.
///
/// # Errors
/// Returns a user-facing reason when the login does not complete.
pub fn wait_for_login(
    client_id: &str,
    device_code: &str,
    interval: u64,
    expires_in: u64,
    cancelled: &dyn Fn() -> bool,
) -> Result<String, String> {
    let started = Instant::now();
    let lifetime = Duration::from_secs(expires_in.max(1));
    let mut delay = Duration::from_secs(interval.max(1));
    loop {
        if cancelled() {
            return Err("GitHub login cancelled".to_owned());
        }
        if started.elapsed() >= lifetime {
            return Err("GitHub login expired; start again".to_owned());
        }
        match poll_device_token(client_id, device_code)? {
            PollOutcome::Pending => {}
            PollOutcome::SlowDown => delay += Duration::from_secs(5),
            PollOutcome::Complete(token) => return Ok(token),
            PollOutcome::Expired => return Err("GitHub login expired; start again".to_owned()),
            PollOutcome::Denied => return Err("GitHub authorization was denied".to_owned()),
        }
        sleep_checking_cancel(delay, cancelled)?;
    }
}

/// Sleeps in short steps so cancellation is noticed promptly.
fn sleep_checking_cancel(delay: Duration, cancelled: &dyn Fn() -> bool) -> Result<(), String> {
    let target = Instant::now() + delay;
    while Instant::now() < target {
        if cancelled() {
            return Err("GitHub login cancelled".to_owned());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(())
}

/// Builds the ureq agent used by device-flow requests.
fn flow_agent() -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .http_status_as_error(false)
        .build();
    ureq::Agent::new_with_config(config)
}

/// Builds an authentication status from a successful user lookup and quota.
fn build_status(
    login: String,
    source: &str,
    rate: Option<crate::providers::github::client::RateLimitInfo>,
) -> GithubStatus {
    GithubStatus {
        authenticated: true,
        login: Some(login),
        source: Some(source.to_owned()),
        rate_limit: rate.as_ref().map(|value| value.limit),
        remaining: rate.as_ref().map(|value| value.remaining),
        reset_at: rate.map(|value| value.reset),
        error: None,
    }
}

/// Fetches the current authentication status using a bounded timeout.
pub fn status_with_timeout(timeout: Duration) -> GithubStatus {
    let Some((token, source)) = github_auth::resolve_token() else {
        return GithubStatus::default();
    };
    let client = GithubClient::new_with_timeout(cache::cache_dir(), Some(token), timeout);
    match client.user() {
        Ok(user) => {
            let rate = client.rate_limit().ok();
            build_status(user.login, source, rate)
        }
        Err(error) => GithubStatus {
            authenticated: false,
            login: None,
            source: Some(source.to_owned()),
            rate_limit: None,
            remaining: None,
            reset_at: None,
            error: Some(error.to_string()),
        },
    }
}

/// Validates a token with `GET /user` and stores it in the OS secret store.
///
/// # Errors
/// Returns a message when the token is empty, rejected or cannot be stored.
pub fn validate_and_store(token: &str) -> Result<GithubStatus, String> {
    let token = token.trim();
    if token.is_empty() {
        return Err("GitHub token is empty".to_owned());
    }
    let client = GithubClient::new_with_timeout(
        cache::cache_dir(),
        Some(token.to_owned()),
        Duration::from_secs(15),
    );
    let user = client.user().map_err(|error| error.to_string())?;
    let rate = client.rate_limit().ok();
    github_auth::store_token(token)?;
    Ok(build_status(user.login, github_auth::storage_name(), rate))
}

/// Opens a GitHub URL in the user's default browser.
///
/// # Errors
/// Rejects non-GitHub URLs and returns an error when the browser cannot start.
pub fn open_browser(url: &str) -> Result<(), String> {
    if !url.starts_with("https://github.com/") {
        return Err("only https://github.com/ links can be opened".to_owned());
    }
    let mut command = if cfg!(target_os = "macos") {
        let mut command = std::process::Command::new("open");
        command.arg(url);
        command
    } else if cfg!(windows) {
        let mut command = std::process::Command::new("cmd");
        command.args(["/C", "start", "", url]);
        command
    } else {
        let mut command = std::process::Command::new("xdg-open");
        command.arg(url);
        command
    };
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    command
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("cannot open browser: {error}"))
}

#[cfg(test)]
mod tests {
    use super::{PollOutcome, open_browser, parse_device_response, parse_token_response};

    #[test]
    fn parses_device_and_token_responses() {
        let login = parse_device_response(
            200,
            r#"{"device_code":"dev","user_code":"ABCD-1234","verification_uri":"https://github.com/login/device","expires_in":900,"interval":5}"#,
        )
        .expect("device response parses");
        assert_eq!(login.user_code, "ABCD-1234");
        assert_eq!(login.device_code, "dev");
        assert_eq!(login.interval, 5);
        assert!(parse_device_response(400, r#"{"error_description":"bad client"}"#).is_err());
        assert_eq!(
            parse_token_response(r#"{"error":"authorization_pending"}"#),
            Ok(PollOutcome::Pending)
        );
        assert_eq!(
            parse_token_response(r#"{"access_token":"gho_test"}"#),
            Ok(PollOutcome::Complete("gho_test".to_owned()))
        );
        assert_eq!(
            parse_token_response(r#"{"error":"access_denied"}"#),
            Ok(PollOutcome::Denied)
        );
        assert!(parse_token_response("{}").is_err());
    }

    #[test]
    fn rejects_non_github_browser_urls() {
        assert!(open_browser("https://example.invalid/").is_err());
    }
}
