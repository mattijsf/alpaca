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
    fallbacks: Vec<Rc<Font>>,
}

/// A private-use codepoint guaranteed to map to `.notdef` in any normal font.
const NOTDEF_PROBE: char = '\u{10FFFD}';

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
            fallbacks: Vec::new(),
        }
    }

    /// Adds fallback fonts used when the primary font does not contain a glyph.
    #[must_use]
    pub fn with_fallbacks(mut self, fallbacks: Vec<Vec<u8>>) -> UiFonts {
        self.fallbacks = fallbacks
            .into_iter()
            .filter_map(|b| Font::parse(Rc::from(b)))
            .collect();
        self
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

    /// True if `font` has a real glyph for `c` (not `.notdef`).
    fn has_glyph(font: &Font, c: char, px: f32) -> bool {
        if c.is_whitespace() {
            return true;
        }
        let glyph = font.glyph(c, Style::Modern, px);
        let notdef = font.glyph(NOTDEF_PROBE, Style::Modern, px);
        !(glyph.w == notdef.w
            && glyph.h == notdef.h
            && glyph.advance == notdef.advance
            && glyph.coverage == notdef.coverage)
    }

    /// Lays out `text` using the primary font with fallback fonts for missing glyphs,
    /// omitting unrenderable characters instead of drawing `.notdef` tofu boxes.
    fn run_with_fallbacks(
        &self,
        font: &Font,
        text: &str,
        px: f32,
        bold: i32,
    ) -> Vec<(i32, Rc<walkit::truetype::Glyph>)> {
        if text.is_ascii() {
            return font.run(text, Style::Modern, px, bold);
        }
        let mut out = Vec::with_capacity(text.len());
        let mut x = 0;
        let mut last: Option<char> = None;
        for c in text.chars() {
            if Self::has_glyph(font, c, px) {
                if let Some(prev) = last {
                    x += font.kerning(prev, c, Style::Modern, px);
                }
                let glyph = font.glyph(c, Style::Modern, px);
                let step = glyph.advance + bold;
                out.push((x, glyph));
                x += step;
                last = Some(c);
            } else if let Some(fb) = self.fallbacks.iter().find(|fb| Self::has_glyph(fb, c, px)) {
                let glyph = fb.glyph(c, Style::Modern, px);
                let step = glyph.advance + bold;
                out.push((x, glyph));
                x += step;
                last = None;
            }
            // Characters absent from primary and all fallback fonts (e.g. color emojis or
            // variation selectors) are skipped cleanly instead of drawing a `.notdef` box.
        }
        out
    }

    /// How wide `text` draws at `px` pixels an em.
    pub fn width(&mut self, text: &str, px: f32, bold: bool) -> i32 {
        let Some((font, thick)) = self.face(px, bold) else {
            return 0;
        };
        let stroke = i32::from(thick);
        if text.is_ascii() {
            return font.width(text, Style::Modern, px, stroke);
        }
        let run = self.run_with_fallbacks(&font, text, px, stroke);
        run.last()
            .map_or(0, |(at, glyph)| at + glyph.advance + stroke)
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
    let letters = fonts.run_with_fallbacks(&font, text, px, i32::from(thick));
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
