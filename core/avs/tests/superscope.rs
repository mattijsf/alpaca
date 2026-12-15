// SPDX-License-Identifier: GPL-3.0-or-later

use alpaca_avs::builtins::superscope::{
    scope_channel, scope_mark, scope_to_pixel, ScopeColourWalk, ScopeMark, SuperScopeConfig,
    SuperScopeReader, SuperScopeRenderer,
};
use alpaca_avs::{
    AvsAudioChannel, AvsAudioFrame, AvsAudioSource, AvsBuffers, AvsComponentRenderer, AvsFrame,
    AvsRenderState, Eel, OPAQUE,
};

const WIDTH: usize = 33;
const HEIGHT: usize = 33;
const DOTS: i32 = 0;
const LINES: i32 = 1;

fn int32(v: i32) -> [u8; 4] {
    v.to_le_bytes()
}

fn scope_bytes(code: [&str; 4], flags: i32, colours: &[i32], draw_mode: i32) -> Vec<u8> {
    let mut out = vec![1_u8];
    for s in code {
        out.extend_from_slice(&int32(s.len() as i32));
        out.extend_from_slice(s.as_bytes());
    }
    out.extend_from_slice(&int32(flags));
    out.extend_from_slice(&int32(colours.len() as i32));
    for &c in colours {
        out.extend_from_slice(&int32(c));
    }
    out.extend_from_slice(&int32(draw_mode));
    out
}

#[test]
fn superscope_maths_and_palette_walk_match_vis_avs() {
    assert_eq!(scope_mark(0.0, 0.0, false), ScopeMark::Dot);
    assert_eq!(scope_mark(0.0, -5.0, false), ScopeMark::Dot);
    assert_eq!(scope_mark(0.0, 1.0, false), ScopeMark::None);
    assert_eq!(scope_mark(0.0, 0.00001, false), ScopeMark::None);
    assert_eq!(scope_mark(0.0, f64::NAN, false), ScopeMark::None);

    assert_eq!(scope_mark(1.0, 0.0, false), ScopeMark::Line);
    assert_eq!(scope_mark(2.0, 0.0, false), ScopeMark::Line);
    assert_eq!(scope_mark(1.0, 0.0, true), ScopeMark::None);
    assert_eq!(scope_mark(0.0, 0.0, true), ScopeMark::Dot);

    assert_eq!(scope_to_pixel(-1.0, 100), 0);
    assert_eq!(scope_to_pixel(0.0, 100), 50);
    assert_eq!(scope_to_pixel(-0.948, 100), 2);
    assert_eq!(scope_to_pixel(1.0, 100), 100);
    assert_eq!(scope_to_pixel(f64::NAN, 100), -1);

    assert_eq!(scope_channel(0.5), 127);
    assert_eq!(scope_channel(0.0), 0);
    assert_eq!(scope_channel(-3.0), 0);
    assert_eq!(scope_channel(1.0), 255);
    assert_eq!(scope_channel(7.0), 255);
    assert_eq!(scope_channel(f64::NAN), 0);

    let mut walk = ScopeColourWalk::new(vec![0xFFFF_0000, 0xFF00_00FF]);
    assert_eq!(walk.next_colour(), 0xFFF7_0003);

    let mut single = ScopeColourWalk::new(vec![0xFFFF_FFFF]);
    for _ in 0..3 {
        assert_eq!(single.next_colour(), 0xFFFB_FBFB);
    }

    let mut wrap = ScopeColourWalk::new(vec![0xFF00_0000, 0xFF00_00FF]);
    let mut last = 0;
    for _ in 0..96 {
        last = wrap.next_colour();
    }
    assert_eq!(last, 0xFF00_007B);
}

