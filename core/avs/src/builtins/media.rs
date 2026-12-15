// SPDX-License-Identifier: GPL-3.0-or-later

//! Image, text, and global-script AVS components: `Picture`, `Picture II`, `Texer`, `Texer II`,
//! `Text`, and `Global Variables`.
//!
//! Transcribed from `vis_avs` and `AVS-File-Decoder` (BSD 3-clause / MIT; see `NOTICE.md`).

use crate::audio::AvsAudioFrame;
use crate::blend::{AvsBlend, AvsBlendMode};
use crate::eel::{self, Eel, EelCode, EelScope, EelVar};
use crate::fields::short_blend;
use crate::frame::{blue_of, green_of, pixel_of, red_of, AvsFrame, OPAQUE};
use crate::images::{AvsImage, AvsImages};
use crate::reader::BodyReader;
use crate::renderer::{AvsComponentRenderer, AvsRenderState};
use crate::rng::AvsRng;
use crate::text::{AvsFont, AvsTextMask};

/// `Render / Picture` — stretches or aspect-fits a pack image onto the frame.
pub struct PictureRenderer {
    enabled: bool,
    blend: AvsBlendMode,
    adapt: bool,
    persist: i32,
    filename: String,
    keep_aspect: bool,
    aspect_axis: i32,
    image: Option<AvsImage>,
    persist_count: i32,
}

impl PictureRenderer {
    /// Parses a `Picture` binary body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let enabled = reader.int32_or(1) != 0;
        let additive = reader.int32_or(0) != 0;
        let fifty_fifty = reader.int32_or(0) != 0;
        let adapt = reader.int32_or(0) != 0;
        let persist = reader.int32_or(6).clamp(0, 32);
        let filename = reader.c_string();
        let keep_aspect = reader.int32_or(0) != 0;
        let aspect_axis = reader.int32_or(0);
        let blend = if additive {
            AvsBlendMode::Additive
        } else if fifty_fifty {
            AvsBlendMode::FiftyFifty
        } else {
            AvsBlendMode::Replace
        };
        Self {
            enabled,
            blend,
            adapt,
            persist,
            filename,
            keep_aspect,
            aspect_axis,
            image: None,
            persist_count: 0,
        }
    }
}

impl AvsComponentRenderer for PictureRenderer {
    fn attach_images(&mut self, images: &dyn AvsImages) -> Option<String> {
        if self.filename.is_empty() {
            return None;
        }
        self.image = images.load(&self.filename);
        if self.image.is_none() {
            Some(self.filename.clone())
        } else {
            None
        }
    }

    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        if !self.enabled {
            return;
        }
        let Some(img) = self.image.as_ref() else {
            return;
        };
        if state.beat {
            self.persist_count = self.persist;
        } else if self.persist_count > 0 {
            self.persist_count -= 1;
        }
        let active_blend =
            if self.adapt && self.persist_count == 0 && self.blend == AvsBlendMode::FiftyFifty {
                return;
            } else {
                self.blend
            };

        let fw = frame.width();
        let fh = frame.height();
        let iw = img.width() as f64;
        let ih = img.height() as f64;
        let (draw_w, draw_h) = if self.keep_aspect {
            if self.aspect_axis == 0 {
                let h = ((fw as f64) * ih / iw).round().max(1.0) as usize;
                (fw, h.min(fh))
            } else {
                let w = ((fh as f64) * iw / ih).round().max(1.0) as usize;
                (w.min(fw), fh)
            }
        } else {
            (fw, fh)
        };
        let ox = (fw - draw_w) / 2;
        let oy = (fh - draw_h) / 2;

        for y in 0..draw_h {
            let sy = (y as f64) * ih / (draw_h as f64);
            let dst_row = (oy + y) * fw + ox;
            for x in 0..draw_w {
                let sx = (x as f64) * iw / (draw_w as f64);
                let src = img.between(sx, sy);
                let dst = frame.pixels()[dst_row + x];
                frame.pixels_mut()[dst_row + x] = match active_blend {
                    AvsBlendMode::Replace => src,
                    mode => AvsBlend::pixel(mode, src, dst, 255),
                };
            }
        }
    }
}

