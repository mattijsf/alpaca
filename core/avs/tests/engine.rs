// SPDX-License-Identifier: GPL-3.0-or-later

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

use alpaca_avs::builtins::beat_color::{AvsBpmMode, CustomBpmRenderer};
use alpaca_avs::builtins::blitter_particle::MovingParticleRenderer;
use alpaca_avs::{
    AvsAudioFrame, AvsBlendMode, AvsBuffers, AvsComponent, AvsComponentRenderer, AvsComponentType,
    AvsComponents, AvsEffectListConfig, AvsEngine, AvsFrame, AvsIdlePreset, AvsParser, AvsPreset,
    AvsRenderState, OPAQUE,
};

const RED: u32 = 0xFFFF_0000;
const GREEN: u32 = 0xFF00_FF00;
const WHITE: u32 = 0xFFFF_FFFF;
const INK: u32 = 0xFF20_4060;
const INK_INVERTED: u32 = 0xFFDF_BF9F;

const ON_BEAT_CLEAR: i32 = 5;
const BUFFER_SAVE: i32 = 18;
const SUPER_SCOPE: i32 = 36;
const INVERT: i32 = 37;
const SVP: i32 = 10;

fn int32(v: i32) -> [u8; 4] {
    v.to_le_bytes()
}

fn words(vals: &[i32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vals.len() * 4);
    for &v in vals {
        out.extend_from_slice(&int32(v));
    }
    out
}

fn dummy_builtin(name: &'static str) -> AvsComponent {
    AvsComponent::Builtin {
        id: 0,
        kind: AvsComponentType {
            name,
            group: "Trans",
        },
        body: Vec::new(),
    }
}

fn list_comp(config: AvsEffectListConfig, children: Vec<AvsComponent>) -> AvsComponent {
    AvsComponent::EffectList {
        config,
        components: children,
        body: Vec::new(),
    }
}

#[test]
fn empty_preset_and_clear_every_frame_semantics() {
    let mut engine = AvsEngine::new(4, 4);
    engine.load(&AvsPreset::new(true, Vec::new()));
    assert!(engine.render_silent().pixels().iter().all(|&p| p == OPAQUE));

    let mut persist = AvsEngine::new(2, 2);
    persist.frame_mut().pixels_mut().fill(RED);
    persist.load(&AvsPreset::new(false, Vec::new()));
    let _ = persist.render_silent();
    assert!(persist.frame().pixels().iter().all(|&p| p == RED));

    persist.load(&AvsPreset::new(true, Vec::new()));
    let _ = persist.render_silent();
    assert!(persist.frame().pixels().iter().all(|&p| p == OPAQUE));
}

#[test]
fn unimplemented_components_deduplicate_and_reset_on_reload() {
    let mut engine = AvsEngine::new(2, 2);
    engine.load(&AvsPreset::new(
        false,
        vec![
            dummy_builtin("SVP"),
            dummy_builtin("SVP"),
            dummy_builtin("AVI"),
            AvsComponent::Ape {
                name: "Nonsense FX".to_string(),
                body: vec![0; 4],
            },
        ],
    ));
    assert_eq!(engine.unimplemented(), &["SVP", "AVI", "Nonsense FX"]);

    engine.load(&AvsPreset::new(
        false,
        vec![list_comp(
            AvsEffectListConfig::default(),
            vec![
                dummy_builtin("AVI"),
                list_comp(AvsEffectListConfig::default(), vec![dummy_builtin("SVP")]),
            ],
        )],
    ));
    assert_eq!(engine.unimplemented(), &["AVI", "SVP"]);

    engine.load(&AvsPreset::new(false, Vec::new()));
    assert!(engine.unimplemented().is_empty());
}

