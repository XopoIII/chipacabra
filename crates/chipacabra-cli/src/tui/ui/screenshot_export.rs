//! Headless ratatui frame exporter for reproducible TUI screenshots.
//!
//! Renders real `ui::draw` frames across locales (`en`, `ru`, `zh`) and themes
//! (`OneDark`, `OneLight`) into a JSON file when run via:
//! `TUI_SCREENSHOT_OUT=/path/to/frames.json cargo test -p chipacabra-cli export_tui_screenshot_frames -- --ignored --nocapture`

mod fixtures;

use std::path::PathBuf;

use chipacabra_app::settings::SyncInfo;
use chipacabra_core::automation::ScheduleStatus;
use chipacabra_core::config::Profile;
use chipacabra_core::github_device::GithubStatus;
use chipacabra_core::gui_settings::LastSync;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::style::{Color, Modifier};
use ratatui::widgets::TableState;

use super::draw;
use crate::tui::app::App;
use crate::tui::i18n::Locale;
use crate::tui::model::{AppsSubTab, CleanupSubTab, GroupMode, HitMap, Section};
use crate::tui::theme::ThemeMode;

const COLS: u16 = 140;
const ROWS: u16 = 36;

fn color_hex(color: Color, default_hex: &str) -> String {
    match color {
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        Color::Reset => default_hex.to_owned(),
        Color::Black => "#181a1f".to_owned(),
        Color::Red | Color::LightRed => "#e06c75".to_owned(),
        Color::Green | Color::LightGreen => "#98c379".to_owned(),
        Color::Yellow | Color::LightYellow => "#e5c07b".to_owned(),
        Color::Blue | Color::LightBlue => "#61afef".to_owned(),
        Color::Magenta | Color::LightMagenta => "#c678dd".to_owned(),
        Color::Cyan | Color::LightCyan => "#56b6c2".to_owned(),
        Color::Gray => "#abb2bf".to_owned(),
        Color::DarkGray => "#5c6370".to_owned(),
        Color::White => "#d7dae0".to_owned(),
        Color::Indexed(idx) => format!("#{idx:02x}{idx:02x}{idx:02x}"),
    }
}

fn render_frame_json(app: &App, theme: ThemeMode) -> serde_json::Value {
    let mut terminal = Terminal::new(TestBackend::new(COLS, ROWS)).expect("terminal");
    let mut state = TableState::default();
    let visible = app.visible_count();
    state.select((visible > 0).then_some(app.cursor().min(visible.saturating_sub(1))));
    let mut hits = HitMap::default();
    terminal
        .draw(|frame| draw(frame, app, &mut state, &mut hits))
        .expect("draw");

    let (default_fg, default_bg) = match theme {
        ThemeMode::OneLight => ("#383a42", "#efeef0"),
        ThemeMode::OneDark | ThemeMode::Terminal => ("#abb2bf", "#21252b"),
    };
    let buf = terminal.backend().buffer();
    let mut rows = Vec::with_capacity(usize::from(ROWS));
    for y in 0..ROWS {
        let mut cells: Vec<serde_json::Value> = Vec::new();
        let mut x = 0u16;
        while x < COLS {
            let cell = &buf[(x, y)];
            let mut fg = color_hex(cell.fg, default_fg);
            let mut bg = color_hex(cell.bg, default_bg);
            if cell.modifier.contains(Modifier::REVERSED) {
                std::mem::swap(&mut fg, &mut bg);
            }
            let bold = cell.modifier.contains(Modifier::BOLD);
            let dim = cell.modifier.contains(Modifier::DIM);
            let sym = cell.symbol();
            let text = if sym.is_empty() { " " } else { sym };
            let width = crate::tui::format::display_width(text).max(1);

            cells.push(serde_json::json!({
                "x": x,
                "w": width,
                "t": text,
                "fg": fg,
                "bg": bg,
                "b": bold,
                "d": dim,
            }));
            x = x.saturating_add(width);
        }
        rows.push(cells);
    }

    serde_json::json!({
        "cols": COLS,
        "rows": ROWS,
        "bg": default_bg,
        "fg": default_fg,
        "lines": rows,
    })
}

