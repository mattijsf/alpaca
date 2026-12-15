// SPDX-License-Identifier: GPL-3.0-or-later

//! Renders all 12 built-in `AlpacaPack` presets for 240 frames at `196x147` with synthetic audio
//! (port of Android's `AlpacaPackRenderTest.kt`).

use std::f32::consts::PI;

use alpaca_avs::{AlpacaPack, AvsAudio, AvsBeat, AvsEngine, AvsParser, OPAQUE};

const WIDTH: usize = 196;
const HEIGHT: usize = 147;
const FRAMES: usize = 240;
const MIN_LIT_PIXELS: usize = 300;
const SAMPLES_PER_FRAME: usize = 735;

#[test]
fn alpaca_pack_all_12_presets_compile_cleanly_and_light_the_frame() {
    let files = AlpacaPack::files();
    assert_eq!(files.len(), 12);

    let mut pcm = [0.0_f32; SAMPLES_PER_FRAME];
    for (name, bytes) in &files {
        let preset = AvsParser::parse(bytes).expect("pack preset parses");
        assert!(
            AvsEngine::can_run(&preset),
            "{name} has unsupported components"
        );

        let mut engine = AvsEngine::new(WIDTH, HEIGHT);
        engine.load(&preset);
        assert!(
            engine.unimplemented().is_empty(),
            "{name} reported unimplemented items: {:?}",
            engine.unimplemented()
        );

        let mut audio = AvsAudio::new();
        let mut beat = AvsBeat::new();
        let mut audio_frame = alpaca_avs::AvsAudioFrame::silent();
        let mut most_lit = 0_usize;

        for frame_idx in 0..FRAMES {
            let kick = if frame_idx % 20 < 3 { 0.85_f32 } else { 0.0 };
            for (s, slot) in pcm.iter_mut().enumerate() {
                let t = ((frame_idx * SAMPLES_PER_FRAME + s) as f32) / 44_100.0;
                let bass = (2.0 * PI * 55.0 * t).sin() * 0.45;
                let lead = (2.0 * PI * 220.0 * t).sin() * 0.30;
                let pulse = (2.0 * PI * 70.0 * t).sin() * kick;
                *slot = (bass + lead + pulse).clamp(-1.0, 1.0);
            }
            audio.feed(&pcm);
            let _bins = audio.capture();
            let is_beat = beat.update(audio.captured_waveform());
            audio.fill_frame(is_beat, &mut audio_frame);

            let frame = engine.render(&audio_frame);
            let lit = frame.pixels().iter().filter(|&&px| px != OPAQUE).count();
            if lit > most_lit {
                most_lit = lit;
            }
        }

        assert!(
            most_lit >= MIN_LIT_PIXELS,
            "{name} lit at most {most_lit} pixels (expected >= {MIN_LIT_PIXELS})"
        );
    }
}
