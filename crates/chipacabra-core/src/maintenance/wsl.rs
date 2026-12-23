//! Cleanup actions for WSL2 distributions and their caches.

use crate::maintenance::{MaintenanceAction, MaintenanceOutcome, MaintenanceProgress};

/// Builds cleanup actions for every registered WSL2 distribution.
pub(super) fn actions() -> Vec<MaintenanceAction> {
    #[cfg(windows)]
    {
        let mut actions = Vec::new();
        for distro in crate::wsl::maintenance::distros() {
            let probe = crate::wsl::maintenance::probe(&distro);
            for manager in probe.managers {
                for (key, kind) in manager_actions(manager) {
                    actions.push(wsl_action(
                        &distro,
                        key,
                        kind,
                        probe.sizes.get(key).copied(),
                    ));
                }
            }
            for tool in probe.tools {
                for (key, kind) in tool_actions(tool) {
                    actions.push(wsl_action(
                        &distro,
                        key,
                        kind,
                        probe.sizes.get(key).copied(),
                    ));
                }
            }
        }
        actions
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Actions offered for one WSL OS package manager.
#[cfg(any(windows, test))]
fn manager_actions(manager: &str) -> &'static [(&'static str, &'static str)] {
    match manager {
        "apt" => &[("apt.cache", "cache"), ("apt.autoremove", "old")],
        "dnf" => &[("dnf.cache", "cache"), ("dnf.autoremove", "old")],
        "pacman" => &[("pacman.cache", "cache")],
        "zypper" => &[("zypper.cache", "cache")],
        _ => &[],
    }
}

/// Actions offered for one WSL user ecosystem.
#[cfg(any(windows, test))]
fn tool_actions(tool: &str) -> &'static [(&'static str, &'static str)] {
    match tool {
        "npm" => &[
            ("npm.cache", "cache"),
            ("npm.npx", "old"),
            ("npm.logs", "logs"),
        ],
        "nvm" => &[("nvm.cache", "cache")],
        "uv" => &[("uv.cache", "cache")],
        "pnpm" => &[("pnpm.store", "old")],
        "pip" => &[("pip.cache", "cache")],
        "cargo" => &[("cargo.cache", "cache"), ("cargo.git", "old")],
        "gem" => &[("gem.cleanup", "old"), ("gem.cache", "cache")],
        "go" => &[
            ("go.cache", "cache"),
            ("go.modcache", "cache"),
            ("goimports.cache", "cache"),
        ],
        _ => &[],
    }
}

/// Builds one WSL action descriptor.
#[cfg(windows)]
fn wsl_action(distro: &str, key: &str, kind: &str, size_bytes: Option<u64>) -> MaintenanceAction {
    #[cfg(windows)]
    let command = crate::wsl::maintenance::preview(distro, key);
    #[cfg(not(windows))]
    let command = None;
    MaintenanceAction {
        id: format!("wsl:{distro}:{key}"),
        provider: "wsl".to_owned(),
        target: Some(distro.to_owned()),
        kind: kind.to_owned(),
        title_key: format!("maintenance.wsl.{key}.title"),
        description_key: format!("maintenance.wsl.{key}.desc"),
        command,
        paths: Vec::new(),
        path_details: Vec::new(),
        size_bytes,
        requires_admin: false,
    }
}

/// Runs one WSL cleanup action and reports progress.
pub(super) fn run_command_action(
    action: &MaintenanceAction,
    notify: &mut dyn FnMut(MaintenanceProgress),
) -> Result<MaintenanceOutcome, crate::providers::ProviderError> {
    #[cfg(windows)]
    {
        run_windows_action(action, notify)
    }
    #[cfg(not(windows))]
    {
        let _ = (action, notify);
        Err(crate::providers::ProviderError::Unavailable(
            "WSL cleanup is only available on Windows".to_owned(),
        ))
    }
}

