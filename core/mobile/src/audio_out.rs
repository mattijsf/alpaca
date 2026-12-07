// SPDX-License-Identifier: GPL-3.0-or-later

//! Pull-based audio output device for `alpaca-player` on mobile shells (iOS `AVAudioSourceNode`
//! and Android Oboe/AudioTrack), including the output peak limiter and live peak telemetry.
//!
//! Uses `try_lock` on the audio callback side so the realtime OS audio thread never blocks on
//! device open/close transitions.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use alpaca_player::device::{Device, Fill};
use alpaca_player::output::Shared;

/// Output peak limiter ceiling: -1 dBFS (`10^(-1/20)`).
const CEILING: f32 = 0.891_250_9;

struct ActiveFill {
    id: u64,
    fill: Fill,
    gain: f32,
}

static ACTIVE_FILL: OnceLock<Mutex<Option<ActiveFill>>> = OnceLock::new();
static START_TIME: OnceLock<Instant> = OnceLock::new();
static RUNNING: AtomicBool = AtomicBool::new(false);
static SAMPLE_RATE: AtomicU32 = AtomicU32::new(44_100);
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static LIMITER_ON: AtomicBool = AtomicBool::new(false);
static HOLDING_DB_BITS: AtomicU32 = AtomicU32::new(0);
static CLIPPED_AT_MS: AtomicU64 = AtomicU64::new(0);

static VIS_SHARED: OnceLock<Mutex<Option<Arc<Shared>>>> = OnceLock::new();
static VIS_CURSOR: AtomicUsize = AtomicUsize::new(0);

fn vis_shared_slot() -> &'static Mutex<Option<Arc<Shared>>> {
    VIS_SHARED.get_or_init(|| Mutex::new(None))
}

/// Registers `alpaca-player`'s shared pre-volume audio tap so Milkdrop and other visualizer
/// plugins always run on full track output (post-EQ/DSP, independent of the main volume slider).
pub fn set_vis_shared(shared: Arc<Shared>) {
    if let Ok(mut guard) = vis_shared_slot().lock() {
        *guard = Some(shared);
    }
    VIS_CURSOR.store(0, Ordering::Relaxed);
}

fn slot() -> &'static Mutex<Option<ActiveFill>> {
    ACTIVE_FILL.get_or_init(|| Mutex::new(None))
}

fn now_ms() -> u64 {
    let origin = START_TIME.get_or_init(Instant::now);
    origin.elapsed().as_millis() as u64 + 1
}

struct PullDevice {
    id: u64,
    sample_rate: u32,
}

impl Device for PullDevice {
    fn start(&mut self) -> bool {
        SAMPLE_RATE.store(self.sample_rate, Ordering::Release);
        RUNNING.store(true, Ordering::Release);
        true
    }

    fn stop(&mut self) {
        if let Ok(guard) = slot().lock() {
            if guard.as_ref().is_some_and(|a| a.id == self.id) {
                RUNNING.store(false, Ordering::Release);
            }
        }
    }
}

impl Drop for PullDevice {
    fn drop(&mut self) {
        if let Ok(mut guard) = slot().lock() {
            if guard.as_ref().is_some_and(|a| a.id == self.id) {
                RUNNING.store(false, Ordering::Release);
                *guard = None;
            }
        }
    }
}

/// [`alpaca_player::device::Open`] implementation backed by the shared pull buffer.
///
/// # Errors
/// Returns an error string if the requested sample rate is zero.
pub fn open_pull_device(sample_rate: u32, fill: Fill) -> Result<Box<dyn Device>, String> {
    if sample_rate == 0 {
        return Err("sample rate must be positive".to_string());
    }
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut guard) = slot().lock() {
        *guard = Some(ActiveFill {
            id,
            fill,
            gain: 1.0,
        });
    }
    SAMPLE_RATE.store(sample_rate, Ordering::Release);
    Ok(Box::new(PullDevice { id, sample_rate }))
}

