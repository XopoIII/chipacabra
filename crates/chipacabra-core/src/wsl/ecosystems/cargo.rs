//! Cargo-installed tools inside WSL2 distributions.

use crate::ecosystems::cargo as host_cargo;
use crate::ecosystems::command::shell_quote;
use crate::ecosystems::{EcosystemCheck, InstalledPackage};
use crate::model::AppUpdate;
use crate::providers::ProviderError;

use super::super::exec::{CHECK_TIMEOUT, UPDATE_TIMEOUT};
use super::{failed, run_script, run_script_observed};

/// Reads Cargo metadata files from the distribution and parses them.
fn read_installs(distro: &str) -> Result<Vec<host_cargo::CrateInstall>, ProviderError> {
    let body = "home=\"${CARGO_HOME:-$HOME/.cargo}\"\n\
                if [ -f \"$home/.crates2.json\" ]; then\n\
                cat \"$home/.crates2.json\"\n\
                elif [ -f \"$home/.crates.toml\" ]; then\n\
                cat \"$home/.crates.toml\"\n\
                else\n\
                exit 127\n\
                fi\n";
    let Some(output) = run_script(distro, body, CHECK_TIMEOUT)? else {
        return Ok(Vec::new());
    };
    if !output.status.success() {
        return Err(failed("cargo metadata", &output));
    }
    let text = crate::text::decode_console(&output.stdout);
    Ok(host_cargo::parse_crates_metadata(&text))
}

/// Checks Cargo-installed crates against crates.io.
pub(crate) fn check(distro: &str) -> EcosystemCheck {
    match read_installs(distro) {
        Ok(installs) => host_cargo::check_installs(installs),
        Err(error) => EcosystemCheck {
            updates: Vec::new(),
            errors: vec![error],
        },
    }
}

/// Installed Cargo tools inside `distro`.
pub(crate) fn installed(distro: &str) -> Vec<InstalledPackage> {
    match read_installs(distro) {
        Ok(installs) => host_cargo::installed_from(installs),
        Err(_) => Vec::new(),
    }
}

/// Reinstalls one crate at the latest version, reporting progress.
pub(crate) fn update_with_progress(
    distro: &str,
    update: &AppUpdate,
    progress: crate::progress::ProgressSink<'_>,
) -> Result<(), ProviderError> {
    let name = update.package.as_str();
    if !host_cargo::valid_crate_name(name) {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/cargo: invalid crate name {name:?}"
        )));
    }
    let mut args: Vec<String> = vec!["install".to_owned(), "--force".to_owned()];
    if let Some(target) = update.app.meta.ecosystem_target.as_deref() {
        if let Some(url) = target.strip_prefix("git+") {
            let url = url.split('#').next().unwrap_or(url);
            args.push("--git".to_owned());
            args.push(url.to_owned());
        } else {
            return Err(ProviderError::Unavailable(format!(
                "wsl {distro}/cargo: source {target:?} cannot be updated automatically"
            )));
        }
    }
    args.push(name.to_owned());
    let quoted: Vec<String> = args.iter().map(|arg| shell_quote(arg)).collect();
    let command = format!("\"$p\" {}", quoted.join(" "));
    let monitor =
        r#""${CARGO_HOME:-$HOME/.cargo}/registry/cache" "${CARGO_HOME:-$HOME/.cargo}/git/db""#;
    let body = format!(
        "p=$(pick_bin cargo) || exit 127\n{}",
        super::super::progress::monitored_script(monitor, &command)
    );
    let mut observer = super::super::progress::UpdateObserver::new(progress);
    let Some(output) = run_script_observed(distro, &body, UPDATE_TIMEOUT, &mut observer)? else {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/cargo: cargo is not available"
        )));
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("cargo install", &output))
    }
}

/// Removes one installed crate.
pub(crate) fn uninstall(distro: &str, update: &AppUpdate) -> Result<(), ProviderError> {
    let name = update.package.as_str();
    if !host_cargo::valid_crate_name(name) {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/cargo: invalid crate name {name:?}"
        )));
    }
    let body = format!(
        "p=$(pick_bin cargo) || exit 127\nexec \"$p\" uninstall {}\n",
        shell_quote(name)
    );
    let Some(output) = run_script(distro, &body, UPDATE_TIMEOUT)? else {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/cargo: cargo is not available"
        )));
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("cargo uninstall", &output))
    }
}

/// Command preview for one crate uninstall.
pub(crate) fn preview(update: &AppUpdate) -> Option<String> {
    Some(format!("cargo uninstall {}", update.package))
}
