// SPDX-License-Identifier: GPL-3.0-or-later

//! Grid-based frame warps: [`WarpMesh`], `Movement` (24 built-in effects + custom scripts +
//! pixel-table effects), and `Dynamic Movement`.
//!
//! Transcribed from `vis_avs` (`r_trans.cpp`, `e_movement.h`, `r_dmove.cpp`; BSD 3-clause; see
//! `NOTICE.md`).

use std::f64::consts::PI;

use crate::audio::AvsAudioFrame;
use crate::blend::{AvsBlend, AvsBlendMode};
use crate::eel::{self, Eel, EelCode, EelScope, EelVar};
use crate::frame::AvsFrame;
use crate::reader::{BodyReader, CodeSectionReader};
use crate::renderer::{AvsComponentRenderer, AvsRenderState};
use crate::rng::AvsRng;

/// Coordinate system used by `Movement` and `Dynamic Movement` scripts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvsCoordinates {
    /// Polar coordinates `(d, r)` where `d` is isotropic radius and `r` carries AVS's `+pi/2` offset.
    Polar,
    /// Cartesian coordinates `(x, y)` in `[-1.0, 1.0]`.
    Cartesian,
}

/// Output sample coordinate for one vertex of a [`WarpMesh`].
#[derive(Debug, Clone, Copy, Default)]
pub struct WarpVertex {
    /// Horizontal source coordinate in `[-1.0, 1.0]`.
    pub x: f64,
    /// Vertical source coordinate in `[-1.0, 1.0]`.
    pub y: f64,
}

impl WarpVertex {
    /// Converts AVS polar coordinates `(d, r)` into Cartesian `(x, y)` on `self`.
    #[inline]
    pub fn set_polar(&mut self, d: f64, r: f64, width: f64, height: f64) {
        let diag = (width * width + height * height).sqrt();
        let angle = r - PI * 0.5;
        let radius = d * diag;
        self.x = if width > 0.0 {
            angle.cos() * radius / width
        } else {
            0.0
        };
        self.y = if height > 0.0 {
            angle.sin() * radius / height
        } else {
            0.0
        };
    }
}

/// Coarse `(columns + 1) x (rows + 1)` warp mesh that bilinearly interpolates source sample
/// coordinates across each grid cell and samples pixels (nearest or bilinear).
pub struct WarpMesh {
    columns: usize,
    rows: usize,
    sample_x: Vec<f64>,
    sample_y: Vec<f64>,
    wrap: bool,
}

impl WarpMesh {
    /// Allocates a mesh with `columns` by `rows` cells.
    pub fn new(columns: usize, rows: usize) -> Self {
        let cols = columns.max(1);
        let rws = rows.max(1);
        let count = (cols + 1) * (rws + 1);
        Self {
            columns: cols,
            rows: rws,
            sample_x: vec![0.0; count],
            sample_y: vec![0.0; count],
            wrap: false,
        }
    }

    /// Evaluates every grid vertex via `eval(x, y, d, r, &mut out)` for a `width x height` frame.
    pub fn evaluate<F>(&mut self, width: usize, height: usize, wrap: bool, mut eval: F)
    where
        F: FnMut(f64, f64, f64, f64, &mut WarpVertex),
    {
        self.wrap = wrap;
        let wf = width as f64;
        let hf = height as f64;
        let diag = (wf * wf + hf * hf).sqrt();
        let inv_diag = if diag > 0.0 { 1.0 / diag } else { 0.0 };
        let stride = self.columns + 1;

        for row in 0..=self.rows {
            let py = 2.0 * (row as f64) / (self.rows as f64) - 1.0;
            let sy = py * hf;
            for col in 0..=self.columns {
                let px = 2.0 * (col as f64) / (self.columns as f64) - 1.0;
                let sx = px * wf;
                let pd = (sx * sx + sy * sy).sqrt() * inv_diag;
                let pr = sy.atan2(sx) + PI * 0.5;
                let mut out = WarpVertex { x: px, y: py };
                eval(px, py, pd, pr, &mut out);
                let u = f64::midpoint(out.x, 1.0) * (wf - 1.0);
                let v = f64::midpoint(out.y, 1.0) * (hf - 1.0);
                let idx = row * stride + col;
                self.sample_x[idx] = if u.is_finite() { u } else { 0.0 };
                self.sample_y[idx] = if v.is_finite() { v } else { 0.0 };
            }
        }
    }

