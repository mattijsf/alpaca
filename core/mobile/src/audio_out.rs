// SPDX-License-Identifier: GPL-3.0-or-later

//! Pull-based audio output device for `alpaca-player` on mobile shells (iOS `AVAudioSourceNode`
//! and Android Oboe/AudioTrack).
//!
//! Uses `try_lock` on the audio callback side so the realtime OS audio thread never blocks on
//! device open/close transitions.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use alpaca_player::device::{Device, Fill};

struct ActiveFill {
    id: u64,
    fill: Fill,
}

static ACTIVE_FILL: OnceLock<Mutex<Option<ActiveFill>>> = OnceLock::new();
static RUNNING: AtomicBool = AtomicBool::new(false);
static SAMPLE_RATE: AtomicU32 = AtomicU32::new(44_100);
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn slot() -> &'static Mutex<Option<ActiveFill>> {
    ACTIVE_FILL.get_or_init(|| Mutex::new(None))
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
        *guard = Some(ActiveFill { id, fill });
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
            return out.len();
        }
    }
    out.fill(0.0);
    0
}
