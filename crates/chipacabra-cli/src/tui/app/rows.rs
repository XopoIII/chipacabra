//! Visible row builders, provider filtering and grouping for each TUI section.

use std::collections::{BTreeMap, BTreeSet};

use chipacabra_app::CheckResults;
use chipacabra_core::leftovers::Leftover;
use chipacabra_core::maintenance::MaintenanceAction;
use chipacabra_core::model::AppUpdate;
use chipacabra_core::state::HistoryEntry;

use crate::tui::i18n::{Locale, leftover_kind_label, leftover_risk_label, t};
use crate::tui::model::{GroupMode, Section};

mod apps;
pub(in crate::tui) use apps::AppRow;
pub(super) use apps::app_rows;

/// Stable selection key for one maintenance action.
pub(in crate::tui) fn action_key(action: &MaintenanceAction) -> String {
    format!("{}:{}", action.provider, action.id)
}

/// Fetches the update referenced by a visible update row.
pub(in crate::tui) fn row_update<'a>(
    results: &'a CheckResults,
    row: &UpdateRow,
) -> Option<&'a AppUpdate> {
    match row {
        UpdateRow::Active(index) | UpdateRow::WslUpdate(index) => results.updates.get(*index),
        UpdateRow::Skipped(index) => results.skipped.get(*index),
        UpdateRow::ProviderHeader { .. }
        | UpdateRow::WslDistroHeader { .. }
        | UpdateRow::SkippedHeader { .. } => None,
    }
}

/// Special provider filter key for unmanaged applications in Apps.
pub(in crate::tui) const NO_SOURCE_PROVIDER: &str = "__no_source__";

/// One visible row in the Updates list (item or collapsible group header).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::tui) enum UpdateRow {
    /// Collapsible provider group header (when `GroupMode::ByProvider`).
    ProviderHeader {
        provider: String,
        count: usize,
        collapsed: bool,
    },
    /// Active host update index into `results.updates`.
    Active(usize),
    /// Collapsible WSL2 distribution header.
    WslDistroHeader {
        distro: String,
        count: usize,
        collapsed: bool,
    },
    /// Active WSL2 update index into `results.updates`.
    WslUpdate(usize),
    /// Collapsible skipped updates header.
    SkippedHeader { count: usize, collapsed: bool },
    /// Skipped update index into `results.skipped`.
    Skipped(usize),
}

impl UpdateRow {
    /// Group key when this row is a collapsible header.
    pub(in crate::tui) fn group_key(&self) -> Option<String> {
        match self {
            Self::ProviderHeader { provider, .. } => Some(format!("provider:{provider}")),
            Self::WslDistroHeader { distro, .. } => Some(format!("wsl:{distro}")),
            Self::SkippedHeader { .. } => Some("skipped".to_owned()),
            Self::Active(_) | Self::WslUpdate(_) | Self::Skipped(_) => None,
        }
    }
}

/// Case-insensitive substring filter over the fields shown in the UI.
fn matches(needle: &str, fields: &[&str]) -> bool {
    needle.is_empty()
        || fields
            .iter()
            .any(|field| field.to_lowercase().contains(needle))
}

/// Matches only an application display name or its package identifier.
fn matches_name_or_package(needle: &str, name: &str, package: &str) -> bool {
    needle.is_empty()
        || name.to_lowercase().contains(needle)
        || package.to_lowercase().contains(needle)
}

/// Whether an update belongs in the given section (Updates or System).
pub(in crate::tui) fn update_in_section(update: &AppUpdate, section: Section) -> bool {
    match section {
        Section::System => update.is_system(),
        Section::Updates => !update.is_system(),
        _ => true,
    }
}

