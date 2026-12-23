//! Leftover packages reported by Linux distribution package managers.
//!
//! Debian and Arch keep removed packages whose configuration files remain and
//! list dependencies that nothing requires anymore. Both are removed through
//! the distribution's own package manager.

use crate::leftovers::{Leftover, LeftoverKind, LeftoverOutcome, LeftoverRisk};
use crate::system::{self, PackageManager, ResidualKind, Target};

/// Scans the host for leftover packages, ignoring managers that cannot answer.
pub(super) fn scan() -> Vec<Leftover> {
    let mut items = Vec::new();
    let Ok(managers) = system::detect(&Target::Host) else {
        return items;
    };
    for manager in managers {
        let Ok(residuals) = manager.residuals(&Target::Host) else {
            continue;
        };
        items.extend(
            residuals
                .into_iter()
                .map(|item| build_leftover(manager, &item.package, item.kind)),
        );
    }
    items
}

/// Builds one leftover row for a host package.
fn build_leftover(manager: PackageManager, package: &str, kind: ResidualKind) -> Leftover {
    let leftover_kind = match kind {
        ResidualKind::ConfigFiles => LeftoverKind::LinuxResidualConfig,
        ResidualKind::Orphaned => LeftoverKind::LinuxOrphanedPackage,
    };
    let detail = format!("{} ({}) - {}", manager.as_str(), kind.detail(), package);
    let reason = format!(
        "The {} package manager reports {package} as {}",
        manager.as_str(),
        kind.detail()
    );
    let (detail_key, reason_key) = match kind {
        ResidualKind::ConfigFiles => ("leftover.detail.linuxConfig", "leftover.reason.linuxConfig"),
        ResidualKind::Orphaned => ("leftover.detail.linuxOrphan", "leftover.reason.linuxOrphan"),
    };
    Leftover {
        id: format!("linux:{}:{}:{package}", manager.as_str(), kind.as_str()),
        kind: leftover_kind,
        name: package.to_owned(),
        detail: detail.clone(),
        path: None,
        reason: reason.clone(),
        size_bytes: 0,
        risk: LeftoverRisk::Safe,
        detail_message: Some(
            crate::i18n::TextMessage::new(detail_key, detail)
                .with_param("manager", manager.as_str())
                .with_param("package", package),
        ),
        reason_message: Some(
            crate::i18n::TextMessage::new(reason_key, reason)
                .with_param("manager", manager.as_str())
                .with_param("package", package),
        ),
    }
}

/// Cleans one Linux leftover by id.
pub(super) fn clean(id: &str) -> Result<LeftoverOutcome, String> {
    let (manager, kind, package) = parse_id(id)?;
    manager
        .clean_residual(&Target::Host, &package, kind)
        .map_err(|error| error.to_string())?;
    Ok(LeftoverOutcome {
        name: package.clone(),
        removed_paths: Vec::new(),
        removed_registry_keys: Vec::new(),
        removed_packages: vec![format!("linux:{}:{package}", manager.as_str())],
        notes: Vec::new(),
        warnings: Vec::new(),
    })
}

/// Parsed leftover identity: manager, kind and package name.
type ParsedLeftover = (PackageManager, ResidualKind, String);

/// Parses `linux:<manager>:<kind>:<package>`.
fn parse_id(id: &str) -> Result<ParsedLeftover, String> {
    let rest = id
        .strip_prefix("linux:")
        .ok_or_else(|| "unknown leftover".to_owned())?;
    let mut parts = rest.splitn(3, ':');
    let manager = parts.next().and_then(PackageManager::parse);
    let kind = parts.next().and_then(ResidualKind::parse);
    let package = parts.next().filter(|part| !part.is_empty());
    match (manager, kind, package) {
        (Some(manager), Some(kind), Some(package)) if system::valid_package_name(package) => {
            Ok((manager, kind, package.to_owned()))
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
    fn builds_linux_leftover_rows() {
        let item = build_leftover(PackageManager::Apt, "old-app", ResidualKind::ConfigFiles);
        assert_eq!(item.id, "linux:apt:config:old-app");
        assert_eq!(item.kind, LeftoverKind::LinuxResidualConfig);
        assert_eq!(item.name, "old-app");
        assert!(item.detail.contains("apt"));
    }

    #[test]
    fn parses_linux_leftover_ids() {
        let (manager, kind, package) = parse_id("linux:apt:config:libc6:i386").expect("valid id");
        assert_eq!(manager, PackageManager::Apt);
        assert_eq!(kind, ResidualKind::ConfigFiles);
        assert_eq!(package, "libc6:i386");
        assert!(parse_id("linux:apt:config:-bad").is_err());
        assert!(parse_id("linux:unknown:config:curl").is_err());
    }
}
