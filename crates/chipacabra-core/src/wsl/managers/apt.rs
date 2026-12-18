//! Debian/Ubuntu `apt` package updates.

use std::collections::BTreeSet;

use crate::providers::ProviderError;

use super::super::exec::{CHECK_TIMEOUT, UPDATE_TIMEOUT, run_wsl};
use super::PackageUpdate;
use super::command_label;

/// Lists packages `apt-get` would upgrade.
pub(super) fn check(distro: &str) -> Result<Vec<PackageUpdate>, ProviderError> {
    let output = run_wsl(
        distro,
        &[],
        "apt-get",
        &["--just-print", "--quiet", "upgrade"],
        CHECK_TIMEOUT,
    )?;
    if !output.status.success() {
        return Err(command_label("apt-get upgrade --simulate", &output));
    }
    Ok(parse_upgradable(&String::from_utf8_lossy(&output.stdout)))
}

/// Upgrades one installed package without prompts or conffile questions.
pub(super) fn update(distro: &str, package: &str) -> Result<(), ProviderError> {
    let env = [
        ("DEBIAN_FRONTEND", "noninteractive"),
        ("NEEDRESTART_MODE", "a"),
        ("APT_LISTCHANGES_FRONTEND", "none"),
    ];
    let output = run_wsl(
        distro,
        &env,
        "apt-get",
        &[
            "-y",
            "-o",
            "Dpkg::Options::=--force-confdef",
            "-o",
            "Dpkg::Options::=--force-confold",
            "install",
            "--only-upgrade",
            package,
        ],
        UPDATE_TIMEOUT,
    )?;
    if output.status.success() {
        Ok(())
    } else {
        Err(command_label("apt-get install --only-upgrade", &output))
    }
}

/// Parses `Inst <name> [<old>] (<new> ...)` lines from a simulated upgrade.
fn parse_upgradable(text: &str) -> Vec<PackageUpdate> {
    let mut seen = BTreeSet::new();
    let mut updates: Vec<PackageUpdate> = text
        .lines()
        .filter_map(parse_inst_line)
        .filter(|update| seen.insert(update.package.clone()))
        .collect();
    updates.sort_by(|left, right| left.package.cmp(&right.package));
    updates
}

/// Parses one `Inst` line.
fn parse_inst_line(line: &str) -> Option<PackageUpdate> {
    let rest = line.trim_start().strip_prefix("Inst ")?;
    let mut name_and_tail = rest.splitn(2, char::is_whitespace);
    let package = name_and_tail.next()?.trim();
    if !super::valid_package_name(package) {
        return None;
    }
    let mut tail = name_and_tail.next()?.trim();
    let installed = if let Some(after_open) = tail.strip_prefix('[') {
        let (old, rest) = after_open.split_once(']')?;
        tail = rest.trim();
        Some(old.trim().to_owned()).filter(|value| !value.is_empty())
    } else {
        None
    };
    let inside = tail.strip_prefix('(')?;
    let (new, _) = inside.split_once(')').unwrap_or((inside, ""));
    let available = new.split_whitespace().next()?.trim();
    if available.is_empty() {
        return None;
    }
    Some(PackageUpdate {
        package: package.to_owned(),
        installed,
        available: available.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::{PackageUpdate, parse_upgradable};

    const SAMPLE: &str = "\
Reading package lists...
Building dependency tree...
The following packages will be upgraded:
  curl libc6
2 upgraded, 0 newly installed, 0 to remove and 3 not upgraded.
Inst curl [8.5.0-2ubuntu10.5] (8.5.0-2ubuntu10.6 Ubuntu:24.04/noble-updates [amd64])
Inst libc6 [2.39-0ubuntu8.4] (2.39-0ubuntu8.5 Ubuntu:24.04/noble-updates [amd64])
Inst libc6:i386 [2.39-0ubuntu8.4] (2.39-0ubuntu8.5 Ubuntu:24.04/noble-updates [i386])
Inst broken line without parens
Conf curl (8.5.0-2ubuntu10.6 Ubuntu:24.04/noble-updates [amd64])
";

    #[test]
    fn parses_inst_lines_and_skips_noise() {
        assert_eq!(
            parse_upgradable(SAMPLE),
            vec![
                PackageUpdate {
                    package: "curl".to_owned(),
                    installed: Some("8.5.0-2ubuntu10.5".to_owned()),
                    available: "8.5.0-2ubuntu10.6".to_owned(),
                },
                PackageUpdate {
                    package: "libc6".to_owned(),
                    installed: Some("2.39-0ubuntu8.4".to_owned()),
                    available: "2.39-0ubuntu8.5".to_owned(),
                },
                PackageUpdate {
                    package: "libc6:i386".to_owned(),
                    installed: Some("2.39-0ubuntu8.4".to_owned()),
                    available: "2.39-0ubuntu8.5".to_owned(),
                },
            ]
        );
    }

    #[test]
    fn handles_missing_installed_version() {
        assert_eq!(
            parse_upgradable("Inst foo (1.2 repo [amd64])"),
            vec![PackageUpdate {
                package: "foo".to_owned(),
                installed: None,
                available: "1.2".to_owned(),
            }]
        );
    }
}
