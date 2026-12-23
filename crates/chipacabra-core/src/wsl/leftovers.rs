//! Leftover packages inside WSL2 distributions.
//!
//! Package managers leave two kinds of remnants behind: removed packages whose
//! configuration files are still registered (apt `rc` packages), and
//! dependencies that no installed package needs anymore. Both are listed for
//! cleanup and removed through the distribution's own manager.

use crate::leftovers::{Leftover, LeftoverKind, LeftoverOutcome, LeftoverRisk};
use crate::providers::ProviderError;

use super::distros::wsl2_distros;
use crate::system::{self, PackageManager, ResidualKind, Target};

/// Scans every WSL2 distribution for leftover packages.
pub(crate) fn scan() -> (Vec<Leftover>, Vec<ProviderError>) {
    let mut leftovers = Vec::new();
    let mut errors = Vec::new();
    for distro in wsl2_distros() {
        let target = Target::wsl(&distro);
        let detected = match system::detect(&target) {
            Ok(managers) => managers,
            Err(error) => {
                errors.push(ProviderError::Unavailable(format!("wsl {distro}: {error}")));
                continue;
            }
        };
        for manager in detected {
            match manager.residuals(&target) {
                Ok(items) => leftovers.extend(
                    items
                        .into_iter()
                        .map(|item| build_leftover(&distro, manager, &item.package, item.kind)),
                ),
                Err(error) => errors.push(system::context_error(&target, manager, error)),
            }
        }
    }
    (leftovers, errors)
}

/// Builds one leftover row for a package inside `distro`.
fn build_leftover(
    distro: &str,
    manager: PackageManager,
    package: &str,
    kind: ResidualKind,
) -> Leftover {
    let leftover_kind = match kind {
        ResidualKind::ConfigFiles => LeftoverKind::WslResidualConfig,
        ResidualKind::Orphaned => LeftoverKind::WslOrphanedPackage,
    };
    let detail = format!("WSL {distro} ({}) · {}", manager.as_str(), kind.detail());
    let reason = format!(
        "WSL {distro}: {} reports {package} as {}",
        manager.as_str(),
        kind.detail()
    );
    let (detail_key, reason_key) = match kind {
        ResidualKind::ConfigFiles => ("leftover.detail.wslConfig", "leftover.reason.wslConfig"),
        ResidualKind::Orphaned => ("leftover.detail.wslOrphan", "leftover.reason.wslOrphan"),
    };
    Leftover {
        id: format!(
            "wsl:{distro}:{}:{}:{package}",
            manager.as_str(),
            kind.as_str()
        ),
        kind: leftover_kind,
        name: package.to_owned(),
        detail: detail.clone(),
        path: None,
        reason: reason.clone(),
        size_bytes: 0,
        risk: LeftoverRisk::Safe,
        detail_message: Some(
            crate::i18n::TextMessage::new(detail_key, detail)
                .with_param("distro", distro)
                .with_param("manager", manager.as_str()),
        ),
        reason_message: Some(
            crate::i18n::TextMessage::new(reason_key, reason)
                .with_param("distro", distro)
                .with_param("manager", manager.as_str())
                .with_param("package", package),
        ),
    }
}

/// Cleans one WSL leftover by id.
pub(crate) fn clean(id: &str) -> Result<LeftoverOutcome, String> {
    let (distro, manager, kind, package) = parse_id(id)?;
    manager
        .clean_residual(&Target::wsl(&distro), &package, kind)
        .map_err(|error| error.to_string())?;
    Ok(LeftoverOutcome {
        name: package.clone(),
        removed_paths: Vec::new(),
        removed_registry_keys: Vec::new(),
        removed_packages: vec![format!("wsl:{distro}:{package}")],
        notes: Vec::new(),
        warnings: Vec::new(),
    })
}

/// Parsed leftover identity: distro, manager, kind and package name.
type ParsedLeftover = (String, PackageManager, ResidualKind, String);

/// Parses `wsl:<distro>:<manager>:<kind>:<package>`.
fn parse_id(id: &str) -> Result<ParsedLeftover, String> {
    let rest = id
        .strip_prefix("wsl:")
        .ok_or_else(|| "unknown leftover".to_owned())?;
    let mut parts = rest.splitn(4, ':');
    let distro = parts.next().filter(|part| !part.is_empty());
    let manager = parts.next().and_then(PackageManager::parse);
    let kind = parts.next().and_then(ResidualKind::parse);
    let package = parts.next().filter(|part| !part.is_empty());
    match (distro, manager, kind, package) {
        (Some(distro), Some(manager), Some(kind), Some(package))
            if system::valid_package_name(package) =>
        {
            Ok((distro.to_owned(), manager, kind, package.to_owned()))
        }
        _ => Err("unknown leftover".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::{build_leftover, parse_id};
    use crate::leftovers::LeftoverKind;
    use crate::system::{PackageManager, ResidualKind};

    #[test]
    fn builds_wsl_leftover_rows() {
        let item = build_leftover(
            "Ubuntu",
            PackageManager::Apt,
            "old-app",
            ResidualKind::ConfigFiles,
        );
        assert_eq!(item.id, "wsl:Ubuntu:apt:config:old-app");
        assert_eq!(item.kind, LeftoverKind::WslResidualConfig);
        assert_eq!(item.name, "old-app");
        assert!(item.detail.contains("Ubuntu"));
        assert!(item.detail.contains("apt"));
    }

    #[test]
    fn parses_leftover_ids_including_colons_in_package_names() {
        let (distro, manager, kind, package) =
            parse_id("wsl:Ubuntu:apt:config:libc6:i386").expect("valid id");
        assert_eq!(distro, "Ubuntu");
        assert_eq!(manager, PackageManager::Apt);
        assert_eq!(kind, ResidualKind::ConfigFiles);
        assert_eq!(package, "libc6:i386");
        assert!(parse_id("wsl:Ubuntu:apt:config:-bad").is_err());
        assert!(parse_id("wsl:Ubuntu:unknown:config:curl").is_err());
    }
}
