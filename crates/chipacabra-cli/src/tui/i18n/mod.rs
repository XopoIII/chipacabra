//! Localization support for the terminal UI (`en`, `ru`, `zh`).
//!
//! English (`en.rs`) is canonical. `ru.rs` and `zh.rs` provide translations
//! and fall back to English for any key not specifically translated.

mod en;
mod ru;
mod zh;

use chipacabra_core::brand::IconColor;
use chipacabra_core::leftovers::{LeftoverKind, LeftoverRisk};

use super::format::VersionBump;
use super::theme::ThemeMode;

/// User-facing language preference persisted in local settings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Language {
    /// Follow the environment locale (`LC_ALL`, `LC_MESSAGES`, `LANG`), falling back to English.
    #[default]
    System,
    /// English.
    En,
    /// Russian.
    Ru,
    /// Simplified Chinese.
    Zh,
}

impl Language {
    /// Stable settings key persisted in `gui-settings.json`.
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::En => "en",
            Self::Ru => "ru",
            Self::Zh => "zh",
        }
    }

    /// Parses a persisted language key, defaulting to [`Self::System`].
    pub(super) fn from_str(value: &str) -> Self {
        match value.to_lowercase().as_str() {
            "en" => Self::En,
            "ru" => Self::Ru,
            "zh" | "zh-cn" | "zh-hans" => Self::Zh,
            _ => Self::System,
        }
    }

    /// Next language in cycle order.
    pub(super) fn next(self) -> Self {
        match self {
            Self::System => Self::En,
            Self::En => Self::Ru,
            Self::Ru => Self::Zh,
            Self::Zh => Self::System,
        }
    }

    /// Resolves to a concrete [`Locale`].
    pub(super) fn resolve(self) -> Locale {
        match self {
            Self::System => detect_system_locale(),
            Self::En => Locale::En,
            Self::Ru => Locale::Ru,
            Self::Zh => Locale::Zh,
        }
    }
}

/// Concrete active locale.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Locale {
    /// English.
    #[default]
    En,
    /// Russian.
    Ru,
    /// Simplified Chinese.
    Zh,
}

/// Parses a locale tag such as `ru-RU`, `zh_CN` or `en_US.UTF-8`.
fn locale_from_tag(tag: &str) -> Option<Locale> {
    let trimmed = tag.trim().to_lowercase();
    if trimmed.is_empty() || trimmed == "c" || trimmed == "posix" {
        return None;
    }
    if trimmed.starts_with("ru") {
        Some(Locale::Ru)
    } else if trimmed.starts_with("zh") {
        Some(Locale::Zh)
    } else if trimmed.starts_with("en") {
        Some(Locale::En)
    } else {
        None
    }
}

/// Detects the terminal locale from POSIX environment variables or the OS locale.
fn detect_system_locale() -> Locale {
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(var)
            && let Some(locale) = locale_from_tag(&value)
        {
            return locale;
        }
    }
    sys_locale::get_locale()
        .as_deref()
        .and_then(locale_from_tag)
        .unwrap_or(Locale::En)
}

/// Looks up one localized string by key, falling back to English.
pub(super) fn t(locale: Locale, key: &str) -> &'static str {
    match locale {
        Locale::En => en::lookup(key).unwrap_or("?"),
        Locale::Ru => ru::lookup(key).or_else(|| en::lookup(key)).unwrap_or("?"),
        Locale::Zh => zh::lookup(key).or_else(|| en::lookup(key)).unwrap_or("?"),
    }
}

/// Looks up a localized template and replaces `{name}` placeholders.
pub(super) fn t_fmt(locale: Locale, key: &str, params: &[(&str, &str)]) -> String {
    let mut out = t(locale, key).to_owned();
    for (name, value) in params {
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out
}

/// Localized label for a [`ThemeMode`].
pub(super) fn theme_label(locale: Locale, mode: ThemeMode) -> &'static str {
    match mode {
        ThemeMode::Terminal => t(locale, "settings.theme.terminal"),
        ThemeMode::OneDark => t(locale, "settings.theme.oneDark"),
        ThemeMode::OneLight => t(locale, "settings.theme.oneLight"),
    }
}