#[test]
fn stateful_components_and_apes_run_through_unified_table() {
    let mut engine = AvsEngine::new(2, 2);
    engine.frame_mut().pixels_mut().fill(GREEN);
    let body = words(&[0xFF_0000, 0, 2]);
    let c = AvsComponent::Builtin {
        id: ON_BEAT_CLEAR,
        kind: AvsComponents::get(ON_BEAT_CLEAR).unwrap(),
        body,
    };
    engine.load(&AvsPreset::new(false, vec![c.clone(), c]));

    let _ = engine.render(&AvsAudioFrame::with_beat(true));
    assert!(engine.frame().pixels().iter().all(|&p| p == GREEN));

    let _ = engine.render(&AvsAudioFrame::with_beat(true));
    assert!(engine.frame().pixels().iter().all(|&p| p == RED));

    // APE lookup: Color Reduction
    let mut ape_engine = AvsEngine::new(2, 2);
    let grey = 0xFF7F_7F7F;
    ape_engine.frame_mut().pixels_mut().fill(grey);
    let mut cr_body = vec![0_u8; 260];
    cr_body.extend_from_slice(&int32(1));
    ape_engine.load(&AvsPreset::new(
        false,
        vec![AvsComponent::Ape {
            name: "Color Reduction".to_string(),
            body: cr_body,
        }],
    ));
    let _ = ape_engine.render_silent();
    assert!(ape_engine.unimplemented().is_empty());
    assert!(ape_engine.frame().pixels().iter().all(|&p| p != grey));

    let supported: Vec<_> = AvsEngine::supported().collect();
    assert!(supported.contains(&"Color Reduction"));
    assert!(supported.contains(&"Channel Shift"));
    assert!(supported.contains(&"Simple"));
}

#[test]
fn effect_list_beat_gating_blends_and_buffer_mask() {
    let invert = AvsComponent::Builtin {
        id: INVERT,
        kind: AvsComponents::get(INVERT).unwrap(),
        body: words(&[1]),
    };

    // On-beat flash on a disabled list
    let mut beat_engine = AvsEngine::new(2, 2);
    beat_engine.frame_mut().pixels_mut().fill(INK);
    beat_engine.load(&AvsPreset::new(
        false,
        vec![list_comp(
            AvsEffectListConfig {
                enabled: false,
                input: AvsBlendMode::Replace,
                only_on_beat: true,
                on_beat_frames: 1,
                ..AvsEffectListConfig::default()
            },
            vec![invert.clone()],
        )],
    ));
    let _ = beat_engine.render(&AvsAudioFrame::with_beat(false));
    assert!(beat_engine.frame().pixels().iter().all(|&p| p == INK));
    let _ = beat_engine.render(&AvsAudioFrame::with_beat(true));
    assert!(beat_engine
        .frame()
        .pixels()
        .iter()
        .all(|&p| p == INK_INVERTED));

    // Additive output with Ignore input does not add target to itself
    let mut add_engine = AvsEngine::new(2, 2);
    add_engine.frame_mut().pixels_mut().fill(RED);
    add_engine.load(&AvsPreset::new(
        false,
        vec![list_comp(
            AvsEffectListConfig {
                input: AvsBlendMode::Ignore,
                output: AvsBlendMode::Additive,
                ..AvsEffectListConfig::default()
            },
            Vec::new(),
        )],
    ));
    for _ in 0..3 {
        let _ = add_engine.render_silent();
    }
    assert!(add_engine.frame().pixels().iter().all(|&p| p == RED));

    // Replace vs Ignore input
    let mut replaced = AvsEngine::new(2, 2);
    replaced.frame_mut().pixels_mut().fill(RED);
    replaced.load(&AvsPreset::new(
        false,
        vec![list_comp(
            AvsEffectListConfig {
                input: AvsBlendMode::Replace,
                output: AvsBlendMode::Replace,
                ..AvsEffectListConfig::default()
            },
            vec![invert.clone()],
        )],
    ));
    let _ = replaced.render_silent();
    assert!(replaced.frame().pixels().iter().all(|&p| p == 0xFF00_FFFF));

    let mut ignored = AvsEngine::new(2, 2);
    ignored.frame_mut().pixels_mut().fill(RED);
    ignored.load(&AvsPreset::new(
        false,
        vec![list_comp(
            AvsEffectListConfig {
                input: AvsBlendMode::Ignore,
                output: AvsBlendMode::Replace,
                ..AvsEffectListConfig::default()
            },
            vec![invert],
        )],
    ));
    let _ = ignored.render_silent();
    assert!(ignored.frame().pixels().iter().all(|&p| p == WHITE));

    // Buffer Save + Buffer mask
    let buf_save = |action: i32, slot: i32| AvsComponent::Builtin {
        id: BUFFER_SAVE,
        kind: AvsComponents::get(BUFFER_SAVE).unwrap(),
        body: words(&[action, slot, 0, 255]),
    };
    let mut buf_engine = AvsEngine::new(2, 2);
    buf_engine.frame_mut().pixels_mut().fill(RED);
    buf_engine.load(&AvsPreset::new(
        false,
        vec![
            buf_save(0, 1),
            list_comp(
                AvsEffectListConfig {
                    input: AvsBlendMode::Replace,
                    output: AvsBlendMode::Replace,
                    clear_frame: true,
                    ..AvsEffectListConfig::default()
                },
                Vec::new(),
            ),
            buf_save(1, 1),
        ],
    ));
    let _ = buf_engine.render_silent();
    assert!(buf_engine.frame().pixels().iter().all(|&p| p == RED));

    let mut masked = AvsEngine::new(2, 2);
    masked.frame_mut().pixels_mut().fill(RED);
    masked.load(&AvsPreset::new(
        false,
        vec![
            buf_save(0, 2),
            list_comp(
                AvsEffectListConfig {
                    input: AvsBlendMode::Buffer,
                    in_buffer: 2,
                    output: AvsBlendMode::Replace,
                    ..AvsEffectListConfig::default()
                },
                Vec::new(),
            ),
        ],
    ));
    let _ = masked.render_silent();
    assert!(masked.frame().pixels().iter().all(|&p| p == RED));
}

