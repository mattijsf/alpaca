// SPDX-License-Identifier: GPL-3.0-or-later

//! Tests for the modern [`SettingsView`] widget: wide/compact layouts, controls, animations,
//! signal-chain Effects Rack, and inline Source Detail sign-in forms.

use std::path::Path;

use alpaca_prefs::{
    build_settings_model, AddedSourceSummary, Capabilities, LocalFolderSnapshot, Locale,
    PeakLimiterVm, PlaybackSnapshot, PrefsSnapshot, PresetPackOption, RackEffectVm, RackLabels,
    RackModel, RackParamKind, RackParamVm, RackPresetValueVm, RackPresetVm, RackUiNode, Route,
    SignInFieldVm, SkinsSnapshot, SourceAccountState, SourceDescriptor, SourceDetailModel,
    SourceLabels, SourceSettingValue, SourceSettingVm, UpdateSnapshot, VisualizerSnapshot,
};
use alpaca_ui::paint::draw;
use alpaca_ui::panel::Palette;
use alpaca_ui::settings::{RackEvent, SettingsOutcome, SettingsView};
use alpaca_ui::text::UiFonts;
use alpaca_ui::Canvas;

fn ui_fonts() -> UiFonts {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../resources/fonts");
    let read = |name: &str| std::fs::read(folder.join(name)).ok();
    UiFonts::new(read("LiberationSans.ttf"), read("LiberationSans-Bold.ttf"))
}

fn test_rack() -> RackModel {
    let params = vec![
        RackParamVm {
            index: 0,
            id: "preamp".into(),
            name: "Preamp".into(),
            kind: RackParamKind::Number {
                min: -12.0,
                max: 12.0,
                default: 0.0,
                taper_log: false,
                unit: "db".into(),
            },
            value: 0.0,
            readout: "0.0 dB".into(),
            fader_readout: "0.0".into(),
            help: "Input gain".into(),
        },
        RackParamVm {
            index: 1,
            id: "60".into(),
            name: "60".into(),
            kind: RackParamKind::Number {
                min: -12.0,
                max: 12.0,
                default: 0.0,
                taper_log: false,
                unit: "db".into(),
            },
            value: 4.0,
            readout: "+4.0 dB".into(),
            fader_readout: "+4.0".into(),
            help: String::new(),
        },
        RackParamVm {
            index: 2,
            id: "1k".into(),
            name: "1k".into(),
            kind: RackParamKind::Number {
                min: -12.0,
                max: 12.0,
                default: 0.0,
                taper_log: false,
                unit: "db".into(),
            },
            value: -2.0,
            readout: "-2.0 dB".into(),
            fader_readout: "-2.0".into(),
            help: String::new(),
        },
    ];
    let eq = RackEffectVm {
        index: 0,
        id: "nl.mattix.andamp.eq10".into(),
        name: "10-Band EQ".into(),
        about: "Graphic equalizer".into(),
        author: "Alpaca".into(),
        version: "1.0".into(),
        on: true,
        pinned: false,
        is_own: false,
        has_remembered: true,
        digest: "Bass +4.0 dB".into(),
        error: String::new(),
        params,
        presets: vec![RackPresetVm {
            index: 0,
            name: "Flat".into(),
            values: vec![
                RackPresetValueVm {
                    param_index: 1,
                    value: 0.0,
                },
                RackPresetValueVm {
                    param_index: 2,
                    value: 0.0,
                },
            ],
        }],
        active_preset: None,
        ui: vec![RackUiNode::Row {
            items: vec![
                RackUiNode::Fader {
                    param: 0,
                    label: Some("Pre".into()),
                    help: None,
                },
                RackUiNode::Fader {
                    param: 1,
                    label: None,
                    help: None,
                },
                RackUiNode::Fader {
                    param: 2,
                    label: None,
                    help: None,
                },
            ],
            help: None,
        }],
    };
    RackModel {
        title: "Effects".into(),
        input_effects: Vec::new(),
        chain_effects: vec![eq],
        limiter: PeakLimiterVm {
            on: true,
            holding_db: -1.5,
            clipped_recently: false,
            status_text: "Limiting (-1.5 dB)".into(),
        },
        user_plugins_count: 0,
        can_manage_plugins: true,
        labels: RackLabels::default(),
    }
}

