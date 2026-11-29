// SPDX-License-Identifier: GPL-3.0-or-later

//! Smooth shapes and text for the windows the app draws itself ([`crate::panel`]): boxes with
//! round corners, rings, lines, soft shadows and text in the system's font, drawn into a
//! [`Canvas`] at the screen's own pixels. A skin's windows are drawn by [`crate::render`],
//! pixel for pixel as Winamp does; these are not a skin's.
//!
//! Everything here is in device pixels from the canvas's top left corner.

use std::rc::Rc;

use walkit::draw::Rect;
use walkit::truetype::{Font, Style};

use crate::host::Assets;
use crate::render::Canvas;

/// A color with its opacity: `0xAARRGGBB`, the color not multiplied by the alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color(pub u32);

impl Color {
    /// The opaque color `rgb` (`0xRRGGBB`).
    pub const fn rgb(rgb: u32) -> Color {
        Color(0xff00_0000 | rgb)
    }

    /// The same color at `alpha`, 0..255.
    #[must_use]
    pub const fn alpha(self, alpha: u8) -> Color {
        Color((self.0 & 0x00ff_ffff) | ((alpha as u32) << 24))
    }

    fn a(self) -> u32 {
        self.0 >> 24
    }
}

/// A box by its left and top edge, its width and its height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    /// The left edge.
    pub x: f32,
    /// The top edge.
    pub y: f32,
    /// The width.
    pub w: f32,
    /// The height.
    pub h: f32,
}

impl Bounds {
    /// The box at `x`, `y` of `w` by `h`.
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Bounds {
        Bounds { x, y, w, h }
    }

    /// The box `by` smaller on every side.
    #[must_use]
    pub fn inset(self, by: f32) -> Bounds {
        Bounds::new(
            self.x + by,
            self.y + by,
            (self.w - 2.0 * by).max(0.0),
            (self.h - 2.0 * by).max(0.0),
        )
    }

    /// The pixels the box touches, `more` pixels further on every side.
    fn pixels(self, more: f32) -> Rect {
        let left = (self.x - more).floor() as i32;
        let top = (self.y - more).floor() as i32;
        let right = (self.x + self.w + more).ceil() as i32;
        let bottom = (self.y + self.h + more).ceil() as i32;
        Rect::new(left, top, right - left, bottom - top)
    }
}

/// One thing to draw.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    /// A filled box whose corners are round by `radius`; a circle when the radius is half
    /// its size.
    Box {
        /// The box.
        at: Bounds,
        /// How round its corners are.
        radius: f32,
        /// Its color.
        color: Color,
    },
    /// A line of `width` along the inside of such a box's edge.
    Ring {
        /// The box.
        at: Bounds,
        /// How round its corners are.
        radius: f32,
        /// How wide the line is.
        width: f32,
        /// Its color.
        color: Color,
    },
    /// A line of `width` from point to point, round at its ends and corners.
    Line {
        /// The points.
        points: Vec<(f32, f32)>,
        /// How wide the line is.
        width: f32,
        /// Its color.
        color: Color,
    },
    /// The shadow of a box: its color at the box, fading to nothing `blur` away from its edge.
    Shadow {
        /// The box that casts it.
        at: Bounds,
        /// How round its corners are.
        radius: f32,
        /// How far the shadow reaches.
        blur: f32,
        /// Its color where it is darkest.
        color: Color,
    },
    /// A line of text.
    Text {
        /// The text.
        text: String,
        /// Where its first letter starts.
        x: i32,
        /// The line its letters stand on.
        baseline: i32,
        /// The size of the font, in pixels an em.
        px: f32,
        /// Whether it is bold.
        bold: bool,
        /// Its color.
        color: Color,
        /// The box it shows in.
        clip: Rect,
    },
}

impl Shape {
    /// The pixels the shape can touch.
    pub fn bounds(&self) -> Rect {
        match self {
            Shape::Box { at, .. } | Shape::Ring { at, .. } => at.pixels(1.0),
            Shape::Shadow { at, blur, .. } => at.pixels(*blur + 1.0),
            Shape::Line { points, width, .. } => {
                let far = width / 2.0 + 1.0;
                let (mut l, mut t, mut r, mut b) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                for (x, y) in points {
                    l = l.min(*x);
                    t = t.min(*y);
                    r = r.max(*x);
                    b = b.max(*y);
                }
                if points.is_empty() {
                    return Rect::new(0, 0, 0, 0);
                }
                Bounds::new(l, t, r - l, b - t).pixels(far)
            }
            Shape::Text { clip, .. } => *clip,
        }
    }

