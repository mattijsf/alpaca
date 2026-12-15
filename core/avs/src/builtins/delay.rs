// SPDX-License-Identifier: GPL-3.0-or-later

//! Frame-delay APE components: `Holden04: Video Delay` and `Holden05: Multi Delay`.
//!
//! Transcribed from `vis_avs` `r_videodelay.cpp` and `e_multidelay.cpp`
//! (BSD 3-clause; see `NOTICE.md`).

use crate::audio::AvsAudioFrame;
use crate::frame::{AvsFrame, OPAQUE};
use crate::reader::BodyReader;
use crate::renderer::{AvsComponentRenderer, AvsRenderState};

#[derive(Debug, Clone, Default)]
pub(crate) struct DelayLine {
    frames: Vec<Vec<u32>>,
    at: usize,
}

impl DelayLine {
    pub(crate) fn len(&self) -> usize {
        self.frames.len()
    }

    pub(crate) fn resize(&mut self, length: usize, pixels: usize) {
        if self.frames.len() == length && (length == 0 || self.frames[0].len() == pixels) {
            return;
        }
        self.frames = vec![vec![OPAQUE; pixels]; length];
        self.at = 0;
    }

    pub(crate) fn oldest(&self) -> &[u32] {
        &self.frames[self.at]
    }

    pub(crate) fn oldest_mut(&mut self) -> &mut [u32] {
        &mut self.frames[self.at]
    }

    pub(crate) fn newest_mut(&mut self, ahead_of_oldest: bool) -> &mut [u32] {
        let len = self.frames.len();
        let idx = if ahead_of_oldest {
            (self.at + len - 1) % len
        } else {
            self.at
        };
        &mut self.frames[idx]
    }

    pub(crate) fn advance(&mut self) {
        if !self.frames.is_empty() {
            self.at = (self.at + 1) % self.frames.len();
        }
    }
}

/// Delays the video stream by a fixed number of frames or beats (`Holden04: Video Delay`).
#[derive(Debug, Clone)]
pub struct VideoDelayRenderer {
    enabled: bool,
    in_beats: bool,
    delay: usize,
    line: DelayLine,
    frame_delay: usize,
    frames_since_beat: usize,
    held: Vec<u32>,
}

impl VideoDelayRenderer {
    const DEFAULT_FRAMES: i32 = 10;
    const MAX_FRAMES: usize = 400;
    const MAX_BEATS: i32 = 16;
    const MAX_SETTING: i32 = 200;

    /// Creates a `Video Delay` renderer.
    pub fn new(enabled: bool, in_beats: bool, delay: usize) -> Self {
        Self {
            enabled,
            in_beats,
            delay,
            line: DelayLine::default(),
            frame_delay: if in_beats {
                Self::DEFAULT_FRAMES as usize
            } else {
                delay
            },
            frames_since_beat: 0,
            held: Vec::new(),
        }
    }

    /// Decodes a `Holden04: Video Delay` APE body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let enabled = reader.int32_or(1) == 1;
        let in_beats = reader.int32_or(0) == 1;
        let cap = if in_beats {
            Self::MAX_BEATS
        } else {
            Self::MAX_SETTING
        };
        let delay = reader.int32_or(Self::DEFAULT_FRAMES).clamp(0, cap) as usize;
        Self::new(enabled, in_beats, delay)
    }
}

impl AvsComponentRenderer for VideoDelayRenderer {
    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        if self.in_beats {
            if state.beat {
                self.frame_delay = (self.frames_since_beat * self.delay).min(Self::MAX_FRAMES);
                self.frames_since_beat = 0;
            }
            self.frames_since_beat += 1;
        }
        if !self.enabled || self.frame_delay == 0 {
            return;
        }
        let pixels = frame.pixels_mut();
        self.line.resize(self.frame_delay, pixels.len());
        if self.held.len() != pixels.len() {
            self.held.resize(pixels.len(), OPAQUE);
        }
        let slot = self.line.oldest_mut();
        self.held.copy_from_slice(slot);
        slot.copy_from_slice(pixels);
        pixels.copy_from_slice(&self.held);
        self.line.advance();
    }
}