/// Returns provider counts for the provider filter and System Overview.
pub(in crate::tui) fn provider_counts(
    results: &CheckResults,
    section: Section,
) -> Vec<(String, usize)> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    match section {
        Section::Updates | Section::System => {
            for update in results.updates.iter().chain(&results.skipped) {
                if !update_in_section(update, section) {
                    continue;
                }
                let key = if section == Section::Updates && update.scope.wsl_distro().is_some() {
                    "wsl".to_owned()
                } else {
                    update.provider.clone()
                };
                *counts.entry(key).or_insert(0) += 1;
            }
        }
        Section::Apps => {
            for item in &results.up_to_date {
                *counts.entry(item.provider.clone()).or_insert(0) += 1;
            }
            if !results.wsl_packages.is_empty() {
                *counts.entry("wsl".to_owned()).or_insert(0) += results.wsl_packages.len();
            }
            if !results.system_packages.is_empty() {
                *counts.entry("linux".to_owned()).or_insert(0) += results.system_packages.len();
            }
            if !results.unmanaged.is_empty() {
                *counts.entry(NO_SOURCE_PROVIDER.to_owned()).or_insert(0) +=
                    results.unmanaged.len();
            }
        }
        Section::Cleanup | Section::Activity => {
            for update in &results.updates {
                *counts.entry(update.provider.clone()).or_insert(0) += 1;
            }
            for item in &results.up_to_date {
                *counts.entry(item.provider.clone()).or_insert(0) += 1;
            }
        }
    }
    counts.into_iter().collect()
}

/// Checks whether one update matches the section, search filter and provider filter.
fn update_matches(
    update: &AppUpdate,
    needle: &str,
    provider_filter: Option<&str>,
    section: Section,
) -> bool {
    let provider_ok = match provider_filter {
        None => true,
        Some("wsl") => update.scope.wsl_distro().is_some(),
        Some(p) => update.scope.wsl_distro().is_none() && update.provider == p,
    };
    update_in_section(update, section)
        && provider_ok
        && matches_name_or_package(needle, &update.app.name, &update.package)
}

/// Appends host update rows (flat or grouped by provider).
fn push_host_rows(
    results: &CheckResults,
    host_indices: Vec<usize>,
    group_mode: GroupMode,
    collapsed: &BTreeSet<String>,
    rows: &mut Vec<UpdateRow>,
) {
    match group_mode {
        GroupMode::Flat => {
            rows.extend(host_indices.into_iter().map(UpdateRow::Active));
        }
        GroupMode::ByProvider => {
            let mut by_provider: BTreeMap<String, Vec<usize>> = BTreeMap::new();
            for index in host_indices {
                let provider = results.updates[index].provider.clone();
                by_provider.entry(provider).or_default().push(index);
            }
            for (provider, indices) in by_provider {
                let is_collapsed = collapsed.contains(&format!("provider:{provider}"));
                rows.push(UpdateRow::ProviderHeader {
                    provider,
                    count: indices.len(),
                    collapsed: is_collapsed,
                });
                if !is_collapsed {
                    rows.extend(indices.into_iter().map(UpdateRow::Active));
                }
            }
        }
    }
}

/// Appends collapsible WSL2 distribution groups.
fn push_wsl_rows(
    wsl_by_distro: BTreeMap<String, Vec<usize>>,
    collapsed: &BTreeSet<String>,
    rows: &mut Vec<UpdateRow>,
) {
    for (distro, indices) in wsl_by_distro {
        let is_collapsed = collapsed.contains(&format!("wsl:{distro}"));
        rows.push(UpdateRow::WslDistroHeader {
            distro,
            count: indices.len(),
            collapsed: is_collapsed,
        });
        if !is_collapsed {
            rows.extend(indices.into_iter().map(UpdateRow::WslUpdate));
        }
    }
}

/// Appends the collapsible skipped updates section (Updates only).
fn push_skipped_rows(
    results: &CheckResults,
    needle: &str,
    provider_filter: Option<&str>,
    collapsed: &BTreeSet<String>,
    rows: &mut Vec<UpdateRow>,
) {
    let skipped_indices: Vec<usize> = results
        .skipped
        .iter()
        .enumerate()
        .filter(|(_, update)| update_matches(update, needle, provider_filter, Section::Updates))
        .map(|(index, _)| index)
        .collect();
    if skipped_indices.is_empty() {
        return;
    }
    let is_collapsed = collapsed.contains("skipped");
    rows.push(UpdateRow::SkippedHeader {
        count: skipped_indices.len(),
        collapsed: is_collapsed,
    });
    if !is_collapsed {
        rows.extend(skipped_indices.into_iter().map(UpdateRow::Skipped));
    }
}

