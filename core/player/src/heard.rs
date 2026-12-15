// SPDX-License-Identifier: GPL-3.0-or-later

//! What is heard and seen of it: the volume, the balance, the equalizer and its presets, the
//! spectrum and the wave for a visualizer.

use std::sync::atomic::Ordering;

use rustfft::num_complex::Complex32;
use rustfft::Fft;

use crate::output::eq_db;
use crate::{Player, Status};

/// How many samples the spectrum is worked out from.
pub(crate) const FFT_SIZE: usize = 1024;
/// How many bands a skin's visualizer gets, as Winamp hands them out.
pub const SPECTRUM_BANDS: usize = 75;
/// The lowest and highest frequency the bands cover, in Hz.
const SPECTRUM_RANGE: (f32, f32) = (40.0, 16000.0);
/// How far below full scale a band still shows, in dB.
const SPECTRUM_FLOOR_DB: f32 = 66.0;
/// How many samples of the wave a skin's oscilloscope gets.
pub const WAVE_SAMPLES: usize = 576;

/// The equalizer's seventeen factory presets: a name, the preamp and the ten bands, on
/// Winamp's slider scale of 0..63 with 32 in the middle. The same table as Alpaca on Android,
/// which has it from webamp's reading of Winamp's preset file.
pub const EQ_PRESETS: [(&str, i32, [i32; 10]); 17] = [
    ("Classical", 32, [32, 32, 32, 32, 32, 32, 19, 19, 19, 15]),
    ("Club", 32, [32, 32, 37, 41, 41, 41, 37, 32, 32, 32]),
    ("Dance", 32, [47, 43, 35, 31, 31, 21, 19, 19, 31, 31]),
    (
        "Laptop speakers/headphones",
        32,
        [39, 49, 40, 25, 27, 34, 39, 47, 52, 55],
    ),
    ("Large hall", 32, [48, 48, 41, 41, 32, 23, 23, 23, 32, 32]),
    ("Party", 32, [43, 43, 32, 32, 32, 32, 32, 32, 43, 43]),
    ("Pop", 32, [28, 39, 43, 44, 40, 29, 27, 27, 28, 28]),
    ("Reggae", 32, [32, 32, 30, 21, 32, 42, 42, 32, 32, 32]),
    ("Rock", 32, [44, 39, 22, 18, 25, 38, 46, 49, 49, 49]),
    ("Soft", 32, [39, 34, 29, 27, 29, 38, 45, 47, 49, 51]),
    ("Ska", 32, [27, 23, 24, 30, 38, 41, 46, 47, 49, 47]),
    ("Full Bass", 32, [47, 47, 47, 41, 34, 24, 17, 14, 13, 13]),
    ("Soft Rock", 32, [38, 38, 35, 30, 24, 22, 25, 30, 36, 46]),
    ("Full Treble", 32, [15, 15, 15, 24, 36, 49, 57, 57, 57, 59]),
    (
        "Full Bass & Treble",
        32,
        [43, 41, 32, 19, 23, 34, 45, 49, 51, 51],
    ),
    ("Live", 32, [23, 32, 38, 40, 41, 41, 38, 36, 36, 35]),
    ("Techno", 32, [44, 41, 32, 22, 23, 32, 44, 47, 47, 46]),
];

impl Player {
    /// Shared audio state carrying the pre-volume visualizer tap for visualizers on other threads.
    pub fn vis_shared(&self) -> std::sync::Arc<crate::output::Shared> {
        std::sync::Arc::clone(&self.shared)
    }

    /// The volume, 0..255.
    pub fn volume(&self) -> i32 {
        self.volume
    }

    /// Sets the volume, 0..255.
    pub fn set_volume(&mut self, v: i32) {
        self.volume = v.clamp(0, 255);
        self.shared.volume.set(self.volume as f32 / 255.0);
    }

    /// The balance, -127 for all left to 127 for all right.
    pub fn pan(&self) -> i32 {
        self.pan
    }

    /// Sets the balance, -127..127.
    pub fn set_pan(&mut self, v: i32) {
        self.pan = v.clamp(-127, 127);
        let p = self.pan as f32 / 127.0;
        self.shared.left.set(1.0 - p.max(0.0));
        self.shared.right.set(1.0 + p.min(0.0));
    }

    /// Switches the built-in 10-band equalizer DSP on or off.
    pub fn set_eq_enabled(&mut self, on: bool) {
        if !on && self.rack.eq_index().is_none() {
            return;
        }
        let idx = self.rack.ensure_builtin_eq();
        self.rack.set_on(idx, on);
        self.eq_version = self.eq_version.wrapping_add(1);
    }

    /// Sets one of the built-in equalizer's ten bands, 0..255 with 128 in the middle.
    pub fn set_eq_band(&mut self, band: usize, value: i32) {
        if band < 10 {
            if value == 128 && self.rack.eq_index().is_none() {
                return;
            }
            let idx = self.rack.ensure_builtin_eq();
            // Parameter 0 is preamp; bands 0..10 are parameters 1..=10.
            self.rack.set_value(idx, band + 1, eq_db(value));
            self.eq_version = self.eq_version.wrapping_add(1);
        }
    }

    /// The switches and sliders a run leaves for the next, as one line of text: the equalizer
    /// with its bands and preamp, the balance, shuffle and repeat.
    pub fn state(&self) -> String {
        let bands: Vec<String> = self.eq_bands().iter().map(i32::to_string).collect();
        format!(
            "eq={};bands={};preamp={};pan={};shuffle={};repeat={}",
            u8::from(self.eq_enabled()),
            bands.join(","),
            self.eq_preamp(),
            self.pan,
            u8::from(self.shuffle),
            u8::from(self.repeat)
        )
    }

