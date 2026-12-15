// SPDX-License-Identifier: GPL-3.0-or-later

//! Neighbor-sampling Trans components: `Water`, `Water Bump`, and `Scatter`.
//!
//! Arithmetic transcribed from `vis_avs` `r_water.cpp`, `r_waterbump.cpp`, and `r_scat.cpp`
//! (BSD 3-clause; see `NOTICE.md`).

use crate::audio::AvsAudioFrame;
use crate::frame::{blue_of, green_of, pixel_of, red_of, AvsFrame, OPAQUE};
use crate::reader::BodyReader;
use crate::renderer::{AvsComponentRenderer, AvsRenderState};
use crate::rng::AvsRng;

/// Frame-difference ripple filter (`Water`, `r_water.cpp`).
#[derive(Debug, Clone)]
pub struct WaterRenderer {
    enabled: bool,
    last: Vec<u32>,
    incoming: Vec<u32>,
}

impl WaterRenderer {
    /// Creates a `Water` renderer.
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            last: Vec::new(),
            incoming: Vec::new(),
        }
    }

    /// Decodes a `Water` component body.
    pub fn read(body: &[u8]) -> Self {
        Self::new(BodyReader::new(body).int32_or(1) != 0)
    }
}

impl AvsComponentRenderer for WaterRenderer {
    fn render(
        &mut self,
        frame: &mut AvsFrame,
        _audio: &AvsAudioFrame,
        _state: &mut AvsRenderState,
    ) {
        if !self.enabled {
            return;
        }
        let w = frame.width();
        let h = frame.height();
        let total = w * h;
        if self.last.len() != total {
            self.last.clear();
            self.last.resize(total, 0);
            self.incoming.clear();
            self.incoming.resize(total, 0);
        }
        self.incoming.copy_from_slice(frame.pixels());
        let out = frame.pixels_mut();
        for y in 0..h {
            for x in 0..w {
                let at = y * w + x;
                let (mut r, mut g, mut b, mut n) = (0_i32, 0_i32, 0_i32, 0_i32);
                if x > 0 {
                    let p = self.incoming[at - 1];
                    r += red_of(p);
                    g += green_of(p);
                    b += blue_of(p);
                    n += 1;
                }
                if x + 1 < w {
                    let p = self.incoming[at + 1];
                    r += red_of(p);
                    g += green_of(p);
                    b += blue_of(p);
                    n += 1;
                }
                if y > 0 {
                    let p = self.incoming[at - w];
                    r += red_of(p);
                    g += green_of(p);
                    b += blue_of(p);
                    n += 1;
                }
                if y + 1 < h {
                    let p = self.incoming[at + w];
                    r += red_of(p);
                    g += green_of(p);
                    b += blue_of(p);
                    n += 1;
                }
                if n > 2 {
                    r /= 2;
                    g /= 2;
                    b /= 2;
                }
                let before = self.last[at];
                out[at] = pixel_of(
                    r - red_of(before),
                    g - green_of(before),
                    b - blue_of(before),
                );
            }
        }
        std::mem::swap(&mut self.last, &mut self.incoming);
    }
}

/// Settings for [`WaterBumpRenderer`].
#[derive(Debug, Clone)]
pub struct WaterBumpSettings {
    /// Enabled flag.
    pub enabled: bool,
    /// Ripple damping shift (`0..=31`).
    pub density: i32,
    /// Drop depth.
    pub depth: i32,
    /// Randomize drop location on beat.
    pub random_drop: bool,
    /// Fixed horizontal drop slot (`0` left, `1` center, `2` right).
    pub drop_x: i32,
    /// Fixed vertical drop slot (`0` top, `1` middle, `2` bottom).
    pub drop_y: i32,
    /// Drop radius (pixels when fixed, percent of long side when random).
    pub drop_radius: i32,
}

impl Default for WaterBumpSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            density: 6,
            depth: 600,
            random_drop: false,
            drop_x: 1,
            drop_y: 1,
            drop_radius: 40,
        }
    }
}

