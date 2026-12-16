// SPDX-License-Identifier: GPL-3.0-or-later

//! Page builders for each [`Route`] in the unified Settings model.

use alpaca_i18n::{fmt1, tr, Key, Locale};

use crate::build::{item, section, PrefsSnapshot, VisualizerSnapshot};
use crate::model::{ButtonStyle, CardSection, ItemKind, PageContent, SettingItem};
use crate::{Capabilities, Route};

pub(crate) fn local_music_page(
    snap: &PrefsSnapshot,
    locale: Locale,
    caps: Capabilities,
) -> PageContent {
    let title = if caps.contains(Capabilities::LOCAL_FOLDERS) {
        tr(locale, Key::PrefsThisComputer)
    } else {
        tr(locale, Key::PrefsMobileThisPhone)
    };
    let mut sections = Vec::new();
    if let Some(folders_section) = local_folders_section(snap, locale, caps) {
        sections.push(folders_section);
    }
    sections.push(local_library_section(snap, locale));
    if caps.contains(Capabilities::LOCAL_FOLDERS) {
        sections.push(CardSection {
            title: Some(tr(locale, Key::PrefsLocalAdvancedSection).to_string()),
            note: None,
            collapsible: true,
            collapsed_id: Some("disclosure.library.advanced".to_string()),
            collapsed: !snap.local_advanced_expanded,
            items: vec![item(
                "library.write_ratings",
                tr(locale, Key::PrefsLocalWriteRatings),
                tr(locale, Key::PrefsLocalWriteRatingsSummary),
                ItemKind::Toggle {
                    on: snap.write_ratings_to_files,
                },
            )],
        });
    }
    PageContent::Items {
        title: title.to_string(),
        subtitle: String::new(),
        back: None,
        sections,
    }
}

fn local_folders_section(
    snap: &PrefsSnapshot,
    locale: Locale,
    caps: Capabilities,
) -> Option<CardSection> {
    if caps.contains(Capabilities::LOCAL_FOLDERS) {
        let mut items: Vec<SettingItem> = snap
            .local_folders
            .iter()
            .enumerate()
            .map(|(idx, f)| {
                item(
                    &format!("library.folder.{idx}"),
                    &f.name,
                    &f.path_hint,
                    ItemKind::FolderRow {
                        name: f.name.clone(),
                        path_hint: f.path_hint.clone(),
                        remove_id: format!("library.remove.{idx}"),
                    },
                )
            })
            .collect();
        if items.is_empty() {
            items.push(item(
                "",
                tr(locale, Key::CommonNoneYet),
                "",
                ItemKind::Note {
                    text: tr(locale, Key::CommonNoneYet).to_string(),
                    error: false,
                },
            ));
        }
        items.push(item(
            "library.add",
            tr(locale, Key::PrefsLocalAddFolder),
            "",
            ItemKind::Action {
                style: ButtonStyle::Primary,
            },
        ));
        Some(section(
            Some(tr(locale, Key::PrefsLocalFoldersSection)),
            items,
        ))
    } else if caps.contains(Capabilities::LOCAL_IMPORT) {
        Some(section(
            Some(tr(locale, Key::PrefsLocalFoldersSection)),
            vec![item(
                "library.import",
                tr(locale, Key::MenuAddFiles),
                "",
                ItemKind::Action {
                    style: ButtonStyle::Primary,
                },
            )],
        ))
    } else {
        None
    }
}