    /// Resamples `source` into `dest` using the current vertex grid.
    pub fn sample(&self, source: &AvsFrame, dest: &mut AvsFrame, blend: bool, bilinear: bool) {
        const FIXED_ONE: f64 = 65_536.0;

        let w = dest.width();
        let h = dest.height();
        let wi = w as i32;
        let hi = h as i32;
        let stride = self.columns + 1;
        let wrap = self.wrap;

        for row in 0..self.rows {
            let y0 = row * h / self.rows;
            let y1 = (row + 1) * h / self.rows;
            if y1 <= y0 {
                continue;
            }
            let dy_inv = 1.0 / ((y1 - y0) as f64);
            let top_row = row * stride;
            let bot_row = (row + 1) * stride;

            for col in 0..self.columns {
                let x0 = col * w / self.columns;
                let x1 = (col + 1) * w / self.columns;
                if x1 <= x0 {
                    continue;
                }
                let dx_inv = 1.0 / ((x1 - x0) as f64);

                let tl_x = self.sample_x[top_row + col];
                let tr_x = self.sample_x[top_row + col + 1];
                let bl_x = self.sample_x[bot_row + col];
                let br_x = self.sample_x[bot_row + col + 1];

                let tl_y = self.sample_y[top_row + col];
                let tr_y = self.sample_y[top_row + col + 1];
                let bl_y = self.sample_y[bot_row + col];
                let br_y = self.sample_y[bot_row + col + 1];

                for y in y0..y1 {
                    let ty = ((y - y0) as f64) * dy_inv;
                    let left_x = tl_x + (bl_x - tl_x) * ty;
                    let right_x = tr_x + (br_x - tr_x) * ty;
                    let left_y = tl_y + (bl_y - tl_y) * ty;
                    let right_y = tr_y + (br_y - tr_y) * ty;

                    let step_x = (right_x - left_x) * dx_inv;
                    let step_y = (right_y - left_y) * dx_inv;
                    let mut ux = left_x;
                    let mut vy = left_y;
                    let dest_row = y * w;

                    for x in x0..x1 {
                        let pixel = if bilinear {
                            let x16 = (ux * FIXED_ONE) as i32;
                            let y16 = (vy * FIXED_ONE) as i32;
                            source.sample_bilinear_fixed(x16, y16, wrap)
                        } else {
                            let sx = if wrap {
                                (ux as i32).rem_euclid(wi) as usize
                            } else {
                                (ux as i32).clamp(0, wi - 1) as usize
                            };
                            let sy = if wrap {
                                (vy as i32).rem_euclid(hi) as usize
                            } else {
                                (vy as i32).clamp(0, hi - 1) as usize
                            };
                            source.pixels()[sy * w + sx]
                        };
                        dest.pixels_mut()[dest_row + x] = if blend {
                            AvsBlend::pixel(
                                AvsBlendMode::FiftyFifty,
                                pixel,
                                source.pixels()[dest_row + x],
                                255,
                            )
                        } else {
                            pixel
                        };
                        ux += step_x;
                        vy += step_y;
                    }
                }
            }
        }
    }
}

/// Non-scripted pixel-table effect kind for `Movement`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovementTableKind {
    /// Each pixel is read from itself or one of its eight neighbors.
    SlightFuzzify,
    /// One pixel in four (`x & 2 == 0 && y & 2 == 0`) reads from 7/8 of the way from center.
    BlockyPartialOut,
}

