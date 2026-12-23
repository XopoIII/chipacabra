//! Install/update execution for the GitHub Releases provider.

use crate::model::AppUpdate;
use crate::progress::{InstallStage, ProgressEvent, ProgressSink};
use crate::providers::ProviderError;

use super::Github;
#[cfg(not(target_os = "linux"))]
use super::assets::select_asset;
use super::assets::{select_wsl_asset, verify_sha256};
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
use crate::providers::install::{TempInstaller, run_installer};

/// Installs one GitHub-sourced update, reporting download and install phases.
pub(super) fn install_update(
    provider: &Github,
    update: &AppUpdate,
    progress: ProgressSink<'_>,
) -> Result<(), ProviderError> {
    let distro = update.scope.wsl_distro();
    let rule = provider
        .rules
        .iter()
        .find(|rule| rule.id == update.package && rule.distro.as_deref() == distro)
        .ok_or_else(|| {
            ProviderError::Unavailable(format!("no github rule for {}", update.package))
        })?;
    let release = provider.client.latest_release(&rule.id)?;
    if let Some(distro) = distro {
        let asset = select_wsl_asset(&release, rule.asset_pattern()).ok_or_else(|| {
            ProviderError::Unavailable(format!(
                "github {}: no Linux installer asset for WSL",
                rule.id
            ))
        })?;
        let bytes = provider
            .client
            .download_with_progress(asset, &mut *progress)?;
        progress(ProgressEvent::stage(InstallStage::Verifying));
        let expected = rule.sha256.as_deref().or(asset.digest.as_deref());
        if expected.is_none() {
            return Err(ProviderError::Unavailable(format!(
                "github {}: WSL installs require a sha256 rule or asset digest",
                rule.id
            )));
        }
        verify_sha256(&bytes, expected)?;
        progress(ProgressEvent::stage(InstallStage::Installing));
        #[cfg(windows)]
        {
            return crate::wsl::install_github_asset(distro, &asset.name, &bytes, rule);
        }
        #[cfg(not(windows))]
        {
            let _ = distro;
            return Err(ProviderError::Unsupported);
        }
    }
    #[cfg(target_os = "linux")]
    {
        install_linux_host(provider, rule, &release, progress)
    }
    #[cfg(not(target_os = "linux"))]
    {
        install_desktop_installer(provider, rule, update, &release, progress)
    }
}

/// Installs a verified Linux asset on the Linux host.
///
/// Like WSL installs, a checksum from the rule or the GitHub asset digest is
/// mandatory: Linux packages are not code-signed.
#[cfg(target_os = "linux")]
fn install_linux_host(
    provider: &Github,
    rule: &crate::config::AppRule,
    release: &super::client::Release,
    progress: ProgressSink<'_>,
) -> Result<(), ProviderError> {
    let asset = select_wsl_asset(release, rule.asset_pattern()).ok_or_else(|| {
        ProviderError::Unavailable(format!("github {}: no Linux installer asset", rule.id))
    })?;
    let bytes = provider
        .client
        .download_with_progress(asset, &mut *progress)?;
    progress(ProgressEvent::stage(InstallStage::Verifying));
    let expected = rule.sha256.as_deref().or(asset.digest.as_deref());
    if expected.is_none() {
        return Err(ProviderError::Unavailable(format!(
            "github {}: Linux installs require a sha256 rule or asset digest",
            rule.id
        )));
    }
    verify_sha256(&bytes, expected)?;
    progress(ProgressEvent::stage(InstallStage::Installing));
    crate::system::install_asset(&crate::system::Target::Host, &asset.name, &bytes, rule)
}

/// Installs a Windows or macOS installer asset.
#[cfg(not(target_os = "linux"))]
fn install_desktop_installer(
    provider: &Github,
    rule: &crate::config::AppRule,
    update: &AppUpdate,
    release: &super::client::Release,
    progress: ProgressSink<'_>,
) -> Result<(), ProviderError> {
    let asset = select_asset(release, rule.asset_pattern()).ok_or_else(|| {
        ProviderError::Unavailable(format!("github {}: no installer asset", rule.id))
    })?;
    let bytes = provider
        .client
        .download_with_progress(asset, &mut *progress)?;
    progress(ProgressEvent::stage(InstallStage::Verifying));
    let expected = rule.sha256.as_deref().or(asset.digest.as_deref());
    verify_sha256(&bytes, expected)?;
    let evidence = crate::trust::EvidenceSet {
        sha256: expected.is_some(),
        ..crate::trust::EvidenceSet::default()
    };
    progress(ProgressEvent::stage(InstallStage::Installing));
    #[cfg(target_os = "macos")]
    {
        let destination = update.app.meta.bundle_path.as_deref().or(update
            .app
            .install
            .location
            .as_deref());
        crate::providers::mac_install::install_archive(
            &asset.name,
            &bytes,
            destination,
            update.app.meta.bundle_id.as_deref(),
            Some((update, evidence)),
        )
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = update;
        let installer = TempInstaller::create(&asset.name, &bytes)?;
        crate::verify::verify_for_update(update, installer.path(), evidence)?;
        run_installer(installer.path(), rule.silent_args.as_deref())
    }
}
