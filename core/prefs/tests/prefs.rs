// SPDX-License-Identifier: GPL-3.0-or-later

//! Unit tests for `alpaca-prefs` capability filtering, de-technicalized structure, and rack helpers.

use alpaca_i18n::Locale;
use alpaca_prefs::{
    build_settings_model, format_digest, from_normalized, matches_preset, to_normalized,
    AddedSourceSummary, Capabilities, LocalFolderSnapshot, PageContent, PeakLimiterVm,
    PlaybackSnapshot, PrefsSnapshot, PresetPackOption, RackEffectVm, RackLabels, RackModel,
    RackParamKind, RackParamVm, RackPresetValueVm, RackPresetVm, Route, SkinsSnapshot,
    SourceAccountState, SourceDescriptor, UpdateSnapshot, VisualizerSnapshot,
};

fn sample_eq() -> RackEffectVm {
    let eq_params = vec![
        RackParamVm {
            index: 0,
            id: "preamp".into(),
            name: "Preamp".into(),
            kind: RackParamKind::Number {
                min: -12.0,
                max: 12.0,
                default: 0.0,
                taper_log: false,
                unit: "dB".into(),
            },
            value: 3.0,
            readout: "+3.0 dB".into(),
            fader_readout: "+3.0".into(),
            help: String::new(),
        },
        RackParamVm {
            index: 1,
            id: "freq".into(),
            name: "Freq".into(),
            kind: RackParamKind::Number {
                min: 20.0,
                max: 20000.0,
                default: 1000.0,
                taper_log: true,
                unit: "Hz".into(),
            },
            value: 1000.0,
            readout: "1000 Hz".into(),
            fader_readout: "1000 Hz".into(),
            help: String::new(),
        },
    ];
    let preset = RackPresetVm {
        index: 0,
        name: "Warm".into(),
        values: vec![
            RackPresetValueVm {
                param_index: 0,
                value: 3.0,
            },
            RackPresetValueVm {
                param_index: 1,
                value: 1000.0,
            },
        ],
    };
    RackEffectVm {
        index: 0,
        id: "alpaca.eq10".into(),
        name: "10-Band EQ".into(),
        about: "Classic graphic equalizer".into(),
        author: "Alpaca".into(),
        version: "1.0".into(),
        on: true,
        pinned: false,
        is_own: false,
        has_remembered: false,
        digest: "Warm".into(),
        error: String::new(),
        params: eq_params,
        presets: vec![preset],
        active_preset: Some(0),
        ui: Vec::new(),
    }
}

fn sample_snapshot() -> PrefsSnapshot {
    let eq = sample_eq();
    PrefsSnapshot {
        app_version: "0.1.0".into(),
        local_folders: vec![LocalFolderSnapshot {
            name: "Music".into(),
            path_hint: "~/Music".into(),
        }],
        local_tracks_count: 120,
        local_scan_status: "Up to date".into(),
        write_ratings_to_files: false,
        local_advanced_expanded: false,
        added_sources: vec![AddedSourceSummary {
            id: "jellyfin".into(),
            name: "Jellyfin".into(),
            tracks_count: 400,
            account: SourceAccountState::SignedIn {
                name: "mattijs".into(),
            },
            detail: None,
        }],
        addable_sources: vec![SourceDescriptor {
            id: "plex".into(),
            name: "Plex".into(),
            description: "Stream from Plex Media Server".into(),
        }],
        external_source_note: None,
        rack: RackModel {
            title: "Effects".into(),
            input_effects: Vec::new(),
            chain_effects: vec![eq],
            limiter: PeakLimiterVm {
                on: true,
                holding_db: 0.0,
                clipped_recently: false,
                status_text: "Active (−1 dBFS ceiling)".into(),
            },
            user_plugins_count: 0,
            can_manage_plugins: true,
            labels: RackLabels::default(),
        },
        user_plugins: Vec::new(),
        playback: PlaybackSnapshot {
            shuffle: true,
            repeat: false,
            crossfade: false,
            time_remaining: false,
        },
        skins: SkinsSnapshot {
            current_value: "walkit-classic.wsz".into(),
            current_label: "Walkit Classic".into(),
            double_size: false,
            always_on_top: false,
            opacity: 100,
            ..SkinsSnapshot::default()
        },
        visualizer: VisualizerSnapshot {
            engine: "milkdrop".into(),
            show_window: true,
            preset_source: "pack:Built-in".into(),
            packs: vec![PresetPackOption {
                value: "pack:Built-in".into(),
                name: "Built-in".into(),
                count: 5,
                built_in: true,
            }],
            stay_seconds: 25,
            fps: 30,
            warp_mesh: "fine".into(),
            classic_vis_mode: "analyzer".into(),
            classic_analyzer: "normal".into(),
            classic_peaks: true,
            classic_scope: "lines".into(),
            ..VisualizerSnapshot::default()
        },
        locale_pref: "system".into(),
        system_locale_tag: Some("en-US".into()),
        update: UpdateSnapshot::Idle,
        toast: None,
    }
}