    /// Whether the shape shows at all.
    fn seen(&self) -> bool {
        let color = match self {
            Shape::Box { color, .. }
            | Shape::Ring { color, .. }
            | Shape::Line { color, .. }
            | Shape::Shadow { color, .. }
            | Shape::Text { color, .. } => color,
        };
        color.a() != 0
    }
}

/// The part of a window that differs between two lists of shapes drawn for it: the box around
/// every shape that changed. `None` when the lists are not of the same length, and the whole
/// window is drawn again.
pub fn damage(old: &[Shape], new: &[Shape]) -> Option<Rect> {
    if old.len() != new.len() {
        return None;
    }
    let mut part: Option<Rect> = None;
    for (a, b) in old.iter().zip(new) {
        if a == b {
            continue;
        }
        for shape in [a, b] {
            // a shape that does not show takes no room
            if !shape.seen() {
                continue;
            }
            let r = shape.bounds();
            part = Some(part.map_or(r, |p| union(p, r)));
        }
    }
    Some(part.unwrap_or(Rect::new(0, 0, 0, 0)))
}

fn union(a: Rect, b: Rect) -> Rect {
    let (left, top) = (a.left.min(b.left), a.top.min(b.top));
    let (right, bottom) = (a.right().max(b.right()), a.bottom().max(b.bottom()));
    Rect::new(left, top, right - left, bottom - top)
}

/// The fonts the app's own windows are written in: the system's font for its windows, or the
/// font the app brings where that one is not found.
pub struct UiFonts {
    assets: Assets,
    /// Whether the files were looked for yet.
    read: bool,
    regular: Option<Rc<Font>>,
    bold: Option<Rc<Font>>,
}

/// The system's font for its windows, the first that is there.
#[cfg(target_os = "macos")]
const SYSTEM_REGULAR: &[&str] = &["/System/Library/Fonts/SFNS.ttf"];
/// Its bold cut. Where there is none the regular letters are thickened.
#[cfg(target_os = "macos")]
const SYSTEM_BOLD: &[&str] = &[];
#[cfg(target_os = "windows")]
const SYSTEM_REGULAR: &[&str] = &["C:\\Windows\\Fonts\\segoeui.ttf"];
#[cfg(target_os = "windows")]
const SYSTEM_BOLD: &[&str] = &["C:\\Windows\\Fonts\\seguisb.ttf"];
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const SYSTEM_REGULAR: &[&str] = &[
    "/usr/share/fonts/truetype/inter/Inter-Regular.ttf",
    "/usr/share/fonts/inter/Inter-Regular.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
];
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const SYSTEM_BOLD: &[&str] = &[
    "/usr/share/fonts/truetype/inter/Inter-SemiBold.ttf",
    "/usr/share/fonts/inter/Inter-SemiBold.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-SemiBold.ttf",
    "/usr/share/fonts/noto/NotoSans-SemiBold.ttf",
    "/usr/share/fonts/google-noto/NotoSans-SemiBold.ttf",
];

/// The size from which bold text in a font with no bold cut is thickened, in pixels an em.
const THICKENED_FROM: f32 = 16.0;

impl UiFonts {
    /// The fonts, with `assets` to take the app's own font from where the system has none.
    /// No file is read until text is drawn.
    pub fn new(assets: Assets) -> UiFonts {
        UiFonts {
            assets,
            read: false,
            regular: None,
            bold: None,
        }
    }

    /// The font for text of `px` pixels an em that is `bold` or not, and whether its letters
    /// are to be thickened for want of a bold cut. Small letters are not: a second stroke a
    /// pixel on fills them in.
    fn face(&mut self, px: f32, bold: bool) -> Option<(Rc<Font>, bool)> {
        let read = |paths: &[&str]| {
            paths
                .iter()
                .find_map(|path| Font::parse(Rc::from(std::fs::read(path).ok()?)))
        };
        if !self.read {
            self.read = true;
            let system = read(SYSTEM_REGULAR);
            // the app's bold cut goes with the app's font only
            self.bold = if system.is_some() {
                read(SYSTEM_BOLD)
            } else {
                let own = self.assets.face(None, true, Style::Classic);
                own.map(|face| face.font)
            };
            self.regular = system.or_else(|| {
                let own = self.assets.face(None, false, Style::Classic);
                own.map(|face| face.font)
            });
        }
        let regular = self.regular.clone()?;
        if !bold {
            return Some((regular, false));
        }
        match self.bold.clone() {
            Some(bold) => Some((bold, false)),
            None => Some((regular, px >= THICKENED_FROM)),
        }
    }