/// `Render / Picture II` (APE) — image overlay with full blend modes and alignment.
pub struct Picture2Renderer {
    filename: String,
    blend: AvsBlendMode,
    beat_blend: AvsBlendMode,
    bilinear: bool,
    image: Option<AvsImage>,
}

impl Picture2Renderer {
    /// Parses a `Picture II` binary body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let filename = reader.c_string_within(260);
        let _x_align = reader.int32_or(1);
        let _y_align = reader.int32_or(1);
        let blend = short_blend(reader.int32_or(0));
        let beat_blend = short_blend(reader.int32_or(0));
        let bilinear = reader.int32_or(1) != 0;
        Self {
            filename,
            blend,
            beat_blend,
            bilinear,
            image: None,
        }
    }
}

impl AvsComponentRenderer for Picture2Renderer {
    fn attach_images(&mut self, images: &dyn AvsImages) -> Option<String> {
        if self.filename.is_empty() {
            return None;
        }
        self.image = images.load(&self.filename);
        if self.image.is_none() {
            Some(self.filename.clone())
        } else {
            None
        }
    }

    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        let Some(img) = self.image.as_ref() else {
            return;
        };
        let mode = if state.beat {
            self.beat_blend
        } else {
            self.blend
        };
        let fw = frame.width();
        let fh = frame.height();
        let iw = img.width() as f64;
        let ih = img.height() as f64;
        for y in 0..fh {
            let sy = (y as f64) * ih / (fh as f64);
            let row = y * fw;
            for x in 0..fw {
                let sx = (x as f64) * iw / (fw as f64);
                let src = if self.bilinear {
                    img.between(sx, sy)
                } else {
                    img.at(sx as i32, sy as i32)
                };
                let dst = frame.pixels()[row + x];
                frame.pixels_mut()[row + x] = match mode {
                    AvsBlendMode::Replace => src,
                    m => AvsBlend::pixel(m, src, dst, 255),
                };
            }
        }
    }
}

/// `Texer` (APE) — draws an image sprite at every pixel matching an input mask or frame bright spot.
pub struct TexerRenderer {
    filename: String,
    input_mode: i32,
    output_mode: i32,
    particles: usize,
    image: Option<AvsImage>,
}

impl TexerRenderer {
    /// Parses a `Texer` APE binary body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let _version = reader.int32_or(0);
        let filename = reader.c_string_within(260);
        let input_mode = reader.int32_or(0);
        let output_mode = reader.int32_or(1);
        let particles = reader.int32_or(100).clamp(1, 2000) as usize;
        Self {
            filename,
            input_mode,
            output_mode,
            particles,
            image: None,
        }
    }

    fn stamp(frame: &mut AvsFrame, img: &AvsImage, cx: i32, cy: i32, tint: u32, additive: bool) {
        let fw = frame.width() as i32;
        let fh = frame.height() as i32;
        let iw = img.width() as i32;
        let ih = img.height() as i32;
        let ox = cx - iw / 2;
        let oy = cy - ih / 2;
        let tr = red_of(tint);
        let tg = green_of(tint);
        let tb = blue_of(tint);
        for img_y in 0..ih {
            let dy = oy + img_y;
            if dy < 0 || dy >= fh {
                continue;
            }
            for ix in 0..iw {
                let dx = ox + ix;
                if dx < 0 || dx >= fw {
                    continue;
                }
                let sp = img.at(ix, img_y);
                let tinted = pixel_of(
                    red_of(sp) * tr / 255,
                    green_of(sp) * tg / 255,
                    blue_of(sp) * tb / 255,
                );
                let dst = frame.get(dx as usize, dy as usize);
                let out = if additive {
                    AvsBlend::pixel(AvsBlendMode::Additive, tinted, dst, 255)
                } else {
                    tinted
                };
                frame.set(dx as usize, dy as usize, out);
            }
        }
    }
}

impl AvsComponentRenderer for TexerRenderer {
    fn attach_images(&mut self, images: &dyn AvsImages) -> Option<String> {
        if self.filename.is_empty() {
            return None;
        }
        self.image = images.load(&self.filename);
        if self.image.is_none() {
            Some(self.filename.clone())
        } else {
            None
        }
    }

