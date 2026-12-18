//! Arch Linux `pacman` package updates.

use crate::providers::ProviderError;

use super::super::exec::{CHECK_TIMEOUT, UPDATE_TIMEOUT, run_wsl};
use super::PackageUpdate;
use super::command_label;

/// Lists outdated packages reported by `pacman -Qu`.
pub(super) fn check(distro: &str) -> Result<Vec<PackageUpdate>, ProviderError> {
    let output = run_wsl(distro, &[], "pacman", &["-Qu"], CHECK_TIMEOUT)?;
    let updates = parse_query(&String::from_utf8_lossy(&output.stdout));
    if output.status.success() || !updates.is_empty() {
        return Ok(updates);
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    if stderr.trim().is_empty() {
        // `pacman -Qu` exits non-zero with no rows when everything is current.
        Ok(Vec::new())
    } else {
        Err(command_label("pacman -Qu", &output))
    }
}

/// Upgrades the whole system; partial Arch upgrades are unsupported.
pub(super) fn update(distro: &str, _package: &str) -> Result<(), ProviderError> {
    let output = run_wsl(
        distro,
        &[],
        "pacman",
        &["-Syu", "--noconfirm"],
        UPDATE_TIMEOUT,
    )?;
    if output.status.success() {
        Ok(())
    } else {
        Err(command_label("pacman -Syu", &output))
    }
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
    use super::{PackageUpdate, parse_query};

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
}
