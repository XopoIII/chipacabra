//! RGBA, SVG, and ANSI terminal renderers for the canonical pixel mascot.

use std::fmt::Write as _;

use super::{
    BadgeLayout, HEIGHT, IconColor, OFFSET_X, OFFSET_Y, Palette, Pixel, RenderMode, Rgb, WIDTH,
    pixel_at, pixel_rgb, terminal_rows,
};

/// Returns whether `(px, py)` falls inside an inset rounded rectangle.
fn inside_inset_rounded_rect(px: u32, py: u32, margin: u32, tile_side: u32, radius: u32) -> bool {
    if px < margin || py < margin || px >= margin + tile_side || py >= margin + tile_side {
        return false;
    }
    let lx = px - margin;
    let ly = py - margin;
    if radius == 0 {
        return true;
    }
    let dx = if lx < radius {
        radius - lx - 1
    } else if lx >= tile_side.saturating_sub(radius) {
        lx - (tile_side - radius)
    } else {
        0
    };
    let dy = if ly < radius {
        radius - ly - 1
    } else if ly >= tile_side.saturating_sub(radius) {
        ly - (tile_side - radius)
    } else {
        0
    };
    (dx * dx + dy * dy) <= radius * radius
}

/// Renders a platform-aligned badged app, Dock, or window icon into `size × size` RGBA.
///
/// - [`BadgeLayout::MacOsDock`]: Apple HIG `824/1024` squircle (~10% outer margin),
///   matching native macOS Dock icon scale.
/// - [`BadgeLayout::Standard`]: Windows 11 & Linux GNOME/Freedesktop `896/1024`
///   (`112/128`) tile with crisp integer pixel blocks.
pub fn render_badge_rgba(size: u32, layout: BadgeLayout, mode: RenderMode) -> Vec<u8> {
    let side = size.max(16);
    let mut buf = vec![0_u8; (side as usize) * (side as usize) * 4];
    let bg_rgb = match mode {
        RenderMode::Color(p) => p.tile_bg,
        RenderMode::Monochrome { badge_bg, .. } => badge_bg,
    };

    let (margin, radius_pct, cell_divisor) = match layout {
        BadgeLayout::MacOsDock => ((side * 100 + 512) / 1024, 225_u32, 23_u32),
        BadgeLayout::Standard => ((side * 64 + 512) / 1024, 210_u32, 21_u32),
    };
    let tile_side = side.saturating_sub(margin * 2).max(1);
    let radius = (tile_side * radius_pct) / 1000;

    for py in 0..side {
        for px in 0..side {
            if inside_inset_rounded_rect(px, py, margin, tile_side, radius) {
                write_rgba(&mut buf, side, px, py, bg_rgb);
            }
        }
    }

    let scale = (side / cell_divisor).max(1);
    let art_w = scale * WIDTH as u32;
    let art_h = scale * HEIGHT as u32;
    let origin_x = side.saturating_sub(art_w) / 2;
    let origin_y = side.saturating_sub(art_h) / 2;
    paint_mascot(&mut buf, side, origin_x, origin_y, scale, mode);
    buf
}

/// Renders a platform-aligned transparent system tray / menu bar RGBA icon.
///
/// Returns `(rgba_bytes, side_px)`:
/// - **macOS** (`is_macos = true`): `52×52` px with `39×36` px centered sprite
///   (`scale = 3`), which macOS `NSStatusItem` (`MAX_ICON_HEIGHT = 22pt`) displays
///   at `15.2pt × 16.5pt` — matching native menu bar icons.
/// - **Windows / Linux** (`is_macos = false`): `32×32` px with `26×24` px centered
///   sprite (`scale = 2`), leaving a clean `3–4px` (~10–12%) safe border.
pub fn render_tray_rgba(is_macos: bool, mode: RenderMode) -> (Vec<u8>, u32) {
    let (side, scale) = if is_macos {
        (52_u32, 3_u32)
    } else {
        (32_u32, 2_u32)
    };
    let mut buf = vec![0_u8; (side as usize) * (side as usize) * 4];
    let art_w = scale * WIDTH as u32;
    let art_h = scale * HEIGHT as u32;
    let origin_x = side.saturating_sub(art_w) / 2;
    let origin_y = side.saturating_sub(art_h) / 2;
    paint_mascot(&mut buf, side, origin_x, origin_y, scale, mode);
    (buf, side)
}

