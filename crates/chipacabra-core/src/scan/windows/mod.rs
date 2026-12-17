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
    apps
}