impl MovementTableKind {
    /// Builds the per-pixel source index table for a `width x height` frame.
    pub(crate) fn build(self, width: usize, height: usize, rng: &mut AvsRng) -> Vec<usize> {
        let len = width * height;
        match self {
            Self::SlightFuzzify => {
                let last = (len.saturating_sub(1)) as i32;
                let wi = width as i32;
                (0..len)
                    .map(|at| {
                        let dx = rng.next_i32(3) - 1;
                        let dy = rng.next_i32(3) - 1;
                        (at as i32 + dx + dy * wi).clamp(0, last) as usize
                    })
                    .collect()
            }
            Self::BlockyPartialOut => {
                let half_w = width / 2;
                let half_h = height / 2;
                (0..len)
                    .map(|at| {
                        let x = at % width;
                        let y = at / width;
                        if (x & 2) != 0 || (y & 2) != 0 {
                            at
                        } else {
                            let fx = ((x & !1) as i32 - half_w as i32) * 7 / 8 + half_w as i32;
                            let fy = ((y & !1) as i32 - half_h as i32) * 7 / 8 + half_h as i32;
                            let cx = fx.clamp(0, width as i32 - 1) as usize;
                            let cy = fy.clamp(0, height as i32 - 1) as usize;
                            cy * width + cx
                        }
                    })
                    .collect()
            }
        }
    }
}

/// One of `Movement`'s built-in or custom effects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovementEffect {
    /// Human-readable effect name.
    pub name: String,
    /// ns-eel warp script (empty for `None` and table effects).
    pub code: String,
    /// Coordinate convention for `code`.
    pub coordinates: AvsCoordinates,
    /// Optional pixel-table effect instead of a script.
    pub table: Option<MovementTableKind>,
}

/// Registry of AVS's 24 built-in `Movement` effects (`0..=23`), transcribed from `vis_avs`
/// `e_movement.h`.
pub struct MovementEffects;

impl MovementEffects {
    /// Effect ID written when a preset carries its own custom script.
    pub const CUSTOM: i32 = 0x7FFF;
    /// Default effect ID (`Slight Fuzzify`).
    pub const DEFAULT: i32 = 1;

