//! Visible row builders, provider filtering and grouping for each TUI section.

use std::collections::{BTreeMap, BTreeSet};

use chipacabra_app::{CheckResults, up_to_date_as_update, up_to_date_key, update_key};
use chipacabra_core::leftovers::Leftover;
use chipacabra_core::maintenance::MaintenanceAction;
use chipacabra_core::model::{AppUpdate, InstalledApp};
use chipacabra_core::state::HistoryEntry;

use crate::tui::model::{AppsSubTab, GroupMode, Section};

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

/// One application row from the Apps section.
#[derive(Debug, Clone)]
pub(in crate::tui) struct AppRow {
    /// Stable uninstall key for managed applications.
    pub key: Option<String>,
    /// Synthetic update used for details and uninstall.
    pub update: Option<AppUpdate>,
    /// Installed application.
    pub app: InstalledApp,
    /// Display kind (`up to date`, `WSL package`, `WSL update`, `no source`).
    pub kind: String,
    /// Provider or source label.
    pub source: String,
    /// Underlying provider name for chip styling.
    pub provider: String,
    /// Reason an application has no update source.
    pub reason: Option<String>,
}

impl AppRow {
    /// Whether the row can be uninstalled and selected.
    pub(in crate::tui) fn managed(&self) -> bool {
        self.key.is_some()
    }
}

/// Case-insensitive substring filter over the fields shown in the UI.
fn matches(needle: &str, fields: &[&str]) -> bool {
    needle.is_empty()
        || fields
            .iter()
            .any(|field| field.to_lowercase().contains(needle))
}

