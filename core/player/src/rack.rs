// SPDX-License-Identifier: GPL-3.0-or-later

//! Effects rack over [`rackkit::rack::Rack`] adding signal-chain reordering, batch parameter
//! updates, and a lock-free stereo-linked `-1 dBFS` output peak limiter with live telemetry.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use rackkit::rack::Effect;

/// Output peak limiter ceiling: -1 dBFS (`10^(-1/20)`).
const LIMITER_CEILING: f32 = 0.891_250_9;
/// Line prefix storing the output peak limiter switch in [`Rack::state`].
const LIMITER_LINE: &str = "#limiter";

/// Plugin id of the built-in 10-band equalizer wired to the player's EQ window.
pub const BUILTIN_EQ_ID: &str = "nl.mattix.andamp.eq_10";
/// Source of the built-in 10-band equalizer DSP plugin.
pub const BUILTIN_EQ_LUA: &str = include_str!("../../resources/plugins/eq_10.lua");

/// Lock-free peak-limiter state and live telemetry shared between [`Rack`] and [`RackVoice`].
struct LimiterShared {
    on: AtomicBool,
    holding_db_bits: AtomicU32,
    sample_rate: AtomicU32,
    frames_processed: AtomicU64,
    clipped_at_frame: AtomicU64,
}

impl Default for LimiterShared {
    fn default() -> Self {
        Self {
            on: AtomicBool::new(false),
            holding_db_bits: AtomicU32::new(0.0f32.to_bits()),
            sample_rate: AtomicU32::new(44_100),
            frames_processed: AtomicU64::new(0),
            clipped_at_frame: AtomicU64::new(0),
        }
    }
}

/// The audio thread's end of a [`Rack`]: runs the effect chain and optional output peak limiter.
pub struct RackVoice {
    inner: rackkit::rack::RackVoice,
    limiter: Arc<LimiterShared>,
    limiter_gain: f32,
    sample_rate: u32,
}

impl RackVoice {
    /// A voice that does nothing: for when no rack is connected yet.
    pub fn empty() -> Self {
        Self {
            inner: rackkit::rack::RackVoice::empty(),
            limiter: Arc::new(LimiterShared::default()),
            limiter_gain: 1.0,
            sample_rate: 44_100,
        }
    }

    /// Runs `samples` (interleaved stereo) through the active effects and optional output limiter.
    pub fn run(&mut self, samples: &mut [f32]) {
        self.inner.run(samples);
        apply_output_limiter(
            samples,
            &mut self.limiter_gain,
            self.sample_rate,
            &self.limiter,
        );
    }
}

/// The player's effects rack: wraps [`rackkit::rack::Rack`] with reordering and an output limiter.
#[derive(Default)]
pub struct Rack {
    inner: rackkit::rack::Rack,
    sources: Vec<String>,
    limiter: Arc<LimiterShared>,
}

impl Rack {
    /// The effects, in the order the audio passes through them.
    pub fn effects(&self) -> &[Effect] {
        self.inner.effects()
    }

