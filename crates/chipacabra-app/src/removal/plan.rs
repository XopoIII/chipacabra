//! Uninstall preview planning and target resolution.

use chipacabra_core::model::AppUpdate;

use crate::error::{AppError, AppResult};
use crate::keys::update_key;
#[cfg(target_os = "macos")]
use crate::types::UninstallItem;
use crate::types::{BatchUninstallPlan, UninstallPlan};

/// Builds the uninstall preview for one application.
pub fn plan_uninstall(update: &AppUpdate) -> AppResult<UninstallPlan> {
    if let Some(distro) = update.scope.wsl_distro() {
        return wsl_plan(update, distro);
    }
    if let Some(plan) = provider_plan(update) {
        return Ok(plan);
    }
    #[cfg(target_os = "macos")]
    {
        Ok(macos_plan(update))
    }
    #[cfg(target_os = "linux")]
    {
        linux_plan(update)
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "linux")))]
    {
        portable_plan(update)
    }
}

/// Builds previews for several applications in order.
pub fn plan_uninstall_batch(updates: &[AppUpdate]) -> AppResult<Vec<BatchUninstallPlan>> {
    updates
        .iter()
        .map(|update| {
            Ok(BatchUninstallPlan {
                key: update_key(update),
                plan: plan_uninstall(update)?,
            })
        })
        .collect()
}

/// Finds an uninstall target in a check result by key, package id, entry id or
/// case-insensitive application name.
pub fn find_uninstall_target(
    results: &crate::types::CheckResults,
    query: &str,
) -> AppResult<AppUpdate> {
    if let Some(update) = results.find_target(query) {
        return Ok(update);
    }
    let needle = query.to_lowercase();
    let mut matches: Vec<AppUpdate> = Vec::new();
    for update in results
        .updates
        .iter()
        .chain(&results.skipped)
        .chain(&results.wsl_packages)
        .chain(&results.system_packages)
    {
        if update.package.eq_ignore_ascii_case(query)
            || update.app.entry_id.as_str().eq_ignore_ascii_case(query)
            || update.app.name.to_lowercase() == needle
        {
            matches.push(update.clone());
        }
    }
    if matches.is_empty() {
        for item in &results.up_to_date {
            if item.app.entry_id.as_str().eq_ignore_ascii_case(query)
                || item.app.name.to_lowercase() == needle
                || item
                    .source
                    .as_deref()
                    .is_some_and(|source| source.eq_ignore_ascii_case(query))
            {
                matches.push(crate::keys::up_to_date_as_update(item));
            }
        }
    }
    match matches.len() {
        0 => {
            if let Some(update) = results
                .updates
                .iter()
                .chain(&results.skipped)
                .chain(&results.wsl_packages)
                .chain(&results.system_packages)
                .find(|update| update.app.name.to_lowercase().contains(&needle))
            {
                return Ok(update.clone());
            }
            Err(AppError::message(
                "uninstall.notFound",
                format!("no installed application matches {query:?}"),
            ))
        }
        1 => Ok(matches.remove(0)),
        _ => {
            let names = matches
                .iter()
                .map(update_key)
                .collect::<Vec<_>>()
                .join(", ");
            Err(AppError::message(
                "uninstall.ambiguous",
                format!(
                    "{query:?} matches several applications: {names}; pass a key or package id"
                ),
            ))
        }
    }
}

/// Provider-specific uninstall command and plan description.
pub(super) fn provider_command(update: &AppUpdate) -> Option<(String, String, String)> {
    if let Some(command) = chipacabra_core::ops::uninstall_preview(update) {
        let note = "The package is removed with its language package manager.".to_owned();
        return Some((format!("{} package", update.provider), command, note));
    }
    match update.provider.as_str() {
        "scoop" => Some((
            "Scoop package".to_owned(),
            format!("scoop uninstall {}", update.package),
            "The package is removed with Scoop.".to_owned(),
        )),
        "chocolatey" => Some((
            "Chocolatey package".to_owned(),
            format!("choco uninstall {} -y --no-progress", update.package),
            "The package is removed with Chocolatey using administrator rights.".to_owned(),
        )),
        "macports" => Some((
            "MacPorts port".to_owned(),
            format!("port uninstall {}", update.package),
            "The port is removed with MacPorts using administrator rights.".to_owned(),
        )),
        _ => None,
    }
}

/// Builds a provider-managed uninstall plan.
fn provider_plan(update: &AppUpdate) -> Option<UninstallPlan> {
    let (method, command, note) = provider_command(update)?;
    let admin_required =
        cfg!(target_os = "linux") && matches!(update.provider.as_str(), "linux" | "snap");
    Some(UninstallPlan {
        name: update.app.name.clone(),
        bundle_id: None,
        bundle_path: None,
        method,
        command: Some(command),
        items: Vec::new(),
        admin_required,
        notes: vec![note],
        auto_cleanup: false,
    })
}