/// Heightfield water-surface refraction (`Water Bump`, `r_waterbump.cpp`).
#[derive(Debug, Clone)]
pub struct WaterBumpRenderer {
    settings: WaterBumpSettings,
    rng: AvsRng,
    pages: [Vec<i32>; 2],
    page: usize,
    width: usize,
    height: usize,
    incoming: Vec<u32>,
}

impl WaterBumpRenderer {
    const SEED: u64 = 0x7762_6D70;

    /// Creates a `Water Bump` renderer.
    pub fn new(settings: WaterBumpSettings) -> Self {
        Self {
            settings,
            rng: AvsRng::new(Self::SEED),
            pages: [Vec::new(), Vec::new()],
            page: 0,
            width: 0,
            height: 0,
            incoming: Vec::new(),
        }
    }

    /// Decodes a `Water Bump` component body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let d = WaterBumpSettings::default();
        Self::new(WaterBumpSettings {
            enabled: reader.int32_or(1) != 0,
            density: reader.int32_or(d.density),
            depth: reader.int32_or(d.depth),
            random_drop: reader.int32_or(0) != 0,
            drop_x: reader.int32_or(d.drop_x),
            drop_y: reader.int32_or(d.drop_y),
            drop_radius: reader.int32_or(d.drop_radius),
        })
    }

    fn placed(pos: i32, size: i32) -> i32 {
        match pos {
            0 => size / 4,
            2 => size * 3 / 4,
            _ => size / 2,
        }
    }

    fn random_within(&mut self, size: i32, radius: i32) -> i32 {
        let room = size - 2 * radius - 1;
        if room > 0 {
            1 + radius + self.rng.next_i32(room)
        } else {
            size / 2
        }
    }

    fn sine_blob(&mut self, at_x: i32, at_y: i32, radius: i32, blob_height: i32) {
        if radius <= 0 {
            return;
        }
        let w = self.width as i32;
        let h = self.height as i32;
        let x = if at_x < 0 {
            self.random_within(w, radius)
        } else {
            at_x
        };
        let y = if at_y < 0 {
            self.random_within(h, radius)
        } else {
            at_y
        };
        let r_sq = radius * radius;
        let len = (1024.0_f64 / f64::from(radius)).powi(2);
        let mut left = -radius;
        let mut right = radius;
        let mut top = -radius;
        let mut bottom = radius;
        if x - radius < 1 {
            left -= x - radius - 1;
        }
        if y - radius < 1 {
            top -= y - radius - 1;
        }
        if x + radius > w - 1 {
            right -= x + radius - w + 1;
        }
        if y + radius > h - 1 {
            bottom -= y + radius - h + 1;
        }
        let surface = &mut self.pages[self.page];
        for cy in top..bottom {
            for cx in left..right {
                let sq = cy * cy + cx * cx;
                if sq < r_sq {
                    let dist = (f64::from(sq) * len).sqrt();
                    let delta = ((dist.cos() + f64::from(0xFFFF)) * f64::from(blob_height)) as i32;
                    let idx = ((cy + y) * w + cx + x) as usize;
                    if let Some(cell) = surface.get_mut(idx) {
                        *cell += delta >> 19;
                    }
                }
            }
        }
    }

    fn spread(&mut self) {
        let w = self.width;
        let h = self.height;
        let density = self.settings.density.clamp(0, 31) as u32;
        let (cur_slice, next_slice) = if self.page == 0 {
            let (first, second) = self.pages.split_at_mut(1);
            (&first[0], &mut second[0])
        } else {
            let (first, second) = self.pages.split_at_mut(1);
            (&second[0], &mut first[0])
        };
        for y in 1..h.saturating_sub(1) {
            for x in 1..w.saturating_sub(1) {
                let at = y * w + x;
                let around = cur_slice[at + w]
                    + cur_slice[at - w]
                    + cur_slice[at + 1]
                    + cur_slice[at - 1]
                    + cur_slice[at - w - 1]
                    + cur_slice[at - w + 1]
                    + cur_slice[at + w - 1]
                    + cur_slice[at + w + 1];
                let risen = (around >> 2) - next_slice[at];
                next_slice[at] = risen - (risen >> density);
            }
        }
    }
}