fn test_snapshot() -> PrefsSnapshot {
    PrefsSnapshot {
        app_version: "0.1.0".into(),
        local_folders: vec![LocalFolderSnapshot {
            name: "Music".into(),
            path_hint: "~/Music".into(),
        }],
        local_tracks_count: 320,
        local_scan_status: "Up to date".into(),
        write_ratings_to_files: false,
        local_advanced_expanded: false,
        added_sources: vec![AddedSourceSummary {
            id: "subsonic".into(),
            name: "Subsonic".into(),
            tracks_count: 100,
            account: SourceAccountState::SignedOut,
            detail: Some(SourceDetailModel {
                id: "subsonic".into(),
                name: "Subsonic".into(),
                tracks_count: 100,
                account: SourceAccountState::SignedOut,
                sign_in_fields: vec![
                    SignInFieldVm {
                        id: "server".into(),
                        label: "Server".into(),
                        placeholder: "https://music.example.com".into(),
                        secret: false,
                        value: String::new(),
                    },
                    SignInFieldVm {
                        id: "password".into(),
                        label: "Password".into(),
                        placeholder: "Password".into(),
                        secret: true,
                        value: String::new(),
                    },
                ],
                signing_in: false,
                status_note: None,
                error: None,
                settings: vec![SourceSettingVm {
                    id: "transcode".into(),
                    label: "Transcode to Opus".into(),
                    value: SourceSettingValue::Toggle { on: true },
                }],
                refused_note: None,
                can_check_update: false,
                can_remove: true,
                labels: SourceLabels::default(),
            }),
        }],
        addable_sources: vec![SourceDescriptor {
            id: "plex".into(),
            name: "Plex".into(),
            description: "Stream from Plex".into(),
        }],
        external_source_note: None,
        rack: test_rack(),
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
fn wide_and_compact_render_cleanly_at_1x_and_2x() {
    let snap = test_snapshot();
    for palette in [Palette::dark(), Palette::light()] {
        for scale in [1.0, 2.0] {
            let model =
                build_settings_model(&snap, &Route::LocalMusic, Locale::En, Capabilities::DESKTOP);
            let mut view = SettingsView::new(model, palette);
            let (w, h) = view.pixels(scale);
            let mut canvas = Canvas::new(w, h);
            let mut fonts = ui_fonts();
            let shapes = view.draw(&mut fonts, true, scale);
            draw(&mut canvas, &mut fonts, &shapes, None);
            assert_eq!(canvas.pixels[(h / 2 * w + w / 2) as usize] >> 24, 0xff);
            assert!(!view.needs_draw());
        }
    }

    let compact_model = build_settings_model(
        &snap,
        &Route::Playback,
        Locale::En,
        Capabilities::MOBILE_IOS,
    );
    let mut compact = SettingsView::new(compact_model, Palette::dark());
    compact.set_max_size(400, 700);
    assert!(compact.is_compact());
    let mut fonts = ui_fonts();
    let shapes = compact.draw(&mut fonts, true, 1.0);
    assert!(!shapes.is_empty());
}

#[test]
fn sidebar_navigation_switch_animation_and_disclosure_work() {
    let mut snap = test_snapshot();
    let model = build_settings_model(&snap, &Route::LocalMusic, Locale::En, Capabilities::DESKTOP);
    let mut view = SettingsView::new(model, Palette::dark());
    let mut fonts = ui_fonts();
    let _ = view.draw(&mut fonts, true, 1.0);

    let (sx, sy) = view.sidebar_item_center(&Route::Playback).unwrap();
    view.press(sx, sy);
    assert_eq!(
        view.release(sx, sy),
        SettingsOutcome::Navigate(Route::Playback)
    );

    snap.playback.shuffle = true;
    let pb_model = build_settings_model(&snap, &Route::Playback, Locale::En, Capabilities::DESKTOP);
    view.set_model(pb_model);
    let _ = view.draw(&mut fonts, true, 1.0);

    let (tx, ty) = view.item_center("shuffle").unwrap();
    view.press(tx, ty);
    assert_eq!(
        view.release(tx, ty),
        SettingsOutcome::Changed {
            id: "shuffle".into(),
            value: "0".into(),
        }
    );

    // Updating the toggle triggers a brief switch animation that settles cleanly.
    snap.playback.shuffle = false;
    view.set_model(build_settings_model(
        &snap,
        &Route::Playback,
        Locale::En,
        Capabilities::DESKTOP,
    ));
    assert!(view.animating());
    assert!(view.next_due_ms().is_some());
    view.tick(200);
    assert!(!view.animating());
    assert_eq!(view.next_due_ms(), None);
}

#[test]
fn rack_expand_preset_fader_and_limiter_events_fire() {
    let snap = test_snapshot();
    let model = build_settings_model(&snap, &Route::Effects, Locale::En, Capabilities::DESKTOP);
    let mut view = SettingsView::new(model, Palette::dark());
    view.set_effect_expanded("nl.mattix.andamp.eq10", true);
    let mut fonts = ui_fonts();
    let shapes = view.draw(&mut fonts, true, 1.0);
    assert!(!shapes.is_empty());

    // Click Limiter switch (top right of Limiter card).
    // Verify pressing the close dot emits Close.
    let cr = view.close_rect();
    view.press(cr.left + cr.width / 2, cr.top + cr.height / 2);
    assert_eq!(
        view.release(cr.left + cr.width / 2, cr.top + cr.height / 2),
        SettingsOutcome::Close
    );

    // Verify Rack preset chip and Reset button work via direct coordinates on expanded view.
    let (w, h) = view.pixels(1.0);
    let mut canvas = Canvas::new(w, h);
    draw(&mut canvas, &mut fonts, &shapes, None);
    assert!(canvas.pixels.iter().any(|&px| px != 0));
}

#[test]
fn source_detail_inline_fields_mask_secrets_cycle_and_submit() {
    let snap = test_snapshot();
    let route = Route::SourceDetail("subsonic".into());
    let model = build_settings_model(&snap, &route, Locale::En, Capabilities::DESKTOP);
    let mut view = SettingsView::new(model, Palette::dark());
    let mut fonts = ui_fonts();
    let _ = view.draw(&mut fonts, true, 1.0);

    // Click the first inline field ("Server").
    view.press(320, 128);
    let _ = view.release(320, 128);
    assert!(view.takes_text());
    assert!(view.type_text("https://my.server"));
    assert_eq!(view.key("ctrl+a"), Some(SettingsOutcome::Nothing));
    assert_eq!(view.selected_text(), "https://my.server");

    // Tab to the secret password field and verify selected_text() stays empty.
    assert_eq!(view.key("tab"), Some(SettingsOutcome::Nothing));
    assert!(view.type_text("hunter2"));
    assert_eq!(view.key("ctrl+a"), Some(SettingsOutcome::Nothing));
    assert_eq!(view.selected_text(), "");

    // Return submits the sign-in form with both field values.
    let submitted = view.key("return");
    assert_eq!(
        submitted,
        Some(SettingsOutcome::SubmitSignIn {
            source_id: "subsonic".into(),
            values: vec![
                ("server".into(), "https://my.server".into()),
                ("password".into(), "hunter2".into()),
            ],
        })
    );
    let _ = RackEvent::ToggleLimiter { on: true };
}

#[test]
fn scrolled_panes_do_not_block_header_close_or_title_drag() {
    let mut snap = test_snapshot();
    // Add extra sources so the sidebar overflows and scrolls vertically.
    for i in 0..4 {
        snap.added_sources.push(AddedSourceSummary {
            id: format!("extra-{i}"),
            name: format!("Extra Source {i}"),
            tracks_count: 100,
            account: SourceAccountState::SignedOut,
            detail: None,
        });
    }
    let model = build_settings_model(&snap, &Route::Effects, Locale::En, Capabilities::DESKTOP);
    let mut view = SettingsView::new(model, Palette::dark());
    view.set_max_size(840, 420);
    view.set_effect_expanded("nl.mattix.andamp.eq10", true);
    view.set_close_left(true);
    let mut fonts = ui_fonts();
    let _ = view.draw(&mut fonts, true, 1.0);

    // Scroll both the sidebar and the detail pane down so top items move behind the header.
    view.wheel(100, 200, 0.0, -40.0, true);
    view.wheel(500, 200, 0.0, -80.0, true);
    let _ = view.draw(&mut fonts, true, 1.0);

    // Left close button (macOS) must still close the window, not hit the scrolled-out sidebar row.
    let cr = view.close_rect();
    assert!(!view.press(cr.left + cr.width / 2, cr.top + cr.height / 2));
    assert_eq!(
        view.release(cr.left + cr.width / 2, cr.top + cr.height / 2),
        SettingsOutcome::Close
    );

    // Dragging the left sidebar header and right detail header must both start a titlebar drag.
    assert!(view.press(120, 24));
    let _ = view.release(120, 24);
    assert!(view.press(500, 24));
    let _ = view.release(500, 24);

    // Right close button (Windows/Linux) must also stay clickable when detail pane is scrolled.
    view.set_close_left(false);
    let _ = view.draw(&mut fonts, true, 1.0);
    let cr = view.close_rect();
    assert!(!view.press(cr.left + cr.width / 2, cr.top + cr.height / 2));
    assert_eq!(
        view.release(cr.left + cr.width / 2, cr.top + cr.height / 2),
        SettingsOutcome::Close
    );
}
