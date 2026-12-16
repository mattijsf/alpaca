// SPDX-License-Identifier: GPL-3.0-or-later

//! Canonical builder converting live platform state into a unified [`SettingsModel`].

use alpaca_i18n::{fmt1, tr, Key, Locale};
use serde::{Deserialize, Serialize};

use crate::model::{
    ButtonStyle, CardSection, ItemKind, PageContent, SettingItem, SettingsModel, SidebarItem,
    SidebarSection, ToastVm,
};
use crate::pages;
use crate::rack::{RackLabels, RackModel};
use crate::sources::{SourceAccountState, SourceDetailModel, SourceLabels};
use crate::{Capabilities, NavIcon, Route};

/// One local music folder entry shown in Settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalFolderSnapshot {
    /// Short folder name (last path component).
    pub name: String,
    /// Shortened path hint (e.g. `~/Music/FLAC`).
    pub path_hint: String,
}

/// Summary of an added music source for the sidebar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddedSourceSummary {
    /// Stable source id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Number of indexed tracks from this source.
    pub tracks_count: usize,
    /// Current account sign-in state.
    pub account: SourceAccountState,
    /// Optional detail model when building [`Route::SourceDetail`].
    pub detail: Option<SourceDetailModel>,
}

/// Descriptor for an addable built-in music source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceDescriptor {
    /// Stable source id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// One-line description.
    pub description: String,
}

/// Installed custom Lua DSP plug-in metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserPluginVm {
    /// Index in the rack.
    pub index: usize,
    /// Plugin id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Version string.
    pub version: String,
    /// Author name.
    pub author: String,
    /// Short description.
    pub about: String,
}

/// Playback preferences snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PlaybackSnapshot {
    /// Shuffle enabled.
    pub shuffle: bool,
    /// Repeat enabled.
    pub repeat: bool,
    /// Crossfade enabled (mobile).
    pub crossfade: bool,
    /// Classic skin time display shows remaining time instead of elapsed.
    pub time_remaining: bool,
}

/// One selectable skin entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkinOption {
    /// Display name.
    pub label: String,
    /// Setting value / filename.
    pub value: String,
    /// Short subtitle (e.g. `"Classic"` or `"Modern"`).
    pub summary: String,
}

/// Skins, window chrome, and touch-layout snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SkinsSnapshot {
    /// Active skin setting value.
    pub current_value: String,
    /// Active skin display name.
    pub current_label: String,
    /// Available skins.
    pub skins: Vec<SkinOption>,
    /// Available modern skin color themes.
    pub color_themes: Vec<String>,
    /// Active color theme name.
    pub active_color_theme: Option<String>,
    /// 2x skin scaling (desktop).
    pub double_size: bool,
    /// Keep windows above other apps (desktop).
    pub always_on_top: bool,
    /// Skin window opacity 40..=100 (desktop).
    pub opacity: i32,
    /// Use skin pixel font in playlist (mobile).
    pub skin_list_font: bool,
    /// Row height preset `"classic" | "roomy" | "large"` (mobile).
    pub row_height: String,
    /// Wider touch targets (mobile).
    pub tap_assist: bool,
    /// Window shade mode enabled (mobile).
    pub window_shade: bool,
}

/// One visualizer preset pack entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresetPackOption {
    /// Setting value (`"pack:<name>"`).
    pub value: String,
    /// Pack display name.
    pub name: String,
    /// Number of presets in the pack.
    pub count: usize,
    /// True if built-in (not removable).
    pub built_in: bool,
}

