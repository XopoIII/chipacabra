//! Discovery of installed applications.

pub mod dedupe;
#[cfg(target_os = "linux")]
pub mod linux;
pub mod macos;
pub mod normalize;
#[cfg(windows)]
pub mod windows;

use crate::model::InstalledApp;

/// Discovers applications installed on this machine.
///
/// Entries are deduplicated by their stable [`InstalledApp::entry_id`] and
/// returned in a deterministic order. Platforms without a scanner yet return
/// an empty list.
pub fn installed_apps() -> Vec<InstalledApp> {
    #[cfg(windows)]
    let apps = windows::installed_apps();
    #[cfg(target_os = "macos")]
    let apps = macos::installed_apps();
    #[cfg(target_os = "linux")]
    let apps = linux::installed_apps();
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    let apps = Vec::new();

    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    let apps = with_ecosystem_apps(apps);

    dedupe::dedupe(apps)
}

/// Adds host ecosystem packages that are not already present by display name.
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
fn with_ecosystem_apps(mut apps: Vec<InstalledApp>) -> Vec<InstalledApp> {
    use std::collections::BTreeSet;

    let mut names: BTreeSet<String> = apps.iter().map(|app| normalize::name(&app.name)).collect();
    for app in crate::ecosystems::installed_host_apps() {
        if names.insert(normalize::name(&app.name)) {
            apps.push(app);
        }
    }
    apps
}