fn local_library_section(snap: &PrefsSnapshot, locale: Locale) -> CardSection {
    let tracks_value = fmt1(
        locale,
        Key::PrefsLocalTracksCount,
        &snap.local_tracks_count.to_string(),
    );
    section(
        Some(tr(locale, Key::PrefsLocalLibrarySection)),
        vec![
            item(
                "",
                tr(locale, Key::PrefsLocalLibrarySection),
                "",
                ItemKind::Stat {
                    value: tracks_value,
                },
            ),
            item(
                "",
                tr(locale, Key::CommonStatus),
                "",
                ItemKind::Stat {
                    value: snap.local_scan_status.clone(),
                },
            ),
            item(
                "library.scan",
                tr(locale, Key::PrefsLocalScanNow),
                "",
                ItemKind::Action {
                    style: ButtonStyle::Secondary,
                },
            ),
            item(
                "library.show",
                tr(locale, Key::PrefsLocalOpenLibrary),
                "",
                ItemKind::Action {
                    style: ButtonStyle::Link,
                },
            ),
        ],
    )
}

pub(crate) fn add_source_page(
    snap: &PrefsSnapshot,
    locale: Locale,
    caps: Capabilities,
) -> PageContent {
    let mut sections = Vec::new();
    let builtin_items: Vec<SettingItem> = if snap.addable_sources.is_empty() {
        vec![item(
            "",
            "",
            "",
            ItemKind::Note {
                text: tr(locale, Key::PrefsMobileAllSourcesAdded).to_string(),
                error: false,
            },
        )]
    } else {
        snap.addable_sources
            .iter()
            .map(|src| {
                item(
                    &format!("sources.add.{}", src.id),
                    &src.name,
                    &src.description,
                    ItemKind::Nav {
                        target: Route::SourceDetail(src.id.clone()),
                        badge: Some(tr(locale, Key::CommonAdd).to_string()),
                    },
                )
            })
            .collect()
    };
    sections.push(section(
        Some(tr(locale, Key::PrefsSectionMusicSources)),
        builtin_items,
    ));

    if caps.contains(Capabilities::EXTERNAL_SOURCES) {
        let mut ext_items = vec![
            item(
                "sources.install.file",
                tr(locale, Key::PrefsSourcesInstallFile),
                "",
                ItemKind::Action {
                    style: ButtonStyle::Secondary,
                },
            ),
            item(
                "sources.install.url",
                tr(locale, Key::PrefsSourcesInstallGithub),
                "",
                ItemKind::Action {
                    style: ButtonStyle::Secondary,
                },
            ),
        ];
        if let Some(note) = &snap.external_source_note {
            ext_items.push(item(
                "",
                "",
                "",
                ItemKind::Note {
                    text: note.clone(),
                    error: false,
                },
            ));
        }
        if caps.contains(Capabilities::REVEAL_FOLDERS) {
            ext_items.push(item(
                "sources.reveal",
                tr(locale, Key::PrefsSourcesOpenFolder),
                "",
                ItemKind::Action {
                    style: ButtonStyle::Link,
                },
            ));
        }
        sections.push(section(
            Some(tr(locale, Key::PrefsSourcesExternalSection)),
            ext_items,
        ));
    }

    PageContent::Items {
        title: tr(locale, Key::PrefsMobileAddSource).to_string(),
        subtitle: String::new(),
        back: None,
        sections,
    }
}

pub(crate) fn plugins_page(
    snap: &PrefsSnapshot,
    locale: Locale,
    caps: Capabilities,
) -> PageContent {
    let mut sections = Vec::new();
    let mut header_items = vec![item(
        "plugins.add",
        tr(locale, Key::PrefsMobileAddPluginLua),
        tr(locale, Key::PrefsMobileBuiltinEffectsNote),
        ItemKind::Action {
            style: ButtonStyle::Primary,
        },
    )];
    if caps.contains(Capabilities::REVEAL_FOLDERS) {
        header_items.push(item(
            "plugins.reveal",
            tr(locale, Key::PrefsEffectsOpenPluginsFolder),
            "",
            ItemKind::Action {
                style: ButtonStyle::Link,
            },
        ));
    }
    sections.push(section(None, header_items));

    if snap.user_plugins.is_empty() {
        sections.push(section(
            None,
            vec![item(
                "",
                "",
                "",
                ItemKind::Note {
                    text: tr(locale, Key::PrefsMobileNoCustomPlugins).to_string(),
                    error: false,
                },
            )],
        ));
    } else {
        let rows = snap
            .user_plugins
            .iter()
            .map(|p| {
                let meta = [p.version.as_str(), p.author.as_str()]
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ");
                item(
                    &format!("plugins.item.{}", p.index),
                    &p.name,
                    &meta,
                    ItemKind::PluginRow {
                        name: p.name.clone(),
                        meta: meta.clone(),
                        about: p.about.clone(),
                        remove_id: format!("plugins.remove.{}", p.index),
                    },
                )
            })
            .collect();
        sections.push(section(Some(tr(locale, Key::EffectsPlugins)), rows));
    }

    PageContent::Items {
        title: tr(locale, Key::PrefsMobilePlugins).to_string(),
        subtitle: tr(locale, Key::PrefsEffectsManagePluginsSummary).to_string(),
        back: Some(Route::Effects),
        sections,
    }
}

