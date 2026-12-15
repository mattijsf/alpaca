// SPDX-License-Identifier: GPL-3.0-or-later

//! Beat-driven and color-channel components: `OnBeat Clear`, `Custom BPM`, `Color Reduction`, and
//! `Channel Shift`.

use std::sync::Arc;
use std::time::Instant;

use crate::audio::AvsAudioFrame;
use crate::blend::{AvsBlend, AvsBlendMode};
use crate::frame::{pixel_of, AvsFrame, OPAQUE};
use crate::reader::BodyReader;
use crate::renderer::{AvsComponentRenderer, AvsRenderState};
use crate::rng::AvsRng;

/// Clears or 50/50 flashes the frame to a configured color every `every_beats` beats
/// (`e_onbeatclear.cpp`).
#[derive(Debug, Clone)]
pub struct OnBeatClearRenderer {
    colour: u32,
    blend: AvsBlendMode,
    every_beats: i32,
    beats_seen: i32,
}

impl OnBeatClearRenderer {
    const WHITE: i32 = 0x00FF_FFFF;

    /// Creates an `OnBeat Clear` renderer (`colour` is made opaque).
    pub fn new(colour: u32, blend: AvsBlendMode, every_beats: i32) -> Self {
        Self {
            colour: AvsFrame::from_config(colour),
            blend,
            every_beats,
            beats_seen: 0,
        }
    }

    /// Decodes an `OnBeat Clear` component body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let colour = AvsFrame::from_config(reader.int32_or(Self::WHITE) as u32);
        let blend = if reader.int32_or(0) != 0 {
            AvsBlendMode::FiftyFifty
        } else {
            AvsBlendMode::Replace
        };
        let beats = reader.int32_or(1);
        Self::new(colour, blend, beats)
    }
}

impl AvsComponentRenderer for OnBeatClearRenderer {
    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        if !state.beat || self.every_beats <= 0 {
            return;
        }
        self.beats_seen += 1;
        if self.beats_seen >= self.every_beats {
            self.beats_seen = 0;
            fill_frame(frame, self.colour, self.blend);
        }
    }
}

pub(crate) fn fill_frame(frame: &mut AvsFrame, colour: u32, blend: AvsBlendMode) {
    if blend == AvsBlendMode::Replace {
        frame.pixels_mut().fill(colour);
        return;
    }
    for dst in frame.pixels_mut() {
        *dst = AvsBlend::pixel(blend, colour, *dst, 255);
    }
}

/// Beat rewrite mode for [`CustomBpmRenderer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AvsBpmMode {
    /// Synthesizes beats at a fixed wall-clock millisecond interval.
    Arbitrary,
    /// Passes every `(skip + 1)`th audio beat after discarding `skip_first`.
    Skip,
    /// Inverts the beat flag.
    Reverse,
}

/// Rewrites `AvsRenderState::beat` for subsequent components (`e_custombpm.cpp`).
pub struct CustomBpmRenderer {
    enabled: bool,
    mode: AvsBpmMode,
    beat_interval_ms: i64,
    skip: i32,
    skip_first: i32,
    clock: Arc<dyn Fn() -> i64 + Send + Sync>,
    last_beat_at: i64,
    beats_seen: i32,
}

impl CustomBpmRenderer {
    const DEFAULT_INTERVAL_MS: i32 = 500;

    /// Creates a `Custom BPM` renderer using a monotonic system clock.
    pub fn new(
        enabled: bool,
        mode: AvsBpmMode,
        beat_interval_ms: i64,
        skip: i32,
        skip_first: i32,
    ) -> Self {
        let origin = Instant::now();
        Self::with_clock(
            enabled,
            mode,
            beat_interval_ms,
            skip,
            skip_first,
            Arc::new(move || origin.elapsed().as_millis() as i64),
        )
    }