/// Builds visible update rows: host updates (flat or by provider), WSL2 distros, then skipped.
pub(super) fn update_rows(
    results: &CheckResults,
    filter: &str,
    provider_filter: Option<&str>,
    group_mode: GroupMode,
    collapsed: &BTreeSet<String>,
    section: Section,
) -> Vec<UpdateRow> {
    let needle = filter.to_lowercase();
    let mut host_indices = Vec::new();
    let mut wsl_by_distro: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (index, update) in results.updates.iter().enumerate() {
        if !update_matches(update, &needle, provider_filter, section) {
            continue;
        }
        if section == Section::Updates
            && let Some(distro) = update.scope.wsl_distro()
        {
            wsl_by_distro
                .entry(distro.to_owned())
                .or_default()
                .push(index);
        } else {
            host_indices.push(index);
        }
    }

    let mut rows = Vec::new();
    push_host_rows(results, host_indices, group_mode, collapsed, &mut rows);
    if section == Section::Updates {
        push_wsl_rows(wsl_by_distro, collapsed, &mut rows);
        push_skipped_rows(results, &needle, provider_filter, collapsed, &mut rows);
    }
    rows
}

/// Builds visible leftover rows, sorted by kind then size descending.
pub(super) fn leftover_rows<'a>(
    results: &'a CheckResults,
    filter: &str,
    locale: Locale,
) -> Vec<&'a Leftover> {
    let needle = filter.to_lowercase();
    let mut rows: Vec<&'a Leftover> = results
        .leftovers
        .iter()
        .filter(|item| {
            let size = chipacabra_core::storage::human_bytes(item.size_bytes);
            let path = item
                .path
                .as_ref()
                .map_or_default(|path| path.display().to_string());
            matches(
                &needle,
                &[
                    &item.name,
                    leftover_kind_label(locale, item.kind),
                    leftover_risk_label(locale, item.risk),
                    &item.reason,
                    &item.detail,
                    &size,
                    &path,
                    item.id.as_str(),
                ],
            )
        })
        .collect();
    rows.sort_by(|left, right| {
        (left.kind as u8)
            .cmp(&(right.kind as u8))
            .then_with(|| right.size_bytes.cmp(&left.size_bytes))
            .then_with(|| left.name.cmp(&right.name))
    });
    rows
}

/// Builds visible maintenance action rows.
pub(super) fn action_rows<'a>(
    actions: &'a [MaintenanceAction],
    filter: &str,
    _locale: Locale,
) -> Vec<&'a MaintenanceAction> {
    let needle = filter.to_lowercase();
    actions
        .iter()
        .filter(|action| {
            let size = action
                .size_bytes
                .map_or_else(|| "?".to_owned(), chipacabra_core::storage::human_bytes);
            let paths = action.paths.join(", ");
            matches(
                &needle,
                &[
                    &action.id,
                    &action.provider,
                    &action.kind,
                    &action.title_key,
                    &action.description_key,
                    &size,
                    &paths,
                    action.command.as_deref().unwrap_or(""),
                ],
            )
        })
        .collect()
}

/// Builds visible activity rows, newest first.
pub(super) fn history_rows<'a>(
    history: &'a [HistoryEntry],
    filter: &str,
    locale: Locale,
) -> Vec<&'a HistoryEntry> {
    let needle = filter.to_lowercase();
    history
        .iter()
        .rev()
        .filter(|entry| {
            let when = crate::tui::format::format_timestamp(entry.timestamp);
            let result = if entry.ok {
                t(locale, "activity.ok")
            } else {
                t(locale, "activity.failed")
            };
            matches(
                &needle,
                &[
                    &entry.name,
                    &entry.action,
                    &entry.detail,
                    entry.package.as_deref().unwrap_or(""),
                    &when,
                    result,
                ],
            )
        })
        .collect()
}
