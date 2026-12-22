//! Package-manager adapters for packages inside a WSL distribution.

mod apt;
mod dnf;
mod pacman;
mod zypper;

use crate::providers::ProviderError;

use super::exec::{CHECK_TIMEOUT, run_wsl};

/// One upgradable package reported by a package manager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PackageUpdate {
    /// Package name used to upgrade it.
    pub(crate) package: String,
    /// Installed version, when the manager reports it.
    pub(crate) installed: Option<String>,
    /// Version the manager offers.
    pub(crate) available: String,
}

/// One installed package reported by an OS package manager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InstalledSystemPackage {
    /// Package name used to remove it.
    pub(crate) package: String,
    /// Installed version.
    pub(crate) version: String,
}

/// Why a package is considered a cleanup leftover.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ResidualKind {
    /// Removed package whose configuration files were left behind.
    ConfigFiles,
    /// Installed dependency that no installed package requires anymore.
    Orphaned,
}

impl ResidualKind {
    /// Short identifier used in leftover ids and GUI keys.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::ConfigFiles => "config",
            Self::Orphaned => "orphan",
        }
    }

    /// Parses the identifier stored in a leftover id.
    pub(crate) fn parse(raw: &str) -> Option<Self> {
        match raw {
            "config" => Some(Self::ConfigFiles),
            "orphan" => Some(Self::Orphaned),
            _ => None,
        }
    }

    /// Human-readable explanation shown in the leftover list.
    pub(crate) fn detail(self) -> &'static str {
        match self {
            Self::ConfigFiles => "Configuration files left behind after the package was removed",
            Self::Orphaned => "Installed dependency that no installed package requires anymore",
        }
    }
}

/// One leftover package found inside a distribution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PackageResidual {
    /// Package name passed to the package manager for cleanup.
    pub(crate) package: String,
    /// Why it is listed as a leftover.
    pub(crate) kind: ResidualKind,
}

/// A supported Linux package manager.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum PackageManager {
    /// Debian/Ubuntu `apt`.
    Apt,
    /// Fedora/RHEL `dnf`.
    Dnf,
    /// Arch `pacman`.
    Pacman,
    /// openSUSE `zypper`.
    Zypper,
}

/// Script printed by the probe; only its two-column stdout is parsed.
const PROBE: &str = "for m in apt-get dnf pacman zypper; do command -v \"$m\" >/dev/null 2>&1 && echo \"$m\"; done; exit 0";

/// Architecture suffixes stripped from dnf package ids for display.
const DNF_ARCHES: [&str; 8] = [
    "x86_64", "aarch64", "noarch", "i686", "armv7hl", "ppc64le", "s390x", "riscv64",
];

impl PackageManager {
    /// Stable identifier stored in [`crate::model::AppUpdate::source`].
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Apt => "apt",
            Self::Dnf => "dnf",
            Self::Pacman => "pacman",
            Self::Zypper => "zypper",
        }
    }

    /// Parses the identifier stored in an update's source.
    pub(crate) fn parse(raw: &str) -> Option<Self> {
        match raw {
            "apt" => Some(Self::Apt),
            "dnf" => Some(Self::Dnf),
            "pacman" => Some(Self::Pacman),
            "zypper" => Some(Self::Zypper),
            _ => None,
        }
    }

    /// Lists upgradable packages in `distro`.
    pub(crate) fn check(self, distro: &str) -> Result<Vec<PackageUpdate>, ProviderError> {
        match self {
            Self::Apt => apt::check(distro),
            Self::Dnf => dnf::check(distro),
            Self::Pacman => pacman::check(distro),
            Self::Zypper => zypper::check(distro),
        }
    }

    /// Lists installed packages in `distro`.
    pub(crate) fn installed(
        self,
        distro: &str,
    ) -> Result<Vec<InstalledSystemPackage>, ProviderError> {
        match self {
            Self::Apt => apt::installed(distro),
            Self::Dnf => dnf::installed(distro),
            Self::Pacman => pacman::installed(distro),
            Self::Zypper => zypper::installed(distro),
        }
    }

    /// Upgrades one package in `distro` non-interactively as root.
    pub(crate) fn update_with_progress(
        self,
        distro: &str,
        package: &str,
        progress: crate::progress::ProgressSink<'_>,
    ) -> Result<(), ProviderError> {
        self.check_package(distro, package)?;
        match self {
            Self::Apt => apt::update_with_progress(distro, package, progress),
            Self::Dnf => dnf::update_with_progress(distro, package, progress),
            Self::Pacman => pacman::update_with_progress(distro, package, progress),
            Self::Zypper => zypper::update_with_progress(distro, package, progress),
        }
    }

    /// Removes one installed package non-interactively as root.
    pub(crate) fn uninstall(self, distro: &str, package: &str) -> Result<(), ProviderError> {
        self.check_package(distro, package)?;
        match self {
            Self::Apt => apt::uninstall(distro, package),
            Self::Dnf => dnf::uninstall(distro, package),
            Self::Pacman => pacman::uninstall(distro, package),
            Self::Zypper => zypper::uninstall(distro, package),
        }
    }

    /// Human-readable uninstall command shown in the confirmation preview.
    pub(crate) fn uninstall_display(self, package: &str) -> String {
        match self {
            Self::Apt => format!("apt-get -y purge {package}"),
            Self::Dnf => format!("dnf -y remove {package}"),
            Self::Pacman => format!("pacman -R --noconfirm {package}"),
            Self::Zypper => format!("zypper --non-interactive remove {package}"),
        }
    }

    /// Lists residual configuration files and orphaned packages.
    pub(crate) fn residuals(self, distro: &str) -> Result<Vec<PackageResidual>, ProviderError> {
        match self {
            Self::Apt => apt::residuals(distro),
            Self::Dnf => dnf::residuals(distro),
            Self::Pacman => pacman::residuals(distro),
            Self::Zypper => zypper::residuals(distro),
        }
    }

    /// Removes one leftover package non-interactively as root.
    pub(crate) fn clean_residual(
        self,
        distro: &str,
        package: &str,
        kind: ResidualKind,
    ) -> Result<(), ProviderError> {
        self.check_package(distro, package)?;
        match (self, kind) {
            (Self::Apt, _) => apt::clean_residual(distro, package),
            (Self::Pacman, _) => pacman::clean_residual(distro, package),
            (Self::Dnf, _) => dnf::uninstall(distro, package),
            (Self::Zypper, _) => zypper::uninstall(distro, package),
        }
    }

    /// Rejects empty, option-like or unsafe package names.
    fn check_package(self, distro: &str, package: &str) -> Result<(), ProviderError> {
        if valid_package_name(package) {
            Ok(())
        } else {
            Err(ProviderError::Unavailable(format!(
                "wsl {distro}/{}: invalid package name {package:?}",
                self.as_str()
            )))
        }
    }
}