    /// Puts back what [`Player::state`] gave; what the text does not say stays as it is.
    pub fn restore(&mut self, state: &str) {
        for part in state.split(';') {
            let Some((key, value)) = part.split_once('=') else {
                continue;
            };
            let number = value.parse::<i32>().ok();
            match (key, number) {
                ("eq", Some(on)) => self.set_eq_enabled(on != 0),
                ("preamp", Some(v)) => self.set_eq_preamp(v),
                ("pan", Some(v)) => self.set_pan(v),
                ("shuffle", Some(on)) => self.shuffle = on != 0,
                ("repeat", Some(on)) => self.repeat = on != 0,
                ("bands", _) => {
                    for (band, v) in value.split(',').filter_map(|v| v.parse().ok()).enumerate() {
                        self.set_eq_band(band, v);
                    }
                }
                _ => {}
            }
        }
    }

    /// Sets the built-in equalizer DSP to factory preset `index` and switches it on;
    /// `None` applies its Flat preset.
    pub fn apply_eq_preset(&mut self, index: Option<usize>) {
        let idx = self.rack.ensure_builtin_eq();
        // Preset 0 in eq_10.lua is "Flat"; presets 1..=17 match EQ_PRESETS[0..17].
        let preset_idx = index.filter(|&i| i < EQ_PRESETS.len()).map_or(0, |i| i + 1);
        self.rack.apply_preset(idx, preset_idx);
        if index.is_some() {
            self.rack.set_on(idx, true);
        }
        self.eq_version = self.eq_version.wrapping_add(1);
    }

    /// Sets the built-in equalizer's preamp, 0..255 with 128 in the middle.
    pub fn set_eq_preamp(&mut self, value: i32) {
        if value == 128 && self.rack.eq_index().is_none() {
            return;
        }
        let idx = self.rack.ensure_builtin_eq();
        self.rack.set_value(idx, 0, eq_db(value));
        self.eq_version = self.eq_version.wrapping_add(1);
    }

    /// The spectrum of what is heard: 75 bands, 0..1; empty when nothing plays.
    pub fn spectrum(&self) -> Vec<f32> {
        if self.status != Status::Playing {
            return Vec::new();
        }
        let rate = self.playing.as_ref().map_or(44100, |p| {
            p.stream.sample_rate.load(Ordering::Relaxed).max(1)
        });
        spectrum(&self.shared.tap.last(FFT_SIZE), rate, &*self.fft)
    }

    /// The wave being heard: 576 samples, -1..1; empty when nothing plays.
    pub fn waveform(&self) -> Vec<f32> {
        if self.status != Status::Playing {
            return Vec::new();
        }
        self.shared.tap.last(WAVE_SAMPLES)
    }

    /// The samples heard since the last call, both sides mixed, oldest first, at most `max`:
    /// for a visualizer that takes every sample once. Empty when nothing plays.
    pub fn take_wave(&mut self, max: usize) -> Vec<f32> {
        if self.status != Status::Playing {
            return Vec::new();
        }
        self.shared.tap.since(&mut self.wave_cursor, max)
    }

    /// The level of each side, 0..255.
    pub fn vu(&self) -> (i32, i32) {
        if self.status != Status::Playing {
            return (0, 0);
        }
        let level = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as i32;
        (
            level(self.shared.level_left.get()),
            level(self.shared.level_right.get()),
        )
    }

    /// Blocks in which the output ran dry while a song went on.
    pub fn underruns(&self) -> u64 {
        self.shared.underruns.load(Ordering::Relaxed)
    }

    /// What the player asked the app for since the last call, as `REQUEST_` bits.
    pub fn take_requests(&mut self) -> u32 {
        std::mem::take(&mut self.requests)
    }
}

/// The spectrum of `samples` at `sample_rate`: `SPECTRUM_BANDS` bands spaced evenly in
/// pitch across `SPECTRUM_RANGE`, each the loudest frequency in it, 0 at
/// `SPECTRUM_FLOOR_DB` below full scale and 1 at full scale.
pub fn spectrum(samples: &[f32], sample_rate: u32, fft: &dyn Fft<f32>) -> Vec<f32> {
    let n = fft.len();
    if samples.len() < n {
        return vec![0.0; SPECTRUM_BANDS];
    }
    let mut bins: Vec<Complex32> = samples[samples.len() - n..]
        .iter()
        .enumerate()
        .map(|(i, s)| {
            // a Hann window keeps a steady tone in its own band
            let w = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (n - 1) as f32).cos();
            Complex32::new(s * w, 0.0)
        })
        .collect();
    fft.process(&mut bins);
    // a full-scale sine comes out of the windowed transform at a quarter of its length
    let full = n as f32 / 4.0;
    let hz_per_bin = sample_rate as f32 / n as f32;
    let (low, high) = SPECTRUM_RANGE;
    let edge = |band: usize| low * (high / low).powf(band as f32 / SPECTRUM_BANDS as f32);
    (0..SPECTRUM_BANDS)
        .map(|band| {
            let first = ((edge(band) / hz_per_bin).floor() as usize).clamp(1, n / 2 - 1);
            let last = ((edge(band + 1) / hz_per_bin).ceil() as usize).clamp(first + 1, n / 2);
            let peak = bins[first..last]
                .iter()
                .map(|c| c.norm())
                .fold(0.0f32, f32::max);
            let db = 20.0 * (peak / full).max(1e-9).log10();
            ((db + SPECTRUM_FLOOR_DB) / SPECTRUM_FLOOR_DB).clamp(0.0, 1.0)
        })
        .collect()
}