/// Visualizer settings snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct VisualizerSnapshot {
    /// Active engine (`"avs"` or `"milkdrop"`).
    pub engine: String,
    /// Whether the visualizer window is shown (desktop).
    pub show_window: bool,
    /// Active preset source (`"pack:..."`, `"favorites"`, `"custom"`).
    pub preset_source: String,
    /// Available preset packs.
    pub packs: Vec<PresetPackOption>,
    /// Number of favorited presets.
    pub favorites_count: usize,
    /// Whether a custom presets folder is configured.
    pub has_custom_folder: bool,
    /// Friendly name/path of the custom presets folder.
    pub custom_folder_label: Option<String>,
    /// Whether a current preset can be favorited.
    pub can_favorite_current: bool,
    /// Whether the current preset is already a favorite.
    pub current_is_favorite: bool,
    /// Whether presets cycle in random order.
    pub random_presets: bool,
    /// Seconds each preset stays before transitioning.
    pub stay_seconds: i32,
    /// Target frames per second (`30` or `60`).
    pub fps: i32,
    /// Milkdrop warp detail (`"fine"` or `"coarse"`).
    pub warp_mesh: String,
    /// Classic skin embedded vis mode (`"analyzer"`, `"scope"`, `"off"`).
    pub classic_vis_mode: String,
    /// Classic analyzer color style (`"normal"`, `"fire"`, `"line"`).
    pub classic_analyzer: String,
    /// Classic analyzer thin bars.
    pub classic_thin: bool,
    /// Classic analyzer peak dots.
    pub classic_peaks: bool,
    /// Classic oscilloscope style (`"dots"`, `"lines"`, `"solid"`).
    pub classic_scope: String,
    /// Whether the "Classic skin & performance" disclosure card is expanded.
    pub advanced_expanded: bool,
}

/// App update check status.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UpdateSnapshot {
    /// No check started yet.
    #[default]
    Idle,
    /// Request in flight.
    Checking,
    /// Running the latest version.
    UpToDate,
    /// Newer version available.
    Available {
        /// Version string.
        version: String,
    },
    /// Update check failed.
    Failed {
        /// Reason text.
        reason: String,
    },
}

/// Complete live state handed to [`build_settings_model`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrefsSnapshot {
    /// Application version string (e.g. `"0.1.0"`).
    pub app_version: String,
    /// Configured local music folders (desktop).
    pub local_folders: Vec<LocalFolderSnapshot>,
    /// Total tracks indexed in the local library.
    pub local_tracks_count: usize,
    /// Concise scan status text (e.g. `"Up to date"` or `"Scanning…"`).
    pub local_scan_status: String,
    /// Whether rating a track also writes tags into audio files.
    pub write_ratings_to_files: bool,
    /// Whether the local music Advanced disclosure card is expanded.
    pub local_advanced_expanded: bool,
    /// Added music sources in display order.
    pub added_sources: Vec<AddedSourceSummary>,
    /// Built-in sources available to add.
    pub addable_sources: Vec<SourceDescriptor>,
    /// Optional status note from installing an external source plugin.
    pub external_source_note: Option<String>,
    /// Effects rack model.
    pub rack: RackModel,
    /// User-added `.lua` DSP plugins.
    pub user_plugins: Vec<UserPluginVm>,
    /// Playback settings.
    pub playback: PlaybackSnapshot,
    /// Skins & player settings.
    pub skins: SkinsSnapshot,
    /// Visualizer settings.
    pub visualizer: VisualizerSnapshot,
    /// Persisted locale preference (`"system"` or code).
    pub locale_pref: String,
    /// Detected OS locale tag.
    pub system_locale_tag: Option<String>,
    /// App update status.
    pub update: UpdateSnapshot,
    /// Optional active toast notification.
    pub toast: Option<ToastVm>,
}

/// Builds the complete unified [`SettingsModel`] for `route`, `locale`, and `caps`.
pub fn build_settings_model(
    snap: &PrefsSnapshot,
    route: &Route,
    locale: Locale,
    caps: Capabilities,
) -> SettingsModel {
    let sidebar = build_sidebar(snap, locale, caps);
    let page = build_page(snap, route, locale, caps);
    SettingsModel {
        title: tr(locale, Key::PrefsTitle).to_string(),
        sidebar,
        active_route: route.clone(),
        page,
        toast: snap.toast.clone(),
    }
}

