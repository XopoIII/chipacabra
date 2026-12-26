//! CLI command for checking and installing updates of `cpc` itself.

use anyhow::{Context as _, Result};

use crate::actions_cmds::ensure_confirmed;

/// Runs `cpc self-update`; `--check` only reports availability.
pub(crate) fn run(check_only: bool, yes: bool, json: bool) -> Result<()> {
    let current = env!("CARGO_PKG_VERSION");
    let Some(update) =
        chipacabra_app::self_update::check_cli(current).map_err(anyhow::Error::msg)?
    else {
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
    chipacabra_app::self_update::install_cli(&update, &mut |_| {})
        .map_err(anyhow::Error::msg)
        .context("cannot install update")?;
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
