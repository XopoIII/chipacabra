//! Application rows for the Apps section.

use chipacabra_app::{CheckResults, up_to_date_as_update, up_to_date_key, update_key};
use chipacabra_core::model::{AppUpdate, InstalledApp};

use super::{NO_SOURCE_PROVIDER, matches};
use crate::tui::i18n::{Locale, t};
use crate::tui::model::AppsSubTab;

/// One application row from the Apps section.
#[derive(Debug, Clone)]
pub(in crate::tui) struct AppRow {
    /// Stable uninstall key for managed applications.
    pub key: Option<String>,
    /// Synthetic update used for details and uninstall.
    pub update: Option<AppUpdate>,
    /// Installed application.
    pub app: InstalledApp,
    /// Localization key for the display kind (`apps.kind*`).
    pub kind: &'static str,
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

/// Appends up-to-date host application rows.
fn push_up_to_date_rows(
    results: &CheckResults,
    needle: &str,
    provider_filter: Option<&str>,
    locale: Locale,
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
        let kind = "apps.kindUpToDate";
        let version = item.app.version.as_ref().map(ToString::to_string);
        let publisher = item.app.publisher.as_deref().unwrap_or("");
        let path = chipacabra_app::keys::install_path(&item.app).unwrap_or_default();
        if matches(
            needle,
            &[
                &item.app.name,
                &source,
                &item.provider,
                t(locale, kind),
                t(Locale::En, kind),
                &update.package,
                version.as_deref().unwrap_or(""),
                publisher,
                &path,
            ],
        ) {
            rows.push(AppRow {
                key: Some(key),
                update: Some(update),
                app: item.app.clone(),
                kind,
                source,
                provider: item.provider.clone(),
                reason: None,
            });
        }
    }
}

/// Appends installed WSL2 package rows.
fn push_wsl_app_rows(results: &CheckResults, needle: &str, locale: Locale, rows: &mut Vec<AppRow>) {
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
            "apps.kindWslUpdate"
        } else {
            "apps.kindWslPackage"
        };
        let version = update.app.version.as_ref().map(ToString::to_string);
        let publisher = update.app.publisher.as_deref().unwrap_or("");
        if matches(
            needle,
            &[
                &update.app.name,
                &source,
                manager,
                t(locale, kind),
                t(Locale::En, kind),
                &update.package,
                version.as_deref().unwrap_or(""),
                publisher,
                distro,
            ],
        ) {
            rows.push(AppRow {
                key: Some(key),
                update: Some(update.clone()),
                app: update.app.clone(),
                kind,
                source,
                provider: "wsl".to_owned(),
                reason: None,
            });
        }
    }
}

/// Appends unmanaged application rows without an update source.
fn push_unmanaged_rows(
    results: &CheckResults,
    needle: &str,
    locale: Locale,
    rows: &mut Vec<AppRow>,
) {
    for app in &results.unmanaged {
        let reason = chipacabra_core::ops::unmanaged_reason(app);
        let source = app
            .publisher
            .clone()
            .unwrap_or_else(|| t(locale, "apps.kindNoSource").to_owned());
        let kind = "apps.kindNoSource";
        let version = app.version.as_ref().map(ToString::to_string);
        let path = chipacabra_app::keys::install_path(app).unwrap_or_default();
        let publisher = app.publisher.as_deref().unwrap_or("");
        if matches(
            needle,
            &[
                &app.name,
                &source,
                publisher,
                t(locale, kind),
                t(Locale::En, kind),
                &reason,
                &app.entry_id.to_string(),
                version.as_deref().unwrap_or(""),
                &path,
            ],
        ) {
            rows.push(AppRow {
                key: None,
                update: None,
                app: app.clone(),
                kind,
                source,
                provider: "unmanaged".to_owned(),
                reason: Some(reason),
            });
        }
    }
}

/// Builds visible application rows respecting `AppsSubTab` and `provider_filter`.
pub(in crate::tui) fn app_rows(
    results: &CheckResults,
    filter: &str,
    sub_tab: AppsSubTab,
    provider_filter: Option<&str>,
    locale: Locale,
) -> Vec<AppRow> {
    let needle = filter.to_lowercase();
    let mut rows = Vec::new();

    let show_up_to_date = matches!(sub_tab, AppsSubTab::All | AppsSubTab::UpToDate)
        && provider_filter != Some("wsl")
        && provider_filter != Some(NO_SOURCE_PROVIDER);
    if show_up_to_date {
        push_up_to_date_rows(results, &needle, provider_filter, locale, &mut rows);
    }

    let show_wsl = matches!(sub_tab, AppsSubTab::All | AppsSubTab::Wsl)
        && matches!(provider_filter, None | Some("wsl"));
    if show_wsl {
        push_wsl_app_rows(results, &needle, locale, &mut rows);
    }

    let show_unmanaged = matches!(sub_tab, AppsSubTab::All | AppsSubTab::Unmanaged)
        && matches!(provider_filter, None | Some(NO_SOURCE_PROVIDER));
    if show_unmanaged {
        push_unmanaged_rows(results, &needle, locale, &mut rows);
    }

    rows
}
