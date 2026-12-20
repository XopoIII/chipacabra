//! GitHub authentication commands.

use std::io::Read as _;
use std::time::Duration;

use anyhow::{Result, anyhow, bail};
use chipacabra_core::{github_auth, github_device};

/// Prints the current GitHub login and API quota.
pub(crate) fn status() -> Result<()> {
    let status = github_device::status_with_timeout(Duration::from_secs(15));
    if status.authenticated {
        println!(
            "signed in as @{} ({})",
            status.login.as_deref().unwrap_or("unknown"),
            status.source.as_deref().unwrap_or("token")
        );
        if let (Some(remaining), Some(limit)) = (status.remaining, status.rate_limit) {
            let reset = status.reset_at.map_or_else(String::new, |epoch| {
                format!(
                    ", resets at {}",
                    chipacabra_core::providers::github::client::format_reset(epoch)
                )
            });
            println!("GitHub API: {remaining}/{limit} requests left{reset}");
        }
        return Ok(());
    }
    if let Some(error) = status.error {
        bail!(
            "GitHub token from {} is not usable: {error}",
            status.source.as_deref().unwrap_or("environment")
        );
    }
    println!("not signed in to GitHub");
    println!("run `cpc auth login` or set GITHUB_TOKEN / GH_TOKEN");
    Ok(())
}

/// Signs in with Device Flow or a token read from standard input.
pub(crate) fn login(token_stdin: bool) -> Result<()> {
    if token_stdin {
        let mut token = String::new();
        std::io::stdin()
            .read_to_string(&mut token)
            .map_err(|error| anyhow!("cannot read token from stdin: {error}"))?;
        let status = github_device::validate_and_store(&token).map_err(|error| anyhow!(error))?;
        println!(
            "signed in as @{}",
            status.login.as_deref().unwrap_or("unknown")
        );
        return Ok(());
    }
    let client_id = github_auth::client_id().ok_or_else(|| {
        anyhow!(
            "GitHub Device Flow is not configured; set CHIPACABRA_GITHUB_CLIENT_ID or use `cpc auth login --token-stdin`"
        )
    })?;
    let login = github_device::request_device_code(&client_id).map_err(|error| anyhow!(error))?;
    println!(
        "Open {} and enter code {}",
        login.verification_uri, login.user_code
    );
    if let Err(error) = github_device::open_browser(&login.verification_uri) {
        eprintln!("hint: {error}");
    }
    let token = github_device::wait_for_login(
        &client_id,
        &login.device_code,
        login.interval,
        login.expires_in,
        &|| false,
    )
    .map_err(|error| anyhow!(error))?;
    let status = github_device::validate_and_store(&token).map_err(|error| anyhow!(error))?;
    println!(
        "signed in as @{}",
        status.login.as_deref().unwrap_or("unknown")
    );
    Ok(())
}

/// Removes the stored GitHub token.
pub(crate) fn logout() -> Result<()> {
    github_auth::clear_token().map_err(|error| anyhow!(error))?;
    println!("signed out of GitHub");
    Ok(())
}
