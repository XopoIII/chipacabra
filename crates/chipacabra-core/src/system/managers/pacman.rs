//! Arch Linux `pacman` package updates.

use crate::providers::ProviderError;

use super::super::Target;
use super::super::exec;
use super::super::exec::{CHECK_TIMEOUT, UPDATE_TIMEOUT};
use super::PackageUpdate;
use super::command_label;
use super::{InstalledSystemPackage, PackageResidual, ResidualKind};

/// Lists outdated packages reported by `pacman -Qu`.
pub(super) fn check(target: &Target) -> Result<Vec<PackageUpdate>, ProviderError> {
    let output = exec::run(target, false, &[], "pacman", &["-Qu"], CHECK_TIMEOUT)?;
    let updates = parse_query(&crate::text::decode_console(&output.stdout));
    if output.status.success() || !updates.is_empty() {
        return Ok(updates);
    }
    let stderr = crate::text::decode_console(&output.stderr);
    if stderr.trim().is_empty() {
        // `pacman -Qu` exits non-zero with no rows when everything is current.
        Ok(Vec::new())
    } else {
        Err(command_label("pacman -Qu", &output))
    }
}

/// Upgrades the whole system; partial Arch upgrades are unsupported.
pub(super) fn update_with_progress(
    target: &Target,
    _package: &str,
    progress: crate::progress::ProgressSink<'_>,
) -> Result<(), ProviderError> {
    let script = super::super::progress::monitored_script(
        "\"/var/cache/pacman/pkg\"",
        "pacman -Syu --noconfirm",
    );
    let mut observer = super::super::progress::UpdateObserver::new(progress);
    let output = exec::run_observed_script(target, "sh", &script, UPDATE_TIMEOUT, &mut observer)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(command_label("pacman -Syu", &output))
    }
}

/// Removes one package without interactive prompts.
pub(super) fn uninstall(target: &Target, package: &str) -> Result<(), ProviderError> {
    let output = exec::run(
        target,
        true,
        &[],
        "pacman",
        &["-R", "--noconfirm", package],
        UPDATE_TIMEOUT,
    )?;
    if output.status.success() {
        Ok(())
    } else {
        Err(command_label("pacman -R", &output))
    }
}

/// Lists installed packages via `pacman -Q`.
pub(super) fn installed(target: &Target) -> Result<Vec<InstalledSystemPackage>, ProviderError> {
    let output = exec::run(target, false, &[], "pacman", &["-Q"], CHECK_TIMEOUT)?;
    if !output.status.success() {
        return Err(command_label("pacman -Q", &output));
    }
    let mut packages: Vec<InstalledSystemPackage> = crate::text::decode_console(&output.stdout)
        .lines()
        .filter_map(|line| {
            let (package, version) = line.trim().split_once(char::is_whitespace)?;
            (super::valid_package_name(package) && !version.trim().is_empty()).then(|| {
                InstalledSystemPackage {
                    package: package.to_owned(),
                    version: version.trim().to_owned(),
                }
            })
        })
        .collect();
    packages.sort_by(|left, right| left.package.cmp(&right.package));
    packages.dedup_by(|later, earlier| later.package == earlier.package);
    Ok(packages)
}

/// Removes one orphaned package together with its unneeded dependencies.
pub(super) fn clean_residual(target: &Target, package: &str) -> Result<(), ProviderError> {
    let output = exec::run(
        target,
        true,
        &[],
        "pacman",
        &["-Rns", "--noconfirm", package],
        UPDATE_TIMEOUT,
    )?;
    if output.status.success() {
        Ok(())
    } else {
        Err(command_label("pacman -Rns", &output))
    }
}

/// Lists installed packages that no other package requires.
pub(super) fn residuals(target: &Target) -> Result<Vec<PackageResidual>, ProviderError> {
    let output = exec::run(target, false, &[], "pacman", &["-Qtdq"], CHECK_TIMEOUT)?;
    if output.status.success() {
        return Ok(parse_orphans(&crate::text::decode_console(&output.stdout)));
    }
    if crate::text::decode_console(&output.stderr)
        .trim()
        .is_empty()
    {
        return Ok(Vec::new());
    }
    Err(command_label("pacman -Qtdq", &output))
}

/// Parses one package name per line.
fn parse_orphans(text: &str) -> Vec<PackageResidual> {
    let mut names: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|line| super::valid_package_name(line))
        .map(str::to_owned)
        .collect();
    names.sort();
    names.dedup();
    names
        .into_iter()
        .map(|package| PackageResidual {
            package,
            kind: ResidualKind::Orphaned,
        })
        .collect()
}

/// Parses `name oldversion -> newversion` rows.
fn parse_query(text: &str) -> Vec<PackageUpdate> {
    let mut updates: Vec<PackageUpdate> = text
        .lines()
        .filter_map(|line| {
            let (package, versions) = line.trim().split_once(char::is_whitespace)?;
            if !super::valid_package_name(package) {
                return None;
            }
            let (old, new) = versions.trim().split_once(" -> ")?;
            Some(PackageUpdate {
                package: package.to_owned(),
                installed: Some(old.trim().to_owned()),
                available: new.trim().to_owned(),
            })
        })
        .collect();
    updates.sort_by(|left, right| left.package.cmp(&right.package));
    updates
}

#[cfg(test)]
mod tests {
    use super::{PackageResidual, PackageUpdate, ResidualKind, parse_orphans, parse_query};

    #[test]
    fn parses_pacman_query_rows() {
        assert_eq!(
            parse_query("zlib 1:1.3.1-1 -> 1:1.3.1-2\nbash 5.2.026-2 -> 5.2.037-1\nnoise\n"),
            vec![
                PackageUpdate {
                    package: "bash".to_owned(),
                    installed: Some("5.2.026-2".to_owned()),
                    available: "5.2.037-1".to_owned(),
                },
                PackageUpdate {
                    package: "zlib".to_owned(),
                    installed: Some("1:1.3.1-1".to_owned()),
                    available: "1:1.3.1-2".to_owned(),
                },
            ]
        );
    }

    #[test]
    fn parses_orphan_packages() {
        assert_eq!(
            parse_orphans("zlib\nbash\n\nauto\n-bad\n"),
            vec![
                PackageResidual {
                    package: "auto".to_owned(),
                    kind: ResidualKind::Orphaned,
                },
                PackageResidual {
                    package: "bash".to_owned(),
                    kind: ResidualKind::Orphaned,
                },
                PackageResidual {
                    package: "zlib".to_owned(),
                    kind: ResidualKind::Orphaned,
                },
            ]
        );
    }
}