/// Returns provider counts for the provider filter and System Overview.
pub(in crate::tui) fn provider_counts(
    results: &CheckResults,
    section: Section,
) -> Vec<(String, usize)> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    match section {
        Section::Updates => {
            for update in results.updates.iter().chain(&results.skipped) {
                let key = if update.scope.wsl_distro().is_some() {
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

/// Checks whether one update matches the search filter and provider filter.
fn update_matches(update: &AppUpdate, needle: &str, provider_filter: Option<&str>) -> bool {
    let provider_ok = match provider_filter {
        None => true,
        Some("wsl") => update.scope.wsl_distro().is_some(),
        Some(p) => update.scope.wsl_distro().is_none() && update.provider == p,
    };
    provider_ok
        && matches(
            needle,
            &[
                &update.app.name,
                &update.package,
                &update.provider,
                &update.available,
                update.scope.wsl_distro().unwrap_or(""),
            ],
        )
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

/// Appends the collapsible skipped updates section.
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
        .filter(|(_, update)| update_matches(update, needle, provider_filter))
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
) -> Vec<UpdateRow> {
    let needle = filter.to_lowercase();
    let mut host_indices = Vec::new();
    let mut wsl_by_distro: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (index, update) in results.updates.iter().enumerate() {
        if !update_matches(update, &needle, provider_filter) {
            continue;
        }
        if let Some(distro) = update.scope.wsl_distro() {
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
    push_wsl_rows(wsl_by_distro, collapsed, &mut rows);
    push_skipped_rows(results, &needle, provider_filter, collapsed, &mut rows);
    rows
}

/// Appends up-to-date host application rows.
fn push_up_to_date_rows(
    results: &CheckResults,
    needle: &str,
    provider_filter: Option<&str>,
    rows: &mut Vec<AppRow>,
) {
    for item in &results.up_to_date {
        if let Some(p) = provider_filter
            && item.provider != p
        {
            continue;
        }
        let update = up_to_date_as_update(item);
        let key = up_to_date_key(
            &item.provider,
            item.source.as_deref(),
            item.app.entry_id.as_str(),
        );
        let source = item.source.as_ref().map_or_else(
            || item.provider.clone(),
            |source| format!("{} · {source}", item.provider),
        );
        let kind = "up to date";
        let version = item.app.version.as_ref().map(ToString::to_string);
        if matches(
            needle,
            &[
                &item.app.name,
                &source,
                kind,
                &update.package,
                version.as_deref().unwrap_or(""),
            ],
        ) {
            rows.push(AppRow {
                key: Some(key),
                update: Some(update),
                app: item.app.clone(),
                kind: kind.to_owned(),
                source,
                provider: item.provider.clone(),
                reason: None,
            });
        }
    }
}

/// Appends installed WSL2 package rows.
fn push_wsl_app_rows(results: &CheckResults, needle: &str, rows: &mut Vec<AppRow>) {
    for update in &results.wsl_packages {
        let key = update_key(update);
        let distro = update.scope.wsl_distro().unwrap_or("WSL");
        let manager = update.source.as_deref().unwrap_or(&update.provider);
        let source = format!("wsl:{distro} · {manager}");
        let has_update = results
            .updates
            .iter()
            .chain(&results.skipped)
            .any(|candidate| update_key(candidate) == key);
        let kind = if has_update {
            "WSL update"
        } else {
            "WSL package"
        };
        if matches(needle, &[&update.app.name, &source, kind, &update.package]) {
            rows.push(AppRow {
                key: Some(key),
                update: Some(update.clone()),
                app: update.app.clone(),
                kind: kind.to_owned(),
                source,
                provider: "wsl".to_owned(),
                reason: None,
            });
        }
    }
}

/// Appends unmanaged application rows without an update source.
fn push_unmanaged_rows(results: &CheckResults, needle: &str, rows: &mut Vec<AppRow>) {
    for app in &results.unmanaged {
        let reason = chipacabra_core::ops::unmanaged_reason(app);
        let source = app
            .publisher
            .clone()
            .unwrap_or_else(|| "no source".to_owned());
        if matches(
            needle,
            &[
                &app.name,
                &source,
                "no source",
                &reason,
                &app.entry_id.to_string(),
            ],
        ) {
            rows.push(AppRow {
                key: None,
                update: None,
                app: app.clone(),
                kind: "no source".to_owned(),
                source,
                provider: "unmanaged".to_owned(),
                reason: Some(reason),
            });
        }
    }
}

/// Builds visible application rows respecting `AppsSubTab` and `provider_filter`.
pub(super) fn app_rows(
    results: &CheckResults,
    filter: &str,
    sub_tab: AppsSubTab,
    provider_filter: Option<&str>,
) -> Vec<AppRow> {
    let needle = filter.to_lowercase();
    let mut rows = Vec::new();

    let show_up_to_date = matches!(sub_tab, AppsSubTab::All | AppsSubTab::UpToDate)
        && provider_filter != Some("wsl")
        && provider_filter != Some(NO_SOURCE_PROVIDER);
    if show_up_to_date {
        push_up_to_date_rows(results, &needle, provider_filter, &mut rows);
    }

    let show_wsl = matches!(sub_tab, AppsSubTab::All | AppsSubTab::Wsl)
        && matches!(provider_filter, None | Some("wsl"));
    if show_wsl {
        push_wsl_app_rows(results, &needle, &mut rows);
    }

    let show_unmanaged = matches!(sub_tab, AppsSubTab::All | AppsSubTab::Unmanaged)
        && matches!(provider_filter, None | Some(NO_SOURCE_PROVIDER));
    if show_unmanaged {
        push_unmanaged_rows(results, &needle, &mut rows);
    }

    rows
}

/// Builds visible leftover rows, sorted by kind then size descending.
pub(super) fn leftover_rows<'a>(results: &'a CheckResults, filter: &str) -> Vec<&'a Leftover> {
    let needle = filter.to_lowercase();
    let mut rows: Vec<&'a Leftover> = results
        .leftovers
        .iter()
        .filter(|item| {
            matches(
                &needle,
                &[
                    &item.name,
                    crate::tools::leftover_kind_label(item.kind),
                    &item.reason,
                    &item.detail,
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
) -> Vec<&'a MaintenanceAction> {
    let needle = filter.to_lowercase();
    actions
        .iter()
        .filter(|action| {
            matches(
                &needle,
                &[
                    &action.id,
                    &action.provider,
                    &action.kind,
                    &action.title_key,
                    &action.description_key,
                    action.command.as_deref().unwrap_or(""),
                ],
            )
        })
        .collect()
}

/// Builds visible activity rows, newest first.
pub(super) fn history_rows<'a>(history: &'a [HistoryEntry], filter: &str) -> Vec<&'a HistoryEntry> {
    let needle = filter.to_lowercase();
    history
        .iter()
        .rev()
        .filter(|entry| matches(&needle, &[&entry.name, &entry.action, &entry.detail]))
        .collect()
}
