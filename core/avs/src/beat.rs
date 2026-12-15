// SPDX-License-Identifier: GPL-3.0-or-later

//! AVS's envelope-follower beat detector, transcribed from `vis_avs` `main.cpp`
//! (BSD 3-clause; see `NOTICE.md`).

use crate::audio::AVS_SAMPLES;

const HALF_RANGE: f32 = 128.0;
const HALF_RANGE_I64: i64 = 128;
const DRIFT_KEEP: i64 = 125;
const DRIFT_TAKE: i64 = 3;
const DRIFT_SCALE: i64 = 128;
const THRESHOLD_NUM: i64 = 34;
const THRESHOLD_DEN: i64 = 32;
const FLOOR: i64 = (AVS_SAMPLES as i64) * 16;
const DECAY_NUM: i64 = 14;
const DECAY_DEN: i64 = 16;

/// AVS dual-envelope full-wave amplitude beat detector.
#[derive(Debug, Clone, Default)]
pub struct AvsBeat {
    peak1: i64,
    peak1_peak: i64,
    peak2: i64,
    count: i32,
}

impl AvsBeat {
    /// Creates a fresh beat detector with zeroed envelopes.
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds one frame's waveform (`-1.0..=1.0`) and returns `true` when a beat fires.
    pub fn update(&mut self, waveform: &[f32]) -> bool {
        let mut sum = 0_i64;
        for &sample in waveform {
            let scaled = ((sample * HALF_RANGE) as i64).abs().min(HALF_RANGE_I64);
            sum += scaled;
        }

        self.peak1 = (self.peak1 * DRIFT_KEEP + self.peak2 * DRIFT_TAKE) / DRIFT_SCALE;
        self.count += 1;

        if sum >= (self.peak1 * THRESHOLD_NUM) / THRESHOLD_DEN && sum > FLOOR {
            let beat = self.count > 0;
            if beat {
                self.count = 0;
            }
            self.peak1 = i64::midpoint(sum, self.peak1_peak);
            self.peak1_peak = sum;
            beat
        } else {
            if sum > self.peak2 {
                self.peak2 = sum;
            } else {
                self.peak2 = (self.peak2 * DECAY_NUM) / DECAY_DEN;
            }
            false
        }
    }

    /// Feeds one silent 576-sample window so the internal envelopes decay while playback is paused.
    pub fn idle(&mut self) {
        const SILENCE: [f32; AVS_SAMPLES] = [0.0; AVS_SAMPLES];
        let _ = self.update(&SILENCE);
    }
}