/// Localized label for an [`IconColor`] preset.
pub(super) fn icon_color_label(locale: Locale, color: IconColor) -> &'static str {
    match color {
        IconColor::Auto => t(locale, "settings.iconColor.auto"),
        IconColor::Mint => t(locale, "settings.iconColor.mint"),
        IconColor::Coral => t(locale, "settings.iconColor.coral"),
        IconColor::Blue => t(locale, "settings.iconColor.blue"),
    }
}

/// Localized label for a [`Language`] preference.
pub(super) fn language_label(locale: Locale, lang: Language) -> &'static str {
    match lang {
        Language::System => t(locale, "settings.lang.system"),
        Language::En => "English",
        Language::Ru => t(Locale::Ru, "settings.lang.native"),
        Language::Zh => t(Locale::Zh, "settings.lang.native"),
    }
}

/// Localized label for a [`LeftoverKind`].
pub(super) fn leftover_kind_label(locale: Locale, kind: LeftoverKind) -> &'static str {
    match kind {
        LeftoverKind::OrphanedApp => t(locale, "cleanup.kind.orphanedApp"),
        LeftoverKind::BrokenShortcut => t(locale, "cleanup.kind.brokenShortcut"),
        LeftoverKind::WslResidualConfig => t(locale, "cleanup.kind.wslResidual"),
        LeftoverKind::WslOrphanedPackage => t(locale, "cleanup.kind.wslOrphaned"),
        LeftoverKind::OrphanedAutostart => t(locale, "cleanup.kind.orphanedAutostart"),
        LeftoverKind::OrphanedData => t(locale, "cleanup.kind.orphanedData"),
        LeftoverKind::LinuxResidualConfig => t(locale, "cleanup.kind.linuxResidual"),
        LeftoverKind::LinuxOrphanedPackage => t(locale, "cleanup.kind.linuxOrphaned"),
    }
}

/// Localized label for a [`LeftoverRisk`].
pub(super) fn leftover_risk_label(locale: Locale, risk: LeftoverRisk) -> &'static str {
    match risk {
        LeftoverRisk::Safe => t(locale, "cleanup.risk.safe"),
        LeftoverRisk::Review => t(locale, "cleanup.risk.review"),
        LeftoverRisk::Risky => t(locale, "cleanup.risk.risky"),
    }
}

/// Localized label for a [`VersionBump`].
pub(super) fn bump_label(locale: Locale, bump: VersionBump) -> &'static str {
    match bump {
        VersionBump::Major => t(locale, "update.bump.major"),
        VersionBump::Minor => t(locale, "update.bump.minor"),
        VersionBump::Patch => t(locale, "update.bump.patch"),
    }
}

#[cfg(test)]
mod tests {
    use super::{Language, Locale, t, t_fmt};

    #[test]
    fn resolves_translations_for_all_locales() {
        assert_eq!(t(Locale::En, "nav.updates"), "Updates");
        assert_ne!(t(Locale::Ru, "nav.updates"), "Updates");
        assert_ne!(t(Locale::Zh, "nav.updates"), "Updates");
        assert_eq!(
            t_fmt(
                Locale::En,
                "updates.meta",
                &[("active", "3"), ("skipped", "1")]
            ),
            "3 active, 1 skipped"
        );
        assert_eq!(Language::from_str("ru"), Language::Ru);
        assert_eq!(Language::from_str("zh"), Language::Zh);
        assert_eq!(super::locale_from_tag("ru-RU"), Some(Locale::Ru));
        assert_eq!(super::locale_from_tag("zh_CN.UTF-8"), Some(Locale::Zh));
        assert_eq!(super::locale_from_tag("C"), None);
        assert!(t(Locale::Ru, "help.body").lines().count() > 5);
    }
}