#[test]
fn sidebar_has_four_sections_with_music_sources_first() {
    let snap = sample_snapshot();
    let model = build_settings_model(&snap, &Route::LocalMusic, Locale::En, Capabilities::DESKTOP);
    assert_eq!(model.sidebar.len(), 4);
    assert_eq!(model.sidebar[0].title.as_deref(), Some("Music sources"));
    assert_eq!(model.sidebar[0].items[0].title, "This Computer");
    assert_eq!(model.sidebar[0].items[1].title, "Jellyfin");
    assert_eq!(model.sidebar[1].title.as_deref(), Some("Sound"));
    assert!(model.sidebar[1].items[0].lit);
    assert_eq!(model.sidebar[2].title.as_deref(), Some("Look & feel"));
    assert_eq!(model.sidebar[3].title.as_deref(), Some("App"));
}

#[test]
fn mobile_capabilities_hide_desktop_chrome_and_reveal_links() {
    let snap = sample_snapshot();
    let model = build_settings_model(&snap, &Route::Skins, Locale::En, Capabilities::MOBILE_IOS);
    assert_eq!(model.sidebar[0].items[0].title, "This Phone");
    let PageContent::Items { sections, .. } = &model.page else {
        panic!("expected items page");
    };
    assert!(!sections
        .iter()
        .flat_map(|s| &s.items)
        .any(|i| i.id == "double" || i.id == "skins.reveal"));
    assert!(sections
        .iter()
        .flat_map(|s| &s.items)
        .any(|i| i.id == "lists.font"));
}

#[test]
fn visualizer_advanced_card_starts_collapsed() {
    let snap = sample_snapshot();
    let model = build_settings_model(&snap, &Route::Visualizer, Locale::En, Capabilities::DESKTOP);
    let PageContent::Items { sections, .. } = &model.page else {
        panic!("expected items page");
    };
    let adv = sections.last().unwrap();
    assert!(adv.collapsible);
    assert!(adv.collapsed);
}

#[test]
fn rack_helpers_compute_digest_preset_match_and_log_taper() {
    let snap = sample_snapshot();
    let eff = &snap.rack.chain_effects[0];
    assert!(matches_preset(eff, &eff.presets[0]));
    assert_eq!(format_digest(eff, "Off"), "Warm");

    let log_kind = &eff.params[1].kind;
    let norm = to_normalized(log_kind, 200.0);
    let back = from_normalized(log_kind, norm);
    assert!((back - 200.0).abs() < 0.01);

    let json = serde_json::to_string(&build_settings_model(
        &snap,
        &Route::Effects,
        Locale::En,
        Capabilities::DESKTOP,
    ))
    .unwrap();
    let decoded: alpaca_prefs::SettingsModel = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded.active_route, Route::Effects);
}