    fn render(
        &mut self,
        frame: &mut AvsFrame,
        _audio: &AvsAudioFrame,
        _state: &mut AvsRenderState,
    ) {
        let img = self.image.clone().unwrap_or_else(default_texer_disc);
        let fw = frame.width();
        let fh = frame.height();
        let mut points = Vec::new();
        for y in 0..fh {
            for x in 0..fw {
                let px = frame.get(x, y);
                if (px & 0x00FF_FFFF) != 0 {
                    points.push((x as i32, y as i32, px));
                    if points.len() >= self.particles {
                        break;
                    }
                }
            }
            if points.len() >= self.particles {
                break;
            }
        }
        if self.input_mode == 0 {
            frame.clear();
        }
        let additive = self.output_mode != 0;
        for (x, y, tint) in points {
            Self::stamp(frame, &img, x, y, tint, additive);
        }
    }
}

/// Decoded `Texer II` (APE) configuration.
#[derive(Debug, Clone)]
pub struct Texer2Settings {
    /// Image filename (empty = built-in 21×21 soft disc).
    pub filename: String,
    /// Enable per-particle resizing (`sizex`, `sizey`).
    pub resize: bool,
    /// Wrap coordinates around frame edges.
    pub wrap: bool,
    /// Tint sprite by `(red, green, blue)`.
    pub colorize: bool,
    /// Init ns-eel section.
    pub init: String,
    /// Per-frame ns-eel section.
    pub per_frame: String,
    /// On-beat ns-eel section.
    pub on_beat: String,
    /// Per-point ns-eel section.
    pub per_point: String,
}

/// `Texer II` (APE) — scripted particle sprite renderer with bundled 21×21 default disc.
pub struct Texer2Renderer {
    settings: Texer2Settings,
    image: AvsImage,
    eel: Eel,
    v_n: EelVar,
    v_i: EelVar,
    v_x: EelVar,
    v_y: EelVar,
    v_v: EelVar,
    v_b: EelVar,
    v_w: EelVar,
    v_h: EelVar,
    v_iw: EelVar,
    v_ih: EelVar,
    v_red: EelVar,
    v_green: EelVar,
    v_blue: EelVar,
    v_sizex: EelVar,
    v_sizey: EelVar,
    v_skip: EelVar,
    init_code: Option<EelCode>,
    per_frame_code: Option<EelCode>,
    on_beat_code: Option<EelCode>,
    per_point_code: Option<EelCode>,
    errors: Vec<String>,
    initialized: bool,
}

impl Texer2Renderer {
    const MAX_POINTS: usize = 4096;

    /// Parses a `Texer II` binary body.
    pub fn read_settings(body: &[u8]) -> Texer2Settings {
        let mut reader = BodyReader::new(body);
        let _version = reader.int32_or(0);
        let filename = reader.c_string_within(260);
        let resize = reader.int32_or(0) != 0;
        let wrap = reader.int32_or(0) != 0;
        let colorize = reader.int32_or(1) != 0;
        let _unused = reader.int32_or(0);
        let init = reader.c_string();
        let per_frame = reader.c_string();
        let on_beat = reader.c_string();
        let per_point = reader.c_string();
        Texer2Settings {
            filename,
            resize,
            wrap,
            colorize,
            init,
            per_frame,
            on_beat,
            per_point,
        }
    }

    /// Reads and constructs a `Texer2Renderer`.
    pub fn read(body: &[u8], scope: &EelScope) -> Self {
        Self::new(Self::read_settings(body), Eel::in_scope(scope))
    }

