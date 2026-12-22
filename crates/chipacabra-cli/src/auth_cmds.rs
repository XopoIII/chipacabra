//! GitHub authentication commands.

use std::io::Read as _;

use anyhow::{Result, anyhow, bail};
use chipacabra_app::settings;

/// Prints the current GitHub login and API quota.
pub(crate) fn status() -> Result<()> {
    let status = settings::auth_status();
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
        let status =
            settings::auth_store_token(&token).map_err(|error| anyhow!(error.to_string()))?;
        println!(
            "signed in as @{}",
            status.login.as_deref().unwrap_or("unknown")
        );
        return Ok(());
    }
    let client_id = settings::github_client_id().ok_or_else(|| {
        anyhow!(
            "GitHub Device Flow is not configured; set CHIPACABRA_GITHUB_CLIENT_ID or use `cpc auth login --token-stdin`"
        )
    })?;
    let login = settings::auth_start_device().map_err(|error| anyhow!(error.to_string()))?;
    println!(
        "Open {} and enter code {}",
        login.verification_uri, login.user_code
    );
    if let Err(error) = settings::open_browser(&login.verification_uri) {
        eprintln!("hint: {error}");
    }
    let status = settings::auth_complete_device(
        &client_id,
        &login.device_code,
        login.interval,
        login.expires_in,
        &|| false,
    )
    .map_err(|error| anyhow!(error.to_string()))?;
    println!(
        "signed in as @{}",
        status.login.as_deref().unwrap_or("unknown")
    );
    Ok(())
}

/// Removes the stored GitHub token.
pub(crate) fn logout() -> Result<()> {
    settings::auth_logout().map_err(|error| anyhow!(error.to_string()))?;
    println!("signed out of GitHub");
    Ok(())
}