pub(crate) fn playback_page(
    snap: &PrefsSnapshot,
    locale: Locale,
    caps: Capabilities,
) -> PageContent {
    let pb = &snap.playback;
    let mut playlist_items = vec![
        item(
            "shuffle",
            tr(locale, Key::MenuShuffle),
            tr(locale, Key::PrefsPlaybackShuffleSummary),
            ItemKind::Toggle { on: pb.shuffle },
        ),
        item(
            "repeat",
            tr(locale, Key::MenuRepeat),
            tr(locale, Key::PrefsPlaybackRepeatSummary),
            ItemKind::Toggle { on: pb.repeat },
        ),
    ];
    if caps.contains(Capabilities::CROSSFADE) {
        playlist_items.push(item(
            "crossfade",
            tr(locale, Key::PrefsMobileCrossfade),
            tr(locale, Key::PrefsPlaybackCrossfadeSummary),
            ItemKind::Toggle { on: pb.crossfade },
        ));
    }
    let mut sections = vec![section(
        Some(tr(locale, Key::PrefsSectionPlaylist)),
        playlist_items,
    )];

    if caps.contains(Capabilities::CLASSIC_MINI_VIS) {
        sections.push(section(
            Some(tr(locale, Key::PrefsSectionTime)),
            vec![item(
                "time",
                tr(locale, Key::PrefsTimeShowClassic),
                "",
                ItemKind::Segmented {
                    value: if pb.time_remaining {
                        "remaining".to_string()
                    } else {
                        "elapsed".to_string()
                    },
                    options: vec![
                        (
                            tr(locale, Key::MenuTimeElapsed).to_string(),
                            "elapsed".into(),
                        ),
                        (
                            tr(locale, Key::MenuTimeRemaining).to_string(),
                            "remaining".into(),
                        ),
                    ],
                },
            )],
        ));
    }

    PageContent::Items {
        title: tr(locale, Key::PrefsPagePlayback).to_string(),
        subtitle: String::new(),
        back: None,
        sections,
    }
}

pub(crate) fn skins_page(snap: &PrefsSnapshot, locale: Locale, caps: Capabilities) -> PageContent {
    let mut sections = vec![
        skins_picker_section(snap, locale),
        skins_actions_section(locale, caps),
    ];
    if caps.contains(Capabilities::WINDOW_CHROME) {
        sections.push(skins_window_section(snap, locale));
    }
    if caps.contains(Capabilities::TOUCH_LAYOUT) {
        sections.push(skins_touch_section(snap, locale));
    }
    PageContent::Items {
        title: tr(locale, Key::PrefsMobilePlayerAndSkins).to_string(),
        subtitle: String::new(),
        back: None,
        sections,
    }
}

