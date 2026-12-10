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
use crate::parts::{self, CLOSE_DOT, INSET, TEXT};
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
/// The label over each field in a form dialog, and the room under each field.
const LABEL_H: i32 = 20;
const STATUS_H: i32 = 24;
/// A row of the list, and how many show at once.
const ROW_H: i32 = 24;
const ROWS: usize = 10;
/// The buttons, and the strip they stand in.
const BUTTON_W: i32 = 96;
const BUTTON_H: i32 = 28;
const BOTTOM: i32 = 52;
/// The close button, as a panel has it.
const CLOSE: i32 = 28;
/// How round the dialog's corners are, and those of what is in it.
const RADIUS: f32 = 10.0;
const SMALL_RADIUS: f32 = 6.0;
/// The size of the title's text.
const TITLE: f32 = 14.0;

/// One labeled text input of a form dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    /// The label shown above the input.
    pub label: String,
    /// Example text shown while the input is empty.
    pub placeholder: String,
    /// Whether characters are masked with bullets (as for a password).
    pub secret: bool,
    /// The text field itself.
    pub field: Field,
    pub(super) scroll: i32,
}

impl Input {
    /// A new labeled form input, prefilled with `value` (caret at the end).
    pub fn new(label: &str, placeholder: &str, secret: bool, value: &str) -> Input {
        let mut field = Field::default();
        if !value.is_empty() {
            field.insert(value);
        }
        Input {
            label: label.to_string(),
            placeholder: placeholder.to_string(),
            secret,
            field,
            scroll: 0,
        }
    }
}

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
    /// The single field of a plain or list dialog.
    Field,
    /// One input of a form dialog, by index.
    Input(usize),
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