#[test]
fn superscope_reader_decodes_modern_legacy_and_hostile_bodies() {
    let cfg = SuperScopeReader::read(&scope_bytes(
        ["point", "frame", "beat", "init"],
        0,
        &[0xFF_0000, 0x00_00FF],
        2,
    ))
    .unwrap();
    assert_eq!(cfg.init, "init");
    assert_eq!(cfg.per_frame, "frame");
    assert_eq!(cfg.on_beat, "beat");
    assert_eq!(cfg.per_point, "point");
    assert_eq!(cfg.source, AvsAudioSource::Waveform);
    assert_eq!(cfg.channel, AvsAudioChannel::Left);
    assert_eq!(cfg.draw_mode, 2);
    assert_eq!(cfg.colours, vec![0xFFFF_0000, 0xFF00_00FF]);

    let spec_right =
        SuperScopeReader::read(&scope_bytes(["", "", "", ""], 0x04 | 0x01, &[0xFF_FFFF], 0))
            .unwrap();
    assert_eq!(spec_right.source, AvsAudioSource::Spectrum);
    assert_eq!(spec_right.channel, AvsAudioChannel::Right);

    // > 16 colors consumes zero color ints
    let mut too_many = vec![1_u8];
    for _ in 0..4 {
        too_many.extend_from_slice(&int32(0));
    }
    too_many.extend_from_slice(&int32(0));
    too_many.extend_from_slice(&int32(17));
    for _ in 0..17 {
        too_many.extend_from_slice(&int32(0x12_3456));
    }
    too_many.extend_from_slice(&int32(1));
    let unconsumed = SuperScopeReader::read(&too_many).unwrap();
    assert!(unconsumed.colours.is_empty());
    assert_eq!(unconsumed.draw_mode, 0x12_3456);

    // Legacy 4x256 layout
    let mut legacy = Vec::new();
    for s in ["point", "frame", "beat", "init"] {
        let mut slot = [0_u8; 256];
        slot[..s.len()].copy_from_slice(s.as_bytes());
        legacy.extend_from_slice(&slot);
    }
    legacy.extend_from_slice(&int32(2));
    legacy.extend_from_slice(&int32(1));
    legacy.extend_from_slice(&int32(0xFF_FFFF));
    legacy.extend_from_slice(&int32(1));
    let leg_cfg = SuperScopeReader::read(&legacy).unwrap();
    assert_eq!(leg_cfg.init, "init");
    assert_eq!(leg_cfg.per_point, "point");
    assert_eq!(leg_cfg.channel, AvsAudioChannel::Center);

    assert!(SuperScopeReader::read(&[1, 0, 0]).is_none());
    assert!(SuperScopeReader::read(&[]).is_none());
    for bad_len in [i32::MAX, i32::MAX - 3, 0x7FFF_FFF0, -1] {
        let mut bad = vec![1_u8];
        bad.extend_from_slice(&int32(bad_len));
        bad.extend_from_slice(&[0; 64]);
        assert!(SuperScopeReader::read(&bad).is_none());
    }
}

fn render_scope(cfg: SuperScopeConfig, waveform: Vec<f32>) -> AvsFrame {
    let mut frame = AvsFrame::new(WIDTH, HEIGHT);
    let mut state = AvsRenderState::new(AvsBuffers::new(WIDTH, HEIGHT));
    let audio = AvsAudioFrame::new(waveform, vec![0.0; AvsAudioFrame::SAMPLES], false);
    let mut renderer = SuperScopeRenderer::new(cfg, Eel::new());
    renderer.render(&mut frame, &audio, &mut state);
    frame
}

fn cfg(
    init: &str,
    per_frame: &str,
    on_beat: &str,
    per_point: &str,
    draw_mode: i32,
) -> SuperScopeConfig {
    SuperScopeConfig {
        init: init.to_string(),
        per_frame: per_frame.to_string(),
        on_beat: on_beat.to_string(),
        per_point: per_point.to_string(),
        draw_mode,
        ..SuperScopeConfig::default()
    }
}