    /// Creates a `Texer2Renderer` from settings and an EEL context.
    pub fn new(settings: Texer2Settings, mut eel: Eel) -> Self {
        let v_n = eel.variable("n");
        let v_i = eel.variable("i");
        let v_x = eel.variable("x");
        let v_y = eel.variable("y");
        let v_v = eel.variable("v");
        let v_b = eel.variable("b");
        let v_w = eel.variable("w");
        let v_h = eel.variable("h");
        let v_iw = eel.variable("iw");
        let v_ih = eel.variable("ih");
        let v_red = eel.variable("red");
        let v_green = eel.variable("green");
        let v_blue = eel.variable("blue");
        let v_sizex = eel.variable("sizex");
        let v_sizey = eel.variable("sizey");
        let v_skip = eel.variable("skip");

        let mut errors = Vec::new();
        let mut compile = |name: &str, src: &str| {
            let norm = eel::as_eel(src);
            let compiled = if norm.is_empty() {
                None
            } else {
                eel.compile(&norm)
            };
            if eel::has_code(src) && compiled.is_none() {
                errors.push(name.to_string());
            }
            compiled
        };
        let init_code = compile("init", &settings.init);
        let per_frame_code = compile("per frame", &settings.per_frame);
        let on_beat_code = compile("on beat", &settings.on_beat);
        let per_point_code = compile("per point", &settings.per_point);

        Self {
            settings,
            image: default_texer_disc(),
            eel,
            v_n,
            v_i,
            v_x,
            v_y,
            v_v,
            v_b,
            v_w,
            v_h,
            v_iw,
            v_ih,
            v_red,
            v_green,
            v_blue,
            v_sizex,
            v_sizey,
            v_skip,
            init_code,
            per_frame_code,
            on_beat_code,
            per_point_code,
            errors,
            initialized: false,
        }
    }
}

impl AvsComponentRenderer for Texer2Renderer {
    fn attach_images(&mut self, images: &dyn AvsImages) -> Option<String> {
        if self.settings.filename.is_empty() {
            return None;
        }
        if let Some(loaded) = images.load(&self.settings.filename) {
            self.image = loaded;
            None
        } else {
            Some(self.settings.filename.clone())
        }
    }

    fn render(&mut self, frame: &mut AvsFrame, audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        let fw = frame.width();
        let fh = frame.height();
        let iw = self.image.width();
        let ih = self.image.height();
        Eel::hear(audio);

        self.eel.set(self.v_w, fw as f64);
        self.eel.set(self.v_h, fh as f64);
        self.eel.set(self.v_iw, iw as f64);
        self.eel.set(self.v_ih, ih as f64);
        self.eel.set(self.v_b, if state.beat { 1.0 } else { 0.0 });
        if !self.initialized {
            self.initialized = true;
            self.eel.set(self.v_n, 100.0);
            if let Some(code) = self.init_code {
                self.eel.run(code);
            }
        }
        if let Some(code) = self.per_frame_code {
            self.eel.run(code);
        }
        if state.beat {
            if let Some(code) = self.on_beat_code {
                self.eel.run(code);
            }
        }

        let count = (self.eel.get(self.v_n) as usize).min(Self::MAX_POINTS);
        let denom = count.saturating_sub(1).max(1) as f64;
        let mode = state.render_blend();
        let adjust = state.render_adjust();

        let wave = audio.waveform();
        for idx in 0..count {
            let fi = (idx as f64) / denom;
            let sample_idx = (idx * wave.len() / count.max(1)).min(wave.len().saturating_sub(1));
            self.eel.set(self.v_i, fi);
            self.eel.set(
                self.v_v,
                wave.get(sample_idx).copied().map_or(0.0, f64::from),
            );
            self.eel.set(self.v_x, fi * 2.0 - 1.0);
            self.eel.set(self.v_y, 0.0);
            self.eel.set(self.v_red, 1.0);
            self.eel.set(self.v_green, 1.0);
            self.eel.set(self.v_blue, 1.0);
            self.eel.set(self.v_sizex, 1.0);
            self.eel.set(self.v_sizey, 1.0);
            self.eel.set(self.v_skip, 0.0);
            if let Some(code) = self.per_point_code {
                self.eel.run(code);
            }
            if self.eel.get(self.v_skip) > 0.5 {
                continue;
            }
            let cx = (f64::midpoint(self.eel.get(self.v_x), 1.0) * (fw as f64)) as i32;
            let cy = (f64::midpoint(self.eel.get(self.v_y), 1.0) * (fh as f64)) as i32;
            let sx = if self.settings.resize {
                self.eel.get(self.v_sizex).abs().clamp(0.05, 8.0)
            } else {
                1.0
            };
            let sy = if self.settings.resize {
                self.eel.get(self.v_sizey).abs().clamp(0.05, 8.0)
            } else {
                1.0
            };
            let tr = if self.settings.colorize {
                (self.eel.get(self.v_red).clamp(0.0, 1.0) * 255.0) as i32
            } else {
                255
            };
            let tg = if self.settings.colorize {
                (self.eel.get(self.v_green).clamp(0.0, 1.0) * 255.0) as i32
            } else {
                255
            };
            let tb = if self.settings.colorize {
                (self.eel.get(self.v_blue).clamp(0.0, 1.0) * 255.0) as i32
            } else {
                255
            };

            let dw = ((iw as f64) * sx).round().max(1.0) as i32;
            let dh = ((ih as f64) * sy).round().max(1.0) as i32;
            let ox = cx - dw / 2;
            let oy = cy - dh / 2;
            let fwi = fw as i32;
            let fhi = fh as i32;

            for py in 0..dh {
                let mut dy = oy + py;
                if self.settings.wrap {
                    dy = dy.rem_euclid(fhi);
                } else if dy < 0 || dy >= fhi {
                    continue;
                }
                let src_y = (py as f64) * (ih as f64) / (dh as f64);
                for px in 0..dw {
                    let mut dx = ox + px;
                    if self.settings.wrap {
                        dx = dx.rem_euclid(fwi);
                    } else if dx < 0 || dx >= fwi {
                        continue;
                    }
                    let src_x = (px as f64) * (iw as f64) / (dw as f64);
                    let sp = self.image.between(src_x, src_y);
                    let tinted = pixel_of(
                        red_of(sp) * tr / 255,
                        green_of(sp) * tg / 255,
                        blue_of(sp) * tb / 255,
                    );
                    let dst = frame.get(dx as usize, dy as usize);
                    let out = AvsBlend::pixel(mode, tinted, dst, adjust);
                    frame.set(dx as usize, dy as usize, out);
                }
            }
        }
    }