/// Builds the preview for an application installed on a Linux host.
#[cfg(target_os = "linux")]
fn linux_plan(update: &AppUpdate) -> AppResult<UninstallPlan> {
    let (method, command, admin_required, note) =
        match chipacabra_core::uninstall::linux::plan(&update.app) {
            Some(plan) => (
                plan.method,
                plan.command,
                plan.admin_required,
                "The application is removed using the system that installed it.".to_owned(),
            ),
            None => (
                "Manual removal".to_owned(),
                None,
                false,
                format!(
                    "No package manager owns {}; remove it manually.",
                    update.app.name
                ),
            ),
        };
    Ok(UninstallPlan {
        name: update.app.name.clone(),
        bundle_id: None,
        bundle_path: update
            .app
            .install
            .location
            .as_ref()
            .map(|path| path.display().to_string()),
        method,
        command,
        items: Vec::new(),
        admin_required,
        notes: vec![note],
        auto_cleanup: false,
    })
}

/// Builds the macOS preview from the core plan.
#[cfg(target_os = "macos")]
fn macos_plan(update: &AppUpdate) -> UninstallPlan {
    let plan = chipacabra_core::uninstall::macos::plan(&update.app);
    UninstallPlan {
        name: plan.name,
        bundle_id: plan.bundle_id,
        bundle_path: plan.bundle_path.map(|path| path.display().to_string()),
        method: plan.method,
        command: plan.command,
        items: plan
            .items
            .into_iter()
            .map(|item| UninstallItem {
                id: item.id,
                path: item.path.map(|path| path.display().to_string()),
                kind: item.kind.message_key().to_owned(),
                label: item.label,
                size: item.size,
                risky: item.risky,
                enabled: item.enabled,
                requires_admin: item.requires_admin,
                note: item.note,
            })
            .collect(),
        admin_required: plan.admin_required,
        notes: plan.notes,
        auto_cleanup: false,
    }
}

/// Builds the preview for platforms without dedicated leftover listing.
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn portable_plan(update: &AppUpdate) -> AppResult<UninstallPlan> {
    #[cfg(windows)]
    if update.provider == "drivers" {
        let plan = chipacabra_core::providers::drivers::plan_removal(update)
            .map_err(|error| AppError::message("uninstall.plan", error))?;
        let (method, bundle_path, notes) = if let Some(package) = &plan.package {
            (
                "Windows driver package".to_owned(),
                Some(package.clone()),
                vec![
                    "Removing the driver package can disable the device until Windows installs a driver again; a restart may be required.".to_owned(),
                    "Administrator authorisation will be requested when you confirm.".to_owned(),
                ],
            )
        } else {
            (
                "Hide Windows Update driver offer".to_owned(),
                None,
                vec![
                    "No installed third-party driver package matches this update, so confirming hides the offer in Windows Update and removes it from chipacabra.".to_owned(),
                    "Administrator authorisation will be requested when you confirm.".to_owned(),
                ],
            )
        };
        return Ok(UninstallPlan {
            name: update.app.name.clone(),
            bundle_id: None,
            bundle_path,
            method,
            command: Some(plan.command),
            items: Vec::new(),
            admin_required: true,
            notes,
            auto_cleanup: false,
        });
    }
    let command = chipacabra_core::uninstall::plan::plan_command(&update.app)
        .map_err(|error| AppError::message("uninstall.plan", error.to_string()))?
        .map(|plan| plan.display());
    let method = if command.is_some() {
        "Windows uninstaller"
    } else {
        "Install directory cleanup"
    };
    let note =
        "The uninstaller runs and leftover files and shortcuts are cleaned up automatically.";
    Ok(UninstallPlan {
        name: update.app.name.clone(),
        bundle_id: None,
        bundle_path: update
            .app
            .install
            .location
            .as_ref()
            .map(|path| path.display().to_string()),
        method: method.to_owned(),
        command,
        items: Vec::new(),
        admin_required: false,
        notes: vec![note.to_owned()],
        auto_cleanup: true,
    })
}

/// Builds the preview for a package inside a WSL distribution.
fn wsl_plan(update: &AppUpdate, distro: &str) -> AppResult<UninstallPlan> {
    #[cfg(windows)]
    {
        let manager = update.source.as_deref().ok_or_else(|| {
            AppError::message("uninstall.wsl", "the WSL package has no package manager")
        })?;
        let command = chipacabra_core::wsl::uninstall_plan_for(distro, update)
            .map_err(|error| AppError::message("uninstall.wsl", error))?;
        Ok(UninstallPlan {
            name: update.app.name.clone(),
            bundle_id: None,
            bundle_path: Some(format!("WSL {distro}")),
            method: format!("WSL package ({manager})"),
            command: Some(command),
            items: Vec::new(),
            admin_required: false,
            notes: vec![format!(
                "The package is removed inside the {distro} distribution."
            )],
            auto_cleanup: false,
        })
    }
    #[cfg(not(windows))]
    {
        let _ = (update, distro);
        Err(AppError::message(
            "uninstall.wsl",
            "WSL is only available on Windows",
        ))
    }
}