pub(crate) fn item(id: &str, title: &str, summary: &str, kind: ItemKind) -> SettingItem {
    SettingItem {
        id: id.to_string(),
        title: title.to_string(),
        summary: summary.to_string(),
        kind,
        disabled: false,
        help: String::new(),
    }
}

pub(crate) fn section(title: Option<&str>, items: Vec<SettingItem>) -> CardSection {
    CardSection {
        title: title.map(str::to_string),
        note: None,
        collapsible: false,
        collapsed_id: None,
        collapsed: false,
        items,
    }
}

fn build_sidebar(snap: &PrefsSnapshot, locale: Locale, caps: Capabilities) -> Vec<SidebarSection> {
    let active_effects = snap
        .rack
        .input_effects
        .iter()
        .chain(&snap.rack.chain_effects)
        .filter(|e| e.on)
        .count();
    let effects_summary = if active_effects > 0 {
        fmt1(
            locale,
            Key::PrefsEffectsSummaryActive,
            &active_effects.to_string(),
        )
    } else {
        tr(locale, Key::PrefsEffectsSummaryNone).to_string()
    };

    vec![
        SidebarSection {
            title: Some(tr(locale, Key::PrefsSectionMusicSources).to_string()),
            items: sidebar_sources_items(snap, locale, caps),
        },
        SidebarSection {
            title: Some(tr(locale, Key::PrefsSectionSound).to_string()),
            items: vec![
                SidebarItem {
                    route: Route::Effects,
                    icon: NavIcon::Effects,
                    title: tr(locale, Key::PrefsPageEffects).to_string(),
                    summary: effects_summary,
                    badge: None,
                    lit: active_effects > 0 || snap.rack.limiter.on,
                },
                SidebarItem {
                    route: Route::Playback,
                    icon: NavIcon::Playback,
                    title: tr(locale, Key::PrefsPagePlayback).to_string(),
                    summary: playback_sidebar_summary(&snap.playback, locale),
                    badge: None,
                    lit: false,
                },
            ],
        },
        SidebarSection {
            title: Some(tr(locale, Key::PrefsSectionLookAndFeel).to_string()),
            items: vec![
                SidebarItem {
                    route: Route::Skins,
                    icon: NavIcon::Skins,
                    title: tr(locale, Key::PrefsMobilePlayerAndSkins).to_string(),
                    summary: snap.skins.current_label.clone(),
                    badge: None,
                    lit: false,
                },
                SidebarItem {
                    route: Route::Visualizer,
                    icon: NavIcon::Visualizer,
                    title: tr(locale, Key::PrefsPageVisualizer).to_string(),
                    summary: visualizer_sidebar_summary(&snap.visualizer, locale),
                    badge: None,
                    lit: false,
                },
                SidebarItem {
                    route: Route::Language,
                    icon: NavIcon::Language,
                    title: tr(locale, Key::LangLabel).to_string(),
                    summary: language_label(snap, locale),
                    badge: None,
                    lit: false,
                },
            ],
        },
        SidebarSection {
            title: Some(tr(locale, Key::PrefsSectionApp).to_string()),
            items: vec![SidebarItem {
                route: Route::About,
                icon: NavIcon::Info,
                title: tr(locale, Key::MenuAboutAlpaca).to_string(),
                summary: fmt1(locale, Key::PrefsAboutVersion, &snap.app_version),
                badge: match &snap.update {
                    UpdateSnapshot::Available { version } => Some(version.clone()),
                    _ => None,
                },
                lit: matches!(snap.update, UpdateSnapshot::Available { .. }),
            }],
        },
    ]
}