    /// Returns the built-in effect for `id`, or `None` if outside `0..=23`.
    pub fn get(id: i32) -> Option<MovementEffect> {
        const TABLE: &[(&str, &str, AvsCoordinates, Option<MovementTableKind>)] = &[
            ("None", "", AvsCoordinates::Polar, None),
            (
                "Slight Fuzzify",
                "",
                AvsCoordinates::Polar,
                Some(MovementTableKind::SlightFuzzify),
            ),
            ("Shift Rotate Left", "x=x+(1/32)-(1/sw),", AvsCoordinates::Cartesian, None),
            ("Big Swirl Out", "r = r + (0.1 - (0.2 * d)), d = d * 0.96,", AvsCoordinates::Polar, None),
            (
                "Medium Swirl",
                "d = d * (0.99 * (1.0 - sin(r-3.141592653589793*0.5) / 32.0)), r = r + (0.03 * sin(d * 3.141592653589793 * 4)),",
                AvsCoordinates::Polar,
                None,
            ),
            (
                "Sunburster",
                "d = d * (0.94 + (cos((r-3.141592653589793*0.5) * 32.0) * 0.06)),",
                AvsCoordinates::Polar,
                None,
            ),
            (
                "Swirl To Center",
                "d = d * (1.01 + (cos((r-3.141592653589793*0.5) * 4) * 0.04)), r = r + (0.03 * sin(d * 3.141592653589793 * 4)),",
                AvsCoordinates::Polar,
                None,
            ),
            (
                "Blocky Partial Out",
                "",
                AvsCoordinates::Polar,
                Some(MovementTableKind::BlockyPartialOut),
            ),
            (
                "Swirling Around Both Ways At Once",
                "r = r + (0.1 * sin(d * 3.141592653589793 * 5)),",
                AvsCoordinates::Polar,
                None,
            ),
            (
                "Bubbling Outward",
                "t = sin(d * 3.141592653589793), d = d - (8*t*t*t*t*t)/sqrt((sw*sw+sh*sh)/4),",
                AvsCoordinates::Polar,
                None,
            ),
            (
                "Bubbling Outward With Swirl",
                "t = sin(d * 3.141592653589793), d = d - (8*t*t*t*t*t)/sqrt((sw*sw+sh*sh)/4), t=cos(d*3.141592653589793/2.0), r= r + 0.1*t*t*t,",
                AvsCoordinates::Polar,
                None,
            ),
            (
                "5 Pointed Distro",
                "d = d * (0.95 + (cos(((r-3.141592653589793*0.5) * 5.0) - (3.141592653589793 / 2.50)) * 0.03)),",
                AvsCoordinates::Polar,
                None,
            ),
            (
                "Tunneling",
                "r = r + 0.04, d = d * (0.96 + cos(d * 3.141592653589793) * 0.05),",
                AvsCoordinates::Polar,
                None,
            ),
            (
                "Bleedin'",
                "t = cos(d * 3.141592653589793), r = r + (0.07 * t), d = d * (0.98 + t * 0.10),",
                AvsCoordinates::Polar,
                None,
            ),
            (
                "Shifted Big Swirl Out",
                "r=r+0.1-0.2*d, d=d*0.96, x=cos(r-3.141592653589793/2)*d*sqrt(sw*sw+sh*sh)/sw + 8/128, y=sin(r-3.141592653589793/2)*d*sqrt(sw*sw+sh*sh)/sh,",
                AvsCoordinates::Cartesian,
                None,
            ),
            ("Psychotic Beaming Outward", "d = 0.15", AvsCoordinates::Polar, None),
            (
                "Cosine Radial 3-way",
                "r = cos((r - 3.141592653589793/2) * 3) + 3.141592653589793/2",
                AvsCoordinates::Polar,
                None,
            ),
            ("Spinny Tube", "d = d * (1 - ((d - .35) * .5)), r = r + .1,", AvsCoordinates::Polar, None),
            (
                "Radial Swirlies",
                "d = d * (1 - (sin((r-3.141592653589793*0.5) * 7) * .03)), r = r + (cos(d * 12) * .03),",
                AvsCoordinates::Polar,
                None,
            ),
            (
                "Swill",
                "d = d * (1 - (sin((r - 3.141592653589793*0.5) * 12) * .05)), r = r + (cos(d * 18) * .05), d = d * (1-((d - .4) * .03)), r = r + ((d - .4) * .13)",
                AvsCoordinates::Polar,
                None,
            ),
            ("Gridley", "x = x + (cos(y * 18) * .02), y = y + (sin(x * 14) * .03),", AvsCoordinates::Cartesian, None),
            (
                "Grapevine",
                "x = x + (cos(abs(y-.5) * 8) * .02), y = y + (sin(abs(x-.5) * 8) * .05), x = x * .95, y = y * .95,",
                AvsCoordinates::Cartesian,
                None,
            ),
            (
                "Quadrant",
                "y = y * ( 1 + (sin(r + 3.141592653589793/2) * .3) ), x = x * ( 1 + (cos(r + 3.141592653589793/2) * .3) ), x = x * .995, y = y * .995,",
                AvsCoordinates::Cartesian,
                None,
            ),
            ("6-way Kaleida (use Wrap!)", "y = (r*6)/(3.141592653589793), x = d,", AvsCoordinates::Cartesian, None),
        ];
        let idx = usize::try_from(id).ok()?;
        let &(name, code, coordinates, table) = TABLE.get(idx)?;
        Some(MovementEffect {
            name: name.to_string(),
            code: code.to_string(),
            coordinates,
            table,
        })
    }
}

/// Renderer for pixel-table `Movement` effects (`Slight Fuzzify` and `Blocky Partial Out`).
pub struct MovementTableRenderer {
    table: MovementTableKind,
    blend: AvsBlendMode,
    indices: Vec<usize>,
    source: Option<AvsFrame>,
    rng: AvsRng,
}

impl MovementTableRenderer {
    /// Creates a table-based movement renderer.
    pub fn new(table: MovementTableKind, blend: AvsBlendMode) -> Self {
        Self {
            table,
            blend,
            indices: Vec::new(),
            source: None,
            rng: AvsRng::new(0x5EED_F022),
        }
    }
}

