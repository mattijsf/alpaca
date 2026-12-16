// SPDX-License-Identifier: GPL-3.0-or-later

//! Canonical cross-platform Settings, Effects Rack, and Music Sources schema.
//!
//! This crate defines one listener-friendly hierarchy shared across desktop (macOS,
//! Windows, Linux) and mobile (Android, iOS). Platform differences are expressed through
//! [`Capabilities`] rather than duplicated page definitions.

#![warn(missing_docs)]
#![forbid(unsafe_code)]

mod build;
pub mod model;
mod pages;
pub mod rack;
pub mod sources;

pub use alpaca_i18n::Locale;
pub use build::{
    build_settings_model, localized_rack_labels, localized_source_labels, AddedSourceSummary,
    LocalFolderSnapshot, PlaybackSnapshot, PrefsSnapshot, PresetPackOption, SkinOption,
    SkinsSnapshot, SourceDescriptor, UpdateSnapshot, UserPluginVm, VisualizerSnapshot,
};
pub use model::{
    ButtonStyle, CardSection, ItemKind, PageContent, SettingItem, SettingsModel, SidebarItem,
    SidebarSection, ToastVm,
};
pub use rack::{
    format_digest, from_normalized, matches_preset, to_normalized, PeakLimiterVm, RackEffectVm,
    RackLabels, RackModel, RackParamKind, RackParamVm, RackPresetValueVm, RackPresetVm, RackUiNode,
    PINNED_INPUT_ID,
};
pub use sources::{
    SignInFieldVm, SourceAccountState, SourceDetailModel, SourceLabels, SourceSettingValue,
    SourceSettingVm,
};

use serde::{Deserialize, Serialize};

/// Platform capabilities controlling which settings items are offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Capabilities(u32);

impl Capabilities {
    /// No optional capabilities enabled.
    pub const EMPTY: Self = Self(0);
    /// Desktop local music folder list & rescan controls.
    pub const LOCAL_FOLDERS: Self = Self(1 << 0);
    /// Mobile file/media library import action.
    pub const LOCAL_IMPORT: Self = Self(1 << 1);
    /// Desktop window chrome settings (2x size, always on top, opacity, visualizer window).
    pub const WINDOW_CHROME: Self = Self(1 << 2);
    /// Classic Winamp mini-visualizer style options & time elapsed/remaining display.
    pub const CLASSIC_MINI_VIS: Self = Self(1 << 3);
    /// Touch-focused playlist row height, list font, tap assist, and window shade.
    pub const TOUCH_LAYOUT: Self = Self(1 << 4);
    /// Desktop external source plugin install from file/GitHub and update checks.
    pub const EXTERNAL_SOURCES: Self = Self(1 << 5);
    /// Desktop self-updater check & download link.
    pub const APP_UPDATES: Self = Self(1 << 6);
    /// Smooth track crossfade toggle.
    pub const CROSSFADE: Self = Self(1 << 7);
    /// Android-specific extras (home widget, Android Auto).
    pub const ANDROID_EXTRAS: Self = Self(1 << 8);
    /// Desktop folder reveal shortcuts (Skins, Plug-ins, Sources, Settings).
    pub const REVEAL_FOLDERS: Self = Self(1 << 9);

    /// Full desktop capability set (macOS, Windows, Linux).
    pub const DESKTOP: Self = Self(
        Self::LOCAL_FOLDERS.0
            | Self::WINDOW_CHROME.0
            | Self::CLASSIC_MINI_VIS.0
            | Self::EXTERNAL_SOURCES.0
            | Self::APP_UPDATES.0
            | Self::REVEAL_FOLDERS.0,
    );

    /// Full iOS capability set.
    pub const MOBILE_IOS: Self =
        Self(Self::LOCAL_IMPORT.0 | Self::TOUCH_LAYOUT.0 | Self::CROSSFADE.0);

    /// Full Android capability set.
    pub const MOBILE_ANDROID: Self = Self(
        Self::LOCAL_IMPORT.0 | Self::TOUCH_LAYOUT.0 | Self::CROSSFADE.0 | Self::ANDROID_EXTRAS.0,
    );

    /// Returns `true` if all flags in `other` are present in `self`.
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// Combines two capability sets.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// Logical destination inside the unified Settings hierarchy.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum Route {
    /// Local music folders, scan status, and library preferences.
    #[default]
    LocalMusic,
    /// Dedicated account & settings page for one added music source.
    SourceDetail(String),
    /// Picker for adding built-in or external music sources.
    AddSource,
    /// Unified signal-chain Effects & EQ rack.
    Effects,
    /// Custom Lua DSP plug-in manager (sub-page of Effects).
    Plugins,
    /// Shuffle, repeat, crossfade, and classic time display.
    Playback,
    /// Skins, color themes, window sizing/opacity, and touch layout.
    Skins,
    /// Visualizer engine (AVS / `MilkDrop`), presets, and advanced tuning.
    Visualizer,
    /// UI language selector.
    Language,
    /// App version, updates, and data folder.
    About,
    /// Platform-specific extension route (e.g. Android widget / Android Auto).
    PlatformExtra(String),
}

impl Route {
    /// Parent route when this page is a nested sub-page (shown with a Back breadcrumb).
    pub fn parent(&self) -> Option<Route> {
        match self {
            Self::Plugins => Some(Self::Effects),
            _ => None,
        }
    }

    /// Canonical sidebar route that stays highlighted while viewing `self`.
    #[must_use]
    pub fn sidebar_route(&self) -> Route {
        match self {
            Self::Plugins => Self::Effects,
            other => other.clone(),
        }
    }
}

/// Semantic icon identifier for sidebar rows, cards, and navigation buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavIcon {
    /// Desktop / local computer icon.
    Computer,
    /// Mobile phone icon.
    Phone,
    /// Remote music source globe/server icon.
    Source,
    /// Plus / add icon.
    Add,
    /// Effects rack / sliders icon.
    Effects,
    /// Playback / note icon.
    Playback,
    /// Skins / palette icon.
    Skins,
    /// Visualizer / sparkles icon.
    Visualizer,
    /// Language icon.
    Language,
    /// Info / about icon.
    Info,
    /// Plug-in icon.
    Plugin,
    /// Folder icon.
    Folder,
}