/// Windows implementation of one WSL cleanup command.
#[cfg(windows)]
fn run_windows_action(
    action: &MaintenanceAction,
    notify: &mut dyn FnMut(MaintenanceProgress),
) -> Result<MaintenanceOutcome, crate::providers::ProviderError> {
    use crate::providers::ProviderError;

    use super::output::{concise_failure_text, output_summary, truncate_tail};

    let Some((distro, key)) = parse_action_id(&action.id) else {
        return Err(ProviderError::Unavailable(format!(
            "invalid WSL maintenance action {}",
            action.id
        )));
    };
    let before = action.size_bytes.unwrap_or(0);
    notify(MaintenanceProgress {
        provider: action.provider.clone(),
        action_id: action.id.clone(),
        current: action.command.clone(),
        done: 0,
        total: None,
        bytes: 0,
    });
    let mut lines_seen = 0_u64;
    let mut on_line = |line: &str| {
        lines_seen = lines_seen.saturating_add(1);
        notify(MaintenanceProgress {
            provider: action.provider.clone(),
            action_id: action.id.clone(),
            current: Some(truncate_tail(line, 200)),
            done: lines_seen,
            total: None,
            bytes: 0,
        });
    };
    let result = crate::wsl::maintenance::run_action(distro, key, &mut on_line);
    let output = match result {
        Ok(Some(output)) => output,
        Ok(None) => {
            return Err(ProviderError::Unavailable(format!(
                "{}: cleanup tool is not available",
                action.command.as_deref().unwrap_or("wsl cleanup")
            )));
        }
        Err(ProviderError::Cancelled) => {
            let after = crate::wsl::maintenance::size(distro, key).unwrap_or(before);
            return Ok(MaintenanceOutcome {
                provider: action.provider.clone(),
                action_id: action.id.clone(),
                removed_items: usize::try_from(lines_seen).unwrap_or(usize::MAX),
                freed_bytes: action
                    .size_bytes
                    .is_some()
                    .then(|| before.saturating_sub(after)),
                output: None,
                warnings: vec!["cleanup stopped by user".to_owned()],
                cancelled: true,
            });
        }
        Err(error) => return Err(error),
    };
    let after = crate::wsl::maintenance::size(distro, key).unwrap_or(before);
    let freed = before.saturating_sub(after);
    if !output.status.success() {
        return Err(ProviderError::CommandFailed {
            program: format!("wsl {distro} {key}"),
            status: output.status.to_string(),
            stderr: concise_failure_text(&output),
        });
    }
    let mut warnings = Vec::new();
    let stderr = crate::text::decode_console(&output.stderr);
    let stderr = stderr.trim();
    if !stderr.is_empty() {
        warnings.push(truncate_tail(stderr, 800));
    }
    let summary = output_summary(&output);
    Ok(MaintenanceOutcome {
        provider: action.provider.clone(),
        action_id: action.id.clone(),
        removed_items: usize::try_from(lines_seen).unwrap_or(usize::MAX),
        freed_bytes: action.size_bytes.is_some().then_some(freed),
        output: (!summary.is_empty()).then_some(summary),
        warnings,
        cancelled: false,
    })
}

/// Splits a `wsl:<distro>:<key>` action id.
#[cfg(windows)]
fn parse_action_id(id: &str) -> Option<(&str, &str)> {
    let rest = id.strip_prefix("wsl:")?;
    let (distro, key) = rest.split_once(':')?;
    (!distro.is_empty() && !key.is_empty()).then_some((distro, key))
}

#[cfg(test)]
mod tests {
    use super::{manager_actions, tool_actions};

    #[test]
    fn maps_managers_and_tools_to_actions() {
        assert_eq!(
            manager_actions("apt"),
            [("apt.cache", "cache"), ("apt.autoremove", "old")]
        );
        assert_eq!(manager_actions("unknown"), []);
        assert!(tool_actions("pip").contains(&("pip.cache", "cache")));
        assert!(tool_actions("go").contains(&("go.modcache", "cache")));
        assert!(tool_actions("go").contains(&("goimports.cache", "cache")));
        assert_eq!(tool_actions("nvm"), [("nvm.cache", "cache")]);
        assert_eq!(tool_actions("uv"), [("uv.cache", "cache")]);
        assert_eq!(tool_actions("pnpm"), [("pnpm.store", "old")]);
    }
}