impl AvsComponentRenderer for MovementTableRenderer {
    fn render(
        &mut self,
        frame: &mut AvsFrame,
        _audio: &AvsAudioFrame,
        _state: &mut AvsRenderState,
    ) {
        let needs_rebuild = self
            .source
            .as_ref()
            .is_none_or(|buf| !buf.same_size_as(frame));
        if needs_rebuild {
            self.source = Some(AvsFrame::new(frame.width(), frame.height()));
            self.indices = self
                .table
                .build(frame.width(), frame.height(), &mut self.rng);
        }
        let scratch = self.source.as_mut().expect("source initialized");
        scratch.copy_from(frame);
        let from = scratch.pixels();
        let to = frame.pixels_mut();
        for (dst, &src_idx) in to.iter_mut().zip(self.indices.iter()) {
            *dst = from[src_idx];
        }
        if self.blend != AvsBlendMode::Replace {
            AvsBlend::blend(self.blend, scratch, frame, 255);
        }
    }
}

/// Decoded `Movement` component body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedMovement {
    /// Selected built-in or custom effect.
    pub effect: MovementEffect,
    /// Whether to blend 50/50 with the incoming frame.
    pub fifty_fifty: bool,
    /// Whether to wrap out-of-bounds coordinates.
    pub wrap: bool,
    /// Whether to use bilinear pixel sampling.
    pub bilinear: bool,
}

/// `Trans / Movement` component renderer.
pub struct MovementRenderer {
    coordinates: AvsCoordinates,
    blend: AvsBlendMode,
    wrap: bool,
    bilinear: bool,
    eel: Eel,
    v_x: EelVar,
    v_y: EelVar,
    v_d: EelVar,
    v_r: EelVar,
    v_sw: EelVar,
    v_sh: EelVar,
    compiled: Option<EelCode>,
    errors: Vec<String>,
    mesh: Option<WarpMesh>,
    mesh_w: usize,
    mesh_h: usize,
    source: Option<AvsFrame>,
    built: bool,
}

impl MovementRenderer {
    const GRID_STEP: usize = 8;
    const MIN_GRID: usize = 8;
    const CUSTOM_NEW_VERSION: u8 = 1;
    const RECT_PREFIX: &'static str = "!rect ";
    const LEGACY_CODE: usize = 256;

    /// Parses a `Movement` body, returning `None` only on malformed custom script lengths.
    pub fn parse(body: &[u8]) -> Option<ParsedMovement> {
        let mut cursor = MovementCursor::new(body);
        let mut id = if cursor.has(4) {
            cursor.int32()
        } else {
            MovementEffects::DEFAULT
        };
        let mut cartesian = false;
        let mut code = String::new();
        if id == MovementEffects::CUSTOM {
            cartesian = cursor.starts_with(Self::RECT_PREFIX);
            if cartesian {
                cursor.skip(Self::RECT_PREFIX.len());
            }
            code = Self::custom_code(&mut cursor, cartesian)?;
        }
        let fifty_fifty = cursor.has(4) && cursor.int32() != 0;
        if cursor.has(4) {
            let _source_mapped = cursor.int32();
        }
        if cursor.has(4) {
            cartesian = cursor.int32() != 0;
        }
        let bilinear = if cursor.has(4) {
            cursor.int32() != 0
        } else {
            true
        };
        let wrap = cursor.has(4) && cursor.int32() != 0;
        if id == 0 && cursor.has(4) {
            id = cursor.int32();
        }
        let effect = if id == MovementEffects::CUSTOM {
            MovementEffect {
                name: "Custom".to_string(),
                code,
                coordinates: if cartesian {
                    AvsCoordinates::Cartesian
                } else {
                    AvsCoordinates::Polar
                },
                table: None,
            }
        } else {
            MovementEffects::get(id).or_else(|| MovementEffects::get(0))?
        };
        Some(ParsedMovement {
            effect,
            fifty_fifty,
            wrap,
            bilinear,
        })
    }

    /// Reads a `Movement` body into either a [`MovementTableRenderer`] or [`MovementRenderer`].
    pub fn read_boxed(body: &[u8], scope: &EelScope) -> Option<Box<dyn AvsComponentRenderer>> {
        let parsed = Self::parse(body)?;
        let blend = if parsed.fifty_fifty {
            AvsBlendMode::FiftyFifty
        } else {
            AvsBlendMode::Replace
        };
        if let Some(table) = parsed.effect.table {
            Some(Box::new(MovementTableRenderer::new(table, blend)))
        } else {
            Some(Box::new(Self::from_parsed(&parsed, scope)))
        }
    }

