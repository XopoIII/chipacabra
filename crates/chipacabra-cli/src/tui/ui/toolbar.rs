//! Top workspace toolbar (title, search box, provider filter, group mode) and alert banners.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::tui::app::{App, NO_SOURCE_PROVIDER};
use crate::tui::i18n::{t, t_fmt};
use crate::tui::model::{GroupMode, HitMap, HitTarget, Section};

/// Draws the 1-line workspace toolbar with search, provider filter and grouping pills.
pub(super) fn draw_toolbar(frame: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
    let theme = app.theme();
    let locale = app.locale();
    let title = t(locale, app.section().title_key());

    let mut spans = vec![Span::styled(format!(" {title} "), theme.strong())];
    let mut x = area
        .x
        .saturating_add(crate::tui::format::display_width(&format!(" {title} ")));

    // Search pill
    let search_text = if app.filter_editing() {
        format!(" / {}_ ", app.filter())
    } else if !app.filter().is_empty() {
        format!(" / {} [Esc] ", app.filter())
    } else {
        format!(" {} ", t(locale, "toolbar.searchHint"))
    };
    let search_w = crate::tui::format::display_width(&search_text);
    hits.push(Rect::new(x, area.y, search_w, 1), HitTarget::Search);
    x = x.saturating_add(search_w + 1);
    let search_style = if app.filter_editing() {
        Style::new()
            .fg(theme.on_accent)
            .bg(theme.warn)
            .add_modifier(Modifier::BOLD)
    } else if !app.filter().is_empty() {
        theme.pill_active()
    } else {
        theme.pill_muted()
    };
    spans.push(Span::styled(search_text, search_style));
    spans.push(Span::raw(" "));

    // Provider filter pill (Updates, System & Apps)
    if matches!(
        app.section(),
        Section::Updates | Section::System | Section::Apps
    ) && app.available_providers().len() > 1
    {
        let label = match app.provider_filter() {
            None => format!(" {} ", t(locale, "toolbar.providerAll")),
            Some(NO_SOURCE_PROVIDER) => format!(
                " {}: {} ",
                t(locale, "toolbar.providerPrefix"),
                t(locale, "apps.subUnmanaged")
            ),
            Some("wsl") => format!(" {}: WSL2 ", t(locale, "toolbar.providerPrefix")),
            Some(provider) => format!(" {}: {provider} ", t(locale, "toolbar.providerPrefix")),
        };
        let width = crate::tui::format::display_width(&label);
        hits.push(Rect::new(x, area.y, width, 1), HitTarget::ProviderFilter);
        x = x.saturating_add(width + 1);
        let style = if app.provider_filter().is_some() {
            theme.pill_active()
        } else {
            theme.pill_muted()
        };
        spans.push(Span::styled(label, style));
        spans.push(Span::raw(" "));
    }

    // Group mode toggle (Updates & System)
    if matches!(app.section(), Section::Updates | Section::System) {
        let label = match app.group_mode() {
            GroupMode::Flat => format!(" {} ", t(locale, "toolbar.groupFlat")),
            GroupMode::ByProvider => format!(" {} ", t(locale, "toolbar.groupProvider")),
        };
        let width = crate::tui::format::display_width(&label);
        hits.push(Rect::new(x, area.y, width, 1), HitTarget::GroupToggle);
        x = x.saturating_add(width + 1);
        let style = if app.group_mode() == GroupMode::ByProvider {
            theme.pill_active()
        } else {
            theme.pill_muted()
        };
        spans.push(Span::styled(label, style));
        spans.push(Span::raw(" "));
    }

    // Refresh pill
    let refresh_label = " ↻ r ";
    let refresh_w = crate::tui::format::display_width(refresh_label);
    hits.push(Rect::new(x, area.y, refresh_w, 1), HitTarget::Refresh);
    spans.push(Span::styled(refresh_label, theme.pill_muted()));

    frame.render_widget(
        Paragraph::new(Line::from(spans)).style(theme.surface_style()),
        area,
    );
}

/// Returns the highest-priority contextual alert banner, if any.
pub(super) fn active_banner(app: &App) -> Option<(String, bool)> {
    let locale = app.locale();
    if !app.blockers().is_empty() {
        let list = chipacabra_core::blockers::describe(app.blockers());
        return Some((t_fmt(locale, "banner.blockers", &[("list", &list)]), false));
    }
    if !app.failed_updates().is_empty() {
        let n = app.failed_updates().len().to_string();
        return Some((t_fmt(locale, "banner.failedUpdates", &[("n", &n)]), true));
    }
    if !app.failed_operations().is_empty() {
        let n = app.failed_operations().len().to_string();
        return Some((t_fmt(locale, "banner.failedOperations", &[("n", &n)]), true));
    }
    if !app.errors().is_empty() {
        let n = app.errors().len().to_string();
        return Some((t_fmt(locale, "banner.providerErrors", &[("n", &n)]), true));
    }
    if let Some(error) = app.results().sync_error.as_deref() {
        let short = error.replace('\n', "; ");
        return Some((
            t_fmt(locale, "banner.syncError", &[("error", &short)]),
            false,
        ));
    }
    if let Some(update) = app.available_self_update() {
        let version = format!("v{}", update.version());
        return Some((
            t_fmt(locale, "banner.selfUpdate", &[("version", &version)]),
            false,
        ));
    }
    if let Some(batch) = app.interrupted() {
        let done = batch.completed.to_string();
        let total = batch.total.to_string();
        return Some((
            t_fmt(
                locale,
                "banner.interrupted",
                &[("kind", &batch.kind), ("done", &done), ("total", &total)],
            ),
            false,
        ));
    }
    if let Some(error) = app.mouse_error() {
        let short = error.replace('\n', "; ");
        return Some((
            t_fmt(locale, "banner.mouseUnavailable", &[("error", &short)]),
            true,
        ));
    }
    None
}

/// Renders one contextual alert banner line.
pub(super) fn draw_banner(frame: &mut Frame, area: Rect, app: &App, text: &str, is_error: bool) {
    let theme = app.theme();
    let color = if is_error { theme.danger } else { theme.warn };
    let icon = if is_error { " ✗ " } else { " ▲ " };
    let line = Line::from(vec![
        Span::styled(icon, Style::new().fg(color).add_modifier(Modifier::BOLD)),
        Span::styled(text.to_owned(), Style::new().fg(color)),
    ]);
    frame.render_widget(Paragraph::new(line).style(theme.surface_style()), area);
}