    /// How wide `text` draws at `px` pixels an em.
    pub fn width(&mut self, text: &str, px: f32, bold: bool) -> i32 {
        let Some((font, thick)) = self.face(px, bold) else {
            return 0;
        };
        font.width(text, Style::Modern, px, i32::from(thick))
    }

    /// How high a capital letter stands at `px` pixels an em: text is centered by it.
    pub fn cap_height(&mut self, px: f32, bold: bool) -> i32 {
        let Some((font, _)) = self.face(px, bold) else {
            return 0;
        };
        font.glyph('H', Style::Modern, px).top
    }
}

/// Lays `rgb` (not multiplied) over the pixel at `dst` with alpha `a`, 0..255.
#[inline(always)]
fn over(dst: &mut u32, rgb: u32, a: u32) {
    if a >= 255 {
        *dst = 0xff00_0000 | (rgb & 0x00ff_ffff);
        return;
    }
    if a == 0 {
        return;
    }
    let under = *dst;
    let rest = 255 - a;
    let mix = |shift: u32| {
        let s = (rgb >> shift) & 0xff;
        let d = (under >> shift) & 0xff;
        ((s * a + d * rest) / 255) << shift
    };
    let alpha = a + (under >> 24) * rest / 255;
    *dst = (alpha << 24) | mix(16) | mix(8) | mix(0);
}