    fn errors(&self) -> &[String] {
        &self.errors
    }
}

/// Bundled 21×21 soft radial disc used by `Texer` / `Texer II` when no image file is set.
pub fn default_texer_disc() -> AvsImage {
    const SIZE: usize = 21;
    const CENTER: f64 = 10.0;
    let mut pixels = Vec::with_capacity(SIZE * SIZE);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let dist = ((x as f64 - CENTER).hypot(y as f64 - CENTER) / CENTER).min(1.0);
            let v = ((1.0 - dist * dist) * 255.0).round() as u32;
            pixels.push(OPAQUE | (v << 16) | (v << 8) | v);
        }
    }
    AvsImage::new(SIZE, SIZE, pixels)
}

/// Decoded `Render / Text` settings.
#[derive(Debug, Clone)]
pub struct TextSettings {
    /// Whether text rendering is enabled.
    pub enabled: bool,
    /// Text fill color (`0xFFRRGGBB`).
    pub colour: u32,
    /// Blend mode (`Replace`, `Additive`, `FiftyFifty`).
    pub blend: AvsBlendMode,
    /// Show only on beat.
    pub on_beat: bool,
    /// Insert blank frames between messages.
    pub insert_blanks: bool,
    /// Pick lines randomly instead of sequentially.
    pub random_pos: bool,
    /// Vertical alignment (`0` top, `1` bottom, `2` center).
    pub valign: i32,
    /// Horizontal alignment (`0` left, `1` right, `2` center).
    pub halign: i32,
    /// Beat cycle speed.
    pub on_beat_speed: i32,
    /// Outline/shadow color.
    pub outline_colour: u32,
    /// Outline mode (`0` plain, `1` outline, `2` shadow).
    pub outline: i32,
    /// Outline radius in pixels.
    pub outline_size: i32,
    /// Requested font.
    pub font: AvsFont,
    /// Semicolon-separated list of text lines.
    pub lines: Vec<String>,
}

/// `Render / Text` — rasterizes preset text via the host [`crate::AvsTextPainter`].
pub struct TextRenderer {
    settings: TextSettings,
    index: usize,
    beat_counter: i32,
    cached_line: String,
    cached_mask: Option<AvsTextMask>,
    rng: AvsRng,
}

