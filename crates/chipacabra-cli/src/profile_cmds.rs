//! Profile sync and GitHub rule learning commands.

use std::path::Path;

use anyhow::{Result, bail};
use chipacabra_core::config::Profile;
use chipacabra_core::ops;

/// Merges the local profile with a shared copy and writes both back.
pub(crate) fn sync_profile(profile_path: &Path, remote: Option<std::path::PathBuf>) -> Result<()> {
    let remote = remote
        .or_else(|| std::env::var_os("CHIPACABRA_SYNC_PATH").map(std::path::PathBuf::from))
        .ok_or_else(|| anyhow::anyhow!("pass --remote <path> or set CHIPACABRA_SYNC_PATH"))?;
    let report = chipacabra_core::sync::sync_profiles(profile_path, &remote)?;
    println!(
        "synced {} ({} added, {} updated, {} removed, {} rules){}",
        remote.display(),
        report.added,
        report.updated,
        report.removed,
        report.rules,
        if report.remote_created {
            " [created shared profile]"
        } else {
            ""
        }
    );
    Ok(())
}

/// Remembers an application-to-repository mapping in the profile.
pub(crate) fn learn(
    profile_path: &Path,
    name: String,
    repo: Option<String>,
    asset: Option<String>,
    silent_args: Option<String>,
) -> Result<()> {
    let mut profile = Profile::load_or_default(profile_path)?;
    let apps = chipacabra_core::scan::installed_apps();
    match ops::learn_github(
        &mut profile,
        &apps,
        &name,
        repo.as_deref(),
        asset.as_deref(),
        silent_args.as_deref(),
    ) {
        Ok(result) => {
            profile.save(profile_path)?;
            if result.matched {
                println!("matched {} -> {}", name, result.repo);
            }
            println!("learned: {name} -> github {}", result.repo);
            Ok(())
        }
        Err(ops::LearnError::Ambiguous(matches)) => {
            println!("ambiguous match for \"{name}\"; pass owner/repo explicitly:");
            for matched in matches.iter().take(5) {
                println!("  {:>3}  {}", matched.score, matched.candidate.full_name);
                if let Some(description) = &matched.candidate.description {
                    println!("       {description}");
                }
            }
            bail!("cannot pick a repository for \"{name}\" automatically")
        }
        Err(ops::LearnError::NoMatch) => {
            bail!("no GitHub repository looks like \"{name}\"; pass owner/repo explicitly")
        }
        Err(ops::LearnError::Provider(error)) => Err(error.into()),
    }
}