    /// Builds a scripted `MovementRenderer` from [`ParsedMovement`].
    pub fn from_parsed(parsed: &ParsedMovement, scope: &EelScope) -> Self {
        let blend = if parsed.fifty_fifty {
            AvsBlendMode::FiftyFifty
        } else {
            AvsBlendMode::Replace
        };
        Self::new(
            &parsed.effect.code,
            parsed.effect.coordinates,
            blend,
            parsed.wrap,
            parsed.bilinear,
            Eel::in_scope(scope),
        )
    }

    /// Creates a scripted `MovementRenderer` directly.
    pub fn new(
        code: &str,
        coordinates: AvsCoordinates,
        blend: AvsBlendMode,
        wrap: bool,
        bilinear: bool,
        mut eel: Eel,
    ) -> Self {
        let v_x = eel.variable("x");
        let v_y = eel.variable("y");
        let v_d = eel.variable("d");
        let v_r = eel.variable("r");
        let v_sw = eel.variable("sw");
        let v_sh = eel.variable("sh");
        let normalized = eel::as_eel(code);
        let compiled = if normalized.is_empty() {
            None
        } else {
            eel.compile(&normalized)
        };
        let mut errors = Vec::new();
        if eel::has_code(code) && compiled.is_none() {
            errors.push("script".to_string());
        }
        Self {
            coordinates,
            blend,
            wrap,
            bilinear,
            eel,
            v_x,
            v_y,
            v_d,
            v_r,
            v_sw,
            v_sh,
            compiled,
            errors,
            mesh: None,
            mesh_w: 0,
            mesh_h: 0,
            source: None,
            built: false,
        }
    }

    fn custom_code(cursor: &mut MovementCursor<'_>, prefixed: bool) -> Option<String> {
        if cursor.peek() == Some(Self::CUSTOM_NEW_VERSION) {
            cursor.skip(1);
            cursor.sized()
        } else if cursor.has(Self::LEGACY_CODE) {
            let len = Self::LEGACY_CODE - if prefixed { Self::RECT_PREFIX.len() } else { 0 };
            Some(cursor.fixed(len))
        } else {
            Some(String::new())
        }
    }
}

impl AvsComponentRenderer for MovementRenderer {
    fn render(
        &mut self,
        frame: &mut AvsFrame,
        _audio: &AvsAudioFrame,
        _state: &mut AvsRenderState,
    ) {
        let Some(code) = self.compiled else {
            return;
        };
        let w = frame.width();
        let h = frame.height();
        if self.mesh.is_none() || self.mesh_w != w || self.mesh_h != h {
            self.mesh_w = w;
            self.mesh_h = h;
            self.built = false;
            let cols = (w / Self::GRID_STEP).max(Self::MIN_GRID);
            let rows = (h / Self::GRID_STEP).max(Self::MIN_GRID);
            self.mesh = Some(WarpMesh::new(cols, rows));
        }
        if self
            .source
            .as_ref()
            .is_none_or(|buf| !buf.same_size_as(frame))
        {
            self.source = Some(AvsFrame::new(w, h));
        }
        let mesh = self.mesh.as_mut().expect("mesh initialized");
        if !self.built {
            self.built = true;
            self.eel.set(self.v_sw, w as f64);
            self.eel.set(self.v_sh, h as f64);
            let wf = w as f64;
            let hf = h as f64;
            let coords = self.coordinates;
            let (vx, vy, vd, vr) = (self.v_x, self.v_y, self.v_d, self.v_r);
            let eel = &mut self.eel;
            mesh.evaluate(w, h, self.wrap, |px, py, pd, pr, out| {
                eel.set(vx, px);
                eel.set(vy, py);
                eel.set(vd, pd);
                eel.set(vr, pr);
                eel.run(code);
                if coords == AvsCoordinates::Polar {
                    out.set_polar(eel.get(vd), eel.get(vr), wf, hf);
                } else {
                    out.x = eel.get(vx);
                    out.y = eel.get(vy);
                }
            });
        }
        let scratch = self.source.as_mut().expect("source initialized");
        scratch.copy_from(frame);
        mesh.sample(scratch, frame, false, self.bilinear);
        if self.blend != AvsBlendMode::Replace {
            AvsBlend::blend(self.blend, scratch, frame, 255);
        }
    }

