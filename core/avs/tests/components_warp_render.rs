// SPDX-License-Identifier: GPL-3.0-or-later

//! Tests for warp components (`WarpMesh`, `Movement`, `Dynamic Movement`, `Roto Blitter`,
//! `Dynamic Shift`, `Dynamic Distance Modifier`, `Bump`) — including bilinear sampling — and
//! `Render` components (`Timescope`, `Dot Grid`, `Ring`, `Starfield`, `Bass Spin`,
//! `Oscilloscope Star`, `Rotating Stars`, `Dot Fountain`, `Dot Plane`, `Triangle`).

use alpaca_avs::builtins::render::{
    BassSpinRenderer, DotFountainRenderer, DotGridRenderer, DotPlaneRenderer,
    OscilloscopeStarRenderer, RingRenderer, RotatingStarsRenderer, StarfieldRenderer,
    TimescopeRenderer, TriangleRenderer,
};
use alpaca_avs::builtins::warp::{
    AvsCoordinates, DynamicMovementRenderer, MovementEffects, MovementRenderer, WarpMesh,
};
use alpaca_avs::builtins::zoom::{
    BumpRenderer, DynamicDistanceModifierRenderer, DynamicShiftRenderer, RotoBlitterRenderer,
};
use alpaca_avs::{
    AvsAudioFrame, AvsBuffers, AvsComponentRenderer, AvsFrame, AvsRenderState, BodyWriter, Eel,
    EelScope, OPAQUE,
};

fn state_for(w: usize, h: usize) -> AvsRenderState {
    AvsRenderState::new(AvsBuffers::new(w, h))
}

#[test]
fn warp_mesh_supports_nearest_and_bilinear_sampling() {
    let mut src = AvsFrame::new(4, 4);
    for y in 0..4 {
        src.set(0, y, 0xFF00_0000);
        src.set(1, y, 0xFFFF_FFFF);
        src.set(2, y, 0xFFFF_FFFF);
        src.set(3, y, 0xFF00_0000);
    }
    let mut mesh = WarpMesh::new(2, 2);
    // Shift sample coordinate by +0.5 pixels horizontally to trigger interpolation.
    mesh.evaluate(4, 4, false, |px, py, _pd, _pr, out| {
        out.x = px + 1.0 / 3.0;
        out.y = py;
    });

    let mut dst_nearest = AvsFrame::new(4, 4);
    mesh.sample(&src, &mut dst_nearest, false, false);
    let mut dst_bilinear = AvsFrame::new(4, 4);
    mesh.sample(&src, &mut dst_bilinear, false, true);

    // Bilinear produces intermediate gray values along the black/white step edge.
    let has_gray = dst_bilinear.pixels().iter().any(|&px| {
        let r = (px >> 16) & 0xFF;
        r > 10 && r < 245
    });
    assert!(has_gray, "bilinear WarpMesh should interpolate step edges");
}

#[test]
fn movement_parses_all_24_builtins_and_preserves_bilinear_flag() {
    for id in 0..=23 {
        let eff = MovementEffects::get(id).expect("built-in exists");
        assert!(!eff.name.is_empty());
    }

    // Custom cartesian script with bilinear = 1 and wrap = 1
    let body = BodyWriter::new()
        .int32(MovementEffects::CUSTOM)
        .byte(1)
        .sized_string("x=x+0.05;")
        .int32(0) // 50/50
        .int32(0) // source_mapped
        .int32(1) // cartesian
        .int32(1) // bilinear
        .int32(1) // wrap
        .into_bytes();
    let parsed = MovementRenderer::parse(&body).expect("parses custom");
    assert_eq!(parsed.effect.coordinates, AvsCoordinates::Cartesian);
    assert!(parsed.bilinear);
    assert!(parsed.wrap);

    let scope = EelScope::new();
    let mut renderer = MovementRenderer::read_boxed(&body, &scope).expect("builds renderer");
    let mut frame = AvsFrame::new(16, 16);
    frame.set(8, 8, 0xFFFF_FFFF);
    let mut state = state_for(16, 16);
    renderer.render(&mut frame, &AvsAudioFrame::silent(), &mut state);
}

