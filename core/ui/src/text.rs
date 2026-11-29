// SPDX-License-Identifier: GPL-3.0-or-later

//! Text for the app's own windows: the fonts ([`UiFonts`]), how wide a line is, and its
//! letters laid into a [`Canvas`]. The one place that reads a font, with the reader the skin
//! engine brings.

use std::rc::Rc;

use walkit::truetype::{Font, Style};

use crate::paint::{over, Color};
use crate::{Canvas, Rect};

/// The fonts the app's own windows are written in. Whoever makes them hands over the files'
/// bytes: the system's font for its windows, or the font the app brings.
pub struct UiFonts {
    regular: Option<Rc<Font>>,
    bold: Option<Rc<Font>>,
}

/// The size from which bold text in a font with no bold cut is thickened, in pixels an em.
const THICKENED_FROM: f32 = 16.0;

impl UiFonts {
    /// The fonts in the files' bytes given: the regular cut, and the bold one where there
    /// is one. Bytes that are no font count as none; with no regular font no text is drawn.
    pub fn new(regular: Option<Vec<u8>>, bold: Option<Vec<u8>>) -> UiFonts {
        let parse = |bytes: Option<Vec<u8>>| bytes.and_then(|b| Font::parse(Rc::from(b)));
        UiFonts {
            regular: parse(regular),
            bold: parse(bold),
        }
    }

    /// The font for text of `px` pixels an em that is `bold` or not, and whether its letters
    /// are to be thickened for want of a bold cut. Small letters are not: a second stroke a
    /// pixel on fills them in.
    fn face(&self, px: f32, bold: bool) -> Option<(Rc<Font>, bool)> {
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

/// Lays `text` into `canvas` from `at` on its baseline, inside `clip`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn write(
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
