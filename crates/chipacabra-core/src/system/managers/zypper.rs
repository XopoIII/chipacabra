//! openSUSE `zypper` package updates.

use crate::providers::ProviderError;

use super::super::Target;
use super::super::exec;
use super::super::exec::{CHECK_TIMEOUT, UPDATE_TIMEOUT};
use super::{InstalledSystemPackage, PackageResidual, PackageUpdate, ResidualKind, command_label};

/// Lists available updates using zypper's XML output.
pub(super) fn check(target: &Target) -> Result<Vec<PackageUpdate>, ProviderError> {
    let output = exec::run(
        target,
        false,
        &[],
        "zypper",
        &["--xmlout", "--non-interactive", "list-updates"],
        CHECK_TIMEOUT,
    )?;
    if !output.status.success() {
        return Err(command_label("zypper list-updates", &output));
    }
    parse_list_updates(&crate::text::decode_console(&output.stdout))
        .map_err(|reason| ProviderError::Unavailable(format!("zypper list-updates: {reason}")))
}

/// Upgrades one package non-interactively.
pub(super) fn update_with_progress(
    target: &Target,
    package: &str,
    progress: crate::progress::ProgressSink<'_>,
) -> Result<(), ProviderError> {
    let command = format!(
        "zypper --non-interactive --auto-agree-with-licenses update {}",
        crate::ecosystems::command::shell_quote(package)
    );
    let script = super::super::progress::monitored_script("\"/var/cache/zypp/packages\"", &command);
    let mut observer = super::super::progress::UpdateObserver::new(progress);
    let output = exec::run_observed_script(target, "sh", &script, UPDATE_TIMEOUT, &mut observer)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(command_label("zypper update", &output))
    }
}

/// Removes one package without interactive prompts.
pub(super) fn uninstall(target: &Target, package: &str) -> Result<(), ProviderError> {
    let output = exec::run(
        target,
        true,
        &[],
        "zypper",
        &["--non-interactive", "remove", package],
        UPDATE_TIMEOUT,
    )?;
    if output.status.success() {
        Ok(())
    } else {
        Err(command_label("zypper remove", &output))
    }
}

/// Lists installed packages via `rpm -qa`.
pub(super) fn installed(target: &Target) -> Result<Vec<InstalledSystemPackage>, ProviderError> {
    let output = exec::run(
        target,
        false,
        &[],
        "rpm",
        &["-qa", "--qf", "%{NAME}\t%{EVR}\n"],
        CHECK_TIMEOUT,
    )?;
    if !output.status.success() {
        return Err(command_label("rpm -qa", &output));
    }
    let mut packages: Vec<InstalledSystemPackage> = crate::text::decode_console(&output.stdout)
        .lines()
        .filter_map(|line| {
            let (package, version) = line.trim().split_once('\t')?;
            (super::valid_package_name(package) && !version.is_empty()).then(|| {
                InstalledSystemPackage {
                    package: package.to_owned(),
                    version: version.to_owned(),
                }
            })
        })
        .collect();
    packages.sort_by(|left, right| left.package.cmp(&right.package));
    packages.dedup_by(|later, earlier| later.package == earlier.package);
    Ok(packages)
}

/// Lists packages zypper marks as unneeded, when the command is available.
pub(super) fn residuals(target: &Target) -> Result<Vec<PackageResidual>, ProviderError> {
    let output = exec::run(
        target,
        false,
        &[],
        "zypper",
        &["--xmlout", "--non-interactive", "packages", "--unneeded"],
        CHECK_TIMEOUT,
    )?;
    if !output.status.success() {
        return Ok(Vec::new());
    }
    let text = crate::text::decode_console(&output.stdout);
    let Ok(document) = roxmltree::Document::parse(&text) else {
        return Ok(Vec::new());
    };
    let mut names: Vec<String> = document
        .descendants()
        .filter(|node| node.has_tag_name("package"))
        .filter_map(|node| node.attribute("name"))
        .map(str::trim)
        .filter(|name| super::valid_package_name(name))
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

/// Parses the `<update name="..." edition="..." edition-old="...">` elements.
fn parse_list_updates(text: &str) -> Result<Vec<PackageUpdate>, String> {
    let document =
        roxmltree::Document::parse(text).map_err(|error| format!("invalid XML: {error}"))?;
    let mut seen = std::collections::BTreeSet::new();
    let mut updates: Vec<PackageUpdate> = document
        .descendants()
        .filter(|node| node.has_tag_name("update"))
        .filter(|node| node.attribute("kind").is_none_or(|kind| kind == "package"))
        .filter_map(parse_update_node)
        .filter(|update| seen.insert(update.package.clone()))
        .collect();
    updates.sort_by(|left, right| left.package.cmp(&right.package));
    Ok(updates)
}

/// Reads one `<update>` element.
fn parse_update_node(node: roxmltree::Node<'_, '_>) -> Option<PackageUpdate> {
    let package = node.attribute("name")?.trim();
    let available = node.attribute("edition")?.trim();
    if !super::valid_package_name(package) || available.is_empty() {
        return None;
    }
    let installed = node
        .attribute("edition-old")
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    Some(PackageUpdate {
        package: package.to_owned(),
        installed,
        available: available.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::{PackageUpdate, parse_list_updates};

    const SAMPLE: &str = r#"<?xml version='1.0'?>
<stream>
  <update-status state="up-to-date"/>
  <update-list>
    <update name="bash" kind="package" edition="5.2.15-1.2" edition-old="5.2.15-1.1" arch="x86_64">
      <summary>Shell</summary>
    </update>
    <update name="bash" kind="patch" edition="5.2.15-1.2" edition-old="5.2.15-1.1" arch="x86_64"/>
    <update name="curl" kind="package" edition="8.6.0-2.1" edition-old="8.6.0-2" arch="x86_64"/>
  </update-list>
</stream>
"#;

    #[test]
    fn parses_package_updates_and_skips_patches() {
        assert_eq!(
            parse_list_updates(SAMPLE).expect("valid XML"),
            vec![
                PackageUpdate {
                    package: "bash".to_owned(),
                    installed: Some("5.2.15-1.1".to_owned()),
                    available: "5.2.15-1.2".to_owned(),
                },
                PackageUpdate {
                    package: "curl".to_owned(),
                    installed: Some("8.6.0-2".to_owned()),
                    available: "8.6.0-2.1".to_owned(),
                },
            ]
        );
    }

    #[test]
    fn rejects_malformed_xml() {
        assert!(parse_list_updates("<stream>").is_err());
    }
}
