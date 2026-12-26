//! Canonical pixel-art Chupacabra brand mark and multi-surface renderers.
//!
//! One `13×12` semantic pixel grid drives every surface of `chipacabra`:
//! desktop app icons (`.svg`, `.png`, `.icns`, `.ico`), live runtime RGBA
//! tray, Dock, and window icons, GUI SVG badges, TUI half-block widgets, and
//! CLI banners. Platform layouts follow current 2026 HIG safe areas for
//! macOS (824×824 squircle on 1024×1024, ~15pt menu bar glyph), Windows 11,
//! and Linux Freedesktop/GNOME.

mod render;

pub use render::{
    render_ansi_banner, render_app_icon_svg, render_badge_rgba, render_compact_svg,
    render_tray_rgba,
};

/// Width of the canonical pixel-art mascot in logical pixels.
pub const WIDTH: usize = 13;
/// Height of the canonical pixel-art mascot in logical pixels (even for half-blocks).
pub const HEIGHT: usize = 12;
/// Logical square canvas size used to frame compact `16×16` SVGs.
pub const CANVAS: usize = 16;
/// Horizontal pixel offset centering the `13×12` mascot inside the `16×16` canvas.
pub const OFFSET_X: usize = 1;
/// Vertical pixel offset centering the `13×12` mascot inside the `16×16` canvas.
pub const OFFSET_Y: usize = 2;

/// Semantic role of one logical pixel in the mascot sprite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pixel {
    /// Transparent background pixel.
    Empty,
    /// Main head, dorsal spikes, snout, and neck silhouette.
    Body,
    /// Glowing eye pixel (transparent cutout in monochrome mode).
    Eye,
    /// Prominent fang pixel under the upper jaw.
    Fang,
}

/// 8-bit sRGB color triplet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// Formats the color as a lowercase `#rrggbb` hex string.
    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }
}

/// Full-color palette for the pixel-art Chupacabra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// Rounded-square tile background color for app/window badges.
    pub tile_bg: Rgb,
    /// Main head and dorsal spike color.
    pub body: Rgb,
    /// Contrasting glowing eye color.
    pub eye: Rgb,
    /// Crisp fang highlight color.
    pub fang: Rgb,
}

/// Platform safe-area layout for badged app/Dock/window icons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadgeLayout {
    /// Apple HIG macOS icon grid (`824×824` squircle on `1024×1024`, ~10% outer margin).
    MacOsDock,
    /// Windows 11 & Linux Freedesktop/GNOME icon grid (`896×896` / `112×112` on `128×128`).
    Standard,
}

/// User-selectable icon color preset persisted in `gui-settings.json`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum IconColor {
    /// Theme-adaptive monochrome everywhere (white on dark, black on light,
    /// native macOS menu bar template).
    #[default]
    Auto,
    /// Mint-teal body (`#38d9a9`) with glowing coral-red eye (`#ff6b57`).
    Mint,
    /// Warm coral body (`#e06c58`) with glowing cyan eye (`#56b6c2`).
    Coral,
    /// Electric blue body (`#61afef`) with glowing amber eye (`#e5c07b`).
    Blue,
}

impl IconColor {
    /// All selectable presets in UI cycle order.
    pub const ALL: [Self; 4] = [Self::Auto, Self::Mint, Self::Coral, Self::Blue];

