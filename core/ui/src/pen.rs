// SPDX-License-Identifier: GPL-3.0-or-later

//! What the app's own windows are drawn with: boxes, lines and text given in units, turned
//! into shapes in pixels.

use std::sync::Arc;

use crate::paint::{Bounds, Color, Picture, Shape};
use crate::text::UiFonts;
use crate::Rect;

/// Which end of a text that does not fit is left out.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cut {
    /// Its end.
    End,
    /// Its start: for a path, whose end says most.
    Start,
}

/// Collects a window's shapes: takes places in units and gives them in pixels, with the
/// fonts to measure text by.
pub(crate) struct Pen<'a> {
    pub(crate) shapes: Vec<Shape>,
    pub(crate) fonts: &'a mut UiFonts,
    pub(crate) scale: f32,
}

impl Pen<'_> {
    /// A place in units as a whole pixel: edges are sharp at any scale.
    pub(crate) fn px(&self, v: f32) -> f32 {
        (v * self.scale).round()
    }

    pub(crate) fn bounds(&self, x: f32, y: f32, w: f32, h: f32) -> Bounds {
        let (left, top) = (self.px(x), self.px(y));
        Bounds::new(left, top, self.px(x + w) - left, self.px(y + h) - top)
    }

    pub(crate) fn fill(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color) {
        self.shapes.push(Shape::Box {
            at: self.bounds(x, y, w, h),
            radius: radius * self.scale,
            color,
        });
    }

    /// The shapes after this show only in the box `x`, `y`, `w`, `h`, in units, or with
    /// none anywhere again.
    pub(crate) fn clip(&mut self, at: Option<(f32, f32, f32, f32)>) {
        let at = at.map(|(x, y, w, h)| self.bounds(x, y, w, h).pixels(0.0));
        self.shapes.push(Shape::Clip { at });
    }

    /// A box with corners round by `radius`, of `from` at its top left going over into `to`
    /// at its bottom right.
    pub(crate) fn gradient(
        &mut self,
        (x, y, w, h): (f32, f32, f32, f32),
        radius: f32,
        (from, to): (Color, Color),
    ) {
        self.shapes.push(Shape::Gradient {
            at: self.bounds(x, y, w, h),
            radius: radius * self.scale,
            from,
            to,
        });
    }

    /// A line of one pixel along the inside of a box's edge.
    pub(crate) fn ring(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color) {
        self.shapes.push(Shape::Ring {
            at: self.bounds(x, y, w, h),
            radius: radius * self.scale,
            width: 1.0,
            color,
        });
    }

    /// A line of one pixel from `x`, `y`: `w` to the right, or `h` down.
    pub(crate) fn hair(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        let (left, top) = (self.px(x), self.px(y));
        let at = if h == 0.0 {
            Bounds::new(left, top, self.px(x + w) - left, 1.0)
        } else {
            Bounds::new(left, top, 1.0, self.px(y + h) - top)
        };
        self.shapes.push(Shape::Box {
            at,
            radius: 0.0,
            color,
        });
    }

    /// `picture` in a box with corners round by `radius`; with no picture, `none` fills
    /// the box.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn image(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        picture: Option<Arc<Picture>>,
        none: Color,
    ) {
        let at = self.bounds(x, y, w, h);
        let radius = radius * self.scale;
        self.shapes.push(match picture {
            Some(picture) => Shape::Image {
                at,
                radius,
                picture,
            },
            None => Shape::Box {
                at,
                radius,
                color: none,
            },
        });
    }

    pub(crate) fn line(&mut self, points: &[(f32, f32)], width: f32, color: Color) {
        let s = self.scale;
        self.shapes.push(Shape::Line {
            points: points.iter().map(|(x, y)| (x * s, y * s)).collect(),
            width: width * s,
            color,
        });
    }

    /// A round knob of `size` at `x`, `y`, with its shadow under it and a line round it.
    pub(crate) fn knob(&mut self, x: f32, y: f32, size: f32, color: Color) {
        let s = self.scale;
        let at = Bounds::new(x * s, y * s, size * s, size * s);
        self.shapes.push(Shape::Shadow {
            at: Bounds::new(at.x, at.y + s, at.w, at.h),
            radius: at.w / 2.0,
            blur: 2.5 * s,
            color: Color::rgb(0).alpha(90),
        });
        self.shapes.push(Shape::Box {
            at,
            radius: at.w / 2.0,
            color,
        });
        self.shapes.push(Shape::Ring {
            at,
            radius: at.w / 2.0,
            width: 1.0,
            color: Color::rgb(0).alpha(36),
        });
    }

    /// How wide `text` draws, in units.
    pub(crate) fn width(&mut self, text: &str, size: f32, bold: bool) -> f32 {
        self.fonts.width(text, size * self.scale, bold) as f32 / self.scale
    }

    /// `text` from `x` to the right, the middle of its capitals at `cy`, in at most `room`.
    /// Gives how wide it is as drawn, in units.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn text(
        &mut self,
        text: &str,
        x: f32,
        cy: f32,
        size: f32,
        bold: bool,
        color: Color,
        room: f32,
        cut: Cut,
    ) -> f32 {
        self.write(text, x, cy, size, bold, color, room, cut, false)
    }

    /// `text` ending at `x`, in at most `room`; what does not fit is cut from its start.
    /// Gives how wide it is as drawn, in units.
    pub(crate) fn text_right(
        &mut self,
        text: &str,
        x: f32,
        cy: f32,
        size: f32,
        color: Color,
        room: f32,
    ) -> f32 {
        self.write(text, x, cy, size, false, color, room, Cut::Start, true)
    }

    /// `text` centered at `cx`, in at most `room`. Gives how wide it is as drawn, in units.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn text_center(
        &mut self,
        text: &str,
        cx: f32,
        cy: f32,
        size: f32,
        bold: bool,
        color: Color,
        room: f32,
    ) -> f32 {
        let px = size * self.scale;
        let room_px = (room * self.scale).max(0.0) as i32;
        let (fitted_text, width) = fitted(self.fonts, text, px, bold, room_px, Cut::End);
        let cap = self.fonts.cap_height(px, bold);
        let baseline = (cy * self.scale + cap as f32 / 2.0).round() as i32;
        let x = (self.px(cx) - width as f32 / 2.0).round() as i32;
        let over = (px * 1.25).ceil() as i32;
        let under = (px * 0.45).ceil() as i32;
        self.shapes.push(Shape::Text {
            text: fitted_text,
            x,
            baseline,
            px,
            bold,
            color,
            clip: Rect::new(x - 1, baseline - over, width + 3, over + under),
        });
        width as f32 / self.scale
    }

    #[allow(clippy::too_many_arguments)]
    fn write(
        &mut self,
        text: &str,
        x: f32,
        cy: f32,
        size: f32,
        bold: bool,
        color: Color,
        room: f32,
        cut: Cut,
        right: bool,
    ) -> f32 {
        let px = size * self.scale;
        let room = (room * self.scale).max(0.0) as i32;
        let (text, width) = fitted(self.fonts, text, px, bold, room, cut);
        let cap = self.fonts.cap_height(px, bold);
        let baseline = (cy * self.scale + cap as f32 / 2.0).round() as i32;
        let x = self.px(x) as i32 - if right { width } else { 0 };
        let over = (px * 1.25).ceil() as i32;
        let under = (px * 0.45).ceil() as i32;
        self.shapes.push(Shape::Text {
            text,
            x,
            baseline,
            px,
            bold,
            color,
            clip: Rect::new(x - 1, baseline - over, width + 3, over + under),
        });
        width as f32 / self.scale
    }
}

/// `text` as it fits in `room` pixels, with how wide it then is: all of it, or with an
/// ellipsis where the `cut` end is left out.
fn fitted(
    fonts: &mut UiFonts,
    text: &str,
    px: f32,
    bold: bool,
    room: i32,
    cut: Cut,
) -> (String, i32) {
    let width = fonts.width(text, px, bold);
    if width <= room {
        return (text.to_string(), width);
    }
    let letters: Vec<char> = text.chars().collect();
    for keep in (1..letters.len()).rev() {
        let short: String = match cut {
            Cut::End => {
                let kept: String = letters[..keep].iter().collect();
                format!("{}…", kept.trim_end())
            }
            Cut::Start => {
                let kept: String = letters[letters.len() - keep..].iter().collect();
                format!("…{}", kept.trim_start())
            }
        };
        let width = fonts.width(&short, px, bold);
        if width <= room {
            return (short, width);
        }
    }
    (String::new(), 0)
}
