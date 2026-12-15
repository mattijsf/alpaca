// SPDX-License-Identifier: GPL-3.0-or-later

//! Clipped dot and thick-line drawing on an [`AvsFrame`], transcribed from `vis_avs`
//! `linedraw.cpp` (BSD 3-clause; see `NOTICE.md`).
//!
//! Preserves AVS's exact geometry quirks: thick lines are centered by `width / 2` and drawn as
//! one perpendicular run per major-axis step so no pixel is blended twice, the far endpoint
//! column/row is left undrawn, and zero-length lines draw nothing.

use crate::blend::{AvsBlend, AvsBlendMode};
use crate::frame::AvsFrame;

const MAX_LINE_WIDTH: i32 = 255;

/// Style parameters for [`AvsDraw::line`].
#[derive(Debug, Clone, Copy)]
pub struct LineStyle {
    /// Pixel color (`0xFFRRGGBB`).
    pub colour: u32,
    /// Stroke thickness in pixels (clamped to `1..=255`).
    pub thickness: i32,
    /// Blend mode applied at each plotted pixel.
    pub mode: AvsBlendMode,
    /// Adjustable blend weight (`0..=255`).
    pub adjust: i32,
}

/// Clipped point and line rasterizer matching `vis_avs` `linedraw.cpp`.
pub struct AvsDraw;

impl AvsDraw {
    /// Plots a single pixel at `(x, y)` when inside `frame`'s bounds.
    #[inline]
    pub fn dot(frame: &mut AvsFrame, x: i32, y: i32, colour: u32, mode: AvsBlendMode, adjust: i32) {
        let (w, h) = (frame.width() as i32, frame.height() as i32);
        if x < 0 || x >= w || y < 0 || y >= h {
            return;
        }
        plot(frame, x as usize, y as usize, colour, mode, adjust);
    }

    /// Draws a clipped segment from `from` to `to` using `style`.
    pub fn line(frame: &mut AvsFrame, from: (i32, i32), to: (i32, i32), style: LineStyle) {
        let lw = style.thickness.clamp(1, MAX_LINE_WIDTH);
        let Some([x1, y1, x2, y2]) = clip(
            f64::from(from.0),
            f64::from(from.1),
            f64::from(to.0),
            f64::from(to.1),
            frame.width() as i32,
            frame.height() as i32,
            lw,
        ) else {
            return;
        };
        let styled = LineStyle {
            thickness: lw,
            ..style
        };
        let dx = (x2 - x1).abs();
        let dy = (y2 - y1).abs();
        if dx == 0 {
            vertical_line(frame, x1, y1, y2, styled);
        } else if dy == 0 {
            horizontal_line(frame, y1, x1, x2, styled);
        } else if dy <= dx {
            x_major_line(frame, (x1, y1), (x2, y2), styled);
        } else {
            y_major_line(frame, (x1, y1), (x2, y2), styled);
        }
    }
}

#[inline]
fn plot(frame: &mut AvsFrame, x: usize, y: usize, colour: u32, mode: AvsBlendMode, adjust: i32) {
    let out = if mode == AvsBlendMode::Replace {
        colour
    } else {
        AvsBlend::pixel(mode, colour, frame.get(x, y), adjust)
    };
    frame.set(x, y, out);
}

fn vertical_line(frame: &mut AvsFrame, x: i32, y_a: i32, y_b: i32, style: LineStyle) {
    let (fw, fh) = (frame.width() as i32, frame.height() as i32);
    let mut x1 = x - style.thickness / 2;
    let mut lw = style.thickness;
    if x1 + lw < 0 || x1 >= fw {
        return;
    }
    let mut d = y_a.min(y_b).max(0);
    let ye = y_a.max(y_b).min(fh - 1);
    if x1 < 0 {
        lw += x1;
        x1 = 0;
    }
    if x1 + lw >= fw {
        lw = fw - x1;
    }
    if lw <= 0 {
        return;
    }
    while d < ye {
        for i in 0..lw {
            plot(
                frame,
                (x1 + i) as usize,
                d as usize,
                style.colour,
                style.mode,
                style.adjust,
            );
        }
        d += 1;
    }
}

fn horizontal_line(frame: &mut AvsFrame, y: i32, x_a: i32, x_b: i32, style: LineStyle) {
    let (fw, fh) = (frame.width() as i32, frame.height() as i32);
    let mut y1 = y - style.thickness / 2;
    let mut lw = style.thickness;
    if y1 + lw < 0 || y1 >= fh {
        return;
    }
    let d = x_a.min(x_b).max(0);
    let xe = x_a.max(x_b).min(fw - 1);
    if y1 < 0 {
        lw += y1;
        y1 = 0;
    }
    if y1 + lw >= fh {
        lw = fh - y1;
    }
    for row in 0..lw {
        let mut lt = d;
        while lt < xe {
            plot(
                frame,
                lt as usize,
                (y1 + row) as usize,
                style.colour,
                style.mode,
                style.adjust,
            );
            lt += 1;
        }
    }
}