    /// Creates a `Custom BPM` renderer with an injectable millisecond `clock` (for deterministic
    /// unit tests).
    pub fn with_clock(
        enabled: bool,
        mode: AvsBpmMode,
        beat_interval_ms: i64,
        skip: i32,
        skip_first: i32,
        clock: Arc<dyn Fn() -> i64 + Send + Sync>,
    ) -> Self {
        let last_beat_at = clock();
        Self {
            enabled,
            mode,
            beat_interval_ms,
            skip,
            skip_first,
            clock,
            last_beat_at,
            beats_seen: 0,
        }
    }

    /// Decodes a `Custom BPM` component body using a monotonic clock.
    pub fn read(body: &[u8]) -> Self {
        let origin = Instant::now();
        Self::read_with_clock(body, Arc::new(move || origin.elapsed().as_millis() as i64))
    }

    /// Decodes a `Custom BPM` component body with a custom millisecond `clock`.
    pub fn read_with_clock(body: &[u8], clock: Arc<dyn Fn() -> i64 + Send + Sync>) -> Self {
        let mut reader = BodyReader::new(body);
        let enabled = reader.int32_or(1) != 0;
        let _arbitrary_flag = reader.int32_or(1) != 0;
        let skip_flag = reader.int32_or(0) != 0;
        let invert_flag = reader.int32_or(0) != 0;
        let mode = if invert_flag {
            AvsBpmMode::Reverse
        } else if skip_flag {
            AvsBpmMode::Skip
        } else {
            AvsBpmMode::Arbitrary
        };
        let interval_ms = i64::from(reader.int32_or(Self::DEFAULT_INTERVAL_MS));
        let skip = reader.int32_or(1);
        let skip_first = reader.int32_or(0);
        Self::with_clock(enabled, mode, interval_ms, skip, skip_first, clock)
    }

    fn arbitrary(&mut self) -> bool {
        if self.beat_interval_ms <= 0 {
            return false;
        }
        let now = (self.clock)();
        if now <= self.last_beat_at + self.beat_interval_ms {
            return false;
        }
        self.last_beat_at = if self.last_beat_at < now - self.beat_interval_ms * 2 {
            now
        } else {
            self.last_beat_at + self.beat_interval_ms
        };
        self.beats_seen += 1;
        self.beats_seen > self.skip_first
    }

    fn skipping(&mut self, beat: bool) -> bool {
        if !beat {
            return false;
        }
        self.beats_seen += 1;
        if self.beats_seen <= self.skip_first {
            return false;
        }
        let every = (self.skip + 1).max(1);
        (self.beats_seen - self.skip_first) % every == 0
    }
}

impl AvsComponentRenderer for CustomBpmRenderer {
    fn render(
        &mut self,
        _frame: &mut AvsFrame,
        _audio: &AvsAudioFrame,
        state: &mut AvsRenderState,
    ) {
        if !self.enabled {
            return;
        }
        state.beat = match self.mode {
            AvsBpmMode::Arbitrary => self.arbitrary(),
            AvsBpmMode::Skip => self.skipping(state.beat),
            AvsBpmMode::Reverse => !state.beat,
        };
    }
}

/// Posterizes RGB channels by masking off low bits (`Color Reduction` APE).
#[derive(Debug, Clone)]
pub struct ColorReductionRenderer {
    mask: u32,
}

impl ColorReductionRenderer {
    const BITS: i32 = 8;
    const UNUSED_PATH: usize = 260;

    /// Creates a `Color Reduction` renderer for `levels` (`2..=256`).
    pub fn new(levels: i32) -> Self {
        let bits = Self::bits_for(levels);
        let channel_mask = (0xFF_u32 << (Self::BITS - bits) as u32) & 0xFF;
        Self {
            mask: (channel_mask << 16) | (channel_mask << 8) | channel_mask,
        }
    }