/// Returns `(running, sample_rate)` for the shell's `AVAudioEngine` / audio host.
pub fn audio_state() -> (bool, u32) {
    (
        RUNNING.load(Ordering::Acquire),
        SAMPLE_RATE.load(Ordering::Acquire),
    )
}

/// Enables or disables the output peak limiter (-1 dBFS ceiling).
pub fn set_limiter_on(on: bool) {
    LIMITER_ON.store(on, Ordering::Release);
    if !on {
        HOLDING_DB_BITS.store(0.0f32.to_bits(), Ordering::Relaxed);
    }
}

/// Returns whether the output peak limiter is enabled.
pub fn limiter_on() -> bool {
    LIMITER_ON.load(Ordering::Acquire)
}

/// Returns `(limiter_on, holding_db, clipped_recently)` for the Effects Output card.
///
/// `holding_db` is `<= 0.0` (gain reduction in dB while limiting), and `clipped_recently` is
/// true when any output sample exceeded full scale within the last 2 seconds.
pub fn peak_reading() -> (bool, f32, bool) {
    let on = LIMITER_ON.load(Ordering::Acquire);
    let holding_db = f32::from_bits(HOLDING_DB_BITS.load(Ordering::Relaxed));
    let clipped_ms = CLIPPED_AT_MS.load(Ordering::Relaxed);
    let clipped_recently = clipped_ms > 0 && now_ms().saturating_sub(clipped_ms) < 2_000;
    (on, if on { holding_db } else { 0.0 }, clipped_recently)
}

/// Drains pre-volume interleaved stereo `f32` samples for Milkdrop and visualizer plugins.
///
/// Reads directly from `alpaca-player`'s lock-free pre-volume tap so turning the main window
/// volume down never starves visualizers.
pub fn drain_vis_pcm(out: &mut [f32]) -> usize {
    if !RUNNING.load(Ordering::Acquire) {
        return 0;
    }
    let shared = vis_shared_slot().try_lock().ok().and_then(|g| g.clone());
    let Some(shared) = shared else {
        return 0;
    };
    if !shared.playing.load(Ordering::Relaxed) {
        return 0;
    }
    let mut cursor = VIS_CURSOR.load(Ordering::Relaxed);
    let n = shared.tap.since_stereo(&mut cursor, out);
    VIS_CURSOR.store(cursor, Ordering::Relaxed);
    n
}

/// Realtime-safe pull callback invoked by the OS audio render thread to fill interleaved stereo
/// `f32` samples. Writes silence if stopped or momentarily contended.
pub fn fill_pcm(out: &mut [f32]) -> usize {
    if !RUNNING.load(Ordering::Acquire) {
        out.fill(0.0);
        return 0;
    }
    if let Ok(mut guard) = slot().try_lock() {
        if let Some(active) = guard.as_mut() {
            (active.fill)(out);
            apply_output_stage(out, &mut active.gain);
            return out.len();
        }
    }
    out.fill(0.0);
    0
}

fn apply_output_stage(samples: &mut [f32], gain: &mut f32) {
    let limiter = LIMITER_ON.load(Ordering::Relaxed);
    let sr = SAMPLE_RATE.load(Ordering::Relaxed).max(8_000) as f32;
    let release = (-1.0 / (0.060 * sr)).exp();
    let mut min_gain = 1.0f32;
    let mut clipped = false;

    for frame in samples.chunks_exact_mut(2) {
        let peak = frame[0].abs().max(frame[1].abs());
        if limiter {
            let target = if peak > CEILING { CEILING / peak } else { 1.0 };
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
                frame[0] = frame[0].clamp(-1.0, 1.0);
                frame[1] = frame[1].clamp(-1.0, 1.0);
            }
        }
    }

    let holding_db = if limiter && min_gain < 0.999 {
        20.0 * min_gain.log10()
    } else {
        0.0
    };
    HOLDING_DB_BITS.store(holding_db.to_bits(), Ordering::Relaxed);
    if clipped {
        CLIPPED_AT_MS.store(now_ms(), Ordering::Relaxed);
    }
}
