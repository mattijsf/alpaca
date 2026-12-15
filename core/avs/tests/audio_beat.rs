// SPDX-License-Identifier: GPL-3.0-or-later

use std::f32::consts::PI;

use alpaca_avs::{AvsAudio, AvsAudioFrame, AvsAudioSource, AvsBeat};

#[test]
fn waveform_holds_newest_samples_oldest_first_and_pads_short_input() {
    let mut audio = AvsAudio::new();
    let samples: Vec<f32> = (0..600).map(|i| (i as f32) / 600.0).collect();
    audio.feed(&samples);
    let _ = audio.capture();
    let frame = audio.frame(false);

    assert_eq!(frame.waveform().len(), AvsAudioFrame::SAMPLES);
    assert!((*frame.waveform().last().unwrap() - 599.0 / 600.0).abs() < 0.0001);
    assert!((frame.waveform()[0] - ((600 - AvsAudioFrame::SAMPLES) as f32) / 600.0).abs() < 0.0001);

    let mut short = AvsAudio::new();
    short.feed(&[0.5, -0.5]);
    let _ = short.capture();
    let short_frame = short.frame(false);
    assert_eq!(short_frame.waveform()[0], 0.0);
    assert_eq!(*short_frame.waveform().last().unwrap(), -0.5);
}

#[test]
fn silence_spectrum_is_zero_and_pure_tone_peaks_on_log_curve() {
    let mut quiet = AvsAudio::new();
    quiet.feed(&[0.0; 1024]);
    let _ = quiet.capture();
    assert!(quiet.frame(false).spectrum().iter().all(|&v| v == 0.0));

    let mut full = AvsAudio::new();
    let tone: Vec<f32> = (0..1024)
        .map(|i| (2.0 * PI * 32.0 * (i as f32) / 512.0).sin())
        .collect();
    full.feed(&tone);
    let _ = full.capture();
    let frame = full.frame(true);
    assert!(frame.beat());

    let spectrum = frame.spectrum();
    let (peak_idx, &peak_val) = spectrum
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .unwrap();
    let expected = 32 * (AvsAudioFrame::SAMPLES - 1) / 255;
    assert!(
        (expected.saturating_sub(4)..=expected + 4).contains(&peak_idx),
        "peak {peak_idx} not near {expected}"
    );
    assert!(peak_val > 0.9, "full-scale tone peak={peak_val}");
    assert!(spectrum[expected / 4] < 0.1);

    let mut half = AvsAudio::new();
    let half_tone: Vec<f32> = tone.iter().map(|&s| s * 0.5).collect();
    half.feed(&half_tone);
    let _ = half.capture();
    let half_peak = half
        .frame(false)
        .spectrum()
        .iter()
        .copied()
        .fold(0.0_f32, f32::max);
    assert!(
        (0.78..=0.90).contains(&half_peak),
        "half-scale tone peak={half_peak} expected near 0.84"
    );
}

#[test]
fn audio_frame_value_at_and_scope_value_at_contracts() {
    let quarter = AvsAudioFrame::new(
        vec![0.0; AvsAudioFrame::SAMPLES],
        vec![0.25; AvsAudioFrame::SAMPLES],
        false,
    );
    assert_eq!(quarter.value_at(AvsAudioSource::Spectrum, 0, 10), 0.25);

    let silent = AvsAudioFrame::silent();
    assert_eq!(
        silent.scope_value_at(AvsAudioSource::Spectrum, 0, 100),
        -1.0
    );

    let loud_spec = AvsAudioFrame::new(
        vec![0.0; AvsAudioFrame::SAMPLES],
        vec![1.0; AvsAudioFrame::SAMPLES],
        false,
    );
    assert!((loud_spec.scope_value_at(AvsAudioSource::Spectrum, 42, 100) - 1.0).abs() < 1e-9);

    let wave: Vec<f32> = (0..AvsAudioFrame::SAMPLES)
        .map(|i| ((i % 100) as f32) / 100.0)
        .collect();
    let wave_frame = AvsAudioFrame::new(wave.clone(), vec![0.0; AvsAudioFrame::SAMPLES], false);
    assert!(
        (wave_frame.scope_value_at(AvsAudioSource::Waveform, 123, AvsAudioFrame::SAMPLES)
            - f64::from(wave[123]))
        .abs()
            < 1e-9
    );

    let mut ramp = vec![0.0_f32; AvsAudioFrame::SAMPLES];
    ramp[0] = 0.0;
    ramp[1] = 1.0;
    let ramp_frame = AvsAudioFrame::new(ramp, vec![0.0; AvsAudioFrame::SAMPLES], false);
    assert!(
        (ramp_frame.scope_value_at(AvsAudioSource::Waveform, 1, 2 * AvsAudioFrame::SAMPLES) - 0.5)
            .abs()
            < 1e-9
    );

    let mut tail = vec![0.0_f32; AvsAudioFrame::SAMPLES];
    tail[AvsAudioFrame::SAMPLES - 1] = 0.75;
    let tail_frame = AvsAudioFrame::new(tail, vec![0.0; AvsAudioFrame::SAMPLES], false);
    assert!(
        (tail_frame.scope_value_at(
            AvsAudioSource::Waveform,
            AvsAudioFrame::SAMPLES - 1,
            AvsAudioFrame::SAMPLES,
        ) - 0.75)
            .abs()
            < 1e-9
    );

    assert_eq!(silent.scope_value_at(AvsAudioSource::Waveform, 0, 0), 0.0);
    let empty = AvsAudioFrame::new(Vec::new(), Vec::new(), false);
    assert_eq!(empty.scope_value_at(AvsAudioSource::Waveform, 0, 10), 0.0);
}

fn level(amplitude: f32) -> Vec<f32> {
    (0..AvsAudioFrame::SAMPLES)
        .map(|i| if i % 2 == 0 { amplitude } else { -amplitude })
        .collect()
}

#[test]
fn beat_detector_envelope_and_floor_behavior() {
    let mut beat = AvsBeat::new();
    let quiet = level(0.05);
    let under_floor = level(0.01);
    let loud = level(0.9);

    for _ in 0..30 {
        let _ = beat.update(&quiet);
    }
    assert!(beat.update(&loud));

    let mut floor_beat = AvsBeat::new();
    for _ in 0..60 {
        assert!(!floor_beat.update(&under_floor));
    }

    let followers = (0..20).filter(|_| beat.update(&loud)).count();
    assert!(followers <= 2, "plateau followers={followers}");

    for _ in 0..60 {
        let _ = beat.update(&quiet);
    }
    assert!(beat.update(&loud));
}

#[test]
fn fill_frame_reuses_buffers_and_matches_frame() {
    let mut audio = AvsAudio::new();
    let tone: Vec<f32> = (0..1024)
        .map(|i| (2.0 * PI * 16.0 * (i as f32) / 512.0).sin())
        .collect();
    audio.feed(&tone);
    let _ = audio.capture();

    let alloc_frame = audio.frame(true);
    let mut reused = AvsAudioFrame::silent();
    audio.fill_frame(true, &mut reused);

    assert_eq!(reused.waveform(), alloc_frame.waveform());
    assert_eq!(reused.spectrum(), alloc_frame.spectrum());
    assert_eq!(reused.beat(), alloc_frame.beat());
}
