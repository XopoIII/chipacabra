//! Color themes and semantic styles for the terminal UI.
//!
//! Defaults to `ThemeMode::Terminal` so the TUI blends naturally with the
//! user's terminal palette, while offering `OneDark` and `OneLight` themes
//! matching the desktop GUI's Atom One palettes.

use chipacabra_core::leftovers::LeftoverRisk;
use ratatui::style::{Color, Modifier, Style};

use super::format::VersionBump;

/// Selectable color theme for the TUI.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum ThemeMode {
    /// Inherit the terminal's native background and 16-color ANSI palette.
    #[default]
    Terminal,
    /// Atom One Dark truecolor palette matching the desktop GUI.
    OneDark,
    /// Atom One Light truecolor palette matching the desktop GUI.
    OneLight,
}

impl ThemeMode {
    /// Stable settings key persisted in `gui-settings.json`.
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Terminal => "terminal",
            Self::OneDark => "one-dark",
            Self::OneLight => "one-light",
        }
    }

    /// Parses a persisted theme key, defaulting to [`Self::Terminal`].
    pub(super) fn from_str(value: &str) -> Self {
        match value {
            "one-dark" | "dark" => Self::OneDark,
            "one-light" | "light" => Self::OneLight,
            _ => Self::Terminal,
        }
    }

    /// Next theme in cycle order.
    pub(super) fn next(self) -> Self {
        match self {
            Self::Terminal => Self::OneDark,
            Self::OneDark => Self::OneLight,
            Self::OneLight => Self::Terminal,
        }
    }
}

/// Resolved semantic color palette for one frame.
#[derive(Debug, Clone, Copy)]
pub(super) struct Theme {
    /// Base canvas background (`Reset` for Terminal mode).
    pub bg_base: Color,
    /// Panel / card background.
    pub bg_surface: Color,
    /// Elevated / modal / active pill background.
    pub bg_elevated: Color,
    /// Highlighted row background.
    pub bg_row_focus: Color,
    /// Primary strong text.
    pub text_strong: Color,
    /// Standard body text.
    pub text: Color,
    /// Secondary muted text.
    pub text_muted: Color,
    /// Subtle borders and dividers.
    pub border: Color,
    /// Focused panel border.
    pub border_focus: Color,
    /// Primary brand / selection accent.
    pub accent: Color,
    /// Foreground text painted on top of `accent` backgrounds.
    pub on_accent: Color,
    /// Positive / up-to-date / safe / ok color.
    pub fresh: Color,
    /// Warning / review / major bump color.
    pub warn: Color,
    /// Error / risky / danger color.
    pub danger: Color,
    /// System package manager family color (brew, winget, scoop, choco, etc.).
    pub fam_system: Color,
    /// Ecosystem family color (cargo, npm, pip, pipx, go, gem, nvm).
    pub fam_ecosystem: Color,
    /// GitHub / Sparkle family color.
    pub fam_github: Color,
    /// WSL2 family color.
    pub fam_wsl: Color,
    /// Driver family color.
    pub fam_driver: Color,
}