fn skins_picker_section(snap: &PrefsSnapshot, locale: Locale) -> CardSection {
    let sk = &snap.skins;
    let mut items: Vec<SettingItem> = sk
        .skins
        .iter()
        .map(|s| {
            item(
                &format!("skin.pick.{}", s.value),
                &s.label,
                &s.summary,
                ItemKind::Radio {
                    selected: sk.current_value == s.value,
                    action_button: None,
                },
            )
        })
        .collect();
    if !sk.color_themes.is_empty() {
        let active = sk.active_color_theme.as_deref().unwrap_or("");
        let options = sk
            .color_themes
            .iter()
            .map(|t| (t.clone(), t.clone()))
            .collect();
        items.push(item(
            "skin.theme",
            tr(locale, Key::PrefsSkinsColorTheme),
            "",
            ItemKind::Choice {
                value: active.to_string(),
                options,
            },
        ));
    }
    section(Some(tr(locale, Key::PrefsSectionSkin)), items)
}

fn skins_actions_section(locale: Locale, caps: Capabilities) -> CardSection {
    let mut items = vec![
        item(
            "skin.museum",
            tr(locale, Key::PrefsBrowseSkinMuseum),
            "",
            ItemKind::Action {
                style: ButtonStyle::Primary,
            },
        ),
        item(
            "skin.open",
            tr(locale, Key::PrefsOpenSkinFile),
            "",
            ItemKind::Action {
                style: ButtonStyle::Secondary,
            },
        ),
    ];
    if caps.contains(Capabilities::REVEAL_FOLDERS) {
        items.push(item(
            "skins.reveal",
            tr(locale, Key::PrefsSkinsOpenFolder),
            "",
            ItemKind::Action {
                style: ButtonStyle::Link,
            },
        ));
    }
    section(None, items)
}

fn skins_window_section(snap: &PrefsSnapshot, locale: Locale) -> CardSection {
    let sk = &snap.skins;
    section(
        Some(tr(locale, Key::PrefsSectionWindows)),
        vec![
            item(
                "double",
                tr(locale, Key::PrefsDoubleSize),
                tr(locale, Key::PrefsSkinsDoubleSummary),
                ItemKind::Toggle { on: sk.double_size },
            ),
            item(
                "ontop",
                tr(locale, Key::PrefsAlwaysOnTop),
                tr(locale, Key::PrefsSkinsOntopSummary),
                ItemKind::Toggle {
                    on: sk.always_on_top,
                },
            ),
            item(
                "opacity",
                tr(locale, Key::MenuOpacity),
                "",
                ItemKind::Slider {
                    value: sk.opacity,
                    min: 40,
                    max: 100,
                    step: 10,
                    unit: "%".into(),
                    readout: format!("{}%", sk.opacity),
                },
            ),
        ],
    )
}

fn skins_touch_section(snap: &PrefsSnapshot, locale: Locale) -> CardSection {
    let sk = &snap.skins;
    section(
        Some("Lists & Touch"),
        vec![
            item(
                "lists.font",
                tr(locale, Key::PrefsMobileListFont),
                "",
                ItemKind::Segmented {
                    value: if sk.skin_list_font { "1" } else { "0" }.into(),
                    options: vec![("Skin".into(), "1".into()), ("Regular".into(), "0".into())],
                },
            ),
            item(
                "lists.rows",
                tr(locale, Key::PrefsMobileRowHeight),
                "",
                ItemKind::Segmented {
                    value: sk.row_height.clone(),
                    options: vec![
                        ("Classic".into(), "classic".into()),
                        ("Roomy".into(), "roomy".into()),
                        ("Large".into(), "large".into()),
                    ],
                },
            ),
            item(
                "tap_assist",
                tr(locale, Key::PrefsMobileTapAssist),
                "",
                ItemKind::Toggle { on: sk.tap_assist },
            ),
        ],
    )
}

pub(crate) fn visualizer_page(
    snap: &PrefsSnapshot,
    locale: Locale,
    caps: Capabilities,
) -> PageContent {
    let vis = &snap.visualizer;
    let mut sections = vec![
        vis_engine_section(vis, locale, caps),
        vis_plugin_settings_section(vis, locale, caps),
    ];
    if caps.contains(Capabilities::CLASSIC_MINI_VIS) {
        sections.push(vis_classic_skin_section(vis, locale));
    }
    PageContent::Items {
        title: tr(locale, Key::PrefsPageVisualizer).to_string(),
        subtitle: String::new(),
        back: None,
        sections,
    }
}