#[test]
fn superscope_renderer_executes_scripts_and_draws_expected_shapes() {
    let line_col = render_scope(
        cfg(
            &format!("n = {HEIGHT}"),
            "",
            "",
            "x = 0; y = i * 2 - 1;",
            DOTS,
        ),
        vec![0.0; 64],
    );
    let lit = (0..HEIGHT)
        .filter(|&y| line_col.get(WIDTH / 2, y) != OPAQUE)
        .count();
    assert!(lit > HEIGHT / 2);
    assert_eq!(line_col.get(0, 0), OPAQUE);

    // Waveform reactivity through `v`
    let quiet = render_scope(
        cfg("", "", "", "x = i * 2 - 1; y = v;", DOTS),
        vec![0.0; 64],
    );
    let loud = render_scope(
        cfg("", "", "", "x = i * 2 - 1; y = v;", DOTS),
        vec![0.9; 64],
    );
    assert_ne!(quiet.pixels(), loud.pixels());

    // init runs once, per_frame every frame, on_beat only when state.beat
    let mut counter = SuperScopeRenderer::new(
        cfg(
            "count = 0; hits = 0; n = 4;",
            "count = count + 1; n = n + 1;",
            "hits = hits + 1;",
            "x = 0; y = 0;",
            DOTS,
        ),
        Eel::new(),
    );
    let mut f = AvsFrame::new(WIDTH, HEIGHT);
    let mut st = AvsRenderState::new(AvsBuffers::new(WIDTH, HEIGHT));
    for b in [false, true, false] {
        st.beat = b;
        counter.render(&mut f, &AvsAudioFrame::silent(), &mut st);
    }
    assert_eq!(counter.debug_variable("count"), 3.0);
    assert_eq!(counter.debug_variable("hits"), 1.0);
    assert_eq!(counter.debug_variable("n"), 7.0);

    // Custom color, skip, drawmode switching, linesize tapering & clamping
    let red_dot = render_scope(
        cfg(
            "n = 1",
            "",
            "",
            "x = 0; y = 0; red = 1; green = 0; blue = 0;",
            DOTS,
        ),
        vec![0.0; 64],
    );
    assert_eq!(red_dot.get(WIDTH / 2, HEIGHT / 2), 0xFFFF_0000);

    let skipped = render_scope(
        cfg("n = 1", "", "", "x = 0; y = 0; skip = 1;", DOTS),
        vec![0.0; 64],
    );
    assert_eq!(skipped.get(WIDTH / 2, HEIGHT / 2), OPAQUE);

    let dots = render_scope(
        cfg("n = 4", "", "", "x = i * 2 - 1; y = 0;", DOTS),
        vec![0.0; 64],
    );
    let switched = render_scope(
        cfg("n = 4", "drawmode = 1;", "", "x = i * 2 - 1; y = 0;", DOTS),
        vec![0.0; 64],
    );
    assert!(
        switched.pixels().iter().filter(|&&p| p != OPAQUE).count()
            > dots.pixels().iter().filter(|&&p| p != OPAQUE).count()
    );

    let single_line = render_scope(cfg("n = 1", "", "", "x = 0; y = 0;", LINES), vec![0.0; 64]);
    assert!(single_line.pixels().iter().all(|&p| p == OPAQUE));

    let dot_thick = render_scope(
        cfg("n = 1; linesize = 9;", "", "", "x = 0; y = 0;", DOTS),
        vec![0.0; 64],
    );
    assert_eq!(
        dot_thick.pixels().iter().filter(|&&p| p != OPAQUE).count(),
        1
    );

    let clamped = render_scope(
        cfg(
            "n = 2; linesize = 9999;",
            "",
            "",
            "x = i * 2 - 1; y = 0;",
            LINES,
        ),
        vec![0.0; 64],
    );
    assert!(clamped.pixels().contains(&OPAQUE));

    // Empty palette neither draws nor executes scripts
    let mut inert_cfg = cfg("", "ran = 1;", "", "x = 0; y = 0;", DOTS);
    inert_cfg.colours.clear();
    let mut inert = SuperScopeRenderer::new(inert_cfg, Eel::new());
    let mut inert_f = AvsFrame::new(WIDTH, HEIGHT);
    inert.render(&mut inert_f, &AvsAudioFrame::silent(), &mut st);
    assert_eq!(inert.debug_variable("ran"), 0.0);

    // Partial compile error reports failed section and still runs valid sections
    let mut partial = SuperScopeRenderer::new(
        cfg("n = 1", "this is ( not eel", "", "x = 0; y = 0;", DOTS),
        Eel::new(),
    );
    assert_eq!(partial.errors(), &["per frame"]);
    let mut pf = AvsFrame::new(WIDTH, HEIGHT);
    partial.render(&mut pf, &AvsAudioFrame::silent(), &mut st);
    assert_ne!(pf.get(WIDTH / 2, HEIGHT / 2), OPAQUE);
}