#[test]
fn buffer_bank_lazy_allocation_and_engine_resize() {
    let mut buffers = AvsBuffers::new(2, 2);
    assert_eq!(buffers.allocated(), 0);
    let _ = buffers.get_or_alloc(3);
    assert_eq!(buffers.allocated(), 1);
    let _ = buffers.get_or_alloc(3);
    assert_eq!(buffers.allocated(), 1);
    assert!(buffers.get_or_alloc(buffers.len()).is_none());

    assert!(!buffers.resize(2, 2));
    assert_eq!(buffers.allocated(), 1);
    assert!(buffers.resize(4, 4));
    assert_eq!(buffers.allocated(), 0);
    assert_eq!(buffers.get_or_alloc(0).unwrap().width(), 4);

    let mut engine = AvsEngine::new(2, 2);
    engine.resize(8, 6);
    assert_eq!(engine.frame().width(), 8);
    assert_eq!(engine.frame().height(), 6);
}

#[test]
fn idle_preset_is_runnable_and_draws_within_three_frames() {
    let preset = AvsIdlePreset::preset();
    assert!(AvsEngine::can_run(&preset));

    let mut engine = AvsEngine::new(64, 48);
    engine.load(&preset);
    assert!(engine.unimplemented().is_empty());

    let loud = AvsAudioFrame::new(
        vec![0.8; AvsAudioFrame::SAMPLES],
        vec![0.0; AvsAudioFrame::SAMPLES],
        true,
    );
    for _ in 0..3 {
        let _ = engine.render(&loud);
    }
    assert!(engine.frame().pixels().iter().any(|&p| p != OPAQUE));
}

fn scope_component(
    id: i32,
    init: &str,
    per_frame: &str,
    per_point: &str,
    lines: bool,
) -> AvsComponent {
    let mut body = vec![1_u8];
    for s in [per_point, per_frame, "", init] {
        body.extend_from_slice(&int32(s.len() as i32));
        body.extend_from_slice(s.as_bytes());
    }
    body.extend_from_slice(&int32(0));
    body.extend_from_slice(&int32(1));
    body.extend_from_slice(&int32(0x00FF_FFFF));
    body.extend_from_slice(&int32(i32::from(lines)));
    body.extend_from_slice(&int32(id));
    AvsComponent::Builtin {
        id: SUPER_SCOPE,
        kind: AvsComponents::get(SUPER_SCOPE).unwrap(),
        body,
    }
}

