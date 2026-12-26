//! Half-block pixel-art mascot rendering for the terminal UI.

use chipacabra_core::brand::{IconColor, Pixel, Rgb, WIDTH, terminal_rows};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};

use crate::tui::theme::{Theme, ThemeMode};

/// Converts a core [`Rgb`] triplet into a `ratatui` truecolor [`Color`].
const fn to_rgb(rgb: Rgb) -> Color {
    Color::Rgb(rgb.0, rgb.1, rgb.2)
}

/// Resolves one semantic pixel to a `ratatui` color under the active TUI theme and icon color.
fn resolve_pixel(
    pixel: Pixel,
    mode: ThemeMode,
    icon_color: IconColor,
    theme: Theme,
) -> Option<Color> {
    if icon_color.is_monochrome() {
        return match pixel {
            Pixel::Empty | Pixel::Eye => None,
            Pixel::Body | Pixel::Fang => Some(theme.text_strong),
        };
    }
    if matches!(mode, ThemeMode::Terminal) {
        return match (icon_color, pixel) {
            (_, Pixel::Empty) => None,
            (IconColor::Coral, Pixel::Body) => Some(Color::LightRed),
            (IconColor::Coral, Pixel::Eye) => Some(Color::Cyan),
            (IconColor::Blue, Pixel::Body) => Some(Color::Blue),
            (IconColor::Blue, Pixel::Eye) => Some(Color::Yellow),
            (_, Pixel::Body) => Some(Color::Green),
            (_, Pixel::Eye) => Some(Color::Red),
            (_, Pixel::Fang) => Some(Color::White),
        };
    }
    let palette = icon_color.palette();
    match pixel {
        Pixel::Empty => None,
        Pixel::Body => Some(to_rgb(palette.body)),
        Pixel::Eye => Some(to_rgb(palette.eye)),
        Pixel::Fang => Some(to_rgb(palette.fang)),
    }
}

/// Renders the 6-row Ultra-Minimal Chupacabra pixel sprite centered in `width` columns.
pub(super) fn mascot_lines(
    width: u16,
    mode: ThemeMode,
    icon_color: IconColor,
    theme: Theme,
) -> Vec<Line<'static>> {
    let pad_left = usize::from(width).saturating_sub(WIDTH) / 2;
    let rows = terminal_rows();
    let mut lines = Vec::with_capacity(rows.len());

    for row in &rows {
        let mut spans = Vec::with_capacity(WIDTH + 1);
        if pad_left > 0 {
            spans.push(Span::styled(
                " ".repeat(pad_left),
                Style::new().bg(theme.bg_surface),
            ));
        }
        for &(top, bot) in row {
            let top_c = resolve_pixel(top, mode, icon_color, theme);
            let bot_c = resolve_pixel(bot, mode, icon_color, theme);
            let span = match (top_c, bot_c) {
                (None, None) => Span::styled(" ", Style::new().bg(theme.bg_surface)),
                (Some(t), None) => Span::styled("▀", Style::new().fg(t).bg(theme.bg_surface)),
                (None, Some(b)) => Span::styled("▄", Style::new().fg(b).bg(theme.bg_surface)),
                (Some(t), Some(b)) if t == b => {
                    Span::styled("█", Style::new().fg(t).bg(theme.bg_surface))
                }
                (Some(t), Some(b)) => Span::styled("▀", Style::new().fg(t).bg(b)),
            };
            spans.push(span);
        }
        lines.push(Line::from(spans));
    }

    lines
}