fn vis_engine_section(vis: &VisualizerSnapshot, locale: Locale, caps: Capabilities) -> CardSection {
    let mut items = vec![
        item(
            "vis.engine.avs",
            "AVS",
            tr(locale, Key::PrefsVisAvsBlurb),
            ItemKind::Radio {
                selected: vis.engine == "avs",
                action_button: None,
            },
        ),
        item(
            "vis.engine.milkdrop",
            "MilkDrop",
            tr(locale, Key::PrefsVisMilkdropBlurb),
            ItemKind::Radio {
                selected: vis.engine != "avs",
                action_button: None,
            },
        ),
    ];
    if caps.contains(Capabilities::WINDOW_CHROME) {
        items.push(item(
            "milk.open",
            tr(locale, Key::PrefsMilkShowWindow),
            "",
            ItemKind::Toggle {
                on: vis.show_window,
            },
        ));
    }
    section(Some(tr(locale, Key::PrefsVisEngine)), items)
}

fn vis_preset_pack_items(vis: &VisualizerSnapshot, locale: Locale) -> Vec<SettingItem> {
    let mut items: Vec<SettingItem> = vis
        .packs
        .iter()
        .map(|pack| {
            let remove = if pack.built_in {
                None
            } else {
                Some((
                    "milk.delete_pack".to_string(),
                    tr(locale, Key::CommonRemove).to_string(),
                ))
            };
            item(
                &format!("milk.source.{}", pack.value),
                &pack.name,
                &format!("{} presets", pack.count),
                ItemKind::Radio {
                    selected: vis.preset_source == pack.value,
                    action_button: remove,
                },
            )
        })
        .collect();
    if vis.favorites_count > 0 {
        items.push(item(
            "milk.source.favorites",
            &fmt1(
                locale,
                Key::PrefsMilkFavoritesCount,
                &vis.favorites_count.to_string(),
            ),
            "",
            ItemKind::Radio {
                selected: vis.preset_source == "favorites",
                action_button: None,
            },
        ));
    }
    if vis.has_custom_folder {
        items.push(item(
            "milk.source.custom",
            tr(locale, Key::PrefsMilkCustomFolder),
            vis.custom_folder_label.as_deref().unwrap_or(""),
            ItemKind::Radio {
                selected: vis.preset_source == "custom",
                action_button: None,
            },
        ));
    }
    items
}

