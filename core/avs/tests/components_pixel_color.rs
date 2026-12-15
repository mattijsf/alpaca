// SPDX-License-Identifier: GPL-3.0-or-later

//! Unit and integration tests for pixel, color, water, delay, and APE filter components.

use alpaca_avs::builtins::color::{ColorMapRenderer, ColorModifierRenderer, GrainRenderer};
use alpaca_avs::builtins::delay::{MultiDelayRenderer, VideoDelayRenderer};
use alpaca_avs::builtins::pixel::{
    BrightnessRenderer, ClearScreenRenderer, ColorClipRenderer, ColorfadeRenderer,
    FastBrightnessRenderer, InterleaveRenderer, MirrorRenderer, MosaicRenderer, UniqueToneRenderer,
};
use alpaca_avs::builtins::plugins::{
    AddBordersRenderer, ConvolutionRenderer, FramerateLimiterRenderer, InterferencesRenderer,
    MultiFilterRenderer, MultiplierRenderer, NormaliseRenderer,
};
use alpaca_avs::builtins::water::{ScatterRenderer, WaterBumpRenderer, WaterRenderer};
use alpaca_avs::{
    AvsAudioFrame, AvsBuffers, AvsComponentRenderer, AvsEngine, AvsFrame, AvsRenderState,
    BodyWriter, Eel, OPAQUE,
};

fn state_for(w: usize, h: usize) -> AvsRenderState {
    AvsRenderState::new(AvsBuffers::new(w, h))
}

#[test]
fn supported_registry_has_all_61_components() {
    let count = AvsEngine::supported().count();
    assert_eq!(count, 61);
    assert!(AvsEngine::is_supported("Oscilliscope Star"));
    assert!(AvsEngine::is_supported("Jheriko : MULTIFILTER"));
    assert!(AvsEngine::is_supported("Misc: AVSTrans Automation"));
    assert!(AvsEngine::is_supported("Acko.net: Texer II"));
}

#[test]
fn fast_brightness_and_brightness_scale_pixels() {
    let mut frame = AvsFrame::new(4, 4);
    frame.pixels_mut().fill(0xFF40_4040);
    let mut state = state_for(4, 4);
    let audio = AvsAudioFrame::silent();

    // Fast Brightness mode 0 = 2x
    let mut fb = FastBrightnessRenderer::read(&BodyWriter::new().int32(0).into_bytes());
    fb.render(&mut frame, &audio, &mut state);
    assert_eq!(frame.get(0, 0), 0xFF80_8080);

    // Brightness: enabled=1, blend=0, blendavg=0, r=0, g=0, b=0 (identity)
    let mut br = BrightnessRenderer::read(
        &BodyWriter::new()
            .int32(1)
            .int32(0)
            .int32(0)
            .int32(0)
            .int32(0)
            .int32(0)
            .into_bytes(),
    );
    br.render(&mut frame, &audio, &mut state);
    assert_eq!(frame.get(0, 0), 0xFF80_8080);
}

#[test]
fn color_clip_unique_tone_and_colorfade_transform_pixels() {
    let mut state = state_for(4, 4);
    let audio = AvsAudioFrame::silent();

    let mut frame = AvsFrame::new(4, 4);
    frame.pixels_mut().fill(0xFF10_1010);
    let mut clip = ColorClipRenderer::read(
        &BodyWriter::new()
            .int32(1)
            .colour(0x0080_8080)
            .colour(0x00FF_0000)
            .into_bytes(),
    );
    clip.render(&mut frame, &audio, &mut state);
    assert_eq!(frame.get(0, 0), 0xFFFF_0000);

    let mut ut = UniqueToneRenderer::read(
        &BodyWriter::new()
            .int32(1)
            .colour(0x0000_00FF)
            .int32(0)
            .int32(0)
            .int32(0)
            .into_bytes(),
    );
    frame.pixels_mut().fill(0xFFFF_FFFF);
    ut.render(&mut frame, &audio, &mut state);
    assert_eq!(frame.get(0, 0), 0xFF00_00FF);

    let mut cf = ColorfadeRenderer::read(
        &BodyWriter::new()
            .int32(1)
            .int32(10)
            .int32(0)
            .int32(0)
            .into_bytes(),
    );
    frame.pixels_mut().fill(0xFF80_4040);
    cf.render(&mut frame, &audio, &mut state);
    assert_ne!(frame.get(0, 0), 0xFF80_4040);
}