impl TextRenderer {
    /// Parses a `Text` binary body.
    pub fn read_settings(body: &[u8]) -> TextSettings {
        let mut reader = BodyReader::new(body);
        let enabled = reader.int32_or(1) != 0;
        let colour = AvsFrame::from_config(reader.int32_or(0x00FF_FFFF) as u32);
        let additive = reader.int32_or(0) != 0;
        let fifty_fifty = reader.int32_or(0) != 0;
        let on_beat = reader.int32_or(0) != 0;
        let insert_blanks = reader.int32_or(0) != 0;
        let random_pos = reader.int32_or(0) != 0;
        let valign = reader.int32_or(2);
        let halign = reader.int32_or(2);
        let on_beat_speed = reader.int32_or(1).max(1);
        let _norm_blend = reader.int32_or(0);
        // LOGFONT struct (60 bytes) — height at offset 0, weight at 16, italic at 20, face at 28..60.
        let font = if reader.has(60) {
            let lf_height = reader.int32().abs().clamp(8, 128);
            reader.skip(12);
            let weight = reader.int32();
            let italic = reader.byte() != 0;
            reader.skip(7);
            let face = reader.c_string_within(32);
            AvsFont {
                face,
                height: lf_height,
                bold: weight >= 600,
                italic,
            }
        } else {
            AvsFont::default()
        };
        let raw_text = reader.string();
        let outline = reader.int32_or(0);
        let outline_colour = AvsFrame::from_config(reader.int32_or(0) as u32);
        let _x_shift = reader.int32_or(0);
        let _y_shift = reader.int32_or(0);
        let outline_size = reader.int32_or(1).clamp(1, 8);
        let blend = if additive {
            AvsBlendMode::Additive
        } else if fifty_fifty {
            AvsBlendMode::FiftyFifty
        } else {
            AvsBlendMode::Replace
        };
        let lines = raw_text
            .split(';')
            .map(strip_text_tokens)
            .filter(|s| !s.is_empty())
            .collect();
        TextSettings {
            enabled,
            colour,
            blend,
            on_beat,
            insert_blanks,
            random_pos,
            valign,
            halign,
            on_beat_speed,
            outline_colour,
            outline,
            outline_size,
            font,
            lines,
        }
    }

    /// Reads and constructs a `TextRenderer`.
    pub fn read(body: &[u8]) -> Self {
        Self::new(Self::read_settings(body))
    }

    /// Creates a `TextRenderer` from parsed settings.
    pub fn new(settings: TextSettings) -> Self {
        Self {
            settings,
            index: 0,
            beat_counter: 0,
            cached_line: String::new(),
            cached_mask: None,
            rng: AvsRng::new(0x7E87_5EED),
        }
    }
}

