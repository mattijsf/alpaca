// SPDX-License-Identifier: GPL-3.0-or-later

//! The converter between a song's sample rate and the device's.

use std::f32::consts::PI;

#[test]
fn a_song_at_one_rate_keeps_its_pitch_and_its_time_on_a_device_at_another() {
    use alpaca_audio::resample::Resampler;
    // a 1 kHz tone at 44.1 kHz, asked for by a device at 48 kHz in blocks of 512 frames
    let mut resampler = Resampler::new(44_100, 48_000);
    let mut source_frame = 0u64;
    let mut fill = |block: &mut [f32]| {
        for frame in block.chunks_exact_mut(2) {
            let v = (2.0 * PI * 1000.0 * source_frame as f32 / 44_100.0).sin();
            frame[0] = v;
            frame[1] = -v;
            source_frame += 1;
        }
    };
    let mut out = Vec::new();
    for _ in 0..94 {
        let mut block = vec![0f32; 1024];
        resampler.run(&mut block, &mut fill);
        out.extend(block);
    }
    let frames = out.len() / 2;
    // a second of the device's time took a second of the song's, give or take a block
    let taken = source_frame as f64 / 44_100.0;
    let played = frames as f64 / 48_000.0;
    assert!(
        (taken - played).abs() < 0.02,
        "took {taken} s of song for {played} s of output"
    );
    // the tone is still at 1 kHz: it crosses zero going up a thousand times a second
    let left: Vec<f32> = out.chunks_exact(2).map(|f| f[0]).collect();
    let crossings = left
        .windows(2)
        .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
        .count();
    let hz = crossings as f64 / played;
    assert!((hz - 1000.0).abs() < 3.0, "{hz} Hz");
    // and the sides stay their own
    assert!(out
        .chunks_exact(2)
        .skip(8)
        .all(|f| (f[0] + f[1]).abs() < 1e-5));
    let loudest = left.iter().fold(0f32, |m, v| m.max(v.abs()));
    assert!((0.99..=1.01).contains(&loudest), "{loudest}");
}

/// A tone of `hz` at the rate `from`, converted to `to` in blocks of `block` frames: the
/// left side of `seconds` of it, and the source frames it took.
fn converted(hz: f64, from: u32, to: u32, block: usize, seconds: f64) -> (Vec<f32>, u64) {
    use alpaca_audio::resample::Resampler;
    let mut resampler = Resampler::new(from, to);
    let mut source_frame = 0u64;
    let mut fill = |samples: &mut [f32]| {
        for frame in samples.chunks_exact_mut(2) {
            let turn = 2.0 * std::f64::consts::PI * hz * source_frame as f64 / f64::from(from);
            frame[0] = turn.sin() as f32;
            frame[1] = frame[0];
            source_frame += 1;
        }
    };
    let mut left = Vec::new();
    let mut samples = vec![0f32; block * 2];
    while (left.len() as f64) < seconds * f64::from(to) {
        resampler.run(&mut samples, &mut fill);
        left.extend(samples.chunks_exact(2).map(|frame| frame[0]));
    }
    (left, source_frame)
}

/// How loud `hz` is in `heard` at `rate`, in dB against a tone at full level, with the
/// start left out, where the filter still fills.
fn level(heard: &[f32], hz: f64, rate: u32) -> f64 {
    let heard = &heard[2000..];
    let (mut along, mut across) = (0f64, 0f64);
    for (n, sample) in heard.iter().enumerate() {
        let turn = 2.0 * std::f64::consts::PI * hz * n as f64 / f64::from(rate);
        // a window, so a tone elsewhere does not leak into this one
        let window = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * n as f64 / heard.len() as f64).cos();
        along += f64::from(*sample) * window * turn.cos();
        across += f64::from(*sample) * window * turn.sin();
    }
    let size = 2.0 * along.hypot(across) / (heard.len() as f64 * 0.5);
    20.0 * size.max(1e-12).log10()
}

#[test]
fn the_highest_tones_heard_keep_their_level() {
    for (hz, from, to) in [
        (1_000.0, 44_100, 48_000),
        (15_000.0, 44_100, 48_000),
        (20_000.0, 44_100, 48_000),
        (20_000.0, 48_000, 44_100),
        (20_000.0, 96_000, 44_100),
        (10_000.0, 22_050, 48_000),
    ] {
        let (heard, _) = converted(hz, from, to, 512, 0.5);
        let level = level(&heard, hz, to);
        assert!(
            level.abs() < 0.01,
            "{hz} Hz from {from} to {to}: {level} dB"
        );
    }
}

#[test]
fn a_tone_above_half_the_lower_rate_is_not_heard_as_another() {
    // 23 kHz at 48 kHz would come out as 21.1 kHz at 44.1 kHz
    let (heard, _) = converted(23_000.0, 48_000, 44_100, 512, 0.5);
    let folded = level(&heard, 44_100.0 - 23_000.0, 44_100);
    assert!(folded < -85.0, "{folded} dB");
    // 30 kHz at 96 kHz would come out as 14.1 kHz
    let (heard, _) = converted(30_000.0, 96_000, 44_100, 512, 0.5);
    let folded = level(&heard, 44_100.0 - 30_000.0, 44_100);
    assert!(folded < -85.0, "{folded} dB");
    // 10 kHz at 22.05 kHz has a twin at 12.05 kHz, which a device at 48 kHz could play
    let (heard, _) = converted(10_000.0, 22_050, 48_000, 512, 0.5);
    let twin = level(&heard, 22_050.0 - 10_000.0, 48_000);
    assert!(twin < -85.0, "{twin} dB");
}

#[test]
fn the_size_of_the_blocks_asked_for_changes_nothing() {
    for (from, to) in [(44_100, 48_000), (48_000, 44_100), (96_000, 44_100)] {
        let (whole, _) = converted(3_000.0, from, to, 4800, 0.2);
        for block in [1, 64, 441, 10_000] {
            let (parts, _) = converted(3_000.0, from, to, block, 0.2);
            let shared = whole.len().min(parts.len());
            assert!(
                whole[..shared] == parts[..shared],
                "{from} to {to} by {block}"
            );
        }
    }
}

#[test]
fn ten_minutes_take_ten_minutes_of_the_song_to_the_frame() {
    use alpaca_audio::resample::Resampler;
    // silence, counted: ten minutes of the device's time
    for (from, to) in [(44_100u32, 48_000u32), (48_000, 44_100), (11_025, 48_000)] {
        let mut resampler = Resampler::new(from, to);
        let mut taken = 0u64;
        let mut fill = |samples: &mut [f32]| {
            samples.fill(0.0);
            taken += samples.len() as u64 / 2;
        };
        let mut samples = vec![0f32; 2 * 480];
        for _ in 0..(600 * to / 480) {
            resampler.run(&mut samples, &mut fill);
        }
        // what was asked for is what ten minutes hold, and the half of a row read ahead
        let exact = 600 * u64::from(from);
        assert!(
            taken >= exact && taken - exact < 1000,
            "{from} to {to}: {taken} frames taken for {exact}"
        );
    }
}

#[test]
fn rates_nobody_has_convert_too() {
    for (from, to) in [
        (44_100, 47_999),
        (1_000_000, 1_000),
        (8_000, 192_000),
        (1, 48_000),
    ] {
        let (heard, taken) = converted(100.0, from, to, 256, 0.05);
        assert!(heard.iter().all(|sample| sample.is_finite()));
        assert!(taken > 0, "{from} to {to}");
    }
}