fn x_major_line(frame: &mut AvsFrame, from: (i32, i32), to: (i32, i32), style: LineStyle) {
    let (fw, fh) = (frame.width() as i32, frame.height() as i32);
    let (mut x1, mut y1, mut x2, y2) = if to.0 < from.0 {
        (to.0, to.1, from.0, from.1)
    } else {
        (from.0, from.1, to.0, to.1)
    };
    let dx = x2 - x1;
    let dy = (y2 - y1).abs();
    let y_incr = if y2 > y1 { 1 } else { -1 };
    y1 -= style.thickness / 2;
    let mut d = dy + dy - dx;
    let e_incr = dy + dy;
    let ne_incr = d - dx;
    if x2 < 0 || x1 >= fw {
        return;
    }
    if x1 < 0 {
        y1 += ((i64::from(y_incr) * i64::from(-x1) * i64::from(dy)) / i64::from(dx)) as i32;
        x1 = 0;
    }
    if x2 > fw {
        x2 = fw;
    }
    while x1 < x2 {
        let mut yp = y1.max(0);
        let yp_end = (y1 + style.thickness).min(fh);
        while yp < yp_end {
            plot(
                frame,
                x1 as usize,
                yp as usize,
                style.colour,
                style.mode,
                style.adjust,
            );
            yp += 1;
        }
        if d < 0 {
            d += e_incr;
        } else {
            d += ne_incr;
            y1 += y_incr;
        }
        x1 += 1;
    }
}

fn y_major_line(frame: &mut AvsFrame, from: (i32, i32), to: (i32, i32), style: LineStyle) {
    let (fw, fh) = (frame.width() as i32, frame.height() as i32);
    let (mut x1, mut y1, x2, mut y2) = if to.1 < from.1 {
        (to.0, to.1, from.0, from.1)
    } else {
        (from.0, from.1, to.0, to.1)
    };
    let dx = (x2 - x1).abs();
    let dy = y2 - y1;
    let x_incr = if x2 > x1 { 1 } else { -1 };
    let mut d = dx + dx - dy;
    let e_incr = dx + dx;
    let ne_incr = d - dy;
    x1 -= style.thickness / 2;
    if y2 < 0 || y1 >= fh {
        return;
    }
    if y1 < 0 {
        x1 += ((i64::from(x_incr) * i64::from(-y1) * i64::from(dx)) / i64::from(dy)) as i32;
        y1 = 0;
    }
    if y2 > fh {
        y2 = fh;
    }
    while y1 < y2 {
        let mut xp = x1.max(0);
        let xp_end = (x1 + style.thickness).min(fw);
        while xp < xp_end {
            plot(
                frame,
                xp as usize,
                y1 as usize,
                style.colour,
                style.mode,
                style.adjust,
            );
            xp += 1;
        }
        if d < 0 {
            d += e_incr;
        } else {
            d += ne_incr;
            x1 += x_incr;
        }
        y1 += 1;
    }
}

fn clip(
    from_x: f64,
    from_y: f64,
    to_x: f64,
    to_y: f64,
    frame_w: i32,
    frame_h: i32,
    line_width: i32,
) -> Option<[i32; 4]> {
    let margin = f64::from(line_width);
    let min_x = -margin;
    let min_y = -margin;
    let max_x = f64::from(frame_w - 1) + margin;
    let max_y = f64::from(frame_h - 1) + margin;
    let dx = to_x - from_x;
    let dy = to_y - from_y;
    let mut t0 = 0.0_f64;
    let mut t1 = 1.0_f64;

    let edges = [
        (-dx, from_x - min_x),
        (dx, max_x - from_x),
        (-dy, from_y - min_y),
        (dy, max_y - from_y),
    ];
    for (p, q) in edges {
        if p == 0.0 && q < 0.0 {
            return None;
        } else if p < 0.0 {
            let t = q / p;
            if t > t1 {
                return None;
            }
            if t > t0 {
                t0 = t;
            }
        } else if p > 0.0 {
            let t = q / p;
            if t < t0 {
                return None;
            }
            if t < t1 {
                t1 = t;
            }
        }
    }
    Some([
        (from_x + t0 * dx) as i32,
        (from_y + t0 * dy) as i32,
        (from_x + t1 * dx) as i32,
        (from_y + t1 * dy) as i32,
    ])
}