/// A window that asks for a line of text, a row of a list, both, or a form of labeled inputs.
pub struct Dialog {
    /// The window's title.
    pub title: String,
    /// The sentence over the field.
    pub hint: String,
    /// What the empty field shows.
    pub placeholder: String,
    /// What the button that takes the answer says.
    pub done: String,
    /// Whether the dialog also shows a Cancel button beside [`Dialog::done`].
    pub cancel: bool,
    /// The field of a plain or list dialog.
    pub field: Field,
    /// Status or error line shown under the inputs of a form dialog; empty for none.
    pub status: String,
    /// Whether the form is currently waiting for an answer (disables submitting again).
    pub busy: bool,
    /// The colors it draws in.
    pub palette: Palette,
    /// Labeled inputs for a form dialog; empty for a single-field or list dialog.
    inputs: Vec<Input>,
    /// Index of the focused input in a form dialog.
    active_input: usize,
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
            cancel: true,
            field: Field::default(),
            status: String::new(),
            busy: false,
            palette,
            inputs: Vec::new(),
            active_input: 0,
            rows: list.then_some(0),
            chosen: 0,
            first: 0,
            scroll: 0,
            pressed: None,
            hover: None,
            close_left: cfg!(target_os = "macos"),
        }
    }

    /// A form dialog with several labeled [`Input`] fields, cycled with Tab and Shift+Tab.
    pub fn form(
        title: &str,
        hint: &str,
        done: &str,
        inputs: Vec<Input>,
        palette: Palette,
    ) -> Dialog {
        // start focus on the first empty input so a listener with server/user prefilled
        // lands straight on the password field
        let active_input = inputs
            .iter()
            .position(|input| input.field.text().is_empty())
            .unwrap_or(0);
        Dialog {
            title: title.to_string(),
            hint: hint.to_string(),
            placeholder: String::new(),
            done: done.to_string(),
            cancel: true,
            field: Field::default(),
            status: String::new(),
            busy: false,
            palette,
            inputs,
            active_input,
            rows: None,
            chosen: 0,
            first: 0,
            scroll: 0,
            pressed: None,
            hover: None,
            close_left: cfg!(target_os = "macos"),
        }
    }

    /// Whether this dialog is a multi-field form.
    pub fn is_form(&self) -> bool {
        !self.inputs.is_empty()
    }

    /// The current text of each input in a form dialog, in order.
    pub fn values(&self) -> Vec<String> {
        self.inputs
            .iter()
            .map(|input| input.field.text().to_string())
            .collect()
    }

    /// The active field (focused form input, or the single field).
    pub fn active_field(&self) -> &Field {
        self.inputs
            .get(self.active_input)
            .map_or(&self.field, |input| &input.field)
    }

    /// Whether the currently focused field holds a secret (and should not be copied out).
    pub fn active_secret(&self) -> bool {
        self.inputs
            .get(self.active_input)
            .is_some_and(|input| input.secret)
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
        if !self.inputs.is_empty() {
            let fields_h = self.inputs.len() as i32 * (LABEL_H + FIELD_H + GAP);
            return (WIDTH, TOP + HINT_H + fields_h + STATUS_H + BOTTOM);
        }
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

    fn input_label_top(index: usize) -> i32 {
        TOP + HINT_H + index as i32 * (LABEL_H + FIELD_H + GAP)
    }

    fn input_rect(index: usize) -> Rect {
        Rect::new(
            PAD,
            Dialog::input_label_top(index) + LABEL_H,
            WIDTH - 2 * PAD,
            FIELD_H,
        )
    }

    fn status_top(&self) -> i32 {
        TOP + HINT_H + self.inputs.len() as i32 * (LABEL_H + FIELD_H + GAP)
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
        if !self.inputs.is_empty() {
            for index in 0..self.inputs.len() {
                if inside(Dialog::input_rect(index), x, y) {
                    return Some(Spot::Input(index));
                }
            }
        } else if inside(Dialog::field_rect(), x, y) {
            return Some(Spot::Field);
        }
        if inside(self.button_rect(true), x, y) {
            return Some(Spot::Done);
        }
        if self.cancel && inside(self.button_rect(false), x, y) {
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
        parts::place_at(
            fonts,
            &self.field,
            Dialog::field_rect(),
            self.scroll,
            x,
            scale,
        )
    }

    fn place_in_input(&self, index: usize, fonts: &mut UiFonts, x: i32, scale: f32) -> usize {
        let Some(input) = self.inputs.get(index) else {
            return 0;
        };
        parts::place_at_masked(
            fonts,
            &input.field,
            Dialog::input_rect(index),
            input.scroll,
            x,
            scale,
            input.secret,
        )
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
            Some(Spot::Input(index)) => {
                self.active_input = index;
                let at = self.place_in_input(index, fonts, x, scale);
                if let Some(input) = self.inputs.get_mut(index) {
                    input.field.place(at, false);
                }
            }
            Some(Spot::Row(row)) => self.chosen = row,
            _ => {}
        }
        self.pressed
    }

    /// The mouse moved to `x`, `y` with the button down: a press in the field selects up
    /// to there. True when what shows changed.
    pub fn drag(&mut self, fonts: &mut UiFonts, x: i32, _y: i32, scale: f32) -> bool {
        match self.pressed {
            Some(Spot::Field) => {
                let before = self.field.caret();
                let at = self.place_at(fonts, x, scale);
                self.field.place(at, true);
                before != self.field.caret()
            }
            Some(Spot::Input(index)) => {
                let at = self.place_in_input(index, fonts, x, scale);
                let Some(input) = self.inputs.get_mut(index) else {
                    return false;
                };
                let before = input.field.caret();
                input.field.place(at, true);
                before != input.field.caret()
            }
            _ => false,
        }
    }

    /// The mouse came up at `x`, `y`: a button pressed is done when the mouse is still on
    /// it. A row pressed twice in a row takes the answer, as a double click does.
    pub fn release(&mut self, x: i32, y: i32, again: bool) -> Outcome {
        let pressed = self.pressed.take();
        let on = self.spot(x, y);
        self.hover = on;
        match pressed {
            Some(spot) if on != Some(spot) => Outcome::Changed,
            Some(Spot::Done) if !self.busy => Outcome::Done,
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

    /// Answers a key by its name: Return takes the answer and Escape leaves; in a form
    /// dialog Tab and Shift+Tab move between inputs; in a list dialog the arrows and page
    /// keys choose rows; the rest goes to the focused [`Field::key`].
    pub fn key(&mut self, key: &str) -> Outcome {
        let page = ROWS as i64 - 1;
        let chosen = self.chosen as i64;
        match key {
            "return" => {
                return if self.busy {
                    Outcome::Nothing
                } else {
                    Outcome::Done
                };
            }
            "escape" => return Outcome::Cancel,
            "tab" if !self.inputs.is_empty() => {
                self.active_input = (self.active_input + 1) % self.inputs.len();
                return Outcome::Changed;
            }
            "shift+tab" if !self.inputs.is_empty() => {
                self.active_input = (self.active_input + self.inputs.len() - 1) % self.inputs.len();
                return Outcome::Changed;
            }
            "up" if self.inputs.is_empty() => self.choose(chosen - 1),
            "down" if self.inputs.is_empty() => self.choose(chosen + 1),
            "pageup" if self.inputs.is_empty() => self.choose(chosen - page),
            "pagedown" if self.inputs.is_empty() => self.choose(chosen + page),
            _ => {
                if self.busy {
                    return Outcome::Nothing;
                }
                let field = self
                    .inputs
                    .get_mut(self.active_input)
                    .map_or(&mut self.field, |input| &mut input.field);
                let before = field.text().len();
                let was = field.text().to_string();
                if !field.key(key) {
                    return Outcome::Nothing;
                }
                return if before != field.text().len() || was != field.text() {
                    Outcome::Typed
                } else {
                    Outcome::Changed
                };
            }
        }
        Outcome::Changed
    }

    /// The listener typed `text`: it goes into the focused field.
    pub fn typed(&mut self, text: &str) -> Outcome {
        if self.busy {
            return Outcome::Nothing;
        }
        let field = self
            .inputs
            .get_mut(self.active_input)
            .map_or(&mut self.field, |input| &mut input.field);
        let was = field.text().to_string();
        field.insert(text);
        if was == field.text() {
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