    /// Stable settings key persisted in `gui-settings.json`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Mint => "mint",
            Self::Coral => "coral",
            Self::Blue => "blue",
        }
    }

    /// Parses a persisted settings key, falling back to [`Self::Auto`].
    ///
    /// Legacy `"mono"` / `"monochrome"` values map to [`Self::Auto`].
    pub fn from_key(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "mint" => Self::Mint,
            "coral" => Self::Coral,
            "blue" => Self::Blue,
            _ => Self::Auto,
        }
    }

    /// Next preset in cycle order.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Auto => Self::Mint,
            Self::Mint => Self::Coral,
            Self::Coral => Self::Blue,
            Self::Blue => Self::Auto,
        }
    }

    /// Whether this preset renders as theme-adaptive monochrome.
    pub const fn is_monochrome(self) -> bool {
        matches!(self, Self::Auto)
    }

    /// Returns the concrete color palette (`Auto` falls back to Mint when a
    /// static colored asset is requested).
    pub const fn palette(self) -> Palette {
        match self {
            Self::Auto | Self::Mint => Palette {
                tile_bg: Rgb(0x1e, 0x22, 0x2a),
                body: Rgb(0x38, 0xd9, 0xa9),
                eye: Rgb(0xff, 0x6b, 0x57),
                fang: Rgb(0xee, 0xf2, 0xf7),
            },
            Self::Coral => Palette {
                tile_bg: Rgb(0x1e, 0x22, 0x2a),
                body: Rgb(0xe0, 0x6c, 0x58),
                eye: Rgb(0x56, 0xb6, 0xc2),
                fang: Rgb(0xfa, 0xfa, 0xfa),
            },
            Self::Blue => Palette {
                tile_bg: Rgb(0x1e, 0x22, 0x2a),
                body: Rgb(0x61, 0xaf, 0xef),
                eye: Rgb(0xe5, 0xc0, 0x7b),
                fang: Rgb(0xee, 0xf2, 0xf7),
            },
        }
    }

    /// Resolves how the system tray icon should be rendered on the current platform.
    ///
    /// Returns `(mode, macos_template)`. On macOS, `Auto` uses a black template
    /// silhouette so macOS automatically switches white/black for the menu bar.
    pub const fn resolve_tray(self, is_macos: bool, dark_surface: bool) -> (RenderMode, bool) {
        match self {
            Self::Auto if is_macos => (
                RenderMode::Monochrome {
                    ink: Rgb(0x00, 0x00, 0x00),
                    badge_bg: Rgb(0x1e, 0x22, 0x2a),
                },
                true,
            ),
            Self::Auto => (RenderMode::monochrome_for_surface(dark_surface), false),
            Self::Mint | Self::Coral | Self::Blue => (RenderMode::Color(self.palette()), false),
        }
    }

    /// Resolves how a badged app, Dock, or window icon should be rendered.
    pub const fn resolve_badge(self, dark_surface: bool) -> RenderMode {
        match self {
            Self::Auto => RenderMode::monochrome_for_surface(dark_surface),
            Self::Mint | Self::Coral | Self::Blue => RenderMode::Color(self.palette()),
        }
    }
}

/// Concrete color mode used when rasterizing or exporting the mascot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderMode {
    /// Full-color palette with distinct body, glowing eye, and fang.
    Color(Palette),
    /// Single-color silhouette where the eye is carved out as transparency.
    Monochrome {
        /// Foreground ink color for the silhouette.
        ink: Rgb,
        /// Rounded-square badge fill when rendering a badged tile.
        badge_bg: Rgb,
    },
}

impl RenderMode {
    /// High-contrast monochrome ink and badge fill matched to a dark or light surface.
    pub const fn monochrome_for_surface(dark_surface: bool) -> Self {
        if dark_surface {
            Self::Monochrome {
                ink: Rgb(0xee, 0xf2, 0xf7),
                badge_bg: Rgb(0x1e, 0x22, 0x2a),
            }
        } else {
            Self::Monochrome {
                ink: Rgb(0x23, 0x25, 0x2c),
                badge_bg: Rgb(0xf2, 0xf3, 0xf6),
            }
        }
    }
}

/// Canonical `13×12` Ultra-Minimal Chupacabra side-profile sprite.
const GRID: [&[u8; WIDTH]; HEIGHT] = [
    b".###.........",
    b"..###........",
    b"..#######....",
    b"...########..",
    b".######EE###.",
    b"#######EE####",
    b"..###########",
    b"...#########.",
    b".#######..F..",
    b"########.....",
    b"..######.....",
    b"..######.....",
];

/// Returns the semantic [`Pixel`] at `(x, y)`, or [`Pixel::Empty`] out of bounds.
pub const fn pixel_at(x: usize, y: usize) -> Pixel {
    if x >= WIDTH || y >= HEIGHT {
        return Pixel::Empty;
    }
    match GRID[y][x] {
        b'#' => Pixel::Body,
        b'E' => Pixel::Eye,
        b'F' => Pixel::Fang,
        _ => Pixel::Empty,
    }
}

/// Pairs adjacent rows `(2y, 2y + 1)` into 6 rows of 13 half-block cells.
pub fn terminal_rows() -> [[(Pixel, Pixel); WIDTH]; HEIGHT / 2] {
    let mut rows = [[(Pixel::Empty, Pixel::Empty); WIDTH]; HEIGHT / 2];
    for (pair_idx, row) in rows.iter_mut().enumerate() {
        let top_y = pair_idx * 2;
        let bot_y = top_y + 1;
        for (x, cell) in row.iter_mut().enumerate() {
            *cell = (pixel_at(x, top_y), pixel_at(x, bot_y));
        }
    }
    rows
}

/// Maps a semantic pixel to an RGB color under `mode`, or `None` when transparent.
pub(super) const fn pixel_rgb(pixel: Pixel, mode: RenderMode) -> Option<Rgb> {
    match (pixel, mode) {
        (Pixel::Empty, _) | (Pixel::Eye, RenderMode::Monochrome { .. }) => None,
        (Pixel::Body, RenderMode::Color(p)) => Some(p.body),
        (Pixel::Eye, RenderMode::Color(p)) => Some(p.eye),
        (Pixel::Fang, RenderMode::Color(p)) => Some(p.fang),
        (Pixel::Body | Pixel::Fang, RenderMode::Monochrome { ink, .. }) => Some(ink),
    }
}
