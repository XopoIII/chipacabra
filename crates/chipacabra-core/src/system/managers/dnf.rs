//! Fedora/RHEL `dnf` package updates.

use std::collections::BTreeMap;

use crate::providers::ProviderError;

use super::super::Target;
use super::super::exec;
use super::super::exec::{CHECK_TIMEOUT, UPDATE_TIMEOUT};
use super::command_label;
use super::{InstalledSystemPackage, PackageResidual, PackageUpdate, ResidualKind};

/// Lists packages `dnf check-update` reports (exit code 100 means updates).
pub(super) fn check(target: &Target) -> Result<Vec<PackageUpdate>, ProviderError> {
    let output = exec::run(
        target,
        false,
        &[],
        "dnf",
        &["-q", "--color=never", "check-update"],
        CHECK_TIMEOUT,
    )?;
    let code = output.status.code();
    if code != Some(0) && code != Some(100) {
        return Err(command_label("dnf check-update", &output));
    }
    let mut updates = parse_check_update(&crate::text::decode_console(&output.stdout));
    if updates.is_empty() {
        return Ok(updates);
    }
    let installed = installed_versions(target)?;
    for update in &mut updates {
        update.installed = installed.get(&update.package).cloned();
    }
    Ok(updates)
}

/// Upgrades one package non-interactively.
pub(super) fn update_with_progress(
    target: &Target,
    package: &str,
    progress: crate::progress::ProgressSink<'_>,
) -> Result<(), ProviderError> {
    let command = format!(
        "dnf -y --color=never upgrade {}",
        crate::ecosystems::command::shell_quote(package)
    );
    let script = super::super::progress::monitored_script("\"/var/cache/dnf\"", &command);
    let mut observer = super::super::progress::UpdateObserver::new(progress);
    let output = exec::run_observed_script(target, "sh", &script, UPDATE_TIMEOUT, &mut observer)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(command_label("dnf upgrade", &output))
    }
}

/// Removes one package without interactive prompts.
pub(super) fn uninstall(target: &Target, package: &str) -> Result<(), ProviderError> {
    let output = exec::run(
        target,
        true,
        &[],
        "dnf",
        &["-y", "--color=never", "remove", package],
        UPDATE_TIMEOUT,
    )?;
    if output.status.success() {
        Ok(())
    } else {
        Err(command_label("dnf remove", &output))
    }
}

/// Lists installed packages via `rpm -qa`.
pub(super) fn installed(target: &Target) -> Result<Vec<InstalledSystemPackage>, ProviderError> {
    let versions = installed_versions(target)?;
    Ok(versions
        .into_iter()
        .map(|(package, version)| InstalledSystemPackage { package, version })
        .collect())
}

/// Lists packages `dnf repoquery --unneeded` reports, when available.
pub(super) fn residuals(target: &Target) -> Result<Vec<PackageResidual>, ProviderError> {
    let output = exec::run(
        target,
        false,
        &[],
        "dnf",
        &[
            "-q",
            "--color=never",
            "repoquery",
            "--unneeded",
            "--queryformat",
            "%{name}\n",
        ],
        CHECK_TIMEOUT,
    )?;
    if !output.status.success() {
        // Older dnf builds may lack --unneeded; keep the check useful without it.
        return Ok(Vec::new());
    }
    let mut names: Vec<String> = crate::text::decode_console(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| super::valid_package_name(line))
        .map(str::to_owned)
        .collect();
    names.sort();
    names.dedup();
    Ok(names
        .into_iter()
        .map(|package| PackageResidual {
            package,
            kind: ResidualKind::Orphaned,
        })
        .collect())
}

/// Parses `name.arch  version  repo` rows.
fn parse_check_update(text: &str) -> Vec<PackageUpdate> {
    let mut seen = BTreeMap::new();
    for line in text.lines() {
        if line.chars().next().is_some_and(char::is_whitespace) {
            continue;
        }
        let mut fields = line.split_whitespace();
        let Some(package) = fields.next() else {
            continue;
        };
        let Some(available) = fields.next() else {
            continue;
        };
        if fields.next().is_none()
            || !super::valid_package_name(package)
            || !available.chars().next().is_some_and(|c| c.is_ascii_digit())
        {
            continue;
        }
        seen.entry(package.to_owned())
            .or_insert_with(|| PackageUpdate {
                package: package.to_owned(),
                installed: None,
                available: available.to_owned(),
            });
    }
    seen.into_values().collect()
}

/// Reads installed versions keyed by `name.arch` from rpm.
fn installed_versions(target: &Target) -> Result<BTreeMap<String, String>, ProviderError> {
    let output = exec::run(
        target,
        false,
        &[],
        "rpm",
        &["-qa", "--qf", "%{NAME}.%{ARCH}\\t%{EVR}\\n"],
        CHECK_TIMEOUT,
    )?;
    if !output.status.success() {
        return Err(command_label("rpm -qa", &output));
    }
    Ok(parse_rpm_query(&crate::text::decode_console(
        &output.stdout,
    )))
}

/// Parses `name.arch<TAB>version` rows.
fn parse_rpm_query(text: &str) -> BTreeMap<String, String> {
    let mut versions = BTreeMap::new();
    for line in text.lines() {
        let Some((package, version)) = line.split_once('\t') else {
            continue;
        };
        if !package.is_empty() && !version.is_empty() {
            versions.insert(package.to_owned(), version.to_owned());
        }
    }
    versions
}

#[cfg(test)]
mod tests {
    use super::{PackageUpdate, parse_check_update, parse_rpm_query};

    const SAMPLE: &str = "\
Last metadata expiration check: 0:12:34 ago.
bash.x86_64    5.2.21-1.fc40    updates
kernel-core.noarch
Obsoleting Packages
  old-package.x86_64 1.0-1 base
curl.x86_64    8.7.1-1.fc40     updates
";

    #[test]
    fn parses_update_rows_and_skips_headers() {
        assert_eq!(
            parse_check_update(SAMPLE),
            vec![
                PackageUpdate {
                    package: "bash.x86_64".to_owned(),
                    installed: None,
                    available: "5.2.21-1.fc40".to_owned(),
                },
                PackageUpdate {
                    package: "curl.x86_64".to_owned(),
                    installed: None,
                    available: "8.7.1-1.fc40".to_owned(),
                },
            ]
        );
    }

    #[test]
    fn parses_installed_versions() {
        let map =
            parse_rpm_query("bash.x86_64\t5.2.18-1.fc40\ncurl.x86_64\t8.7.0-1.fc40\nbroken\n");
        assert_eq!(
            map.get("bash.x86_64").map(String::as_str),
            Some("5.2.18-1.fc40")
        );
        assert_eq!(
            map.get("curl.x86_64").map(String::as_str),
            Some("8.7.0-1.fc40")
        );
        assert_eq!(map.len(), 2);
    }
}