fn paint_mascot(
    buf: &mut [u8],
    side: u32,
    origin_x: u32,
    origin_y: u32,
    scale: u32,
    mode: RenderMode,
) {
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let Some(rgb) = pixel_rgb(pixel_at(x, y), mode) else {
                continue;
            };
            let base_x = origin_x + (x as u32) * scale;
            let base_y = origin_y + (y as u32) * scale;
            paint_block(buf, side, base_x, base_y, scale, rgb);
        }
    }
}

fn paint_block(buf: &mut [u8], side: u32, base_x: u32, base_y: u32, scale: u32, rgb: Rgb) {
    for dy in 0..scale {
        let py = base_y + dy;
        if py >= side {
            continue;
        }
        for dx in 0..scale {
            let px = base_x + dx;
            if px < side {
                write_rgba(buf, side, px, py, rgb);
            }
        }
    }
}

fn write_rgba(buf: &mut [u8], side: u32, x: u32, y: u32, rgb: Rgb) {
    let idx = ((y as usize) * (side as usize) + (x as usize)) * 4;
    if let Some(slot) = buf.get_mut(idx..idx + 4) {
        slot[0] = rgb.0;
        slot[1] = rgb.1;
        slot[2] = rgb.2;
        slot[3] = 0xff;
    }
}

/// Renders a crisp `1024×1024` desktop app icon SVG matching the requested platform layout.
///
/// - [`BadgeLayout::MacOsDock`]: `824×824` squircle (`x=100, rx=186`) with `44×44` cells.
/// - [`BadgeLayout::Standard`]: `896×896` tile (`x=64, rx=188`) with `48×48` cells.
pub fn render_app_icon_svg(layout: BadgeLayout, mode: RenderMode) -> String {
    let bg = match mode {
        RenderMode::Color(p) => p.tile_bg.hex(),
        RenderMode::Monochrome { badge_bg, .. } => badge_bg.hex(),
    };
    let (margin, tile, rx, cell) = match layout {
        BadgeLayout::MacOsDock => (100_usize, 824_usize, 186_usize, 44_usize),
        BadgeLayout::Standard => (64_usize, 896_usize, 188_usize, 48_usize),
    };
    let origin_x = (1024 - WIDTH * cell) / 2;
    let origin_y = (1024 - HEIGHT * cell) / 2;

    let mut svg = String::from(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1024\" height=\"1024\" viewBox=\"0 0 1024 1024\">\n",
    );
    let _ = writeln!(
        svg,
        "  <rect x=\"{margin}\" y=\"{margin}\" width=\"{tile}\" height=\"{tile}\" rx=\"{rx}\" fill=\"{bg}\"/>"
    );
    svg.push_str("  <g shape-rendering=\"crispEdges\">\n");
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let Some(rgb) = pixel_rgb(pixel_at(x, y), mode) else {
                continue;
            };
            let px = origin_x + x * cell;
            let py = origin_y + y * cell;
            let _ = writeln!(
                svg,
                "    <rect x=\"{px}\" y=\"{py}\" width=\"{cell}\" height=\"{cell}\" fill=\"{}\"/>",
                rgb.hex()
            );
        }
    }
    svg.push_str("  </g>\n</svg>\n");
    svg
}

/// Renders a compact `16×16` logical SVG (for favicons, navbar logos, and web marks).
pub fn render_compact_svg(badge: bool, mode: RenderMode) -> String {
    let mut svg =
        String::from("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 16 16\">\n");
    if badge {
        let bg = match mode {
            RenderMode::Color(p) => p.tile_bg.hex(),
            RenderMode::Monochrome { badge_bg, .. } => badge_bg.hex(),
        };
        let _ = writeln!(
            svg,
            "  <rect x=\"0\" y=\"0\" width=\"16\" height=\"16\" rx=\"3.2\" fill=\"{bg}\"/>"
        );
    }
    svg.push_str("  <g shape-rendering=\"crispEdges\">\n");
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let Some(rgb) = pixel_rgb(pixel_at(x, y), mode) else {
                continue;
            };
            let px = x + OFFSET_X;
            let py = y + OFFSET_Y;
            let _ = writeln!(
                svg,
                "    <rect x=\"{px}\" y=\"{py}\" width=\"1\" height=\"1\" fill=\"{}\"/>",
                rgb.hex()
            );
        }
    }
    svg.push_str("  </g>\n</svg>\n");
    svg
}

