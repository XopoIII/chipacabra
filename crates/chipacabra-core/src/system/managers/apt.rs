//! Debian/Ubuntu `apt` package updates.

use std::collections::BTreeSet;

use crate::providers::ProviderError;

use super::super::Target;
use super::super::exec;
use super::super::exec::{CHECK_TIMEOUT, UPDATE_TIMEOUT};
use super::{InstalledSystemPackage, PackageResidual, PackageUpdate, ResidualKind, command_label};

/// Lists packages `apt-get` would upgrade.
pub(super) fn check(target: &Target) -> Result<Vec<PackageUpdate>, ProviderError> {
    let output = exec::run(
        target,
        false,
        &[],
        "apt-get",
        &["--just-print", "--quiet", "upgrade"],
        CHECK_TIMEOUT,
    )?;
    if !output.status.success() {
        return Err(command_label("apt-get upgrade --simulate", &output));
    }
    Ok(parse_upgradable(&crate::text::decode_console(
        &output.stdout,
    )))
}

/// Upgrades one installed package without prompts or conffile questions.
pub(super) fn update_with_progress(
    target: &Target,
    package: &str,
    progress: crate::progress::ProgressSink<'_>,
) -> Result<(), ProviderError> {
    let command = format!(
        "apt-get -y -o Dpkg::Options::=--force-confdef -o Dpkg::Options::=--force-confold install --only-upgrade {}",
        crate::ecosystems::command::shell_quote(package)
    );
    let script = format!(
        "export DEBIAN_FRONTEND=noninteractive NEEDRESTART_MODE=a APT_LISTCHANGES_FRONTEND=none\n{}",
        super::super::progress::monitored_script("\"/var/cache/apt/archives\"", &command)
    );
    let mut observer = super::super::progress::UpdateObserver::new(progress);
    let output = exec::run_observed_script(target, "sh", &script, UPDATE_TIMEOUT, &mut observer)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(command_label("apt-get install --only-upgrade", &output))
    }
}

/// Removes one package and its configuration files without prompts.
pub(super) fn uninstall(target: &Target, package: &str) -> Result<(), ProviderError> {
    let env = [
        ("DEBIAN_FRONTEND", "noninteractive"),
        ("NEEDRESTART_MODE", "a"),
        ("APT_LISTCHANGES_FRONTEND", "none"),
    ];
    let output = exec::run(
        target,
        true,
        &env,
        "apt-get",
        &["-y", "purge", package],
        UPDATE_TIMEOUT,
    )?;
    if output.status.success() {
        Ok(())
    } else {
        Err(command_label("apt-get purge", &output))
    }
}

/// Lists installed packages via `dpkg-query`.
pub(super) fn installed(target: &Target) -> Result<Vec<InstalledSystemPackage>, ProviderError> {
    let output = exec::run(
        target,
        false,
        &[],
        "dpkg-query",
        &["-W", "-f=${Status}\t${Package}\t${Version}\n"],
        CHECK_TIMEOUT,
    )?;
    if !output.status.success() {
        return Err(command_label("dpkg-query", &output));
    }
    Ok(parse_installed(&crate::text::decode_console(
        &output.stdout,
    )))
}

/// Parses installed rows from `dpkg-query`.
fn parse_installed(text: &str) -> Vec<InstalledSystemPackage> {
    let mut seen = BTreeSet::new();
    let mut packages: Vec<InstalledSystemPackage> = text
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let status = fields.next()?.trim();
            let package = fields.next()?.trim();
            let version = fields.next()?.trim();
            if status != "install ok installed"
                || version.is_empty()
                || !super::valid_package_name(package)
            {
                return None;
            }
            seen.insert(package.to_owned())
                .then(|| InstalledSystemPackage {
                    package: package.to_owned(),
                    version: version.to_owned(),
                })
        })
        .collect();
    packages.sort_by(|left, right| left.package.cmp(&right.package));
    packages
}

/// Removes a residual configuration package or an orphaned package.
pub(super) fn clean_residual(target: &Target, package: &str) -> Result<(), ProviderError> {
    uninstall(target, package)
}