fn vis_plugin_settings_section(
    vis: &VisualizerSnapshot,
    locale: Locale,
    caps: Capabilities,
) -> CardSection {
    let mut items = vis_preset_pack_items(vis, locale);
    items.push(item(
        "milk.browse",
        tr(locale, Key::PrefsMilkBrowsePresets),
        "",
        ItemKind::Action {
            style: ButtonStyle::Primary,
        },
    ));
    let mut fav_btn = item(
        "milk.favorite",
        if vis.current_is_favorite {
            tr(locale, Key::PrefsMilkUnfavCurrent)
        } else {
            tr(locale, Key::PrefsMilkFavCurrent)
        },
        "",
        ItemKind::Action {
            style: ButtonStyle::Secondary,
        },
    );
    fav_btn.disabled = !vis.can_favorite_current;
    items.extend([
        fav_btn,
        item(
            "milk.import",
            tr(locale, Key::PrefsMilkImportPack),
            "",
            ItemKind::Action {
                style: ButtonStyle::Secondary,
            },
        ),
        item(
            "milk.random",
            tr(locale, Key::PrefsMilkPickRandom),
            "",
            ItemKind::Toggle {
                on: vis.random_presets,
            },
        ),
        item(
            "milk.stay",
            tr(locale, Key::PrefsMilkStay),
            "",
            ItemKind::Slider {
                value: vis.stay_seconds,
                min: 5,
                max: 120,
                step: 5,
                unit: "s".into(),
                readout: format!("{} s", vis.stay_seconds),
            },
        ),
        item(
            "milk.choose",
            tr(locale, Key::PrefsVisOpenPresetsFolder),
            vis.custom_folder_label.as_deref().unwrap_or(""),
            ItemKind::Action {
                style: ButtonStyle::Secondary,
            },
        ),
    ]);
    if vis.engine != "avs" {
        items.push(item(
            "milk.mesh",
            tr(locale, Key::PrefsMilkWarpDetail),
            "",
            ItemKind::Segmented {
                value: vis.warp_mesh.clone(),
                options: vec![
                    (tr(locale, Key::PrefsMilkFine).into(), "fine".into()),
                    (tr(locale, Key::PrefsMilkCoarse).into(), "coarse".into()),
                ],
            },
        ));
    }
    if !caps.contains(Capabilities::WINDOW_CHROME) {
        items.push(item(
            "milk.fps",
            tr(locale, Key::PrefsMilkFps),
            "",
            ItemKind::Segmented {
                value: vis.fps.to_string(),
                options: vec![("30".into(), "30".into()), ("60".into(), "60".into())],
            },
        ));
    }
    let title = if vis.engine == "avs" {
        "AVS"
    } else {
        "MilkDrop"
    };
    section(Some(title), items)
}

fn vis_classic_skin_section(vis: &VisualizerSnapshot, locale: Locale) -> CardSection {
    let items = vec![
        item(
            "vis.mode",
            tr(locale, Key::PrefsVisShows),
            "",
            ItemKind::Segmented {
                value: vis.classic_vis_mode.clone(),
                options: vec![
                    (
                        tr(locale, Key::MenuSpectrumAnalyzer).into(),
                        "analyzer".into(),
                    ),
                    (tr(locale, Key::MenuOscilloscope).into(), "scope".into()),
                    (tr(locale, Key::PrefsVisNothing).into(), "off".into()),
                ],
            },
        ),
        item(
            "vis.analyzer",
            tr(locale, Key::PrefsVisAnalyzerColors),
            "",
            ItemKind::Segmented {
                value: vis.classic_analyzer.clone(),
                options: vec![
                    (tr(locale, Key::PrefsVisNormal).into(), "normal".into()),
                    (tr(locale, Key::PrefsVisFire).into(), "fire".into()),
                    (tr(locale, Key::PrefsVisLine).into(), "line".into()),
                ],
            },
        ),
        item(
            "vis.thin",
            tr(locale, Key::PrefsVisAnalyzerBars),
            "",
            ItemKind::Segmented {
                value: if vis.classic_thin { "1" } else { "0" }.into(),
                options: vec![
                    (tr(locale, Key::PrefsVisThick).into(), "0".into()),
                    (tr(locale, Key::PrefsVisThin).into(), "1".into()),
                ],
            },
        ),
        item(
            "vis.peaks",
            tr(locale, Key::PrefsVisAnalyzerPeaks),
            "",
            ItemKind::Toggle {
                on: vis.classic_peaks,
            },
        ),
        item(
            "vis.scope",
            tr(locale, Key::MenuOscilloscope),
            "",
            ItemKind::Segmented {
                value: vis.classic_scope.clone(),
                options: vec![
                    (tr(locale, Key::PrefsVisDots).into(), "dots".into()),
                    (tr(locale, Key::PrefsVisLines).into(), "lines".into()),
                    (tr(locale, Key::PrefsVisSolid).into(), "solid".into()),
                ],
            },
        ),
    ];
    CardSection {
        title: Some(tr(locale, Key::PrefsSectionClassicSkin).to_string()),
        note: None,
        collapsible: true,
        collapsed_id: Some("disclosure.vis.advanced".to_string()),
        collapsed: !vis.advanced_expanded,
        items,
    }
}