/// How far the point `x`, `y` is outside the box `at` with corners round by `radius`; less
/// than nothing inside it.
#[inline]
fn distance(at: Bounds, radius: f32, x: f32, y: f32) -> f32 {
    let (hx, hy) = (at.w / 2.0, at.h / 2.0);
    let r = radius.min(hx).min(hy).max(0.0);
    let qx = (x - at.x - hx).abs() - (hx - r);
    let qy = (y - at.y - hy).abs() - (hy - r);
    let (ox, oy) = (qx.max(0.0), qy.max(0.0));
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

/// How much of a pixel a shape covers whose edge is `d` from the pixel's middle, 0..1.
#[inline]
fn cover(d: f32) -> f32 {
    (0.5 - d).clamp(0.0, 1.0)
}

/// Draws `shapes` into `canvas`, one over the other in their order: all of it, or with `only`
/// just that part, which is cleared first; the rest of the canvas stays as it was.
pub fn draw(canvas: &mut Canvas, fonts: &mut UiFonts, shapes: &[Shape], only: Option<Rect>) {
    let whole = Rect::new(0, 0, canvas.w, canvas.h);
    let part = only.map_or(whole, |r| r.cut_to(&whole));
    if part.width <= 0 || part.height <= 0 {
        return;
    }
    let w = canvas.w as usize;
    for y in part.top..part.bottom() {
        let start = y as usize * w + part.left as usize;
        canvas.pixels[start..start + part.width as usize].fill(0);
    }
    for shape in shapes {
        if !shape.seen() {
            continue;
        }
        let area = shape.bounds().cut_to(&part);
        if area.width <= 0 || area.height <= 0 {
            continue;
        }
        match shape {
            Shape::Box { at, radius, color } => fill_box(canvas, area, *at, *radius, *color),
            Shape::Ring {
                at,
                radius,
                width,
                color,
            } => ring(canvas, area, *at, *radius, *width, *color),
            Shape::Line {
                points,
                width,
                color,
            } => line(canvas, area, points, *width, *color),
            Shape::Shadow {
                at,
                radius,
                blur,
                color,
            } => shadow(canvas, area, *at, *radius, *blur, *color),
            Shape::Text {
                text,
                x,
                baseline,
                px,
                bold,
                color,
                clip,
            } => write(
                canvas,
                fonts,
                clip.cut_to(&part),
                text,
                (*x, *baseline),
                *px,
                *bold,
                *color,
            ),
        }
    }
}

/// Lays `color` over the pixels of `area` by what `covered` says of each, 0..1.
#[inline]
fn each(canvas: &mut Canvas, area: Rect, color: Color, covered: impl Fn(f32, f32) -> f32) {
    let w = canvas.w;
    let a = color.a() as f32;
    for y in area.top..area.bottom() {
        for x in area.left..area.right() {
            let c = covered(x as f32 + 0.5, y as f32 + 0.5);
            if c > 0.0 {
                let i = (y * w + x) as usize;
                over(&mut canvas.pixels[i], color.0, (c * a + 0.5) as u32);
            }
        }
    }
}

fn fill_box(canvas: &mut Canvas, area: Rect, at: Bounds, radius: f32, color: Color) {
    let w = canvas.w;
    let a = color.a();
    let r = radius.min(at.w / 2.0).min(at.h / 2.0).max(0.0);
    let (x0, x1) = (area.left, area.right());
    for y in area.top..area.bottom() {
        let py = y as f32 + 0.5;
        // the rows through a corner are worked out pixel by pixel as far as the corner
        // reaches, the others only at their two ends
        let corner = py < at.y + r + 1.0 || py > at.y + at.h - r - 1.0;
        let reach = if corner { r.ceil() as i32 + 2 } else { 2 };
        let inner_left = ((at.x.floor() as i32) + reach).clamp(x0, x1);
        let inner_right = (((at.x + at.w).ceil() as i32) - reach).clamp(inner_left, x1);
        let row = (y * w) as usize;
        let edge = Rect::new(x0, y, inner_left - x0, 1);
        each(canvas, edge, color, |x, y| cover(distance(at, r, x, y)));
        let edge = Rect::new(inner_right, y, x1 - inner_right, 1);
        each(canvas, edge, color, |x, y| cover(distance(at, r, x, y)));
        // between them the row is inside the box, when it is inside it at all
        let inside = cover(distance(at, r, (inner_left + inner_right) as f32 / 2.0, py));
        let solid = (inside * a as f32 + 0.5) as u32;
        if solid == 0 {
            continue;
        }
        let run = &mut canvas.pixels[row + inner_left as usize..row + inner_right as usize];
        if solid >= 255 {
            run.fill(0xff00_0000 | (color.0 & 0x00ff_ffff));
        } else {
            for pixel in run {
                over(pixel, color.0, solid);
            }
        }
    }
}

fn ring(canvas: &mut Canvas, area: Rect, at: Bounds, radius: f32, width: f32, color: Color) {
    let r = radius.min(at.w / 2.0).min(at.h / 2.0).max(0.0);
    let inner = at.inset(width);
    let inner_r = (r - width).max(0.0);
    let covered = |x: f32, y: f32| {
        (cover(distance(at, r, x, y)) - cover(distance(inner, inner_r, x, y))).max(0.0)
    };
    let band = r.max(width).ceil() as i32 + 2;
    let (left, right) = (at.x.floor() as i32, (at.x + at.w).ceil() as i32);
    let (top, bottom) = (at.y.floor() as i32, (at.y + at.h).ceil() as i32);
    for y in area.top..area.bottom() {
        if y < top + band || y >= bottom - band {
            each(
                canvas,
                Rect::new(area.left, y, area.width, 1),
                color,
                covered,
            );
            continue;
        }
        // a row between the corners has the line at its two ends only
        let side = width.ceil() as i32 + 2;
        let a = Rect::new(left, y, side, 1).cut_to(&area);
        let b = Rect::new(right - side, y, side, 1).cut_to(&area);
        for edge in [a, b] {
            if edge.width > 0 {
                each(canvas, edge, color, covered);
            }
        }
    }
}

fn line(canvas: &mut Canvas, area: Rect, points: &[(f32, f32)], width: f32, color: Color) {
    let half = width / 2.0;
    each(canvas, area, color, |x, y| {
        let mut nearest = f32::MAX;
        for pair in points.windows(2) {
            let ((ax, ay), (bx, by)) = (pair[0], pair[1]);
            let (dx, dy) = (bx - ax, by - ay);
            let length = dx * dx + dy * dy;
            let t = if length > 0.0 {
                (((x - ax) * dx + (y - ay) * dy) / length).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let (cx, cy) = (ax + t * dx - x, ay + t * dy - y);
            nearest = nearest.min((cx * cx + cy * cy).sqrt());
        }
        cover(nearest - half)
    });
}

fn shadow(canvas: &mut Canvas, area: Rect, at: Bounds, radius: f32, blur: f32, color: Color) {
    let blur = blur.max(0.5);
    each(canvas, area, color, |x, y| {
        let t = ((distance(at, radius, x, y) + blur) / (2.0 * blur)).clamp(0.0, 1.0);
        (1.0 - t) * (1.0 - t)
    });
}

#[allow(clippy::too_many_arguments)]
fn write(
    canvas: &mut Canvas,
    fonts: &mut UiFonts,
    clip: Rect,
    text: &str,
    at: (i32, i32),
    px: f32,
    bold: bool,
    color: Color,
) {
    if clip.width <= 0 || clip.height <= 0 {
        return;
    }
    let Some((font, thick)) = fonts.face(px, bold) else {
        return;
    };
    let letters = font.run(text, Style::Modern, px, i32::from(thick));
    // a font with no bold cut is drawn twice, a pixel apart
    let strokes: &[i32] = if thick { &[0, 1] } else { &[0] };
    let w = canvas.w;
    let alpha = color.a();
    for &dx in strokes {
        for (x, glyph) in &letters {
            let (gx, gy) = (at.0 + dx + x + glyph.left, at.1 - glyph.top);
            let rows = (clip.top - gy).max(0)..(clip.bottom() - gy).min(glyph.h as i32);
            let cols = (clip.left - gx).max(0)..(clip.right() - gx).min(glyph.w as i32);
            for row in rows {
                for col in cols.clone() {
                    let c = u32::from(glyph.coverage[row as usize * glyph.w + col as usize]);
                    if c != 0 {
                        let i = ((gy + row) * w + gx + col) as usize;
                        over(&mut canvas.pixels[i], color.0, c * alpha / 255);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canvas(shapes: &[Shape]) -> Canvas {
        let mut canvas = Canvas::new(20, 20);
        let mut fonts = UiFonts::new(Assets::new(Box::new(walkit::files::MemoryFiles::new())));
        draw(&mut canvas, &mut fonts, shapes, None);
        canvas
    }

    fn round(at: Bounds, radius: f32) -> Shape {
        Shape::Box {
            at,
            radius,
            color: Color::rgb(0x0010_2030),
        }
    }

    #[test]
    fn a_box_is_solid_inside_clear_outside_and_smooth_at_its_round_corners() {
        let c = canvas(&[round(Bounds::new(2.0, 2.0, 16.0, 16.0), 6.0)]);
        let at = |x: i32, y: i32| c.pixels[(y * 20 + x) as usize];
        assert_eq!(at(10, 10), 0xff10_2030);
        assert_eq!(at(2, 10), 0xff10_2030, "the edge between the corners");
        assert_eq!(at(1, 10), 0, "outside");
        assert_eq!(at(2, 2), 0, "the corner is cut");
        let edge = at(3, 4) >> 24;
        assert!(edge > 0 && edge < 255, "partly covered: {edge}");
        // the color under a partly covered pixel is multiplied by its alpha
        assert!((at(3, 4) & 0xff) <= edge);
    }

    #[test]
    fn a_box_on_half_pixels_covers_its_edge_by_half() {
        let c = canvas(&[round(Bounds::new(2.5, 2.0, 10.0, 10.0), 0.0)]);
        let alpha = c.pixels[5 * 20 + 2] >> 24;
        assert!((126..=129).contains(&alpha), "{alpha}");
        assert_eq!(c.pixels[5 * 20 + 3] >> 24, 255);
    }

    #[test]
    fn a_ring_leaves_its_inside_clear() {
        let c = canvas(&[Shape::Ring {
            at: Bounds::new(2.0, 2.0, 16.0, 16.0),
            radius: 4.0,
            width: 1.0,
            color: Color::rgb(0x00ff_ffff),
        }]);
        assert_eq!(c.pixels[10 * 20 + 2], 0xffff_ffff);
        assert_eq!(c.pixels[2 * 20 + 10], 0xffff_ffff);
        assert_eq!(c.pixels[10 * 20 + 3], 0);
        assert_eq!(c.pixels[10 * 20 + 10], 0);
    }

    #[test]
    fn only_a_part_is_drawn_again_and_damage_names_it() {
        let a = [
            round(Bounds::new(0.0, 0.0, 20.0, 20.0), 0.0),
            round(Bounds::new(4.0, 4.0, 4.0, 4.0), 0.0),
        ];
        let mut b = a.clone();
        b[1] = round(Bounds::new(6.0, 4.0, 4.0, 4.0), 0.0);
        let part = damage(&a, &b).unwrap();
        assert!(part.left <= 4 && part.right() >= 10 && part.width < 20);
        assert_eq!(damage(&a, &a), Some(Rect::new(0, 0, 0, 0)));
        assert_eq!(damage(&a, &a[..1]), None, "another length: all of it");
        // a shape that shows nothing changes nothing
        let mut hidden = a.clone();
        hidden[1] = Shape::Box {
            at: Bounds::new(4.0, 4.0, 4.0, 4.0),
            radius: 0.0,
            color: Color(0),
        };
        let mut moved = hidden.clone();
        moved[1] = Shape::Box {
            at: Bounds::new(9.0, 9.0, 4.0, 4.0),
            radius: 0.0,
            color: Color(0),
        };
        assert_eq!(damage(&hidden, &moved), Some(Rect::new(0, 0, 0, 0)));
    }
}