    /// Decodes a `Color Reduction` APE body (`260` `MAX_PATH` padding bytes + `1..=8` bit key).
    pub fn read(body: &[u8]) -> Option<Self> {
        if body.len() < Self::UNUSED_PATH {
            return None;
        }
        let mut reader = BodyReader::new(&body[Self::UNUSED_PATH..]);
        let key = reader.int32();
        if !reader.ok() || !(1..=Self::BITS).contains(&key) {
            return None;
        }
        Some(Self::new(1 << key))
    }

    fn bits_for(levels: i32) -> i32 {
        let mut bits = 0;
        let mut value = levels.clamp(2, 256);
        while value > 1 {
            value >>= 1;
            bits += 1;
        }
        bits
    }
}

impl AvsComponentRenderer for ColorReductionRenderer {
    fn render(
        &mut self,
        frame: &mut AvsFrame,
        _audio: &AvsAudioFrame,
        _state: &mut AvsRenderState,
    ) {
        if self.mask == 0x00FF_FFFF {
            return;
        }
        let m = self.mask;
        for pixel in frame.pixels_mut() {
            *pixel = OPAQUE | (*pixel & m);
        }
    }
}

/// Permutes RGB channels (`Channel Shift` APE, `e_channelshift.cpp`).
#[derive(Debug, Clone)]
pub struct ChannelShiftRenderer {
    shifts: [u32; 3],
    on_beat_random: bool,
    rng: AvsRng,
}

impl ChannelShiftRenderer {
    const IDENTITY: [u32; 3] = [16, 8, 0];
    const SEED: u64 = 0x6368_6966;
    const STRUCT_SIZE: usize = 8;
    const DEFAULT_ORDER: i32 = 1020;

    const MODES: [[u32; 3]; 6] = [
        [16, 8, 0], // RGB
        [8, 0, 16], // GBR
        [0, 16, 8], // BRG
        [16, 0, 8], // RBG
        [0, 8, 16], // BGR
        [8, 16, 0], // GRB
    ];

    /// Creates a `Channel Shift` renderer for a 3-letter permutation such as `"GBR"` or `"RBG"`.
    pub fn new(order: &str, on_beat_random: bool) -> Self {
        Self {
            shifts: Self::shifts_for(order),
            on_beat_random,
            rng: AvsRng::new(Self::SEED),
        }
    }

    /// Decodes a `Channel Shift` APE body (`1018` GBR, `1019` BRG, `1020` RBG, `1021` BGR,
    /// `1022` GRB).
    pub fn read(body: &[u8]) -> Self {
        let slice = if body.len() <= Self::STRUCT_SIZE {
            body
        } else {
            &[]
        };
        let mut reader = BodyReader::new(slice);
        let mode = reader.int32_or(Self::DEFAULT_ORDER);
        let on_beat_random = reader.int32_or(1) != 0;
        let order = match mode {
            1018 => "GBR",
            1019 => "BRG",
            1020 => "RBG",
            1021 => "BGR",
            1022 => "GRB",
            _ => "RGB",
        };
        Self::new(order, on_beat_random)
    }

    fn shifts_for(order: &str) -> [u32; 3] {
        let bytes = order.as_bytes();
        if bytes.len() != 3 {
            return Self::IDENTITY;
        }
        let map = |b: u8| match b {
            b'R' => 16,
            b'G' => 8,
            _ => 0,
        };
        [map(bytes[0]), map(bytes[1]), map(bytes[2])]
    }
}

impl AvsComponentRenderer for ChannelShiftRenderer {
    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        if state.beat && self.on_beat_random {
            self.shifts = Self::MODES[self.rng.next_usize(Self::MODES.len())];
        }
        if self.shifts == Self::IDENTITY {
            return;
        }
        let [s0, s1, s2] = self.shifts;
        for pixel in frame.pixels_mut() {
            let p = *pixel;
            *pixel = pixel_of(
                ((p >> s0) & 0xFF) as i32,
                ((p >> s1) & 0xFF) as i32,
                ((p >> s2) & 0xFF) as i32,
            );
        }
    }
}
