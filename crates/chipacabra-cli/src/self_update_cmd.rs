//! CLI command for checking and installing updates of `cpc` itself.

use anyhow::{Context as _, Result};
use chipacabra_core::self_update::{
    PUBLIC_KEY, RELEASE_BASE_URL, download_update, extract_binary, fetch_update, install_binary,
};

use crate::actions_cmds::ensure_confirmed;

/// Base URL override used by local release tests.
const BASE_URL_ENV: &str = "CHIPACABRA_UPDATE_BASE_URL";

/// Runs `cpc self-update`; `--check` only reports availability.
pub(crate) fn run(check_only: bool, yes: bool, json: bool) -> Result<()> {
    let current = env!("CARGO_PKG_VERSION");
    let base = std::env::var(BASE_URL_ENV).unwrap_or_else(|_| RELEASE_BASE_URL.to_owned());
    let Some(update) = fetch_update(current, PUBLIC_KEY, &base)? else {
        if json {
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "currentVersion": current,
                    "updateAvailable": false,
                }))?
            );
        } else {
            println!("cpc {current} is up to date");
        }
        return Ok(());
    };
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "currentVersion": current,
                "updateAvailable": true,
                "availableVersion": update.version(),
                "asset": update.asset.name,
                "assetSize": update.asset.size,
                "sha256": update.asset.sha256,
                "target": update.target,
            }))?
        );
    } else {
        println!(
            "update available: cpc {current} -> {} ({})",
            update.version(),
            update.asset.name
        );
    }
    if check_only {
        // Script-friendly: 10 means an update is available, matching `cpc check`.
        std::process::exit(10);
    }
    let prompt = format!("download and install cpc {}?", update.version());
    ensure_confirmed(yes, &prompt)?;
    if !json {
        eprintln!("downloading {}...", update.asset.name);
    }
    let bytes = download_update(&update).context("cannot download update")?;
    let binary = extract_binary(&update.asset.name, &bytes).context("cannot extract update")?;
    install_binary(&binary).context("cannot install update")?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "installed": true,
                "previousVersion": current,
                "version": update.version(),
            }))?
        );
    } else {
        println!("installed cpc {}", update.version());
    }
    Ok(())
}
