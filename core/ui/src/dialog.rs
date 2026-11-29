// SPDX-License-Identifier: GPL-3.0-or-later

//! A small window that asks for something: a sentence, a field to type in, a list to pick
//! from under it where there is one, and a button that takes the answer. The same on every
//! system, in the look of a [`crate::panel`].
//!
//! The list can be long: the dialog knows how many rows there are and which one is chosen,
//! and asks for the rows it shows when it draws ([`Dialog::draw`]).
//!
//! Everything is in units from the dialog's top left corner, as in a panel.

mod draw;

use crate::field::Field;
use crate::panel::Palette;
use crate::text::UiFonts;
use crate::Rect;

/// How wide a dialog is.
const WIDTH: i32 = 440;
/// The strip along the top, which the dialog is dragged by.
const TOP: i32 = 46;
/// The room left and right of what it shows.
const PAD: i32 = 20;
/// The sentence over the field, the field, and the room under each.
const HINT_H: i32 = 22;
const FIELD_H: i32 = 30;
const GAP: i32 = 12;
/// A row of the list, and how many show at once.
const ROW_H: i32 = 24;
const ROWS: usize = 10;
/// The buttons, and the strip they stand in.
const BUTTON_W: i32 = 96;
const BUTTON_H: i32 = 28;
const BOTTOM: i32 = 52;
/// The close button, as a panel has it.
const CLOSE: i32 = 28;
const CLOSE_DOT: i32 = 12;
/// How round the dialog's corners are, and those of what is in it.
const RADIUS: f32 = 10.0;
const SMALL_RADIUS: f32 = 6.0;
/// The room left and right of the field's text.
const INSET: i32 = 9;
/// The sizes of the text.
const TEXT: f32 = 13.0;
const TITLE: f32 = 14.0;

/// A row of the list: what it says, and what it says at its right end.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entry {
    /// The row's text.
    pub text: String,
    /// Shown at the right, smaller in weight: a length, a number.
    pub aside: String,
}

/// A part of a dialog that answers the mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    /// The strip it is dragged by.
    Title,
    /// The close button.
    Close,
    /// The field.
    Field,
    /// A row of the list, counted from the first row there is.
    Row(usize),
    /// The button that takes the answer.
    Done,
    /// The button that leaves.
    Cancel,
}

/// What a key or the mouse did to a dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing the dialog shows changed.
    Nothing,
    /// What it shows changed: the caret moved, another row is chosen.
    Changed,
    /// The field's text changed: the list under it may be another now.
    Typed,
    /// The answer is taken: the field's text, and the row chosen.
    Done,
    /// The listener left without answering.
    Cancel,
}

/// A window that asks for a line of text, a row of a list, or both.
pub struct Dialog {
    /// The window's title.
    pub title: String,
    /// The sentence over the field.
    pub hint: String,
    /// What the empty field shows.
    pub placeholder: String,
    /// What the button that takes the answer says.
    pub done: String,
    /// The field.
    pub field: Field,
    /// The colors it draws in.
    pub palette: Palette,
    /// How many rows the list has; `None` for a dialog with no list.
    rows: Option<usize>,
    /// The row chosen, and the first row shown.
    chosen: usize,
    first: usize,
    /// How far the field's text is moved left, in pixels as last drawn, so the caret shows.
    scroll: i32,
    pressed: Option<Spot>,
    hover: Option<Spot>,
    close_left: bool,
}

impl Dialog {
    /// A dialog titled `title` that asks `hint`, with a button saying `done`; `list` says
    /// whether it has a list under its field.
    pub fn new(title: &str, hint: &str, done: &str, list: bool, palette: Palette) -> Dialog {
        Dialog {
            title: title.to_string(),
            hint: hint.to_string(),
            placeholder: String::new(),
            done: done.to_string(),
            field: Field::default(),
            palette,
            rows: list.then_some(0),
            chosen: 0,
            first: 0,
            scroll: 0,
            pressed: None,
            hover: None,
            close_left: cfg!(target_os = "macos"),
        }
    }

    /// Puts the close button at the top left, as a Mac's windows have it, or at the top
    /// right.
    pub fn set_close_left(&mut self, left: bool) {
        self.close_left = left;
    }

    /// Says how many rows the list has now: the first is chosen and shown.
    pub fn set_rows(&mut self, count: usize) {
        if self.rows.is_some() {
            self.rows = Some(count);
            self.chosen = 0;
            self.first = 0;
        }
    }