    fn errors(&self) -> &[String] {
        &self.errors
    }
}

struct MovementCursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> MovementCursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    fn has(&self, count: usize) -> bool {
        self.bytes.len().saturating_sub(self.at) >= count
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn skip(&mut self, count: usize) {
        self.at = (self.at + count).min(self.bytes.len());
    }

    fn int32(&mut self) -> i32 {
        let b = &self.bytes[self.at..self.at + 4];
        self.at += 4;
        i32::from_le_bytes([b[0], b[1], b[2], b[3]])
    }

    fn starts_with(&self, prefix: &str) -> bool {
        self.bytes[self.at..].starts_with(prefix.as_bytes())
    }

    fn sized(&mut self) -> Option<String> {
        if !self.has(4) {
            return None;
        }
        let len = self.int32();
        if len < 0 || (len as usize) > self.bytes.len() - self.at {
            return None;
        }
        let slice = &self.bytes[self.at..self.at + len as usize];
        self.at += len as usize;
        Some(latin1_nul(slice))
    }

    fn fixed(&mut self, len: usize) -> String {
        let take = len.min(self.bytes.len() - self.at);
        let slice = &self.bytes[self.at..self.at + take];
        self.at += take;
        latin1_nul(slice)
    }
}

fn latin1_nul(slice: &[u8]) -> String {
    let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    slice[..end].iter().map(|&b| char::from(b)).collect()
}

/// Decoded `Trans / Dynamic Movement` configuration.
#[derive(Debug, Clone)]
pub struct DynamicMovementConfig {
    /// Init ns-eel section.
    pub init: String,
    /// Per-frame ns-eel section.
    pub per_frame: String,
    /// On-beat ns-eel section.
    pub on_beat: String,
    /// Per-vertex ns-eel section.
    pub per_point: String,
    /// Coordinate convention.
    pub coordinates: AvsCoordinates,
    /// Grid column count (`1..=512`).
    pub grid_width: usize,
    /// Grid row count (`1..=512`).
    pub grid_height: usize,
    /// Whether to 50/50 blend with the incoming frame.
    pub blend: bool,
    /// Whether to wrap out-of-bounds sample coordinates.
    pub wrap: bool,
    /// Whether to use bilinear pixel sampling.
    pub bilinear: bool,
}

/// `Trans / Dynamic Movement` component renderer.
pub struct DynamicMovementRenderer {
    config: DynamicMovementConfig,
    eel: Eel,
    v_x: EelVar,
    v_y: EelVar,
    v_d: EelVar,
    v_r: EelVar,
    v_b: EelVar,
    v_alpha: EelVar,
    init_code: Option<EelCode>,
    per_frame_code: Option<EelCode>,
    on_beat_code: Option<EelCode>,
    per_point_code: Option<EelCode>,
    errors: Vec<String>,
    mesh: WarpMesh,
    source: Option<AvsFrame>,
    initialized: bool,
}

impl DynamicMovementRenderer {
    const MIN_GRID: i32 = 1;
    const MAX_GRID: i32 = 512;
    const DEFAULT_GRID: i32 = 16;

