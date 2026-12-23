//! Linux system-package management shared by WSL2 distributions and Linux hosts.
//!
//! The package-manager adapters (`apt`, `dnf`, `pacman`, `zypper`) and the
//! Linux asset installer are written once and run through a [`Target`]:
//! inside a WSL2 distribution on Windows, or directly on a Linux host.

#![cfg_attr(
    not(any(windows, target_os = "linux")),
    expect(
        dead_code,
        reason = "system package management runs only on Windows (WSL) and Linux hosts"
    )
)]
#![cfg_attr(
    not(any(windows, target_os = "linux")),
    expect(
        unused_imports,
        reason = "system package management runs only on Windows (WSL) and Linux hosts"
    )
)]

mod exec;
pub(crate) mod linux_install;
mod managers;
pub(crate) mod progress;

pub(crate) use linux_install::install_asset;
#[cfg(any(windows, target_os = "linux"))]
pub(crate) use managers::ResidualKind;
#[cfg(target_os = "linux")]
pub(crate) use managers::failed;
pub(crate) use managers::{
    InstalledSystemPackage, PackageManager, PackageUpdate, context_error, detect, display_name,
    valid_package_name,
};

/// Where a Linux system-package command runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Target {
    /// Inside a WSL2 distribution, reached through `wsl.exe` on Windows.
    #[cfg_attr(
        target_os = "linux",
        expect(dead_code, reason = "WSL targets are only constructed on Windows")
    )]
    Wsl {
        /// Distribution name as shown by WSL.
        distro: String,
    },
    /// The Linux machine this process runs on.
    #[cfg(target_os = "linux")]
    Host,
}

impl Target {
    /// Builds a WSL target for one distribution.
    #[cfg_attr(
        target_os = "linux",
        expect(dead_code, reason = "WSL targets are only constructed on Windows")
    )]
    pub(crate) fn wsl(distro: &str) -> Self {
        Self::Wsl {
            distro: distro.to_owned(),
        }
    }

    /// Human-readable prefix used in errors and leftover details.
    pub(crate) fn label(&self) -> String {
        match self {
            Self::Wsl { distro } => format!("wsl {distro}"),
            #[cfg(target_os = "linux")]
            Self::Host => "linux".to_owned(),
        }
    }
}