    /// The row chosen; `None` with no list, or an empty one.
    pub fn chosen(&self) -> Option<usize> {
        self.rows.filter(|count| *count > 0).map(|_| self.chosen)
    }

    /// The rows the list shows now: the first, and how many.
    pub fn shown(&self) -> (usize, usize) {
        let count = self.rows.unwrap_or(0);
        (self.first, count.saturating_sub(self.first).min(ROWS))
    }

    /// The dialog's size in units.
    pub fn size(&self) -> (i32, i32) {
        let list = match self.rows {
            Some(_) => ROWS as i32 * ROW_H + GAP,
            None => 0,
        };
        (WIDTH, TOP + HINT_H + FIELD_H + GAP + list + BOTTOM)
    }

    /// The dialog's size in pixels where a unit is `scale` pixels.
    pub fn pixels(&self, scale: f32) -> (i32, i32) {
        let (w, h) = self.size();
        (
            (w as f32 * scale).round() as i32,
            (h as f32 * scale).round() as i32,
        )
    }

    fn field_rect() -> Rect {
        Rect::new(PAD, TOP + HINT_H, WIDTH - 2 * PAD, FIELD_H)
    }

    fn list_rect() -> Rect {
        let top = TOP + HINT_H + FIELD_H + GAP;
        Rect::new(PAD, top, WIDTH - 2 * PAD, ROWS as i32 * ROW_H)
    }

    fn button_rect(&self, done: bool) -> Rect {
        let top = self.size().1 - BOTTOM + (BOTTOM - BUTTON_H) / 2;
        let right = WIDTH - PAD - if done { 0 } else { BUTTON_W + 10 };
        Rect::new(right - BUTTON_W, top, BUTTON_W, BUTTON_H)
    }

    fn close_rect(&self) -> Rect {
        if self.close_left {
            Rect::new(18, (TOP - CLOSE_DOT) / 2, CLOSE_DOT, CLOSE_DOT)
        } else {
            Rect::new(WIDTH - 10 - CLOSE, (TOP - CLOSE) / 2, CLOSE, CLOSE)
        }
    }

    /// The part of the dialog at `x`, `y` that answers the mouse; `None` for the rest.
    pub fn spot(&self, x: i32, y: i32) -> Option<Spot> {
        let (w, h) = self.size();
        if x < 0 || y < 0 || x >= w || y >= h {
            return None;
        }
        if inside(self.close_rect(), x, y) {
            return Some(Spot::Close);
        }
        if y < TOP {
            return Some(Spot::Title);
        }
        if inside(Dialog::field_rect(), x, y) {
            return Some(Spot::Field);
        }
        if inside(self.button_rect(true), x, y) {
            return Some(Spot::Done);
        }
        if inside(self.button_rect(false), x, y) {
            return Some(Spot::Cancel);
        }
        let list = Dialog::list_rect();
        if self.rows.is_some() && inside(list, x, y) {
            let row = self.first + ((y - list.top) / ROW_H) as usize;
            return (row < self.rows.unwrap_or(0)).then_some(Spot::Row(row));
        }
        None
    }

    /// The mouse moved to `x`, `y` with no button down. True when what shows changed.
    pub fn hover(&mut self, x: i32, y: i32) -> bool {
        let spot = self.spot(x, y);
        let changed = spot != self.hover;
        self.hover = spot;
        changed
    }

    /// The mouse left the dialog.
    pub fn leave(&mut self) -> bool {
        let changed = self.hover.is_some();
        self.hover = None;
        changed
    }

    /// The place in the field's text nearest the unit `x` of the dialog.
    fn place_at(&self, fonts: &mut UiFonts, x: i32, scale: f32) -> usize {
        let px = TEXT * scale;
        let field = Dialog::field_rect();
        let at = ((x - field.left - INSET) as f32 * scale) as i32 + self.scroll;
        let text = self.field.text();
        let mut best = (0, i32::MAX);
        for place in text.char_indices().map(|(i, _)| i).chain([text.len()]) {
            let off = (fonts.width(&text[..place], px, false) - at).abs();
            if off < best.1 {
                best = (place, off);
            }
        }
        best.0
    }