fn sidebar_sources_items(
    snap: &PrefsSnapshot,
    locale: Locale,
    caps: Capabilities,
) -> Vec<SidebarItem> {
    let local_title = if caps.contains(Capabilities::LOCAL_FOLDERS) {
        tr(locale, Key::PrefsThisComputer)
    } else {
        tr(locale, Key::PrefsMobileThisPhone)
    };
    let local_icon = if caps.contains(Capabilities::LOCAL_FOLDERS) {
        NavIcon::Computer
    } else {
        NavIcon::Phone
    };
    let mut items = vec![SidebarItem {
        route: Route::LocalMusic,
        icon: local_icon,
        title: local_title.to_string(),
        summary: local_sidebar_summary(snap, locale, caps),
        badge: None,
        lit: false,
    }];
    for src in &snap.added_sources {
        items.push(SidebarItem {
            route: Route::SourceDetail(src.id.clone()),
            icon: NavIcon::Source,
            title: src.name.clone(),
            summary: source_sidebar_summary(src, locale),
            badge: None,
            lit: !matches!(src.account, SourceAccountState::SignedOut),
        });
    }
    if !snap.addable_sources.is_empty() || caps.contains(Capabilities::EXTERNAL_SOURCES) {
        let summary = if snap.addable_sources.is_empty() {
            tr(locale, Key::PrefsSourcesExternalSection).to_string()
        } else {
            snap.addable_sources
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        items.push(SidebarItem {
            route: Route::AddSource,
            icon: NavIcon::Add,
            title: tr(locale, Key::PrefsMobileAddSource).to_string(),
            summary,
            badge: None,
            lit: false,
        });
    }
    items
}

fn source_sidebar_summary(src: &AddedSourceSummary, locale: Locale) -> String {
    match &src.account {
        SourceAccountState::NoAccount => fmt1(
            locale,
            Key::PrefsLocalTracksCount,
            &src.tracks_count.to_string(),
        ),
        SourceAccountState::SignedOut => tr(locale, Key::PrefsSourcesSignInRequired).to_string(),
        SourceAccountState::SignedIn { name } => {
            let who = if name.is_empty() {
                tr(locale, Key::SourceSignedIn).to_string()
            } else {
                name.clone()
            };
            if src.tracks_count > 0 {
                format!(
                    "{who} · {}",
                    fmt1(
                        locale,
                        Key::PrefsLocalTracksCount,
                        &src.tracks_count.to_string()
                    )
                )
            } else {
                who
            }
        }
    }
}

fn local_sidebar_summary(snap: &PrefsSnapshot, locale: Locale, caps: Capabilities) -> String {
    if snap.local_tracks_count > 0 {
        let tracks = fmt1(
            locale,
            Key::PrefsLocalTracksCount,
            &snap.local_tracks_count.to_string(),
        );
        if caps.contains(Capabilities::LOCAL_FOLDERS) && !snap.local_folders.is_empty() {
            let folders = fmt1(
                locale,
                Key::PrefsLocalFoldersCount,
                &snap.local_folders.len().to_string(),
            );
            format!("{tracks} · {folders}")
        } else {
            tracks
        }
    } else if caps.contains(Capabilities::LOCAL_FOLDERS) && snap.local_folders.is_empty() {
        tr(locale, Key::CommonNoneYet).to_string()
    } else {
        snap.local_scan_status.clone()
    }
}

fn playback_sidebar_summary(pb: &PlaybackSnapshot, locale: Locale) -> String {
    let mut active = Vec::new();
    if pb.shuffle {
        active.push(tr(locale, Key::MenuShuffle));
    }
    if pb.repeat {
        active.push(tr(locale, Key::MenuRepeat));
    }
    if pb.crossfade {
        active.push(tr(locale, Key::PrefsMobileCrossfade));
    }
    if active.is_empty() {
        tr(locale, Key::PrefsPlaybackSummaryStandard).to_string()
    } else {
        active.join(" · ")
    }
}

fn visualizer_sidebar_summary(vis: &VisualizerSnapshot, locale: Locale) -> String {
    let engine = if vis.engine == "avs" {
        "AVS"
    } else {
        "MilkDrop"
    };
    let preset = if vis.preset_source == "favorites" {
        tr(locale, Key::MilkdropFavorites).to_string()
    } else if vis.preset_source == "custom" {
        tr(locale, Key::PrefsMilkCustomFolder).to_string()
    } else if let Some(name) = vis.preset_source.strip_prefix("pack:") {
        name.to_string()
    } else {
        tr(locale, Key::MilkdropBuiltinIdle).to_string()
    };
    format!("{engine} · {preset}")
}

fn language_label(snap: &PrefsSnapshot, locale: Locale) -> String {
    let pref = snap.locale_pref.trim();
    if pref.is_empty() || pref.eq_ignore_ascii_case("system") {
        tr(locale, Key::LangSystem).to_string()
    } else {
        Locale::from_tag(pref).native_name().to_string()
    }
}

/// Populates localized labels on a [`RackModel`].
pub fn localized_rack_labels(locale: Locale) -> RackLabels {
    RackLabels {
        input_section: tr(locale, Key::PrefsEffectsInputLabel).to_string(),
        effects_section: tr(locale, Key::PrefsPageEffects).to_string(),
        order_note: tr(locale, Key::PrefsMobileOrderNote).to_string(),
        output_section: tr(locale, Key::PrefsEffectsOutputLabel).to_string(),
        limiter_title: tr(locale, Key::PrefsEffectsPeakLimiter).to_string(),
        limiter_help: tr(locale, Key::EffectsPeakLimiterHelp).to_string(),
        save: tr(locale, Key::CommonSave).to_string(),
        restore: tr(locale, Key::PrefsMobileRestoreSettings).to_string(),
        reset: tr(locale, Key::PrefsMobileResetDefaults).to_string(),
        manage_plugins: tr(locale, Key::PrefsMobileManagePlugins).to_string(),
        manage_plugins_summary: tr(locale, Key::PrefsEffectsManagePluginsSummary).to_string(),
    }
}

/// Populates localized labels on a [`SourceDetailModel`].
pub fn localized_source_labels(locale: Locale) -> SourceLabels {
    SourceLabels {
        account_section: tr(locale, Key::SourceAccount).to_string(),
        settings_section: tr(locale, Key::SourceSettings).to_string(),
        signed_in: tr(locale, Key::SourceSignedIn).to_string(),
        sign_in: tr(locale, Key::SourceSignIn).to_string(),
        signing_in: tr(locale, Key::SourceSigningIn).to_string(),
        sign_out: tr(locale, Key::SourceSignOut).to_string(),
        cancel: tr(locale, Key::CommonCancel).to_string(),
        check_update: tr(locale, Key::PrefsSourcesCheckUpdate).to_string(),
        remove_source: tr(locale, Key::SourceRemove).to_string(),
        in_library: tr(locale, Key::PrefsLocalLibrarySection).to_string(),
    }
}

fn build_page(
    snap: &PrefsSnapshot,
    route: &Route,
    locale: Locale,
    caps: Capabilities,
) -> PageContent {
    match route {
        Route::LocalMusic => pages::local_music_page(snap, locale, caps),
        Route::SourceDetail(id) => {
            if let Some(mut detail) = snap
                .added_sources
                .iter()
                .find(|s| s.id == *id)
                .and_then(|s| s.detail.clone())
            {
                detail.labels = localized_source_labels(locale);
                PageContent::SourceDetail(detail)
            } else {
                pages::local_music_page(snap, locale, caps)
            }
        }
        Route::AddSource => pages::add_source_page(snap, locale, caps),
        Route::Effects => {
            let mut rack = snap.rack.clone();
            rack.labels = localized_rack_labels(locale);
            PageContent::Effects(rack)
        }
        Route::Plugins => pages::plugins_page(snap, locale, caps),
        Route::Playback => pages::playback_page(snap, locale, caps),
        Route::Skins => pages::skins_page(snap, locale, caps),
        Route::Visualizer => pages::visualizer_page(snap, locale, caps),
        Route::Language => language_page(snap, locale),
        Route::About | Route::PlatformExtra(_) => about_page(snap, locale, caps),
    }
}

fn language_page(snap: &PrefsSnapshot, locale: Locale) -> PageContent {
    let pref = snap.locale_pref.trim();
    let is_system = pref.is_empty() || pref.eq_ignore_ascii_case("system");
    let sys_name = snap
        .system_locale_tag
        .as_deref()
        .map(Locale::from_tag)
        .unwrap_or(Locale::En)
        .native_name();
    let mut items = vec![item(
        "locale.system",
        tr(locale, Key::LangSystem),
        sys_name,
        ItemKind::Radio {
            selected: is_system,
            action_button: None,
        },
    )];
    for &loc in Locale::ALL {
        items.push(item(
            &format!("locale.{}", loc.code()),
            loc.native_name(),
            loc.code(),
            ItemKind::Radio {
                selected: !is_system && Locale::from_tag(pref) == loc,
                action_button: None,
            },
        ));
    }
    PageContent::Items {
        title: tr(locale, Key::LangLabel).to_string(),
        subtitle: String::new(),
        back: None,
        sections: vec![section(None, items)],
    }
}

fn about_page(snap: &PrefsSnapshot, locale: Locale, caps: Capabilities) -> PageContent {
    let mut sections = vec![section(
        None,
        vec![
            item(
                "",
                "Alpaca",
                "",
                ItemKind::Stat {
                    value: snap.app_version.clone(),
                },
            ),
            item(
                "",
                "License",
                "",
                ItemKind::Stat {
                    value: "GPL-3.0-or-later".to_string(),
                },
            ),
        ],
    )];

    if caps.contains(Capabilities::APP_UPDATES) {
        sections.push(about_update_section(snap, locale));
    }
    if caps.contains(Capabilities::REVEAL_FOLDERS) {
        sections.push(section(
            None,
            vec![item(
                "settings.reveal",
                tr(locale, Key::PrefsAboutOpenSettingsFolder),
                "",
                ItemKind::Action {
                    style: ButtonStyle::Link,
                },
            )],
        ));
    }

    PageContent::Items {
        title: tr(locale, Key::MenuAboutAlpaca).to_string(),
        subtitle: tr(locale, Key::PrefsAboutSummary).to_string(),
        back: None,
        sections,
    }
}

fn about_update_section(snap: &PrefsSnapshot, locale: Locale) -> CardSection {
    let mut items = Vec::new();
    let mut check_btn = item(
        "update.check",
        tr(locale, Key::PrefsAboutCheckUpdates),
        "",
        ItemKind::Action {
            style: ButtonStyle::Secondary,
        },
    );
    match &snap.update {
        UpdateSnapshot::Idle => {}
        UpdateSnapshot::Checking => {
            items.push(item(
                "",
                tr(locale, Key::PrefsAboutUpdates),
                "",
                ItemKind::Stat {
                    value: tr(locale, Key::PrefsAboutChecking).to_string(),
                },
            ));
            check_btn.disabled = true;
        }
        UpdateSnapshot::UpToDate => items.push(item(
            "",
            tr(locale, Key::PrefsAboutUpdates),
            "",
            ItemKind::Stat {
                value: tr(locale, Key::PrefsAboutUpToDate).to_string(),
            },
        )),
        UpdateSnapshot::Available { version } => {
            items.push(item(
                "",
                tr(locale, Key::PrefsAboutUpdates),
                "",
                ItemKind::Stat {
                    value: fmt1(locale, Key::PrefsAboutVersionAvailable, version),
                },
            ));
            items.push(item(
                "update.open",
                tr(locale, Key::PrefsAboutDownloadUpdate),
                "",
                ItemKind::Action {
                    style: ButtonStyle::Primary,
                },
            ));
        }
        UpdateSnapshot::Failed { reason } => items.push(item(
            "",
            "",
            "",
            ItemKind::Note {
                text: reason.clone(),
                error: true,
            },
        )),
    }
    items.push(check_btn);
    section(Some(tr(locale, Key::PrefsAboutUpdates)), items)
}
