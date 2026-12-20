//! Windows discovery: the uninstall registry and executable metadata.

mod appx;
mod dirs;
mod exe;
mod registry;
mod version_winapi;

use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::model::InstalledApp;
use crate::scan::normalize;

/// Discovers applications installed on this Windows machine.
pub fn installed_apps() -> Vec<InstalledApp> {
    let mut apps = registry::installed_apps();
    let known_paths: Vec<PathBuf> = apps
        .iter()
        .flat_map(|app| {
            app.install
                .location
                .iter()
                .chain(app.install.executable.iter())
                .cloned()
        })
        .collect();
    let known_names: BTreeSet<String> = apps.iter().map(|app| normalize::name(&app.name)).collect();

    apps.extend(dirs::installed_apps(&known_paths, &known_names));
    apps.extend(appx::installed_apps());
    attach_scoop(&mut apps);
    attach_chocolatey(&mut apps);
    apps
}

/// Merges Scoop package provenance into scanned applications, adding entries
/// for packages no other scanner found.
fn attach_scoop(apps: &mut Vec<InstalledApp>) {
    for package in crate::providers::scoop::installed_app_packages() {
        let name = normalize::name(&package.name);
        if let Some(existing) = apps
            .iter_mut()
            .find(|app| normalize::name(&app.name) == name)
        {
            existing
                .meta
                .scoop_package
                .clone_from(&package.meta.scoop_package);
        } else {
            apps.push(package);
        }
    }
}

/// Merges Chocolatey package provenance into scanned applications.
fn attach_chocolatey(apps: &mut Vec<InstalledApp>) {
    for package in crate::providers::chocolatey::installed_app_packages() {
        let name = normalize::name(&package.name);
        if let Some(existing) = apps.iter_mut().find(|app| {
            normalize::name(&app.name) == name
                || app
                    .meta
                    .chocolatey_package
                    .as_deref()
                    .is_some_and(|id| id.eq_ignore_ascii_case(&package.name))
        }) {
            existing
                .meta
                .chocolatey_package
                .clone_from(&package.meta.chocolatey_package);
        } else {
            apps.push(package);
        }
    }
}