    /// The mouse went down at `x`, `y`, on a screen of `scale` pixels a unit. Gives the
    /// spot it went down on: in the field the caret goes there, in the list the row is
    /// chosen.
    pub fn press(&mut self, fonts: &mut UiFonts, x: i32, y: i32, scale: f32) -> Option<Spot> {
        self.pressed = self.spot(x, y);
        match self.pressed {
            Some(Spot::Field) => {
                let at = self.place_at(fonts, x, scale);
                self.field.place(at, false);
            }
            Some(Spot::Row(row)) => self.chosen = row,
            _ => {}
        }
        self.pressed
    }

    /// The mouse moved to `x`, `y` with the button down: a press in the field selects up
    /// to there. True when what shows changed.
    pub fn drag(&mut self, fonts: &mut UiFonts, x: i32, _y: i32, scale: f32) -> bool {
        if self.pressed != Some(Spot::Field) {
            return false;
        }
        let before = self.field.caret();
        let at = self.place_at(fonts, x, scale);
        self.field.place(at, true);
        before != self.field.caret()
    }

    /// The mouse came up at `x`, `y`: a button pressed is done when the mouse is still on
    /// it. A row pressed twice in a row takes the answer, as a double click does.
    pub fn release(&mut self, x: i32, y: i32, again: bool) -> Outcome {
        let pressed = self.pressed.take();
        let on = self.spot(x, y);
        self.hover = on;
        match pressed {
            Some(spot) if on != Some(spot) => Outcome::Changed,
            Some(Spot::Done) => Outcome::Done,
            Some(Spot::Cancel | Spot::Close) => Outcome::Cancel,
            Some(Spot::Row(_)) if again => Outcome::Done,
            Some(_) => Outcome::Changed,
            None => Outcome::Nothing,
        }
    }

    /// Chooses row `row` of the list and brings it into view: as the keys do.
    pub fn choose_row(&mut self, row: usize) {
        self.choose(row as i64);
    }

    /// Chooses row `row`, kept inside the list, and brings it into view.
    fn choose(&mut self, row: i64) {
        let Some(count) = self.rows.filter(|count| *count > 0) else {
            return;
        };
        self.chosen = row.clamp(0, count as i64 - 1) as usize;
        if self.chosen < self.first {
            self.first = self.chosen;
        } else if self.chosen >= self.first + ROWS {
            self.first = self.chosen + 1 - ROWS;
        }
    }

    /// The wheel turned by `rows` rows over the list, down for more than 0. True when the
    /// list shows other rows now.
    pub fn wheel(&mut self, rows: i32) -> bool {
        let count = self.rows.unwrap_or(0);
        let last = count.saturating_sub(ROWS) as i64;
        let first = (self.first as i64 + i64::from(rows)).clamp(0, last) as usize;
        let changed = first != self.first;
        self.first = first;
        changed
    }

    /// Answers a key by its name: Return takes the answer and Escape leaves; the up and
    /// down arrows and the page keys choose in the list; the rest is the field's
    /// ([`Field::key`]).
    pub fn key(&mut self, key: &str) -> Outcome {
        let page = ROWS as i64 - 1;
        let chosen = self.chosen as i64;
        match key {
            "return" => return Outcome::Done,
            "escape" => return Outcome::Cancel,
            "up" => self.choose(chosen - 1),
            "down" => self.choose(chosen + 1),
            "pageup" => self.choose(chosen - page),
            "pagedown" => self.choose(chosen + page),
            _ => {
                let before = self.field.text().len();
                let was = self.field.text().to_string();
                if !self.field.key(key) {
                    return Outcome::Nothing;
                }
                return if before != self.field.text().len() || was != self.field.text() {
                    Outcome::Typed
                } else {
                    Outcome::Changed
                };
            }
        }
        Outcome::Changed
    }

    /// The listener typed `text`: it goes into the field.
    pub fn typed(&mut self, text: &str) -> Outcome {
        let was = self.field.text().to_string();
        self.field.insert(text);
        if was == self.field.text() {
            Outcome::Nothing
        } else {
            Outcome::Typed
        }
    }

    fn over(&self, spot: Spot) -> bool {
        match self.pressed {
            Some(pressed) => pressed == spot && self.hover == Some(spot),
            None => self.hover == Some(spot),
        }
    }
}

fn inside(rect: Rect, x: i32, y: i32) -> bool {
    x >= rect.left && x < rect.right() && y >= rect.top && y < rect.bottom()
}