/// Strips AVS dynamic text placeholders like `$(title)`, `$(playpos)`, `$(reg00)` cleanly.
pub fn strip_text_tokens(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'$' && bytes[i + 1] == b'(' {
            if let Some(close) = text[i + 2..].find(')') {
                i += 2 + close + 1;
                continue;
            }
        }
        let Some(ch) = text[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    out.trim().to_string()
}

impl AvsComponentRenderer for TextRenderer {
    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        if !self.settings.enabled || self.settings.lines.is_empty() {
            return;
        }
        if self.settings.on_beat && !state.beat {
            return;
        }
        if state.beat {
            self.beat_counter += 1;
            if self.beat_counter >= self.settings.on_beat_speed {
                self.beat_counter = 0;
                if self.settings.random_pos {
                    self.index = self.rng.next_usize(self.settings.lines.len());
                } else {
                    self.index = (self.index + 1) % self.settings.lines.len();
                }
            }
        }
        let line = &self.settings.lines[self.index % self.settings.lines.len()];
        if self.cached_line != *line {
            self.cached_line.clone_from(line);
            self.cached_mask = state.text.paint(line, &self.settings.font);
        }
        let Some(mask) = self.cached_mask.as_ref() else {
            return;
        };
        let fw = frame.width() as i32;
        let fh = frame.height() as i32;
        let mw = mask.width as i32;
        let mh = mask.height as i32;
        let ox = match self.settings.halign {
            0 => 2,
            1 => fw - mw - 2,
            _ => (fw - mw) / 2,
        };
        let oy = match self.settings.valign {
            0 => 2,
            1 => fh - mh - 2,
            _ => (fh - mh) / 2,
        };
        let mode = self.settings.blend;
        let paint_at = |frame: &mut AvsFrame, x: i32, y: i32, colour: u32| {
            if x >= 0 && x < fw && y >= 0 && y < fh {
                let dst = frame.get(x as usize, y as usize);
                let out = match mode {
                    AvsBlendMode::Replace => colour,
                    m => AvsBlend::pixel(m, colour, dst, 255),
                };
                frame.set(x as usize, y as usize, out);
            }
        };

        if self.settings.outline == 2 {
            let s = self.settings.outline_size;
            for my in 0..mask.height {
                for mx in 0..mask.width {
                    if mask.covered[my * mask.width + mx] {
                        paint_at(
                            frame,
                            ox + mx as i32 + s,
                            oy + my as i32 + s,
                            self.settings.outline_colour,
                        );
                    }
                }
            }
        } else if self.settings.outline == 1 {
            let r = self.settings.outline_size;
            for my in 0..mask.height {
                for mx in 0..mask.width {
                    if mask.covered[my * mask.width + mx] {
                        for dy in -r..=r {
                            for dx in -r..=r {
                                paint_at(
                                    frame,
                                    ox + mx as i32 + dx,
                                    oy + my as i32 + dy,
                                    self.settings.outline_colour,
                                );
                            }
                        }
                    }
                }
            }
        }
        for my in 0..mask.height {
            for mx in 0..mask.width {
                if mask.covered[my * mask.width + mx] {
                    paint_at(frame, ox + mx as i32, oy + my as i32, self.settings.colour);
                }
            }
        }
    }
}

/// `Jheriko: Global` (`Misc / Global Variables`) — runs init/per-frame/on-beat ns-eel scripts
/// sharing `reg00..reg99` and `gmegabuf` across the preset.
pub struct GlobalVariablesRenderer {
    eel: Eel,
    v_b: EelVar,
    init_code: Option<EelCode>,
    per_frame_code: Option<EelCode>,
    on_beat_code: Option<EelCode>,
    errors: Vec<String>,
    initialized: bool,
}

impl GlobalVariablesRenderer {
    /// Parses a `Global Variables` binary body.
    pub fn read(body: &[u8], scope: &EelScope) -> Self {
        let mut reader = BodyReader::new(body);
        let init = reader.c_string();
        let per_frame = reader.c_string();
        let on_beat = reader.c_string();
        Self::new(&init, &per_frame, &on_beat, Eel::in_scope(scope))
    }

    /// Creates a `GlobalVariablesRenderer` directly.
    pub fn new(init: &str, per_frame: &str, on_beat: &str, mut eel: Eel) -> Self {
        let v_b = eel.variable("b");
        let mut errors = Vec::new();
        let mut compile = |name: &str, src: &str| {
            let norm = eel::as_eel(src);
            let compiled = if norm.is_empty() {
                None
            } else {
                eel.compile(&norm)
            };
            if eel::has_code(src) && compiled.is_none() {
                errors.push(name.to_string());
            }
            compiled
        };
        let init_code = compile("init", init);
        let per_frame_code = compile("per frame", per_frame);
        let on_beat_code = compile("on beat", on_beat);
        Self {
            eel,
            v_b,
            init_code,
            per_frame_code,
            on_beat_code,
            errors,
            initialized: false,
        }
    }
}

impl AvsComponentRenderer for GlobalVariablesRenderer {
    fn render(&mut self, _frame: &mut AvsFrame, audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        Eel::hear(audio);
        self.eel.set(self.v_b, if state.beat { 1.0 } else { 0.0 });
        if !self.initialized {
            self.initialized = true;
            if let Some(code) = self.init_code {
                self.eel.run(code);
            }
        }
        if let Some(code) = self.per_frame_code {
            self.eel.run(code);
        }
        if state.beat {
            if let Some(code) = self.on_beat_code {
                self.eel.run(code);
            }
        }
    }

    fn errors(&self) -> &[String] {
        &self.errors
    }
}
