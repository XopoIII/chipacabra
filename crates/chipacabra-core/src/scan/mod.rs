//! Discovery of installed applications.

pub mod dedupe;
#[cfg(target_os = "macos")]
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
    #[cfg(not(any(windows, target_os = "macos")))]
    let apps = Vec::new();

    dedupe::dedupe(apps)
}
