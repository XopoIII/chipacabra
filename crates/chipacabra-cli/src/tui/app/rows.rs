//! Visible row builders for each TUI section.

use chipacabra_app::{CheckResults, up_to_date_as_update, up_to_date_key, update_key};
use chipacabra_core::doctor::Check;
use chipacabra_core::leftovers::Leftover;
use chipacabra_core::maintenance::MaintenanceAction;
use chipacabra_core::model::{AppUpdate, InstalledApp};
use chipacabra_core::state::HistoryEntry;

/// One update row: active or skipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::tui) enum UpdateRow {
    /// Index into `results.updates`.
    Active(usize),
    /// Index into `results.skipped`.
    Skipped(usize),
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

/// Builds visible update rows (active first, then skipped).
pub(super) fn update_rows(results: &CheckResults, filter: &str) -> Vec<UpdateRow> {
    let needle = filter.to_lowercase();
    let active = results
        .updates
        .iter()
        .enumerate()
        .filter(|(_, update)| {
            matches(
                &needle,
                &[
                    &update.app.name,
                    &update.package,
                    &update.provider,
                    &update.available,
                ],
            )
        })
        .map(|(index, _)| UpdateRow::Active(index));
    let skipped = results
        .skipped
        .iter()
        .enumerate()
        .filter(|(_, update)| {
            matches(
                &needle,
                &[
                    &update.app.name,
                    &update.package,
                    &update.provider,
                    &update.available,
                ],
            )
        })
        .map(|(index, _)| UpdateRow::Skipped(index));
    active.chain(skipped).collect()
}

/// Builds visible application rows.
pub(super) fn app_rows(results: &CheckResults, filter: &str) -> Vec<AppRow> {
    let needle = filter.to_lowercase();
    let mut rows = Vec::new();
    for item in &results.up_to_date {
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
        if matches(
            &needle,
            &[
                &item.app.name,
                &source,
                kind,
                &update.package,
                item.app
                    .version
                    .as_ref()
                    .map(ToString::to_string)
                    .as_deref()
                    .unwrap_or(""),
            ],
        ) {
            rows.push(AppRow {
                key: Some(key),
                update: Some(update),
                app: item.app.clone(),
                kind: kind.to_owned(),
                source,
                reason: None,
            });
        }
    }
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
        if matches(&needle, &[&update.app.name, &source, kind, &update.package]) {
            rows.push(AppRow {
                key: Some(key),
                update: Some(update.clone()),
                app: update.app.clone(),
                kind: kind.to_owned(),
                source,
                reason: None,
            });
        }
    }
    for app in &results.unmanaged {
        let reason = chipacabra_core::ops::unmanaged_reason(app);
        let source = app
            .publisher
            .clone()
            .unwrap_or_else(|| "no source".to_owned());
        if matches(
            &needle,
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
                reason: Some(reason),
            });
        }
    }
    rows
}

/// Builds visible leftover rows.
pub(super) fn leftover_rows<'a>(results: &'a CheckResults, filter: &str) -> Vec<&'a Leftover> {
    let needle = filter.to_lowercase();
    results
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
        .collect()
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

/// Builds visible activity rows.
pub(super) fn history_rows<'a>(history: &'a [HistoryEntry], filter: &str) -> Vec<&'a HistoryEntry> {
    let needle = filter.to_lowercase();
    history
        .iter()
        .filter(|entry| matches(&needle, &[&entry.name, &entry.action, &entry.detail]))
        .collect()
}

/// Builds visible doctor check rows.
pub(super) fn doctor_rows<'a>(checks: &'a [Check], filter: &str) -> Vec<&'a Check> {
    let needle = filter.to_lowercase();
    checks
        .iter()
        .filter(|check| {
            matches(
                &needle,
                &[&check.label, &check.detail, &check.status, &check.id],
            )
        })
        .collect()
}