#[test]
fn shared_eel_isolates_local_variables_across_sibling_scopes() {
    let setter = scope_component(1, "n=1;", "q=0.5;", "x=-1;y=-1;", true);
    let reader = scope_component(2, "n=8;", "", "x=i*2-1;y=q;", true);

    let mut engine = AvsEngine::new(32, 32);
    engine.load(&AvsPreset::new(true, vec![setter, reader]));
    let _ = engine.render_silent();

    let rows: Vec<usize> = (0..32)
        .filter(|&y| (0..32).any(|x| engine.frame().get(x, y) != OPAQUE))
        .collect();
    assert!(!rows.is_empty());
    assert_eq!(*rows.iter().max().unwrap(), 16);

    // Independent rotation accumulators across 4 scopes
    let scopes: Vec<AvsComponent> = (0..4)
        .map(|k| {
            scope_component(
                10 + k,
                "rz=0;rdz=1;n=2;",
                "rz=rz+rdz;",
                "x=i*2-1;y=rz/90;",
                true,
            )
        })
        .collect();
    let mut rot_engine = AvsEngine::new(64, 64);
    rot_engine.load(&AvsPreset::new(true, scopes));
    for _ in 0..30 {
        let _ = rot_engine.render_silent();
    }
    let rot_rows: Vec<usize> = (0..64)
        .filter(|&y| (0..64).any(|x| rot_engine.frame().get(x, y) != OPAQUE))
        .collect();
    assert!((40..=44).contains(rot_rows.iter().max().unwrap()));

    // Independent `n` point counts
    let many = scope_component(1, "n=32;", "", "x=i*2-1;y=-0.5;", false);
    let few = scope_component(2, "n=2;", "", "x=i*2-1;y=0.5;", false);
    let mut n_engine = AvsEngine::new(64, 32);
    n_engine.load(&AvsPreset::new(true, vec![many, few]));
    for _ in 0..3 {
        let _ = n_engine.render_silent();
    }
    let many_row = (0..64)
        .filter(|&x| n_engine.frame().get(x, 8) != OPAQUE)
        .count();
    let few_row = (0..64)
        .filter(|&x| n_engine.frame().get(x, 23) != OPAQUE)
        .count();
    assert!(many_row >= 16);
    assert!(few_row <= 4);
}

#[test]
fn real_serialized_preset_with_nested_scope_and_unimplemented_sibling_draws() {
    let build_preset = |per_point: &str, init: &str, clear: bool, extra: &[u8]| -> Vec<u8> {
        let mut scope_body = vec![1_u8];
        for s in [per_point, "", "", init] {
            scope_body.extend_from_slice(&int32(s.len() as i32));
            scope_body.extend_from_slice(s.as_bytes());
        }
        scope_body.extend_from_slice(&words(&[0, 1, 0xFF_FFFF, 0]));

        let mut list_body = vec![0_u8; 37];
        list_body[0] = 0x80;
        list_body[4] = 36;
        list_body.extend_from_slice(&int32(SUPER_SCOPE));
        list_body.extend_from_slice(&int32(scope_body.len() as i32));
        list_body.extend_from_slice(&scope_body);
        list_body.extend_from_slice(extra);

        let mut out = b"Nullsoft AVS Preset 0.2\x1a".to_vec();
        out.push(u8::from(clear));
        out.extend_from_slice(&int32(AvsComponents::EFFECT_LIST));
        out.extend_from_slice(&int32(list_body.len() as i32));
        out.extend_from_slice(&list_body);
        out
    };

    let bytes = build_preset("x = 0; y = i * 2 - 1;", "n = 33", false, &[]);
    let preset = AvsParser::parse(&bytes).unwrap();
    let mut engine = AvsEngine::new(33, 33);
    engine.load(&preset);
    assert!(engine.unimplemented().is_empty());
    let frame = engine.render_silent();
    let lit = (0..33).filter(|&y| frame.get(16, y) != OPAQUE).count();
    assert!(lit > 16);

    let mut extra_svp = Vec::new();
    extra_svp.extend_from_slice(&int32(SVP));
    extra_svp.extend_from_slice(&int32(0));
    let mixed = AvsParser::parse(&build_preset(
        "x = 0; y = i * 2 - 1;",
        "n = 33",
        true,
        &extra_svp,
    ))
    .unwrap();
    engine.load(&mixed);
    assert_eq!(engine.unimplemented(), &["SVP"]);
    assert!(engine.render_silent().pixels().iter().any(|&p| p != OPAQUE));
}