#[test]
fn dynamic_movement_roto_shift_ddm_and_bump_run_cleanly() {
    let scope = EelScope::new();
    let mut state = state_for(16, 16);
    let audio = AvsAudioFrame::silent();
    let mut frame = AvsFrame::new(16, 16);
    frame.set(8, 8, 0xFF80_FF40);

    let dm_body = BodyWriter::new()
        .byte(1)
        .sized_string("d=d*0.95;")
        .sized_string("t=t+1;")
        .sized_string("")
        .sized_string("t=0;")
        .int32(1) // bilinear
        .int32(0) // polar
        .int32(4) // grid_w
        .int32(4) // grid_h
        .int32(0) // blend
        .int32(0) // wrap
        .into_bytes();
    let mut dm = DynamicMovementRenderer::read(&dm_body, &scope).expect("dm parses");
    dm.render(&mut frame, &audio, &mut state);
    assert!((dm.debug_variable("t") - 1.0).abs() < 1e-6);

    let mut roto = RotoBlitterRenderer::read(
        &BodyWriter::new()
            .int32(30)
            .int32(35)
            .int32(0)
            .int32(0)
            .int32(0)
            .int32(30)
            .int32(0)
            .int32(1) // bilinear
            .into_bytes(),
    );
    roto.render(&mut frame, &audio, &mut state);

    let ds_body = BodyWriter::new()
        .byte(1)
        .sized_string("")
        .sized_string("x=1.5;y=0.5;")
        .sized_string("")
        .int32(0)
        .int32(1) // bilinear
        .into_bytes();
    let mut ds = DynamicShiftRenderer::read(&ds_body, &scope).expect("ds parses");
    ds.render(&mut frame, &audio, &mut state);

    let ddm_body = BodyWriter::new()
        .byte(1)
        .sized_string("d=d*0.9;")
        .sized_string("")
        .sized_string("")
        .sized_string("")
        .int32(0)
        .int32(1) // bilinear
        .into_bytes();
    let mut ddm = DynamicDistanceModifierRenderer::read(&ddm_body, &scope).expect("ddm parses");
    ddm.render(&mut frame, &audio, &mut state);
    assert_eq!(DynamicDistanceModifierRenderer::isqrt(81), 9);

    let mut bump = BumpRenderer::read(&[], &scope);
    bump.render(&mut frame, &audio, &mut state);
}

#[test]
fn render_components_and_triangle_zbuffer_draw_pixels() {
    let mut state = state_for(32, 32);
    let audio = AvsAudioFrame::new(vec![0.5; 576], vec![0.6; 576], true);

    let mut components: Vec<Box<dyn AvsComponentRenderer>> = vec![
        Box::new(TimescopeRenderer::read(&[])),
        Box::new(DotGridRenderer::read(&[])),
        Box::new(RingRenderer::read(&[])),
        Box::new(StarfieldRenderer::read(&[])),
        Box::new(BassSpinRenderer::read(&[])),
        Box::new(OscilloscopeStarRenderer::read(&[])),
        Box::new(RotatingStarsRenderer::read(&[])),
        Box::new(DotFountainRenderer::read(&[])),
        Box::new(DotPlaneRenderer::read(&[])),
    ];

    for comp in &mut components {
        let mut frame = AvsFrame::new(32, 32);
        comp.render(&mut frame, &audio, &mut state);
        comp.render(&mut frame, &audio, &mut state);
        let lit = frame.pixels().iter().filter(|&&px| px != OPAQUE).count();
        assert!(lit > 0, "render component should draw at least one pixel");
    }

    // Triangle with z-buffer: closer red triangle (z=1) should stay in front of farther blue (z=0).
    let mut tri = TriangleRenderer::new(
        "n=2;zb=1;",
        "",
        "",
        "x1=-0.8;y1=-0.8;x2=0.8;y2=-0.8;x3=0;y3=0.8;z1=1-i;z2=1-i;z3=1-i;red=1-i;green=0;blue=i;",
        Eel::new(),
    );
    assert!(tri.errors().is_empty());
    let mut frame = AvsFrame::new(32, 32);
    state.reset(false);
    tri.render(&mut frame, &audio, &mut state);
    assert_eq!(frame.get(16, 16), 0xFFFF_0000);
}