impl Theme {
    /// Resolves the palette for a [`ThemeMode`].
    pub(super) fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Terminal => Self::terminal(),
            ThemeMode::OneDark => Self::one_dark(),
            ThemeMode::OneLight => Self::one_light(),
        }
    }

    /// Native terminal ANSI palette (zero forced background fills).
    fn terminal() -> Self {
        Self {
            bg_base: Color::Reset,
            bg_surface: Color::Reset,
            bg_elevated: Color::Reset,
            bg_row_focus: Color::DarkGray,
            text_strong: Color::Reset,
            text: Color::Reset,
            text_muted: Color::DarkGray,
            border: Color::DarkGray,
            border_focus: Color::Cyan,
            accent: Color::Cyan,
            on_accent: Color::Black,
            fresh: Color::Green,
            warn: Color::Yellow,
            danger: Color::Red,
            fam_system: Color::Blue,
            fam_ecosystem: Color::Magenta,
            fam_github: Color::Gray,
            fam_wsl: Color::Cyan,
            fam_driver: Color::Yellow,
        }
    }

    /// Atom One Dark palette matching `crates/chipacabra-gui/ui/src/styles.css`.
    fn one_dark() -> Self {
        Self {
            bg_base: Color::Rgb(0x21, 0x25, 0x2b),
            bg_surface: Color::Rgb(0x28, 0x2c, 0x34),
            bg_elevated: Color::Rgb(0x2c, 0x31, 0x3a),
            bg_row_focus: Color::Rgb(0x32, 0x39, 0x46),
            text_strong: Color::Rgb(0xd7, 0xda, 0xe0),
            text: Color::Rgb(0xab, 0xb2, 0xbf),
            text_muted: Color::Rgb(0x84, 0x8b, 0x98),
            border: Color::Rgb(0x3e, 0x44, 0x51),
            border_focus: Color::Rgb(0x61, 0xaf, 0xef),
            accent: Color::Rgb(0x61, 0xaf, 0xef),
            on_accent: Color::Rgb(0x18, 0x1a, 0x1f),
            fresh: Color::Rgb(0x98, 0xc3, 0x79),
            warn: Color::Rgb(0xe5, 0xc0, 0x7b),
            danger: Color::Rgb(0xe0, 0x6c, 0x75),
            fam_system: Color::Rgb(0x61, 0xaf, 0xef),
            fam_ecosystem: Color::Rgb(0xc6, 0x78, 0xdd),
            fam_github: Color::Rgb(0x84, 0x8b, 0x98),
            fam_wsl: Color::Rgb(0x56, 0xb6, 0xc2),
            fam_driver: Color::Rgb(0xd1, 0x9a, 0x66),
        }
    }

    /// Atom One Light palette matching `crates/chipacabra-gui/ui/src/styles.css`.
    fn one_light() -> Self {
        Self {
            bg_base: Color::Rgb(0xef, 0xee, 0xf0),
            bg_surface: Color::Rgb(0xfa, 0xfa, 0xfa),
            bg_elevated: Color::Rgb(0xe5, 0xe5, 0xe8),
            bg_row_focus: Color::Rgb(0xdc, 0xe6, 0xf9),
            text_strong: Color::Rgb(0x23, 0x25, 0x2c),
            text: Color::Rgb(0x38, 0x3a, 0x42),
            text_muted: Color::Rgb(0x69, 0x6c, 0x77),
            border: Color::Rgb(0xc8, 0xca, 0xd0),
            border_focus: Color::Rgb(0x40, 0x78, 0xf2),
            accent: Color::Rgb(0x40, 0x78, 0xf2),
            on_accent: Color::Rgb(0xff, 0xff, 0xff),
            fresh: Color::Rgb(0x50, 0xa1, 0x4f),
            warn: Color::Rgb(0xc1, 0x84, 0x01),
            danger: Color::Rgb(0xe4, 0x56, 0x49),
            fam_system: Color::Rgb(0x40, 0x78, 0xf2),
            fam_ecosystem: Color::Rgb(0xa6, 0x26, 0xa4),
            fam_github: Color::Rgb(0x69, 0x6c, 0x77),
            fam_wsl: Color::Rgb(0x01, 0x84, 0xbc),
            fam_driver: Color::Rgb(0x98, 0x68, 0x01),
        }
    }

    /// Base canvas style.
    pub(super) fn base_style(self) -> Style {
        Style::new().fg(self.text).bg(self.bg_base)
    }

    /// Surface panel style.
    pub(super) fn surface_style(self) -> Style {
        Style::new().fg(self.text).bg(self.bg_surface)
    }

    /// Strong title text style.
    pub(super) fn strong(self) -> Style {
        Style::new()
            .fg(self.text_strong)
            .add_modifier(Modifier::BOLD)
    }

    /// Muted helper text style.
    pub(super) fn muted(self) -> Style {
        Style::new().fg(self.text_muted)
    }

    /// Highlighted table/list row style.
    pub(super) fn row_highlight(self) -> Style {
        if self.bg_base == Color::Reset {
            Style::new().add_modifier(Modifier::REVERSED)
        } else {
            Style::new()
                .bg(self.bg_row_focus)
                .fg(self.text_strong)
                .add_modifier(Modifier::BOLD)
        }
    }

    /// Active pill / tab / primary button style.
    pub(super) fn pill_active(self) -> Style {
        Style::new()
            .fg(self.on_accent)
            .bg(self.accent)
            .add_modifier(Modifier::BOLD)
    }

    /// Danger button / badge style.
    pub(super) fn pill_danger(self) -> Style {
        Style::new()
            .fg(self.on_accent)
            .bg(self.danger)
            .add_modifier(Modifier::BOLD)
    }

    /// Subtle inactive pill style.
    pub(super) fn pill_muted(self) -> Style {
        Style::new().fg(self.text_muted).bg(self.bg_elevated)
    }

    /// Style for a provider badge based on its family.
    pub(super) fn provider_style(self, provider: &str) -> Style {
        let lower = provider.to_lowercase();
        let color = if lower.starts_with("wsl") {
            self.fam_wsl
        } else if lower == "drivers" {
            self.fam_driver
        } else if matches!(
            lower.as_str(),
            "cargo" | "npm" | "pip" | "pipx" | "go" | "gem" | "nvm"
        ) {
            self.fam_ecosystem
        } else if matches!(lower.as_str(), "github" | "sparkle") {
            self.fam_github
        } else {
            self.fam_system
        };
        Style::new().fg(color)
    }

    /// Style for a leftover risk badge.
    pub(super) fn risk_style(self, risk: LeftoverRisk) -> Style {
        match risk {
            LeftoverRisk::Safe => Style::new().fg(self.fresh),
            LeftoverRisk::Review => Style::new().fg(self.warn),
            LeftoverRisk::Risky => Style::new().fg(self.danger).add_modifier(Modifier::BOLD),
        }
    }

    /// Style for an available version based on semver bump severity.
    pub(super) fn bump_style(self, bump: Option<VersionBump>) -> Style {
        match bump {
            Some(VersionBump::Major) => Style::new().fg(self.warn).add_modifier(Modifier::BOLD),
            Some(VersionBump::Minor | VersionBump::Patch) | None => Style::new().fg(self.accent),
        }
    }
}