#[test]
fn custom_bpm_and_moving_particle_behavior() {
    let beat_after = |r: &mut CustomBpmRenderer, heard: bool| -> bool {
        let mut state = AvsRenderState::new(AvsBuffers::new(1, 1));
        state.beat = heard;
        let mut frame = AvsFrame::new(1, 1);
        r.render(&mut frame, &AvsAudioFrame::with_beat(heard), &mut state);
        state.beat
    };

    let mut rev = CustomBpmRenderer::new(true, AvsBpmMode::Reverse, 500, 0, 0);
    assert!(!beat_after(&mut rev, true));
    assert!(beat_after(&mut rev, false));

    let mut skip_one = CustomBpmRenderer::new(true, AvsBpmMode::Skip, 500, 1, 0);
    let passed: Vec<bool> = (0..6).map(|_| beat_after(&mut skip_one, true)).collect();
    assert_eq!(passed, vec![false, true, false, true, false, true]);

    let now = Arc::new(AtomicI64::new(0));
    let now_cl = Arc::clone(&now);
    let mut arb = CustomBpmRenderer::with_clock(
        true,
        AvsBpmMode::Arbitrary,
        1000,
        0,
        0,
        Arc::new(move || now_cl.load(Ordering::Relaxed)),
    );
    let beats = (0..60)
        .filter(|_| {
            now.fetch_add(33, Ordering::Relaxed);
            beat_after(&mut arb, false)
        })
        .count();
    assert_eq!(beats, 1);

    // Moving Particle spring motion & beat decay
    let mut p =
        MovingParticleRenderer::new(true, true, WHITE, 16, 2, 32, Some(AvsBlendMode::Replace));
    let mut f_beat = AvsFrame::new(65, 65);
    let mut f_next = AvsFrame::new(65, 65);
    let mut f_after = AvsFrame::new(65, 65);
    let mut st = AvsRenderState::new(AvsBuffers::new(65, 65));
    st.beat = true;
    p.render(&mut f_beat, &AvsAudioFrame::silent(), &mut st);
    st.beat = false;
    p.render(&mut f_next, &AvsAudioFrame::silent(), &mut st);
    p.render(&mut f_after, &AvsAudioFrame::silent(), &mut st);

    let lit_beat = f_beat.pixels().iter().filter(|&&px| px != OPAQUE).count();
    let lit_next = f_next.pixels().iter().filter(|&&px| px != OPAQUE).count();
    let lit_after = f_after.pixels().iter().filter(|&&px| px != OPAQUE).count();
    assert!(lit_next > 0 && lit_next < lit_beat);
    assert!(lit_after > 0 && lit_after < lit_next);

    let mut one_px =
        MovingParticleRenderer::new(true, false, WHITE, 16, 1, 1, Some(AvsBlendMode::Replace));
    let mut f_one = AvsFrame::new(65, 65);
    one_px.render(&mut f_one, &AvsAudioFrame::silent(), &mut st);
    assert_eq!(f_one.pixels().iter().filter(|&&px| px != OPAQUE).count(), 1);
}

#[test]
fn blitter_feedback_honors_bilinear_flag() {
    use alpaca_avs::builtins::blitter_particle::BlitterFeedbackRenderer;

    let mut sharp = AvsFrame::new(16, 16);
    sharp.set(8, 8, WHITE);
    let mut smooth = sharp.clone();
    let mut st = AvsRenderState::new(AvsBuffers::new(16, 16));

    // zoom = 16 (magnify), beat_zoom = 16, blend = 0 (replace), on_beat = 0, bilinear = 0 vs 1
    let mut nearest = BlitterFeedbackRenderer::read(&words(&[16, 16, 0, 0, 0]));
    let mut bilinear = BlitterFeedbackRenderer::read(&words(&[16, 16, 0, 0, 1]));

    nearest.render(&mut sharp, &AvsAudioFrame::silent(), &mut st);
    bilinear.render(&mut smooth, &AvsAudioFrame::silent(), &mut st);

    assert!(sharp.pixels().iter().all(|&p| p == OPAQUE || p == WHITE));
    assert!(
        smooth.pixels().iter().any(|&p| p != OPAQUE && p != WHITE),
        "bilinear sampling should produce intermediate interpolated colors"
    );
}