#[test]
#[ignore = "run explicitly by scripts/gen-screenshots.mjs to export TUI frames"]
#[expect(
    clippy::too_many_lines,
    reason = "Screenshot sequence for EN/RU/ZH and themes"
)]
fn export_tui_screenshot_frames() {
    let out_path = std::env::var("TUI_SCREENSHOT_OUT")
        .expect("set TUI_SCREENSHOT_OUT to destination JSON path");

    let mut app = App::new(Profile::default(), PathBuf::from("apps.toml"));
    app.seed_screenshot_state(
        fixtures::demo_results(),
        fixtures::demo_maintenance(),
        fixtures::demo_doctor(),
        fixtures::demo_quarantine(),
        fixtures::demo_history(),
    );

    let locales = [("en", Locale::En), ("ru", Locale::Ru), ("zh", Locale::Zh)];
    let mut frames = serde_json::Map::new();

    for (lang, locale) in locales {
        let mut lang_map = serde_json::Map::new();

        app.set_screenshot_theme_locale(ThemeMode::OneDark, locale);
        app.set_screenshot_view(
            Section::Updates,
            AppsSubTab::All,
            CleanupSubTab::Leftovers,
            GroupMode::Flat,
            1,
        );
        app.set_screenshot_selected_updates(vec![
            "winget:Microsoft.VisualStudioCode".to_owned(),
            "github:BurntSushi/ripgrep".to_owned(),
        ]);
        lang_map.insert(
            "tui-overview-dark".to_owned(),
            render_frame_json(&app, ThemeMode::OneDark),
        );

        app.set_screenshot_theme_locale(ThemeMode::OneLight, locale);
        lang_map.insert(
            "tui-overview-light".to_owned(),
            render_frame_json(&app, ThemeMode::OneLight),
        );

        app.set_screenshot_theme_locale(ThemeMode::OneDark, locale);
        app.set_screenshot_view(
            Section::Cleanup,
            AppsSubTab::All,
            CleanupSubTab::Leftovers,
            GroupMode::Flat,
            0,
        );
        app.set_screenshot_selected_leftovers(vec![
            "leftover:orphaned-app-1".to_owned(),
            "leftover:shortcut-1".to_owned(),
            "leftover:autostart-1".to_owned(),
        ]);
        lang_map.insert(
            "tui-cleanup".to_owned(),
            render_frame_json(&app, ThemeMode::OneDark),
        );

        app.set_screenshot_theme_locale(ThemeMode::OneDark, locale);
        app.set_screenshot_view(
            Section::Apps,
            AppsSubTab::All,
            CleanupSubTab::Leftovers,
            GroupMode::Flat,
            0,
        );
        lang_map.insert(
            "tui-apps".to_owned(),
            render_frame_json(&app, ThemeMode::OneDark),
        );

        app.set_screenshot_theme_locale(ThemeMode::OneDark, locale);
        app.set_screenshot_view(
            Section::Updates,
            AppsSubTab::All,
            CleanupSubTab::Leftovers,
            GroupMode::Flat,
            0,
        );
        app.open_screenshot_settings(
            GithubStatus {
                authenticated: true,
                login: Some("xopoiii".to_owned()),
                source: Some("Keychain".to_owned()),
                rate_limit: Some(5000),
                remaining: Some(4972),
                reset_at: Some(1_766_483_600),
                error: None,
            },
            SyncInfo {
                gist_id: Some("a8c4e91f2b0d73c1e5".to_owned()),
                last_sync: Some(LastSync {
                    at: 1_766_479_200,
                    added: 2,
                    updated: 1,
                    removed: 0,
                    rules: 14,
                }),
            },
            ScheduleStatus {
                enabled: true,
                detail: "daily at 09:00 (notify)".to_owned(),
            },
        );
        lang_map.insert(
            "tui-settings".to_owned(),
            render_frame_json(&app, ThemeMode::OneDark),
        );

        frames.insert(lang.to_owned(), serde_json::Value::Object(lang_map));
    }

    let json = serde_json::to_string(&frames).expect("serialize frames");
    std::fs::write(&out_path, json).expect("write frames json");
}
