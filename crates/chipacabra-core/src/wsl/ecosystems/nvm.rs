//! Node versions managed by nvm inside WSL2 distributions.

use crate::ecosystems::{EcosystemCheck, InstalledPackage, OutdatedPackage};
use crate::model::AppUpdate;
use crate::providers::ProviderError;
use crate::version::AppVersion;

use super::super::exec::UPDATE_TIMEOUT;
use super::{entry_id, failed, run_bash_script, run_script};

/// Timeout for listing nvm version directories.
const QUERY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// Lists nvm-managed Node version directory names inside `distro`.
pub(crate) fn versions(distro: &str) -> Result<Vec<String>, ProviderError> {
    let body = "if [ -d \"$NVM_DIR/versions/node\" ]; then\n\
                for d in \"$NVM_DIR\"/versions/node/v*; do\n\
                [ -d \"$d\" ] || continue\n\
                basename \"$d\"\n\
                done\n\
                fi\n";
    let Some(output) = run_script(distro, body, QUERY_TIMEOUT)? else {
        return Ok(Vec::new());
    };
    if !output.status.success() {
        return Err(failed("nvm versions", &output));
    }
    let mut versions: Vec<String> = crate::text::decode_console(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| crate::ecosystems::nvm::valid_version(line))
        .map(str::to_owned)
        .collect();
    versions.sort_by(|left, right| AppVersion::parse(left).cmp(&AppVersion::parse(right)));
    versions.dedup();
    Ok(versions)
}

/// Checks nvm-managed Node versions against the latest LTS release.
pub(crate) fn check(distro: &str) -> EcosystemCheck {
    let versions = match versions(distro) {
        Ok(versions) => versions,
        Err(error) => {
            return EcosystemCheck {
                updates: Vec::new(),
                errors: vec![error],
            };
        }
    };
    if versions.is_empty() {
        return EcosystemCheck::default();
    }
    let latest = match crate::ecosystems::nvm::fetch_latest_lts() {
        Ok(version) => version,
        Err(error) => {
            return EcosystemCheck {
                updates: Vec::new(),
                errors: vec![error],
            };
        }
    };
    let offered = AppVersion::parse(&latest);
    let mut found = EcosystemCheck::default();
    for version in versions {
        if AppVersion::parse(&version) >= offered {
            continue;
        }
        found.updates.push(OutdatedPackage {
            name: "Node.js".to_owned(),
            entry_id: entry_id("nvm", Some(&version), "node"),
            package: "node".to_owned(),
            installed: Some(version.clone()),
            available: latest.clone(),
            target: Some(version),
            location: None,
            executable: None,
        });
    }
    found
}

/// Installed nvm-managed Node versions inside `distro`.
pub(crate) fn installed(distro: &str) -> Vec<InstalledPackage> {
    versions(distro)
        .unwrap_or_default()
        .into_iter()
        .map(|version| InstalledPackage {
            entry_id: entry_id("nvm", Some(&version), "node"),
            name: "Node.js".to_owned(),
            package: "node".to_owned(),
            version: Some(version.clone()),
            target: Some(version),
            location: None,
            executable: None,
        })
        .collect()
}

/// Installs the newer Node version while keeping global packages.
pub(crate) fn update_with_progress(
    distro: &str,
    update: &AppUpdate,
    progress: crate::progress::ProgressSink<'_>,
) -> Result<(), ProviderError> {
    let old = update.app.meta.ecosystem_target.as_deref().ok_or_else(|| {
        ProviderError::Unavailable(format!("wsl {distro}/nvm: missing installed version"))
    })?;
    if !crate::ecosystems::nvm::valid_version(old)
        || !crate::ecosystems::nvm::valid_version(&update.available)
    {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/nvm: invalid version {old:?} -> {:?}",
            update.available
        )));
    }
    if old == update.available {
        return Ok(());
    }
    let script = crate::ecosystems::nvm::update_script(old, &update.available);
    let command = format!(
        "bash -c {}",
        crate::ecosystems::command::shell_quote(&script)
    );
    let body = super::super::progress::monitored_script(r#""$HOME/.nvm/.cache""#, &command);
    let mut observer = super::super::progress::UpdateObserver::new(progress);
    let Some(output) =
        super::run_bash_script_observed(distro, &body, UPDATE_TIMEOUT, &mut observer)?
    else {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/nvm: bash is not available"
        )));
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("nvm install", &output))
    }
}

/// Uninstalls one nvm-managed Node version.
pub(crate) fn uninstall(distro: &str, update: &AppUpdate) -> Result<(), ProviderError> {
    let version = update.app.meta.ecosystem_target.as_deref().ok_or_else(|| {
        ProviderError::Unavailable(format!("wsl {distro}/nvm: missing installed version"))
    })?;
    if !crate::ecosystems::nvm::valid_version(version) {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/nvm: invalid version {version:?}"
        )));
    }
    let body = uninstall_script(version);
    let Some(output) = run_bash_script(distro, &body, UPDATE_TIMEOUT)? else {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/nvm: nvm is not available"
        )));
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("nvm uninstall", &output))
    }
}

/// Builds the bash script that uninstalls a version even when it is active.
fn uninstall_script(version: &str) -> String {
    format!(
        "[ -s \"$NVM_DIR/nvm.sh\" ] || exit 127\n\
         . \"$NVM_DIR/nvm.sh\"\n\
         target='{version}'\n\
         replacement=$(for d in \"$NVM_DIR\"/versions/node/v*; do\n\
           [ -d \"$d\" ] || continue\n\
           printf '%s\\n' \"${{d##*/}}\"\n\
         done | grep -vx \"$target\" | sort -t. -k1.2,1n -k2,2n -k3,3n | tail -n 1)\n\
         if [ \"$(nvm version default 2>/dev/null)\" = \"$target\" ]; then\n\
           if [ -n \"$replacement\" ]; then\n\
             nvm alias default \"$replacement\" >/dev/null || exit $?\n\
           else\n\
             nvm unalias default >/dev/null 2>&1 || true\n\
           fi\n\
         fi\n\
         if [ \"$(nvm current 2>/dev/null)\" = \"$target\" ]; then\n\
           if [ -n \"$replacement\" ]; then\n\
             nvm use \"$replacement\" >/dev/null || exit $?\n\
           else\n\
             nvm deactivate >/dev/null 2>&1 || true\n\
           fi\n\
         fi\n\
         nvm uninstall \"$target\"\n"
    )
}

/// Command preview for one nvm uninstall.
pub(crate) fn preview(update: &AppUpdate) -> Option<String> {
    update
        .app
        .meta
        .ecosystem_target
        .as_deref()
        .map(|version| format!("nvm uninstall {version}"))
}

#[cfg(test)]
mod tests {
    use super::uninstall_script;

    #[test]
    fn switches_away_from_the_active_version_before_uninstalling() {
        let script = uninstall_script("v22.18.0");
        assert!(script.contains("target='v22.18.0'"));
        assert!(script.contains("nvm alias default \"$replacement\""));
        assert!(script.contains("nvm use \"$replacement\""));
        assert!(script.contains("nvm deactivate"));
        assert!(script.contains("nvm uninstall \"$target\""));
    }
}