/// Renders a 6-row Unicode half-block terminal banner beside `chipacabra v{version}`.
///
/// `IconColor::Auto` renders clean theme-adaptive monochrome half-blocks;
/// `Mint`, `Coral`, and `Blue` render truecolor ANSI when `allow_color` is true.
pub fn render_ansi_banner(
    version: &str,
    subtitle: &str,
    color: IconColor,
    allow_color: bool,
) -> String {
    let use_rgb = allow_color && !color.is_monochrome();
    let palette = color.palette();
    let rows = terminal_rows();
    let mut out = String::new();
    let version_line = format!("chipacabra v{version}");

    for (idx, row) in rows.iter().enumerate() {
        render_ansi_row(&mut out, row, use_rgb.then_some(palette), allow_color);
        match idx {
            1 => {
                if allow_color {
                    let _ = write!(out, "  \x1b[1m{version_line}\x1b[0m");
                } else {
                    let _ = write!(out, "  {version_line}");
                }
            }
            2 => {
                if allow_color {
                    let _ = write!(out, "  \x1b[2m{subtitle}\x1b[0m");
                } else {
                    let _ = write!(out, "  {subtitle}");
                }
            }
            _ => {}
        }
        out.push('\n');
    }
    out
}

fn render_ansi_row(
    out: &mut String,
    row: &[(Pixel, Pixel); WIDTH],
    palette: Option<Palette>,
    allow_color: bool,
) {
    let mode = match palette {
        Some(p) => RenderMode::Color(p),
        None => RenderMode::Monochrome {
            ink: Rgb(0xff, 0xff, 0xff),
            badge_bg: Rgb(0, 0, 0),
        },
    };
    let mut active_escape = false;
    for &(top, bot) in row {
        let top_rgb = pixel_rgb(top, mode);
        let bot_rgb = pixel_rgb(bot, mode);
        match (palette.is_some(), allow_color, top_rgb, bot_rgb) {
            (_, _, None, None) => {
                if active_escape {
                    out.push_str("\x1b[0m");
                    active_escape = false;
                }
                out.push(' ');
            }
            (false, _, Some(_), None) => {
                if active_escape {
                    out.push_str("\x1b[0m");
                    active_escape = false;
                }
                out.push('▀');
            }
            (false, _, None, Some(_)) => {
                if active_escape {
                    out.push_str("\x1b[0m");
                    active_escape = false;
                }
                out.push('▄');
            }
            (false, false, Some(_), Some(_)) => out.push('█'),
            (false, true, Some(_), Some(_)) => {
                out.push_str("\x1b[7m ");
                active_escape = true;
            }
            (true, _, Some(t), None) => {
                let _ = write!(out, "\x1b[0;38;2;{};{};{}m▀", t.0, t.1, t.2);
                active_escape = true;
            }
            (true, _, None, Some(b)) => {
                let _ = write!(out, "\x1b[0;38;2;{};{};{}m▄", b.0, b.1, b.2);
                active_escape = true;
            }
            (true, _, Some(t), Some(b)) if t == b => {
                let _ = write!(out, "\x1b[0;48;2;{};{};{}m ", t.0, t.1, t.2);
                active_escape = true;
            }
            (true, _, Some(t), Some(b)) => {
                let _ = write!(
                    out,
                    "\x1b[0;38;2;{};{};{};48;2;{};{};{}m▀",
                    t.0, t.1, t.2, b.0, b.1, b.2
                );
                active_escape = true;
            }
        }
    }
    if active_escape {
        out.push_str("\x1b[0m");
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BadgeLayout, HEIGHT, IconColor, Pixel, RenderMode, Rgb, WIDTH, pixel_at,
        render_ansi_banner, render_app_icon_svg, render_badge_rgba, render_compact_svg,
        render_tray_rgba, terminal_rows,
    };

    #[test]
    fn icon_color_round_trips_and_cycles() {
        for color in IconColor::ALL {
            assert_eq!(IconColor::from_key(color.as_str()), color);
        }
        assert_eq!(IconColor::from_key("mono"), IconColor::Auto);
        assert_eq!(IconColor::from_key("monochrome"), IconColor::Auto);
        assert_eq!(IconColor::from_key("unknown"), IconColor::Auto);
        assert_eq!(IconColor::Auto.next().next().next().next(), IconColor::Auto);
        assert!(IconColor::Auto.is_monochrome());
        assert!(!IconColor::Mint.is_monochrome());
    }

    #[test]
    fn grid_contains_eye_and_fang_and_pairs_cleanly() {
        assert_eq!(pixel_at(7, 4), Pixel::Eye);
        assert_eq!(pixel_at(8, 5), Pixel::Eye);
        assert_eq!(pixel_at(10, 8), Pixel::Fang);
        assert_eq!(pixel_at(WIDTH, HEIGHT), Pixel::Empty);

        let rows = terminal_rows();
        assert_eq!(rows.len(), 6);
        assert_eq!(rows[0].len(), WIDTH);
    }

    #[test]
    fn tray_and_badge_rgba_match_platform_hig_sizes() {
        let mode = RenderMode::Monochrome {
            ink: Rgb(0xff, 0xff, 0xff),
            badge_bg: Rgb(0, 0, 0),
        };
        let (mac_tray, mac_side) = render_tray_rgba(true, mode);
        assert_eq!(mac_side, 52);
        assert_eq!(mac_tray.len(), 52 * 52 * 4);

        let (win_tray, win_side) = render_tray_rgba(false, mode);
        assert_eq!(win_side, 32);
        assert_eq!(win_tray.len(), 32 * 32 * 4);
        let eye_x = 3 + 7 * 2;
        let eye_y = 4 + 4 * 2;
        assert_eq!(win_tray[(eye_y * 32 + eye_x) * 4 + 3], 0);
        let body_x = 3 + 5 * 2;
        assert_eq!(win_tray[(eye_y * 32 + body_x) * 4 + 3], 0xff);

        let mac_dock = render_badge_rgba(
            256,
            BadgeLayout::MacOsDock,
            IconColor::Auto.resolve_badge(true),
        );
        assert_eq!(mac_dock.len(), 256 * 256 * 4);
        // Outer corner (0, 0) and Apple HIG 100/1024 margin must stay transparent.
        assert_eq!(mac_dock[3], 0);
        assert_eq!(mac_dock[(10 * 256 + 10) * 4 + 3], 0);
        // Center tile is opaque.
        assert_eq!(mac_dock[(128 * 256 + 128) * 4 + 3], 0xff);
    }

    #[test]
    fn svg_and_terminal_banner_render_cleanly() {
        let mac_svg = render_app_icon_svg(
            BadgeLayout::MacOsDock,
            RenderMode::Color(IconColor::Mint.palette()),
        );
        assert!(mac_svg.contains("width=\"824\" height=\"824\""));
        assert!(mac_svg.contains("#38d9a9"));

        let std_svg = render_app_icon_svg(
            BadgeLayout::Standard,
            RenderMode::Color(IconColor::Mint.palette()),
        );
        assert!(std_svg.contains("width=\"896\" height=\"896\""));

        let mono_svg = render_compact_svg(false, RenderMode::monochrome_for_surface(false));
        assert!(mono_svg.contains("viewBox=\"0 0 16 16\""));
        assert!(!mono_svg.contains("#ff6b57"));

        let plain_banner = render_ansi_banner("0.22.0", "Personal updater", IconColor::Auto, false);
        assert!(!plain_banner.contains("\x1b["));
        assert!(plain_banner.contains("chipacabra v0.22.0"));

        let auto_banner = render_ansi_banner("0.22.0", "Personal updater", IconColor::Auto, true);
        assert!(auto_banner.contains("\x1b[7m "));
        assert!(!auto_banner.contains('█'));
        assert!(auto_banner.contains("chipacabra v0.22.0"));

        let colored = render_ansi_banner("0.22.0", "Personal updater", IconColor::Coral, true);
        assert!(colored.contains("\x1b[0;48;2;224;108;88m "));
        assert!(!colored.contains('█'));
    }
}
