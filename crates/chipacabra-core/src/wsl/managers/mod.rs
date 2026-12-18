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

    /// Upgrades one package in `distro` non-interactively as root.
    pub(crate) fn update(self, distro: &str, package: &str) -> Result<(), ProviderError> {
        if !valid_package_name(package) {
            return Err(ProviderError::Unavailable(format!(
                "wsl {distro}/{}: invalid package name {package:?}",
                self.as_str()
            )));
        }
        match self {
            Self::Apt => apt::update(distro, package),
            Self::Dnf => dnf::update(distro, package),
            Self::Pacman => pacman::update(distro, package),
            Self::Zypper => zypper::update(distro, package),
        }
    }
}

/// Detects supported package managers installed inside `distro`.
pub(crate) fn detect(distro: &str) -> Result<Vec<PackageManager>, ProviderError> {
    let output = run_wsl(distro, &[], "sh", &["-c", PROBE], CHECK_TIMEOUT)?;
    if !output.status.success() {
        return Err(super::exec::failed("package manager probe", &output));
    }
    Ok(parse_probe(&String::from_utf8_lossy(&output.stdout)))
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
