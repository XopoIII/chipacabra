//! Discovery of WSL2 distributions registered for the current user.

use crate::scan::normalize;

/// Returns the names of every registered WSL2 distribution in sorted order.
#[cfg(windows)]
pub(crate) fn wsl2_distros() -> Vec<String> {
    use windows_registry::CURRENT_USER;

    const LXSS: &str = r"Software\Microsoft\Windows\CurrentVersion\Lxss";
    let Ok(key) = CURRENT_USER.open(LXSS) else {
        return Vec::new();
    };
    let Ok(subkeys) = key.keys() else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for subkey in subkeys {
        let Ok(entry) = key.open(&subkey) else {
            continue;
        };
        if entry.get_u32("Version").ok() != Some(2) {
            continue;
        }
        let Some(name) = entry
            .get_string("DistributionName")
            .ok()
            .and_then(|value| normalize::non_empty(&value))
        else {
            continue;
        };
        names.push(name);
    }
    names.sort();
    names
}

/// Returns no distributions on platforms without WSL.
#[cfg(not(windows))]
pub(crate) fn wsl2_distros() -> Vec<String> {
    Vec::new()
}