    /// The place in the rack of the effect with plugin id `id`, if loaded.
    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.inner
            .effects()
            .iter()
            .position(|e| e.plugin.info.id == id)
    }

    /// The place in the rack of the built-in 10-band equalizer, if loaded.
    pub fn eq_index(&self) -> Option<usize> {
        self.index_of(BUILTIN_EQ_ID)
    }

    /// Ensures the built-in 10-band equalizer is loaded in the rack and returns its index.
    ///
    /// # Panics
    /// Panics if the bundled [`BUILTIN_EQ_LUA`] source fails to load into the rack.
    pub fn ensure_builtin_eq(&mut self) -> usize {
        if let Some(index) = self.eq_index() {
            return index;
        }
        self.add(BUILTIN_EQ_LUA)
            .expect("built-in 10-band EQ plugin must load")
    }

    /// Whether the output peak limiter (-1 dBFS ceiling) is enabled.
    pub fn limiter_on(&self) -> bool {
        self.limiter.on.load(Ordering::Acquire)
    }

    /// Enables or disables the output peak limiter (-1 dBFS ceiling).
    pub fn set_limiter_on(&mut self, on: bool) {
        self.limiter.on.store(on, Ordering::Release);
        if !on {
            self.limiter
                .holding_db_bits
                .store(0.0f32.to_bits(), Ordering::Relaxed);
        }
    }

    /// Returns `(limiter_on, holding_db, clipped_recently)` for the live output readout.
    ///
    /// `holding_db` is `<= 0.0` (gain reduction in dB while limiting), and `clipped_recently`
    /// is true when any output sample exceeded full scale within the last 2 seconds.
    pub fn peak_reading(&self) -> (bool, f32, bool) {
        let on = self.limiter.on.load(Ordering::Acquire);
        let holding_db = f32::from_bits(self.limiter.holding_db_bits.load(Ordering::Relaxed));
        let sr = u64::from(self.limiter.sample_rate.load(Ordering::Relaxed).max(8_000));
        let frames = self.limiter.frames_processed.load(Ordering::Relaxed);
        let clipped_at = self.limiter.clipped_at_frame.load(Ordering::Relaxed);
        let clipped_recently = clipped_at > 0 && frames.saturating_sub(clipped_at) < sr * 2;
        (on, if on { holding_db } else { 0.0 }, clipped_recently)
    }

    /// Adds a plug-in from its source, off and at its defaults; returns its place in the rack.
    ///
    /// # Errors
    /// Says why the plug-in was refused, as [`rackkit::lua::Plugin::load`] does.
    pub fn add(&mut self, source: &str) -> Result<usize, String> {
        let at = self.inner.add(source)?;
        if at < self.sources.len() {
            self.sources[at] = source.to_string();
        } else {
            self.sources.push(source.to_string());
        }
        Ok(at)
    }

    /// Which effects are on, their chain order, where their controls stand, and the limiter switch.
    pub fn state(&self) -> String {
        let mut out = self.inner.state();
        out.push_str(LIMITER_LINE);
        out.push('\t');
        out.push(if self.limiter_on() { '1' } else { '0' });
        out.push('\n');
        out
    }

    /// Puts back what [`Rack::state`] gave, including signal-chain order and peak limiter state.
    pub fn restore(&mut self, state: &str) {
        let mut target_pos = 0usize;
        for line in state.lines() {
            let mut parts = line.split('\t');
            let (Some(id), Some(on)) = (parts.next(), parts.next()) else {
                continue;
            };
            if id == LIMITER_LINE {
                self.set_limiter_on(on == "1");
                continue;
            }
            let Some(found) = self.inner.effects()[target_pos..]
                .iter()
                .position(|e| e.plugin.info.id == id)
                .map(|rel| target_pos + rel)
            else {
                continue;
            };
            if found != target_pos {
                self.move_effect(found, target_pos);
            }
            target_pos += 1;
        }
        self.inner.restore(state);
    }

    /// Takes effect `index` out of the rack.
    pub fn remove(&mut self, index: usize) {
        if index < self.sources.len() {
            self.inner.remove(index);
            self.sources.remove(index);
        }
    }

    /// Moves effect `from` to position `to` in the signal chain and rebuilds the audio chain.
    pub fn move_effect(&mut self, from: usize, to: usize) {
        let len = self.sources.len();
        if from >= len || to >= len || from == to {
            return;
        }
        let saved = self.inner.state();
        let src = self.sources.remove(from);
        self.sources.insert(to, src);
        let start = from.min(to);
        for index in (start..len).rev() {
            self.inner.remove(index);
        }
        for source in &self.sources[start..] {
            let _ = self.inner.add(source);
        }
        self.inner.restore(&saved);
    }

    /// Applies several `(param, value)` updates to effect `index`.
    pub fn set_values(&mut self, index: usize, values: &[(usize, f32)]) {
        for &(param, value) in values {
            self.inner.set_value(index, param, value);
        }
    }

    /// Switches effect `index`.
    pub fn set_on(&mut self, index: usize, on: bool) {
        self.inner.set_on(index, on);
    }

    /// Moves control `param` of effect `index` to `value`.
    pub fn set_value(&mut self, index: usize, param: usize, value: f32) {
        self.inner.set_value(index, param, value);
    }

    /// Sets every control of effect `index` to the values of its `preset`.
    pub fn apply_preset(&mut self, index: usize, preset: usize) {
        self.inner.apply_preset(index, preset);
    }

    /// Puts every control of effect `index` back to its default.
    pub fn reset(&mut self, index: usize) {
        self.inner.reset(index);
    }

    /// Connects the rack to a new audio output at `sample_rate`.
    pub fn connect(&mut self, sample_rate: u32) -> RackVoice {
        let sample_rate = sample_rate.max(8_000);
        RackVoice {
            inner: self.inner.connect(sample_rate),
            limiter: Arc::clone(&self.limiter),
            limiter_gain: 1.0,
            sample_rate,
        }
    }

    /// Reclaims chains the audio thread has finished with.
    pub fn collect(&mut self) {
        self.inner.collect();
    }
}