#[test]
fn mirror_clear_screen_mosaic_and_interleave_work() {
    let mut state = state_for(8, 8);
    let audio = AvsAudioFrame::silent();

    let mut frame = AvsFrame::new(8, 8);
    frame.set(1, 1, 0xFFFF_0000);
    // Mirror mode bit 1 = top to bottom
    let mut mirror = MirrorRenderer::read(&BodyWriter::new().int32(1).int32(1).into_bytes());
    mirror.render(&mut frame, &audio, &mut state);
    assert_eq!(frame.get(1, 6), 0xFFFF_0000);

    let mut mosaic = MosaicRenderer::read(
        &BodyWriter::new()
            .int32(1)
            .int32(50)
            .int32(50)
            .int32(0)
            .int32(0)
            .int32(0)
            .into_bytes(),
    );
    mosaic.render(&mut frame, &audio, &mut state);

    let mut interleave = InterleaveRenderer::read(
        &BodyWriter::new()
            .int32(1)
            .int32(2)
            .int32(2)
            .colour(0x0000_FF00)
            .into_bytes(),
    );
    interleave.render(&mut frame, &audio, &mut state);

    let mut clear = ClearScreenRenderer::read(
        &BodyWriter::new()
            .int32(1)
            .colour(0x0012_3456)
            .int32(0)
            .int32(0)
            .into_bytes(),
    );
    clear.render(&mut frame, &audio, &mut state);
    assert_eq!(frame.get(0, 0), 0xFF12_3456);
}

#[test]
fn color_modifier_grain_and_color_map_run_cleanly() {
    let mut state = state_for(8, 8);
    let audio = AvsAudioFrame::silent();
    let mut frame = AvsFrame::new(8, 8);
    frame.pixels_mut().fill(0xFF40_4040);

    let body = BodyWriter::new()
        .byte(1)
        .sized_string("red=1-red;green=1-green;blue=1-blue;")
        .sized_string("")
        .sized_string("")
        .sized_string("")
        .int32(0)
        .into_bytes();
    let mut cm = ColorModifierRenderer::read(&body, Eel::new()).expect("valid body");
    assert!(cm.errors().is_empty());
    cm.render(&mut frame, &audio, &mut state);
    assert!(frame.get(0, 0) != 0xFF40_4040);

    let mut grain =
        GrainRenderer::read(&BodyWriter::new().int32(1).int32(0).int32(40).into_bytes());
    grain.render(&mut frame, &audio, &mut state);

    let mut cmap = ColorMapRenderer::read(&[]);
    cmap.render(&mut frame, &audio, &mut state);
}

#[test]
fn ape_filters_water_and_delays_run_cleanly() {
    let mut state = state_for(12, 12);
    let audio = AvsAudioFrame::silent();
    let mut frame = AvsFrame::new(12, 12);
    frame.set(6, 6, 0xFF80_8080);

    let mut mult = MultiplierRenderer::read(&BodyWriter::new().int32(2).into_bytes());
    mult.render(&mut frame, &audio, &mut state);
    assert_eq!(frame.get(6, 6), 0xFFFF_FFFF);

    let mut norm = NormaliseRenderer::read(&BodyWriter::new().int32(1).into_bytes());
    norm.render(&mut frame, &audio, &mut state);

    let mut borders = AddBordersRenderer::read(
        &BodyWriter::new()
            .int32(1)
            .colour(0x00FF_0000)
            .int32(1)
            .into_bytes(),
    );
    borders.render(&mut frame, &audio, &mut state);
    assert_eq!(frame.get(0, 0), 0xFFFF_0000);

    let mut mf = MultiFilterRenderer::read(&BodyWriter::new().int32(1).into_bytes());
    mf.render(&mut frame, &audio, &mut state);

    let mut fl = FramerateLimiterRenderer;
    fl.render(&mut frame, &audio, &mut state);

    let mut conv = ConvolutionRenderer::read(&[]);
    conv.render(&mut frame, &audio, &mut state);

    let mut interf = InterferencesRenderer::read(&[]);
    interf.render(&mut frame, &audio, &mut state);

    let mut water = WaterRenderer::read(&BodyWriter::new().int32(1).into_bytes());
    water.render(&mut frame, &audio, &mut state);

    let mut wb = WaterBumpRenderer::read(&BodyWriter::new().int32(1).into_bytes());
    wb.render(&mut frame, &audio, &mut state);

    let mut scatter = ScatterRenderer::read(&BodyWriter::new().int32(1).into_bytes());
    scatter.render(&mut frame, &audio, &mut state);

    // Video delay of 1 frame replays previous frame.
    let mut vdelay =
        VideoDelayRenderer::read(&BodyWriter::new().int32(1).int32(0).int32(1).into_bytes());
    let mut f1 = AvsFrame::new(4, 4);
    f1.pixels_mut().fill(0xFFAA_0000);
    vdelay.render(&mut f1, &audio, &mut state);
    f1.pixels_mut().fill(OPAQUE);
    vdelay.render(&mut f1, &audio, &mut state);
    assert_eq!(f1.get(0, 0), 0xFFAA_0000);

    let mut mdelay = MultiDelayRenderer::read(&[]);
    mdelay.render(&mut f1, &audio, &mut state);
}
