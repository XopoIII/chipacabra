//! Ruby gems installed through `RubyGems`.

use std::time::Duration;

use crate::model::AppUpdate;
use crate::providers::ProviderError;
use crate::version::AppVersion;

use super::command::{
    CHECK_TIMEOUT, QUERY_TIMEOUT, UPDATE_TIMEOUT, failed, find_program, run_tool, stdout,
};
use super::{EcosystemCheck, InstalledPackage, OutdatedPackage, package_entry_id};

/// One outdated gem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GemOutdated {
    /// Gem name.
    pub(crate) name: String,
    /// Installed version.
    pub(crate) installed: String,
    /// Latest version `RubyGems` offers.
    pub(crate) available: String,
}

/// Runs `RubyGems` arguments when `gem` is available.
fn run_gem(
    args: &[&str],
    timeout: Duration,
) -> Result<Option<std::process::Output>, ProviderError> {
    let Some(program) = find_program("gem") else {
        return Ok(None);
    };
    run_tool(&program, args, timeout)
}

/// Whether a gem name is safe to pass as one argument.
pub(crate) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 200
        && !name.starts_with('-')
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-')
        })
}

/// Parses `gem list --local` lines (`name (version, ...)`).
pub(crate) fn parse_installed(text: &str) -> Vec<(String, String)> {
    let mut gems = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let Some((name, rest)) = line.split_once('(') else {
            continue;
        };
        let name = name.trim();
        let Some(versions) = rest.strip_suffix(')') else {
            continue;
        };
        if !valid_name(name) {
            continue;
        }
        let best = versions
            .split(',')
            .map(str::trim)
            .filter(|version| !version.is_empty())
            .max_by(|left, right| AppVersion::parse(left).cmp(&AppVersion::parse(right)));
        if let Some(version) = best {
            gems.push((name.to_owned(), version.to_owned()));
        }
    }
    gems.sort_by(|left, right| left.0.cmp(&right.0));
    gems
}

/// Parses `gem outdated` lines (`name (installed < available)`).
pub(crate) fn parse_outdated(text: &str) -> Vec<GemOutdated> {
    let mut items = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let Some((name, rest)) = line.split_once('(') else {
            continue;
        };
        let name = name.trim();
        let Some(versions) = rest.strip_suffix(')') else {
            continue;
        };
        let Some((installed, available)) = versions.split_once('<') else {
            continue;
        };
        let installed = installed.trim();
        let available = available.split_whitespace().next().unwrap_or("").trim();
        if !valid_name(name)
            || installed.is_empty()
            || available.is_empty()
            || AppVersion::parse(installed) >= AppVersion::parse(available)
        {
            continue;
        }
        items.push(GemOutdated {
            name: name.to_owned(),
            installed: installed.to_owned(),
            available: available.to_owned(),
        });
    }
    items.sort_by(|left, right| left.name.cmp(&right.name));
    items
}

/// Installed gems on the host.
pub(crate) fn installed() -> Vec<InstalledPackage> {
    let Ok(Some(output)) = run_gem(&["list", "--local"], QUERY_TIMEOUT) else {
        return Vec::new();
    };
    parse_installed(&stdout(&output))
        .into_iter()
        .map(|(name, version)| InstalledPackage {
            entry_id: package_entry_id("gem", None, &name),
            name: name.clone(),
            package: name,
            version: Some(version),
            target: None,
            location: None,
            executable: None,
        })
        .collect()
}

/// Checks outdated gems on the host.
pub(crate) fn check() -> EcosystemCheck {
    let output = match run_gem(&["outdated"], CHECK_TIMEOUT) {
        Ok(Some(output)) => output,
        Ok(None) => return EcosystemCheck::default(),
        Err(error) => {
            return EcosystemCheck {
                updates: Vec::new(),
                errors: vec![error],
            };
        }
    };
    let text = stdout(&output);
    let items = parse_outdated(&text);
    if !output.status.success() && items.is_empty() {
        return EcosystemCheck {
            updates: Vec::new(),
            errors: vec![failed("gem outdated", &output)],
        };
    }
    EcosystemCheck {
        updates: items
            .into_iter()
            .map(|item| OutdatedPackage {
                entry_id: package_entry_id("gem", None, &item.name),
                name: item.name.clone(),
                package: item.name,
                installed: Some(item.installed),
                available: item.available,
                target: None,
                location: None,
                executable: None,
            })
            .collect(),
        errors: Vec::new(),
    }
}

/// Updates one gem.
pub(crate) fn update(update: &AppUpdate) -> Result<(), ProviderError> {
    let name = update.package.as_str();
    if !valid_name(name) {
        return Err(ProviderError::Unavailable(format!(
            "gem: invalid gem name {name:?}"
        )));
    }
    let Some(output) = run_gem(&["update", "--no-document", name], UPDATE_TIMEOUT)? else {
        return Err(ProviderError::Unavailable(
            "gem is not available".to_owned(),
        ));
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("gem update", &output))
    }
}

/// Removes one gem and its executables.
pub(crate) fn uninstall(update: &AppUpdate) -> Result<(), ProviderError> {
    let name = update.package.as_str();
    if !valid_name(name) {
        return Err(ProviderError::Unavailable(format!(
            "gem: invalid gem name {name:?}"
        )));
    }
    let Some(output) = run_gem(&["uninstall", "-aIx", name], UPDATE_TIMEOUT)? else {
        return Err(ProviderError::Unavailable(
            "gem is not available".to_owned(),
        ));
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("gem uninstall", &output))
    }
}

/// Command preview for uninstalling one gem.
pub(crate) fn uninstall_preview(update: &AppUpdate) -> Option<String> {
    Some(format!("gem uninstall {} -a -x", update.package))
}

#[cfg(test)]
mod tests {
    use super::{parse_installed, parse_outdated};

    #[test]
    fn parses_gem_list_and_outdated() {
        assert_eq!(
            parse_installed("default: 1.0\nrake (13.0.6, 12.3.3)\nbad name (1.0)\n"),
            vec![("rake".to_owned(), "13.0.6".to_owned())]
        );
        let text = "\
Fetching gem metadata from https://rubygems.org/...
rake (13.0.6 < 13.1.0)
same (1.0 < 1.0)
";
        let items = parse_outdated(text);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "rake");
        assert_eq!(items[0].available, "13.1.0");
    }
}