/// Lists residual configuration packages and packages `apt autoremove` would drop.
pub(super) fn residuals(target: &Target) -> Result<Vec<PackageResidual>, ProviderError> {
    let status = exec::run(
        target,
        false,
        &[],
        "dpkg-query",
        &["-W", "-f=${Status}\t${Package}\t${Version}\n"],
        CHECK_TIMEOUT,
    )?;
    if !status.status.success() {
        return Err(command_label("dpkg-query", &status));
    }
    let mut residuals = parse_residual_configs(&crate::text::decode_console(&status.stdout));
    let autoremove = exec::run(
        target,
        false,
        &[],
        "apt-get",
        &["--just-print", "--quiet", "autoremove"],
        CHECK_TIMEOUT,
    )?;
    if !autoremove.status.success() {
        return Err(command_label("apt-get autoremove --simulate", &autoremove));
    }
    residuals.extend(parse_autoremove(&crate::text::decode_console(
        &autoremove.stdout,
    )));
    residuals.sort_by(|left, right| {
        left.kind
            .cmp(&right.kind)
            .then_with(|| left.package.cmp(&right.package))
    });
    residuals
        .dedup_by(|later, earlier| later.package == earlier.package && later.kind == earlier.kind);
    Ok(residuals)
}

/// Parses `dpkg-query` rows in the `config-files` state.
fn parse_residual_configs(text: &str) -> Vec<PackageResidual> {
    let mut seen = BTreeSet::new();
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let status = fields.next()?.trim();
            let package = fields.next()?.trim();
            if !status.contains("config-files") || !super::valid_package_name(package) {
                return None;
            }
            seen.insert(package.to_owned()).then(|| PackageResidual {
                package: package.to_owned(),
                kind: ResidualKind::ConfigFiles,
            })
        })
        .collect()
}

/// Parses `Remv <name> [<version>]` rows from a simulated autoremove.
fn parse_autoremove(text: &str) -> Vec<PackageResidual> {
    let mut seen = BTreeSet::new();
    text.lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("Remv ")?;
            let package = rest.split_whitespace().next()?;
            if !super::valid_package_name(package) {
                return None;
            }
            seen.insert(package.to_owned()).then(|| PackageResidual {
                package: package.to_owned(),
                kind: ResidualKind::Orphaned,
            })
        })
        .collect()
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
    use super::{
        InstalledSystemPackage, PackageResidual, PackageUpdate, ResidualKind, parse_autoremove,
        parse_installed, parse_residual_configs, parse_upgradable,
    };

    #[test]
    fn parses_installed_dpkg_rows() {
        let items = parse_installed(
            "install ok installed\tcurl\t8.5.0-2ubuntu10.5\n\
             deinstall ok config-files\told\t1.0\n\
             install ok installed\tlibc6\t2.39\n\
             broken\tbad\t1\n",
        );
        assert_eq!(
            items,
            vec![
                InstalledSystemPackage {
                    package: "curl".to_owned(),
                    version: "8.5.0-2ubuntu10.5".to_owned(),
                },
                InstalledSystemPackage {
                    package: "libc6".to_owned(),
                    version: "2.39".to_owned(),
                },
            ]
        );
    }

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

    #[test]
    fn parses_residual_config_packages() {
        let text = "\
install ok installed\tcurl\t8.5.0
deinstall ok config-files\told-app\t1.2
deinstall ok config-files\tbad name\t1.0
";
        assert_eq!(
            parse_residual_configs(text),
            vec![PackageResidual {
                package: "old-app".to_owned(),
                kind: ResidualKind::ConfigFiles,
            }]
        );
    }

    #[test]
    fn parses_autoremove_simulations() {
        let text = "\
Reading package lists...
The following packages will be REMOVED:
  libslirp0 slirp4netns
Remv slirp4netns [1.2.1-1build2]
Remv libslirp0 [4.7.0-1ubuntu3.1]
";
        assert_eq!(
            parse_autoremove(text),
            vec![
                PackageResidual {
                    package: "slirp4netns".to_owned(),
                    kind: ResidualKind::Orphaned,
                },
                PackageResidual {
                    package: "libslirp0".to_owned(),
                    kind: ResidualKind::Orphaned,
                },
            ]
        );
    }
}