    /// Parses a `Dynamic Movement` body.
    pub fn read_config(body: &[u8]) -> Option<DynamicMovementConfig> {
        if body.is_empty() {
            return None;
        }
        let current = body[0] == 1;
        let mut reader = CodeSectionReader::new(body, usize::from(current), current);
        let per_point = reader.next_section();
        let per_frame = reader.next_section();
        let on_beat = reader.next_section();
        let init = reader.next_section();
        if !reader.ok() {
            return None;
        }
        let mut rest: BodyReader<'_> = reader.rest();
        let bilinear = rest.int32_or(1) != 0;
        let coordinates = if rest.int32_or(0) != 0 {
            AvsCoordinates::Cartesian
        } else {
            AvsCoordinates::Polar
        };
        let grid_width = rest
            .int32_or(Self::DEFAULT_GRID)
            .clamp(Self::MIN_GRID, Self::MAX_GRID) as usize;
        let grid_height = rest
            .int32_or(Self::DEFAULT_GRID)
            .clamp(Self::MIN_GRID, Self::MAX_GRID) as usize;
        let blend = rest.int32_or(0) != 0;
        let wrap = rest.int32_or(0) != 0;
        Some(DynamicMovementConfig {
            init,
            per_frame,
            on_beat,
            per_point,
            coordinates,
            grid_width,
            grid_height,
            blend,
            wrap,
            bilinear,
        })
    }

    /// Reads and constructs a `DynamicMovementRenderer` from a binary component body.
    pub fn read(body: &[u8], scope: &EelScope) -> Option<Self> {
        Self::read_config(body).map(|cfg| Self::new(cfg, Eel::in_scope(scope)))
    }

    /// Creates a `DynamicMovementRenderer` from `config` and `eel`.
    pub fn new(config: DynamicMovementConfig, mut eel: Eel) -> Self {
        let v_x = eel.variable("x");
        let v_y = eel.variable("y");
        let v_d = eel.variable("d");
        let v_r = eel.variable("r");
        let v_b = eel.variable("b");
        let v_alpha = eel.variable("alpha");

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
        let init_code = compile("init", &config.init);
        let per_frame_code = compile("per frame", &config.per_frame);
        let on_beat_code = compile("on beat", &config.on_beat);
        let per_point_code = compile("per point", &config.per_point);
        let mesh = WarpMesh::new(config.grid_width, config.grid_height);
        Self {
            config,
            eel,
            v_x,
            v_y,
            v_d,
            v_r,
            v_b,
            v_alpha,
            init_code,
            per_frame_code,
            on_beat_code,
            per_point_code,
            errors,
            mesh,
            source: None,
            initialized: false,
        }
    }

    /// Reads a named EEL variable for testing.
    pub fn debug_variable(&mut self, name: &str) -> f64 {
        let var = self.eel.variable(name);
        self.eel.get(var)
    }
}

impl AvsComponentRenderer for DynamicMovementRenderer {
    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        if !self.initialized {
            self.initialized = true;
            if let Some(code) = self.init_code {
                self.eel.run(code);
            }
        }
        self.eel.set(self.v_b, if state.beat { 1.0 } else { 0.0 });
        if let Some(code) = self.per_frame_code {
            self.eel.run(code);
        }
        if state.beat {
            if let Some(code) = self.on_beat_code {
                self.eel.run(code);
            }
        }

        let w = frame.width();
        let h = frame.height();
        let wf = w as f64;
        let hf = h as f64;
        let coords = self.config.coordinates;
        let (vx, vy, vd, vr, valpha) = (self.v_x, self.v_y, self.v_d, self.v_r, self.v_alpha);
        let per_point = self.per_point_code;
        let eel = &mut self.eel;

        self.mesh
            .evaluate(w, h, self.config.wrap, |px, py, pd, pr, out| {
                eel.set(vx, px);
                eel.set(vy, py);
                eel.set(vd, pd);
                eel.set(vr, pr);
                eel.set(valpha, 0.5);
                if let Some(code) = per_point {
                    eel.run(code);
                }
                if coords == AvsCoordinates::Polar {
                    out.set_polar(eel.get(vd), eel.get(vr), wf, hf);
                } else {
                    out.x = eel.get(vx);
                    out.y = eel.get(vy);
                }
            });

        if self
            .source
            .as_ref()
            .is_none_or(|buf| !buf.same_size_as(frame))
        {
            self.source = Some(AvsFrame::new(w, h));
        }
        let scratch = self.source.as_mut().expect("source initialized");
        scratch.copy_from(frame);
        self.mesh
            .sample(scratch, frame, self.config.blend, self.config.bilinear);
    }

    fn errors(&self) -> &[String] {
        &self.errors
    }
}