/// Applies the optional stereo-linked -1 dBFS output peak limiter and updates peak telemetry.
fn apply_output_limiter(
    samples: &mut [f32],
    gain: &mut f32,
    sample_rate: u32,
    shared: &LimiterShared,
) {
    let limiter = shared.on.load(Ordering::Relaxed);
    let sr = sample_rate.max(8_000) as f32;
    let release = (-1.0 / (0.060 * sr)).exp();
    let mut min_gain = 1.0f32;
    let mut clipped = false;

    for frame in samples.chunks_exact_mut(2) {
        let peak = frame[0].abs().max(frame[1].abs());
        if limiter {
            let target = if peak > LIMITER_CEILING {
                LIMITER_CEILING / peak
            } else {
                1.0
            };
            if target < *gain {
                *gain = target;
            } else {
                *gain = 1.0 - release * (1.0 - *gain);
            }
            if *gain < min_gain {
                min_gain = *gain;
            }
            frame[0] *= *gain;
            frame[1] *= *gain;
            if frame[0].abs() > 1.0 || frame[1].abs() > 1.0 {
                clipped = true;
                frame[0] = frame[0].clamp(-1.0, 1.0);
                frame[1] = frame[1].clamp(-1.0, 1.0);
            }
        } else {
            *gain = 1.0;
            if peak > 1.0 {
                clipped = true;
            }
        }
    }

    let holding_db = if limiter && min_gain < 0.999 {
        20.0 * min_gain.log10()
    } else {
        0.0
    };
    shared
        .holding_db_bits
        .store(holding_db.to_bits(), Ordering::Relaxed);
    shared
        .sample_rate
        .store(sample_rate.max(8_000), Ordering::Relaxed);
    let now_frame = shared
        .frames_processed
        .fetch_add((samples.len() / 2) as u64, Ordering::Relaxed)
        + (samples.len() / 2) as u64;
    if clipped {
        shared
            .clipped_at_frame
            .store(now_frame.max(1), Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::Rack;

    const GAIN_A: &str = r#"
plugin { id = "t.a", name = "A", version = "1" }
local level = param.number { id = "level", name = "Level", min = 0, max = 2, default = 1 }
function build(g, ctx)
    local out = {}
    for ch = 0, ctx.channels - 1 do out[ch] = g.mul(g.input(ch), level) end
    return out
end
"#;

    const GAIN_B: &str = r#"
plugin { id = "t.b", name = "B", version = "1" }
local level = param.number { id = "level", name = "Level", min = 0, max = 2, default = 1 }
function build(g, ctx)
    local out = {}
    for ch = 0, ctx.channels - 1 do out[ch] = g.mul(g.input(ch), level) end
    return out
end
"#;

    #[test]
    fn peak_limiter_holds_loud_peaks_and_state_keeps_chain_order() {
        let mut rack = Rack::default();
        rack.add(GAIN_A).expect("a loads");
        rack.add(GAIN_B).expect("b loads");
        let mut voice = rack.connect(44_100);

        // Off: hot samples pass through untouched but trigger the clip indicator.
        let mut loud = vec![1.8f32; 2 * 512];
        voice.run(&mut loud);
        assert_eq!(loud[0], 1.8);
        let (on, holding_db, clipped) = rack.peak_reading();
        assert!(!on);
        assert_eq!(holding_db, 0.0);
        assert!(clipped);

        // On: stereo-linked limiter holds peaks under -1 dBFS (~0.8913) and reports attenuation.
        rack.set_limiter_on(true);
        let mut hot = vec![2.0f32; 2 * 512];
        voice.run(&mut hot);
        assert!(
            hot.iter().all(|s| s.abs() <= 0.892),
            "peaks held under -1 dBFS: max={}",
            hot.iter().copied().fold(0.0f32, f32::max)
        );
        let (on, holding_db, _) = rack.peak_reading();
        assert!(on);
        assert!(holding_db < -6.0, "expected >6 dB reduction: {holding_db}");

        // Reordering effects and peak limiter switch round-trip through state()/restore().
        rack.set_on(1, true);
        rack.set_values(1, &[(0, 1.5)]);
        rack.move_effect(1, 0);
        assert_eq!(rack.effects()[0].plugin.info.id, "t.b");
        assert_eq!(rack.effects()[1].plugin.info.id, "t.a");
        assert!(rack.effects()[0].on);
        assert_eq!(rack.effects()[0].values[0], 1.5);
        let saved = rack.state();

        let mut restored = Rack::default();
        restored.add(GAIN_A).expect("a loads");
        restored.add(GAIN_B).expect("b loads");
        restored.restore(&saved);
        assert!(restored.limiter_on());
        assert_eq!(restored.effects()[0].plugin.info.id, "t.b");
        assert_eq!(restored.effects()[1].plugin.info.id, "t.a");
        assert!(restored.effects()[0].on);
        assert_eq!(restored.effects()[0].values[0], 1.5);
    }
}