/// Six shared delay lines stored inside [`AvsRenderState`] for `Holden05: Multi Delay`.
#[derive(Debug, Clone)]
pub(crate) struct MultiDelayBank {
    lines: [DelayLine; Self::LINES],
    in_beats: [bool; Self::LINES],
    delay: [usize; Self::LINES],
    seen_frame: Option<u64>,
    frames_since_beat: usize,
    frames_per_beat: usize,
}

impl Default for MultiDelayBank {
    fn default() -> Self {
        Self {
            lines: std::array::from_fn(|_| DelayLine::default()),
            in_beats: [false; Self::LINES],
            delay: [0; Self::LINES],
            seen_frame: None,
            frames_since_beat: 0,
            frames_per_beat: 0,
        }
    }
}

impl MultiDelayBank {
    pub(crate) const LINES: usize = 6;
    const MAX_FRAMES: usize = 200;

    pub(crate) fn configure(&mut self, settings: &[(bool, usize)]) {
        for (i, &(beats, frames)) in settings.iter().take(Self::LINES).enumerate() {
            self.in_beats[i] = beats;
            self.delay[i] = frames;
        }
    }

    pub(crate) fn line_mut(
        &mut self,
        index: usize,
        frame_number: u64,
        beat: bool,
        pixels: usize,
    ) -> Option<&mut DelayLine> {
        if self.seen_frame != Some(frame_number) {
            if self.seen_frame.is_some() {
                for line in &mut self.lines {
                    line.advance();
                }
            }
            self.seen_frame = Some(frame_number);
            if beat {
                self.frames_per_beat = self.frames_since_beat;
                self.frames_since_beat = 0;
            }
            self.frames_since_beat += 1;
            for i in 0..Self::LINES {
                let frames = if self.in_beats[i] {
                    self.frames_per_beat
                } else {
                    self.delay[i]
                }
                .min(Self::MAX_FRAMES);
                self.lines[i].resize(if frames > 0 { frames + 1 } else { 0 }, pixels);
            }
        }
        let line = self.lines.get_mut(index)?;
        if line.len() > 1 {
            Some(line)
        } else {
            None
        }
    }
}

/// Operation mode for [`MultiDelayRenderer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MultiDelayMode {
    /// Disabled (still steps the shared delay bank).
    Off,
    /// Store the current frame into the selected delay line.
    Store,
    /// Overwrite the current frame with the oldest frame from the selected delay line.
    Show,
}

/// Shared 6-line video delay (`Holden05: Multi Delay`, `e_multidelay.cpp`).
#[derive(Debug, Clone)]
pub struct MultiDelayRenderer {
    mode: MultiDelayMode,
    line: usize,
    settings: Vec<(bool, usize)>,
    configured: bool,
}

impl MultiDelayRenderer {
    /// Creates a `Multi Delay` renderer.
    pub fn new(mode: MultiDelayMode, line: usize, settings: Vec<(bool, usize)>) -> Self {
        Self {
            mode,
            line,
            settings,
            configured: false,
        }
    }

    /// Decodes a `Holden05: Multi Delay` APE body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let mode = match reader.int32_or(0) {
            1 => MultiDelayMode::Store,
            2 => MultiDelayMode::Show,
            _ => MultiDelayMode::Off,
        };
        let line = reader.int32_or(0).max(0) as usize;
        let mut settings = Vec::new();
        while settings.len() < MultiDelayBank::LINES && reader.has(8) {
            let in_beats = reader.int32() == 1;
            let frames = reader.int32().max(0) as usize;
            settings.push((in_beats, frames));
        }
        Self::new(mode, line, settings)
    }
}

impl AvsComponentRenderer for MultiDelayRenderer {
    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        let frame_number = state.frame_number();
        let beat = state.beat;
        let bank = &mut state.multi_delay;
        if !self.configured {
            self.configured = true;
            if !self.settings.is_empty() {
                bank.configure(&self.settings);
            }
        }
        let pixels = frame.pixels_mut();
        let Some(delay_line) = bank.line_mut(self.line, frame_number, beat, pixels.len()) else {
            return;
        };
        match self.mode {
            MultiDelayMode::Show => pixels.copy_from_slice(delay_line.oldest()),
            MultiDelayMode::Store => delay_line.newest_mut(true).copy_from_slice(pixels),
            MultiDelayMode::Off => {}
        }
    }
}