/// Detects supported package managers installed inside `distro`.
pub(crate) fn detect(distro: &str) -> Result<Vec<PackageManager>, ProviderError> {
    let output = run_wsl(distro, &[], "sh", &["-c", PROBE], CHECK_TIMEOUT)?;
    if !output.status.success() {
        return Err(super::exec::failed("package manager probe", &output));
    }
    Ok(parse_probe(&crate::text::decode_console(&output.stdout)))
}

/// Maps probe output lines to managers in stable order.
fn parse_probe(text: &str) -> Vec<PackageManager> {
    let mut managers = Vec::new();
    for line in text.lines() {
        let manager = match line.trim() {
            "apt-get" => Some(PackageManager::Apt),
            "dnf" => Some(PackageManager::Dnf),
            "pacman" => Some(PackageManager::Pacman),
            "zypper" => Some(PackageManager::Zypper),
            _ => None,
        };
        if let Some(manager) = manager
            && !managers.contains(&manager)
        {
            managers.push(manager);
        }
    }
    managers.sort();
    managers
}

/// Whether a package name is safe to pass as a single non-option argument.
pub(crate) fn valid_package_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 256
        && !name.starts_with('-')
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric()
                || matches!(character, '+' | '-' | '_' | '.' | ':' | '@')
        })
}

/// Removes the architecture suffix from dnf package ids for display.
pub(crate) fn display_name(manager: PackageManager, package: &str) -> String {
    if manager != PackageManager::Dnf {
        return package.to_owned();
    }
    package
        .rsplit_once('.')
        .filter(|(_, arch)| DNF_ARCHES.contains(arch))
        .map_or_else(|| package.to_owned(), |(name, _)| name.to_owned())
}

/// Formats `manager` and `program` for a failed-command error.
pub(crate) fn command_label(program: &str, output: &std::process::Output) -> ProviderError {
    super::exec::failed(program, output)
}

/// Adds distribution context to a provider error.
pub(crate) fn context_error(
    distro: &str,
    manager: PackageManager,
    error: ProviderError,
) -> ProviderError {
    ProviderError::Unavailable(format!("wsl {distro}/{}: {error}", manager.as_str()))
}

#[cfg(test)]
mod tests {
    use super::{PackageManager, display_name, parse_probe, valid_package_name};

    #[test]
    fn detects_managers_in_stable_order() {
        assert_eq!(
            parse_probe("zypper\napt-get\n\nunknown\napt-get\n"),
            [PackageManager::Apt, PackageManager::Zypper]
        );
        assert_eq!(parse_probe(""), Vec::<PackageManager>::new());
    }

    #[test]
    fn rejects_option_like_and_unsafe_package_names() {
        assert!(valid_package_name("7zip"));
        assert!(valid_package_name("libstdc++6"));
        assert!(valid_package_name("python3.12"));
        assert!(valid_package_name("libc6:i386"));
        assert!(!valid_package_name(""));
        assert!(!valid_package_name("-y"));
        assert!(!valid_package_name("pkg;rm -rf /"));
        assert!(!valid_package_name("pkg name"));
    }

    #[test]
    fn strips_dnf_architecture_suffixes_for_display() {
        assert_eq!(display_name(PackageManager::Dnf, "bash.x86_64"), "bash");
        assert_eq!(display_name(PackageManager::Dnf, "odd.name"), "odd.name");
        assert_eq!(
            display_name(PackageManager::Apt, "bash:amd64"),
            "bash:amd64"
        );
    }
}
