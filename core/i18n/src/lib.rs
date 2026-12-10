// SPDX-License-Identifier: GPL-3.0-or-later

//! Unified compile-time localization tables shared across macOS, Windows, Linux, Android, and iOS.
//!
//! All strings come from `design/strings/{en,de,fr,nl,zh-CN}.json` at compile time, so lookups
//! require zero heap allocation and zero startup parsing cost.

/// Supported UI locales across all four Alpaca platforms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Locale {
    /// English (canonical fallback).
    #[default]
    En,
    /// German (`de`).
    De,
    /// French (`fr`).
    Fr,
    /// Dutch (`nl`).
    Nl,
    /// Simplified Chinese (`zh-CN`).
    ZhCn,
}

impl Locale {
    /// All supported locales in canonical display order.
    pub const ALL: &'static [Self] = &[Self::En, Self::De, Self::Fr, Self::Nl, Self::ZhCn];

    /// Canonical BCP-47 code persisted in settings and matched with `design/strings/<code>.json`.
    pub const fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::De => "de",
            Self::Fr => "fr",
            Self::Nl => "nl",
            Self::ZhCn => "zh-CN",
        }
    }

    /// Native display name of the language (shown in Language selectors).
    pub const fn native_name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::De => "Deutsch",
            Self::Fr => "Français",
            Self::Nl => "Nederlands",
            Self::ZhCn => "简体中文",
        }
    }

    /// Parses a BCP-47 or POSIX locale tag (such as `"de-DE"`, `"fr_FR.UTF-8"`, `"nl-BE"`,
    /// `"zh-Hans-CN"`, `"zh-rCN"`, or `"en-US"`) into the closest supported [`Locale`].
    pub fn from_tag(tag: &str) -> Self {
        let cleaned = tag
            .trim()
            .split(['.', '@'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .replace('_', "-");
        if cleaned == "de" || cleaned.starts_with("de-") {
            Self::De
        } else if cleaned == "fr" || cleaned.starts_with("fr-") {
            Self::Fr
        } else if cleaned == "nl" || cleaned.starts_with("nl-") {
            Self::Nl
        } else if cleaned == "zh" || cleaned.starts_with("zh-") {
            Self::ZhCn
        } else {
            Self::En
        }
    }

    /// Resolves a stored preference (`"system"` or an explicit locale code) against `system_tag`.
    pub fn resolve(preference: Option<&str>, system_tag: Option<&str>) -> Self {
        match preference.map(str::trim) {
            None | Some("" | "system") => system_tag.map_or(Self::En, Self::from_tag),
            Some(explicit) => Self::from_tag(explicit),
        }
    }
}

include!(concat!(env!("OUT_DIR"), "/strings.rs"));

/// Returns the localized static string for `locale` and `key`.
pub const fn tr(locale: Locale, key: Key) -> &'static str {
    lookup(locale, key)
}

/// Formats a localized string containing `{0}` with `arg0`.
pub fn fmt1(locale: Locale, key: Key, arg0: &str) -> String {
    lookup(locale, key).replace("{0}", arg0)
}

/// Formats a localized string containing `{0}` and `{1}`.
pub fn fmt2(locale: Locale, key: Key, arg0: &str, arg1: &str) -> String {
    lookup(locale, key)
        .replace("{0}", arg0)
        .replace("{1}", arg1)
}

#[cfg(test)]
mod tests {
    use super::{fmt1, tr, Key, Locale, ALL_KEYS};

    #[test]
    fn parses_bcp47_and_posix_tags() {
        assert_eq!(Locale::from_tag("en"), Locale::En);
        assert_eq!(Locale::from_tag("en-US"), Locale::En);
        assert_eq!(Locale::from_tag("de"), Locale::De);
        assert_eq!(Locale::from_tag("de_AT.UTF-8"), Locale::De);
        assert_eq!(Locale::from_tag("fr-CA"), Locale::Fr);
        assert_eq!(Locale::from_tag("nl-NL"), Locale::Nl);
        assert_eq!(Locale::from_tag("nl_BE"), Locale::Nl);
        assert_eq!(Locale::from_tag("zh-Hans-CN"), Locale::ZhCn);
        assert_eq!(Locale::from_tag("zh-rCN"), Locale::ZhCn);
        assert_eq!(Locale::from_tag("zh_CN.UTF-8"), Locale::ZhCn);
        assert_eq!(Locale::from_tag("ja-JP"), Locale::En);
        assert_eq!(Locale::from_tag("C"), Locale::En);
    }

    #[test]
    fn resolves_preference_or_system_fallback() {
        assert_eq!(Locale::resolve(None, Some("nl-NL")), Locale::Nl);
        assert_eq!(Locale::resolve(Some("system"), Some("de-DE")), Locale::De);
        assert_eq!(Locale::resolve(Some("fr"), Some("de-DE")), Locale::Fr);
        assert_eq!(Locale::resolve(None, None), Locale::En);
    }

    #[test]
    fn every_key_is_non_empty_in_every_locale() {
        assert!(!ALL_KEYS.is_empty());
        for &locale in Locale::ALL {
            for &key in ALL_KEYS {
                assert!(
                    !tr(locale, key).trim().is_empty(),
                    "empty string for {locale:?} {key:?}"
                );
            }
        }
    }

    #[test]
    fn formats_placeholders() {
        assert_eq!(fmt1(Locale::En, Key::MenuPlaySource, "Plex"), "Play Plex");
        assert_eq!(
            fmt1(Locale::Nl, Key::MenuPlaySource, "Plex"),
            "Plex afspelen"
        );
        assert_eq!(
            fmt1(Locale::ZhCn, Key::PrefsMilkFavoritesCount, "12"),
            "收藏 (12)"
        );
    }
}