impl AvsComponentRenderer for WaterBumpRenderer {
    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        if !self.settings.enabled {
            return;
        }
        let w = frame.width();
        let h = frame.height();
        if w != self.width || h != self.height {
            self.pages = [vec![0; w * h], vec![0; w * h]];
            self.incoming = vec![OPAQUE; w * h];
            self.width = w;
            self.height = h;
        }
        if state.beat {
            if self.settings.random_drop {
                let r = self.settings.drop_radius * (w.max(h) as i32) / 100;
                self.sine_blob(-1, -1, r, -self.settings.depth);
            } else {
                let x = Self::placed(self.settings.drop_x, w as i32);
                let y = Self::placed(self.settings.drop_y, h as i32);
                self.sine_blob(x, y, self.settings.drop_radius, -self.settings.depth);
            }
        }
        self.incoming.copy_from_slice(frame.pixels());
        let surface = &self.pages[self.page];
        let out = frame.pixels_mut();
        let total = self.incoming.len() as isize;
        let wi = w as isize;
        for y in 1..h.saturating_sub(1) {
            for x in 1..w.saturating_sub(1) {
                let at = y * w + x;
                let dx = surface[at] - surface[at + 1];
                let dy = surface[at] - surface[at + w];
                let from = (at as isize) + wi * ((dy >> 3) as isize) + ((dx >> 3) as isize);
                out[at] = if (0..total).contains(&from) {
                    self.incoming[from as usize]
                } else {
                    self.incoming[at]
                };
            }
        }
        self.spread();
        self.page = 1 - self.page;
    }
}

/// Randomly scatters every interior pixel within a 7x7 window (`Scatter`, `r_scat.cpp`).
#[derive(Debug, Clone)]
pub struct ScatterRenderer {
    enabled: bool,
    rng: AvsRng,
    offsets: Vec<isize>,
    offsets_for: usize,
    incoming: Vec<u32>,
}

impl ScatterRenderer {
    const EDGE_ROWS: usize = 4;
    const OFFSETS: usize = 512;
    const SPAN: i32 = 8;
    const SEED: u64 = 0x7363_6174;

    /// Creates a `Scatter` renderer.
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            rng: AvsRng::new(Self::SEED),
            offsets: Vec::new(),
            offsets_for: 0,
            incoming: Vec::new(),
        }
    }

    /// Decodes a `Scatter` component body.
    pub fn read(body: &[u8]) -> Self {
        Self::new(BodyReader::new(body).int32_or(1) != 0)
    }

    /// Computes the 512-entry pixel-offset lookup table for `width`.
    pub fn offsets_for(width: usize) -> Vec<isize> {
        let wi = width as isize;
        (0..Self::OFFSETS)
            .map(|idx| {
                let i = idx as i32;
                let mut across = i % Self::SPAN - Self::SPAN / 2;
                let mut down = (i / Self::SPAN) % Self::SPAN - Self::SPAN / 2;
                if across < 0 {
                    across += 1;
                }
                if down < 0 {
                    down += 1;
                }
                wi * (down as isize) + (across as isize)
            })
            .collect()
    }
}

impl AvsComponentRenderer for ScatterRenderer {
    fn render(
        &mut self,
        frame: &mut AvsFrame,
        _audio: &AvsAudioFrame,
        _state: &mut AvsRenderState,
    ) {
        let w = frame.width();
        let h = frame.height();
        if !self.enabled || h <= 2 * Self::EDGE_ROWS {
            return;
        }
        if self.offsets_for != w {
            self.offsets = Self::offsets_for(w);
            self.offsets_for = w;
        }
        let total = w * h;
        if self.incoming.len() != total {
            self.incoming.resize(total, OPAQUE);
        }
        self.incoming.copy_from_slice(frame.pixels());
        let out = frame.pixels_mut();
        let start = w * Self::EDGE_ROWS;
        let end = w * (h - Self::EDGE_ROWS);
        for (idx, slot) in out[start..end].iter_mut().enumerate() {
            let at = start + idx;
            let offset = self.offsets[self.rng.next_usize(Self::OFFSETS)];
            let src = ((at as isize) + offset).clamp(0, (total - 1) as isize) as usize;
            *slot = self.incoming[src];
        }
    }
}
