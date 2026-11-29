// SPDX-License-Identifier: GPL-3.0-or-later

//! A window of controls the core draws itself: pages of rows, laid out, drawn and answered
//! here, the same on every system. A shell shows its pixels as it shows a skin window's.
//!
//! The rows are of a few kinds ([`Kind`]): a heading, a toggle, a choice, a slider, an action
//! and text to read. What a row means is the app's; a panel only says which row the listener
//! set to what ([`Change`]).
//!
//! A panel looks the same under every skin: the pages listed at its left, the rows of the
//! page shown in groups at its right, light or dark as the system is ([`Palette`]). It is
//! drawn with [`crate::paint`] at the screen's own pixels, however large the skin is shown.
//!
//! Everything is in units from the panel's top left corner: a unit is a point on a screen of
//! the usual sharpness, and [`Panel::draw`] takes how many pixels one is.

use walkit::draw::Rect;

use crate::dsp::describe::json_text;
use crate::paint::{Bounds, Color, Shape, UiFonts};

/// How wide the list of pages is.
const SIDE_W: i32 = 190;
/// How wide the part with the rows is.
const CONTENT_W: i32 = 480;
/// The strip along the top, which the panel is dragged by: the close button, the panel's
/// title and the title of the page shown.
const TOP: i32 = 52;
/// The room left and right of the rows.
const PAD: i32 = 28;
/// The room under the last row.
const BOTTOM: i32 = 24;
/// The least a panel is high.
const MIN_H: i32 = 380;
/// How round the panel's corners are.
const RADIUS: i32 = 10;
/// A page's name in the list: how high, and how far one is from the next.
const ITEM_H: i32 = 30;
const ITEM_PITCH: i32 = 32;
/// The room left and right of the names.
const ITEM_PAD: i32 = 10;
/// A row's height.
const ROW_H: i32 = 38;
/// A heading's height: the first of a page stands closer to the top.
const HEAD_H: i32 = 42;
const HEAD_FIRST_H: i32 = 28;
/// The room between a group's edge and what its rows show.
const INSET: i32 = 14;
/// A choice's button.
const CHOICE_W: i32 = 170;
const CONTROL_H: i32 = 26;
/// A toggle's switch and the knob in it.
const SWITCH_W: i32 = 36;
const SWITCH_H: i32 = 20;
const KNOB: i32 = 16;
/// Where a slider's track starts in its row, and how wide its value is shown.
const TRACK_X: i32 = 160;
const VALUE_W: i32 = 56;
/// The close button where it is a button with a cross, and where it is the red dot of a Mac.
const CLOSE: i32 = 28;
const CLOSE_DOT: i32 = 12;
/// The sizes of the text.
const TEXT: f32 = 13.0;
const SMALL: f32 = 12.0;
const TITLE: f32 = 18.0;

/// One page of a panel: a title, shown in the list of pages, and its rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// The page's name.
    pub title: String,
    /// Whether what the page is about is on: its name shows a mark then.
    pub lit: bool,
    /// Its rows, top to bottom.
    pub rows: Vec<Row>,
}

/// One row of a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// What a change of the row is told by; empty for a row that cannot change.
    pub id: String,
    /// What the row says.
    pub label: String,
    /// What kind of row it is, with its value.
    pub kind: Kind,
}

/// What a row is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// A title over the rows after it.
    Heading,
    /// A switch, on or off.
    Toggle(bool),
    /// One of a list of options.
    Choice {
        /// The value of the option picked.
        value: String,
        /// The options: each a name to show and the value it stands for.
        options: Vec<(String, String)>,
    },
    /// A number in a range.
    Slider {
        /// The number.
        value: i32,
        /// The least it can be.
        min: i32,
        /// The most.
        max: i32,
        /// What it moves by.
        step: i32,
        /// What it counts, shown after the number.
        unit: String,
        /// What to show beside it in place of the number and its unit; empty for those.
        text: String,
    },
    /// A button.
    Action,
    /// Something to read.
    Text(String),
}

impl Row {
    /// The row's value as text: `1` or `0` for a toggle, an option's value for a choice, a
    /// number for a slider, the text of a text row, nothing for the rest.
    pub fn value(&self) -> String {
        match &self.kind {
            Kind::Toggle(on) => u8::from(*on).to_string(),
            Kind::Choice { value, .. } | Kind::Text(value) => value.clone(),
            Kind::Slider { value, .. } => value.to_string(),
            Kind::Heading | Kind::Action => String::new(),
        }
    }

    /// The row as JSON, for a shell that draws the rows itself: its `id`, `kind`, `label` and
    /// `value`, a choice's `options` and a slider's `min`, `max`, `step` and `unit`.
    pub fn json(&self) -> String {
        let (kind, more) = match &self.kind {
            Kind::Heading => ("heading", String::new()),
            Kind::Toggle(_) => ("toggle", String::new()),
            Kind::Choice { options, .. } => {
                let options: Vec<String> = options
                    .iter()
                    .map(|(name, value)| {
                        format!(
                            "{{\"name\":{},\"value\":{}}}",
                            json_text(name),
                            json_text(value)
                        )
                    })
                    .collect();
                ("choice", format!(",\"options\":[{}]", options.join(",")))
            }
            Kind::Slider {
                min,
                max,
                step,
                unit,
                ..
            } => (
                "slider",
                format!(
                    ",\"min\":{min},\"max\":{max},\"step\":{step},\"unit\":{}",
                    json_text(unit)
                ),
            ),
            Kind::Action => ("action", String::new()),
            Kind::Text(_) => ("text", String::new()),
        };
        format!(
            "{{\"id\":{},\"kind\":\"{kind}\",\"label\":{},\"value\":{}{more}}}",
            json_text(&self.id),
            json_text(&self.label),
            json_text(&self.value())
        )
    }
}

impl Page {
    /// The page as JSON: its `title` and its `rows`.
    pub fn json(&self) -> String {
        let rows: Vec<String> = self.rows.iter().map(Row::json).collect();
        format!(
            "{{\"title\":{},\"rows\":[{}]}}",
            json_text(&self.title),
            rows.join(",")
        )
    }
}

/// The colors a panel draws in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// The background of the page shown.
    pub window: Color,
    /// The background of the list of pages.
    pub side: Color,
    /// The background of a group of rows.
    pub card: Color,
    /// The lines between rows and around controls.
    pub line: Color,
    /// The line around the panel.
    pub edge: Color,
    /// Its text.
    pub text: Color,
    /// Text that matters less.
    pub dim: Color,
    /// A control's face, and its face with the mouse on it.
    pub control: Color,
    /// The same with the mouse on it.
    pub control_lit: Color,
    /// A slider's track and a switch that is off.
    pub track: Color,
    /// What is on or set: a switch that is on, the part of a slider's track up to its value,
    /// an action's text.
    pub accent: Color,
    /// The knob of a switch and of a slider.
    pub knob: Color,
    /// Laid over what the mouse is on.
    pub hover: Color,
    /// Laid over the page shown in the list, and over what is pressed.
    pub select: Color,
}

impl Default for Palette {
    fn default() -> Palette {
        Palette::dark()
    }
}

impl Palette {
    /// The colors for a system that shows its windows dark.
    pub const fn dark() -> Palette {
        Palette {
            window: Color::rgb(0x0020_2023),
            side: Color::rgb(0x0018_181b),
            card: Color::rgb(0x002b_2b2f),
            line: Color::rgb(0x00ff_ffff).alpha(20),
            edge: Color::rgb(0x00ff_ffff).alpha(34),
            text: Color::rgb(0x00f4_f4f5),
            dim: Color::rgb(0x00a1_a1aa),
            control: Color::rgb(0x003c_3c42),
            control_lit: Color::rgb(0x004a_4a52),
            track: Color::rgb(0x003f_3f45),
            accent: Color::rgb(0x004f_8ef7),
            knob: Color::rgb(0x00ff_ffff),
            hover: Color::rgb(0x00ff_ffff).alpha(14),
            select: Color::rgb(0x00ff_ffff).alpha(28),
        }
    }

    /// The colors for a system that shows its windows light.
    pub const fn light() -> Palette {
        Palette {
            window: Color::rgb(0x00f5_f5f7),
            side: Color::rgb(0x00ea_eaed),
            card: Color::rgb(0x00ff_ffff),
            line: Color::rgb(0).alpha(24),
            edge: Color::rgb(0).alpha(48),
            text: Color::rgb(0x001d_1d1f),
            dim: Color::rgb(0x006e_6e76),
            control: Color::rgb(0x00f1_f1f3),
            control_lit: Color::rgb(0x00e6_e6ea),
            track: Color::rgb(0x00d9_d9de),
            accent: Color::rgb(0x002f_6fed),
            knob: Color::rgb(0x00ff_ffff),
            hover: Color::rgb(0).alpha(12),
            select: Color::rgb(0).alpha(24),
        }
    }
}

/// What the listener did to a row: its id and the value it now has, as [`Row::value`] spells
/// values out. An action has no value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// The row's id.
    pub id: String,
    /// Its new value.
    pub value: String,
}

/// A part of a panel the mouse can be on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    /// The strip along the top, which the panel is dragged by.
    Title,
    /// The close button.
    Close,
    /// A page's name in the list at the side, by the page's place.
    Tab(usize),
    /// A row of the page shown, by its place: a row that can be set or pressed.
    Row(usize),
}

/// What a release of the mouse on a panel asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing the app has to do.
    Nothing,
    /// A row was set, or an action pressed.
    Changed(Change),
    /// A choice was pressed: the app shows its options and sets the one picked.
    Choose(usize),
    /// The close box was pressed.
    Close,
}

/// A window of controls.
pub struct Panel {
    /// The window's title.
    pub title: String,
    pages: Vec<Page>,
    page: usize,
    /// The colors it draws in.
    pub palette: Palette,
    /// Where the mouse went down, while it is down.
    pressed: Option<Spot>,
    /// The spot under the mouse with no button down.
    hover: Option<Spot>,
    /// A slider's value while it is dragged, by its row: shown in place of the row's own.
    dragged: Option<(usize, i32)>,
    /// Whether the close button is the red dot at the top left, as a Mac's windows have it;
    /// else a cross at the top right.
    close_left: bool,
}

impl Panel {
    /// A panel titled `title` with `pages`, its first page shown.
    pub fn new(title: &str, pages: Vec<Page>, palette: Palette) -> Panel {
        Panel {
            title: title.to_string(),
            pages,
            page: 0,
            palette,
            pressed: None,
            hover: None,
            dragged: None,
            close_left: cfg!(target_os = "macos"),
        }
    }

    /// Gives the panel its pages anew, as their values are now. The page shown stays shown.
    pub fn set_pages(&mut self, pages: Vec<Page>) {
        self.pages = pages;
        self.page = self.page.min(self.pages.len().saturating_sub(1));
    }

    /// The pages.
    pub fn pages(&self) -> &[Page] {
        &self.pages
    }

    /// The place of the page shown.
    pub fn page(&self) -> usize {
        self.page
    }

    /// Shows the page at `page`.
    pub fn show_page(&mut self, page: usize) {
        if page < self.pages.len() {
            self.page = page;
        }
    }

    /// The panel's size: as high as its longest page and its list of pages need.
    pub fn size(&self) -> (i32, i32) {
        let rows = self
            .pages
            .iter()
            .filter_map(|page| layout(&page.rows).last().map(Rect::bottom))
            .max()
            .unwrap_or(0);
        let list = TOP + self.pages.len() as i32 * ITEM_PITCH;
        let h = (rows + BOTTOM).max(list + ITEM_PAD).max(MIN_H);
        (SIDE_W + CONTENT_W, h)
    }

    /// The panel's size in pixels where a unit is `scale` pixels.
    pub fn pixels(&self, scale: f32) -> (i32, i32) {
        let (w, h) = self.size();
        (
            (w as f32 * scale).round() as i32,
            (h as f32 * scale).round() as i32,
        )
    }

    fn rows(&self) -> &[Row] {
        self.pages.get(self.page).map_or(&[], |p| &p.rows)
    }

    /// Where row `index` of the page shown is.
    pub fn row_rect(&self, index: usize) -> Rect {
        layout(self.rows())
            .get(index)
            .copied()
            .unwrap_or(Rect::new(0, 0, 0, 0))
    }

    /// Where the name of page `index` is in the list at the side.
    pub fn tab_rect(&self, index: usize) -> Rect {
        Rect::new(
            ITEM_PAD,
            TOP + index as i32 * ITEM_PITCH,
            SIDE_W - 2 * ITEM_PAD,
            ITEM_H,
        )
    }

    /// Where the close button is.
    pub fn close_rect(&self) -> Rect {
        if self.close_left {
            Rect::new(18, (TOP - CLOSE_DOT) / 2, CLOSE_DOT, CLOSE_DOT)
        } else {
            Rect::new(self.size().0 - 12 - CLOSE, 12, CLOSE, CLOSE)
        }
    }

    /// A slider's track in its row `row`: its value runs from the left end to the right.
    pub fn track(&self, row: Rect) -> Rect {
        let left = row.left + TRACK_X;
        Rect::new(
            left,
            row.top,
            row.right() - INSET - VALUE_W - 14 - left,
            row.height,
        )
    }

    /// A choice's button in its row `row`.
    fn choice_rect(row: Rect) -> Rect {
        Rect::new(
            row.right() - INSET - CHOICE_W,
            row.top + (row.height - CONTROL_H) / 2,
            CHOICE_W,
            CONTROL_H,
        )
    }

    /// The part of the panel at `x`, `y` that answers the mouse; `None` for the rest.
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
        if x < SIDE_W {
            return (0..self.pages.len())
                .find(|i| inside(self.tab_rect(*i), x, y))
                .map(Spot::Tab);
        }
        let rects = layout(self.rows());
        let index = rects.iter().position(|rect| inside(*rect, x, y))?;
        let rect = rects[index];
        let hit = match &self.rows()[index].kind {
            Kind::Heading | Kind::Text(_) => false,
            Kind::Toggle(_) | Kind::Action => true,
            Kind::Choice { .. } => inside(Panel::choice_rect(rect), x, y),
            Kind::Slider { .. } => {
                let track = self.track(rect);
                x >= track.left - KNOB / 2 && x < track.right() + KNOB / 2
            }
        };
        hit.then_some(Spot::Row(index))
    }

    /// The mouse moved to `x`, `y` with no button down. True when what the panel shows changed.
    pub fn hover(&mut self, x: i32, y: i32) -> bool {
        let spot = self.spot(x, y);
        let changed = spot != self.hover;
        self.hover = spot;
        changed
    }

    /// The mouse left the panel.
    pub fn leave(&mut self) -> bool {
        let changed = self.hover.is_some();
        self.hover = None;
        changed
    }

    /// The mouse went down at `x`, `y`. Gives the spot it went down on.
    pub fn press(&mut self, x: i32, y: i32) -> Option<Spot> {
        self.pressed = self.spot(x, y);
        self.pressed
    }

    /// The mouse moved to `x`, `y` with the button down, or went down there: a slider
    /// pressed follows it, and says what it is set to now when that changed.
    pub fn drag(&mut self, x: i32, _y: i32) -> Option<Change> {
        let Some(Spot::Row(index)) = self.pressed else {
            return None;
        };
        let row = self.rows().get(index)?;
        let Kind::Slider { min, max, step, .. } = &row.kind else {
            return None;
        };
        let track = self.track(self.row_rect(index));
        let span = (track.width - 1).max(1);
        let part = (x - track.left).clamp(0, span);
        let step = (*step).max(1);
        // the nearest step
        let raw = *min + ((max - min) * part + span / 2) / span;
        let value = (*min + ((raw - min + step / 2) / step) * step).clamp(*min, *max);
        let before = self.dragged.map_or(row.value(), |(_, v)| v.to_string());
        let change = (before != value.to_string()).then(|| Change {
            id: row.id.clone(),
            value: value.to_string(),
        });
        self.dragged = Some((index, value));
        change
    }

    /// The mouse came up at `x`, `y`: what was pressed is done when the mouse is still on it.
    pub fn release(&mut self, x: i32, y: i32) -> Outcome {
        let pressed = self.pressed.take();
        let dragged = self.dragged.take();
        let on = self.spot(x, y);
        self.hover = on;
        let Some(spot) = pressed else {
            return Outcome::Nothing;
        };
        // a slider was set as it was dragged, wherever the mouse came up
        if matches!(spot, Spot::Row(_)) && dragged.is_some() {
            return Outcome::Nothing;
        }
        if on != Some(spot) {
            return Outcome::Nothing;
        }
        match spot {
            Spot::Title => Outcome::Nothing,
            Spot::Close => Outcome::Close,
            Spot::Tab(page) => {
                self.show_page(page);
                Outcome::Nothing
            }
            Spot::Row(index) => match self.rows().get(index) {
                Some(row) => match &row.kind {
                    Kind::Toggle(on) => Outcome::Changed(Change {
                        id: row.id.clone(),
                        value: u8::from(!on).to_string(),
                    }),
                    Kind::Action => Outcome::Changed(Change {
                        id: row.id.clone(),
                        value: String::new(),
                    }),
                    Kind::Choice { .. } => Outcome::Choose(index),
                    _ => Outcome::Nothing,
                },
                None => Outcome::Nothing,
            },
        }
    }

    /// The row at `index` of the page shown.
    pub fn row(&self, index: usize) -> Option<&Row> {
        self.rows().get(index)
    }

    /// Whether `spot` is under the mouse, or held by it.
    fn over(&self, spot: Spot) -> bool {
        match self.pressed {
            Some(pressed) => pressed == spot && self.hover == Some(spot),
            None => self.hover == Some(spot),
        }
    }

    /// What the panel shows now, as shapes for a canvas of [`Panel::pixels`] at `scale`
    /// pixels a unit. `active` says whether it is the window the keys go to: its title shows
    /// it. The page shown always gives as many shapes, whatever the mouse is on, so that
    /// only what changed is drawn again ([`crate::paint::damage`]).
    pub fn draw(&self, fonts: &mut UiFonts, active: bool, scale: f32) -> Vec<Shape> {
        let p = self.palette;
        let (w, h) = self.size();
        let (w, h) = (w as f32, h as f32);
        let (side, radius) = (SIDE_W as f32, RADIUS as f32);
        let mut out = Pen {
            shapes: Vec::new(),
            fonts,
            scale,
        };
        // the page, with the list of pages over its left part
        out.fill(0.0, 0.0, w, h, radius, p.window);
        out.fill(0.0, 0.0, side + radius, h, radius, p.side);
        out.fill(side, 0.0, radius, h, 0.0, p.window);
        out.hair(side, 0.0, 0.0, h, p.line);

        self.draw_close(&mut out, active);
        let top = TOP as f32 / 2.0;
        let title_x = if self.close_left { 40.0 } else { 18.0 };
        let title = if active { p.text } else { p.dim };
        let room = side - title_x - 8.0;
        out.text(
            &self.title,
            title_x,
            top,
            SMALL,
            true,
            title,
            room,
            Cut::End,
        );
        if let Some(page) = self.pages.get(self.page) {
            let x = side + PAD as f32 + 2.0;
            let room = CONTENT_W as f32 - 2.0 * PAD as f32 - CLOSE as f32;
            out.text(
                &page.title,
                x,
                top + 1.0,
                TITLE,
                true,
                p.text,
                room,
                Cut::End,
            );
        }

        // the pages' names: the one shown is marked, and one whose page is on has a dot
        for (i, page) in self.pages.iter().enumerate() {
            let r = self.tab_rect(i);
            let shown = i == self.page;
            let over = self.over(Spot::Tab(i));
            let back = match (shown, over) {
                (true, _) => p.select,
                (false, true) => p.hover,
                (false, false) => Color(0),
            };
            let (x, y) = (r.left as f32, r.top as f32);
            let (rw, rh) = (r.width as f32, r.height as f32);
            out.fill(x, y, rw, rh, 7.0, back);
            let color = if shown || over { p.text } else { p.dim };
            let cy = y + rh / 2.0;
            out.text(
                &page.title,
                x + 10.0,
                cy,
                TEXT,
                false,
                color,
                rw - 34.0,
                Cut::End,
            );
            let dot = if page.lit { p.accent } else { Color(0) };
            out.fill(x + rw - 17.0, cy - 3.0, 6.0, 6.0, 3.0, dot);
        }

        // the rows, in groups: the rows between two headings share a box
        let rows = self.rows();
        let rects = layout(rows);
        let mut at = 0;
        while at < rows.len() {
            if rows[at].kind == Kind::Heading {
                at += 1;
                continue;
            }
            let end = (at..rows.len())
                .find(|i| rows[*i].kind == Kind::Heading)
                .unwrap_or(rows.len());
            let (first, last) = (rects[at], rects[end - 1]);
            let (x, y) = (first.left as f32, first.top as f32);
            let (cw, ch) = (first.width as f32, (last.bottom() - first.top) as f32);
            out.fill(x, y, cw, ch, 9.0, p.card);
            out.ring(x, y, cw, ch, 9.0, p.line);
            for r in &rects[at + 1..end] {
                let (x, w) = ((r.left + INSET) as f32, (r.width - INSET) as f32);
                out.hair(x, r.top as f32, w, 0.0, p.line);
            }
            at = end;
        }
        for (i, row) in rows.iter().enumerate() {
            self.draw_row(&mut out, i, row, rects[i]);
        }
        // the line around the panel, over all of it
        out.ring(0.0, 0.0, w, h, radius, p.edge);
        out.shapes
    }

    fn draw_close(&self, out: &mut Pen, active: bool) {
        let p = self.palette;
        let r = self.close_rect();
        let over = self.over(Spot::Close);
        let (x, y, size) = (r.left as f32, r.top as f32, r.width as f32);
        let (cx, cy) = (x + size / 2.0, y + size / 2.0);
        let (back, cross, reach, width) = if self.close_left {
            // a Mac's red dot, gray on a window behind; the cross shows under the mouse
            let dot = if active || over {
                Color::rgb(0x00ff_5f57)
            } else {
                p.control_lit
            };
            let cross = if over {
                Color::rgb(0).alpha(150)
            } else {
                Color(0)
            };
            (dot, cross, 2.3, 1.2)
        } else {
            let back = if over { p.control_lit } else { Color(0) };
            (back, if over { p.text } else { p.dim }, 4.5, 1.3)
        };
        let round = if self.close_left { size / 2.0 } else { 7.0 };
        out.fill(x, y, size, size, round, back);
        out.line(
            &[(cx - reach, cy - reach), (cx + reach, cy + reach)],
            width,
            cross,
        );
        out.line(
            &[(cx + reach, cy - reach), (cx - reach, cy + reach)],
            width,
            cross,
        );
    }

    fn draw_row(&self, out: &mut Pen, index: usize, row: &Row, rect: Rect) {
        let p = self.palette;
        let lit = self.over(Spot::Row(index));
        let held = self.pressed == Some(Spot::Row(index)) && lit;
        let (left, right) = (rect.left as f32, rect.right() as f32);
        let (top, height) = (rect.top as f32, rect.height as f32);
        let inset = INSET as f32;
        let cy = top + height / 2.0;
        let label_x = left + inset;
        match &row.kind {
            Kind::Heading => {
                let room = rect.width as f32 - 4.0;
                let y = top + height - 12.0;
                out.text(
                    &row.label,
                    left + 2.0,
                    y,
                    SMALL,
                    true,
                    p.dim,
                    room,
                    Cut::End,
                );
            }
            Kind::Toggle(on) => {
                let (sw, sh, knob) = (SWITCH_W as f32, SWITCH_H as f32, KNOB as f32);
                let room = rect.width as f32 - 2.0 * inset - sw - 12.0;
                out.text(&row.label, label_x, cy, TEXT, false, p.text, room, Cut::End);
                // while it is held it shows what letting go sets it to
                let on = *on != held;
                let x = right - inset - sw;
                let back = match (on, lit) {
                    (true, _) => p.accent,
                    (false, true) => p.control_lit,
                    (false, false) => p.track,
                };
                out.fill(x, cy - sh / 2.0, sw, sh, sh / 2.0, back);
                let gap = (sh - knob) / 2.0;
                let kx = if on { x + sw - knob - gap } else { x + gap };
                out.knob(kx, cy - knob / 2.0, knob, p.knob);
            }
            Kind::Choice { value, options } => {
                let c = Panel::choice_rect(rect);
                let room = (c.left - rect.left) as f32 - inset - 12.0;
                out.text(&row.label, label_x, cy, TEXT, false, p.text, room, Cut::End);
                let (x, y) = (c.left as f32, c.top as f32);
                let (cw, ch) = (c.width as f32, c.height as f32);
                let back = if lit { p.control_lit } else { p.control };
                out.fill(x, y, cw, ch, 7.0, back);
                out.ring(x, y, cw, ch, 7.0, p.line);
                // a value that is none of the options shows as it is
                let name = options
                    .iter()
                    .find(|(_, v)| v == value)
                    .map_or(value.as_str(), |(name, _)| name.as_str());
                out.text(name, x + 10.0, cy, TEXT, false, p.text, cw - 36.0, Cut::End);
                // an arrow up over an arrow down
                let ax = x + cw - 14.0;
                for way in [-1.0, 1.0] {
                    let points = [
                        (ax - 3.5, cy + way * 2.5),
                        (ax, cy + way * 6.0),
                        (ax + 3.5, cy + way * 2.5),
                    ];
                    out.line(&points, 1.4, p.dim);
                }
            }
            Kind::Slider {
                value,
                min,
                max,
                unit,
                text,
                ..
            } => {
                let room = TRACK_X as f32 - inset - 10.0;
                out.text(&row.label, label_x, cy, TEXT, false, p.text, room, Cut::End);
                let moving = matches!(self.dragged, Some((dragged, _)) if dragged == index);
                let value = match self.dragged {
                    Some((dragged, value)) if dragged == index => value,
                    _ => *value,
                };
                let track = self.track(rect);
                let (x, tw) = (track.left as f32, track.width as f32);
                let span = (max - min).max(1);
                let part = (value - min).clamp(0, span) as f32 / span as f32;
                let at = x + (tw - 1.0) * part;
                out.fill(x, cy - 2.0, tw, 4.0, 2.0, p.track);
                out.fill(x, cy - 2.0, at - x, 4.0, 2.0, p.accent);
                let knob = KNOB as f32 + if moving || lit { 2.0 } else { 0.0 };
                out.knob(at - knob / 2.0, cy - knob / 2.0, knob, p.knob);
                let said = if text.is_empty() {
                    format!("{value}{unit}")
                } else {
                    text.clone()
                };
                let room = VALUE_W as f32;
                out.text_right(&said, right - inset, cy, SMALL, p.dim, room);
            }
            Kind::Action => {
                let back = match (held, lit) {
                    (true, _) => p.select,
                    (false, true) => p.hover,
                    (false, false) => Color(0),
                };
                let w = rect.width as f32;
                out.fill(left + 4.0, top + 4.0, w - 8.0, height - 8.0, 6.0, back);
                let room = w - 2.0 * inset;
                out.text(
                    &row.label,
                    label_x,
                    cy,
                    TEXT,
                    false,
                    p.accent,
                    room,
                    Cut::End,
                );
            }
            Kind::Text(value) => {
                let label = out.width(&row.label, TEXT, false);
                let room = rect.width as f32 - 2.0 * inset;
                out.text(&row.label, label_x, cy, TEXT, false, p.text, room, Cut::End);
                // a long path shows its end
                out.text_right(value, right - inset, cy, TEXT, p.dim, room - label - 16.0);
            }
        }
    }
}

/// Where the rows of a page are, top to bottom.
fn layout(rows: &[Row]) -> Vec<Rect> {
    let mut y = TOP + 4;
    rows.iter()
        .enumerate()
        .map(|(i, row)| {
            let h = match row.kind {
                Kind::Heading if i == 0 => HEAD_FIRST_H,
                Kind::Heading => HEAD_H,
                _ => ROW_H,
            };
            // a page that starts with no heading leaves the room of one
            if i == 0 && row.kind != Kind::Heading {
                y += 8;
            }
            let rect = Rect::new(SIDE_W + PAD, y, CONTENT_W - 2 * PAD, h);
            y += h;
            rect
        })
        .collect()
}

fn inside(rect: Rect, x: i32, y: i32) -> bool {
    x >= rect.left && x < rect.right() && y >= rect.top && y < rect.bottom()
}

/// Which end of a text that does not fit is left out.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Cut {
    /// Its end.
    End,
    /// Its start: for a path, whose end says most.
    Start,
}

/// Collects a panel's shapes: takes places in units and gives them in pixels, with the fonts
/// to measure text by.
struct Pen<'a> {
    shapes: Vec<Shape>,
    fonts: &'a mut UiFonts,
    scale: f32,
}

impl Pen<'_> {
    /// A place in units as a whole pixel: edges are sharp at any scale.
    fn px(&self, v: f32) -> f32 {
        (v * self.scale).round()
    }

    fn bounds(&self, x: f32, y: f32, w: f32, h: f32) -> Bounds {
        let (left, top) = (self.px(x), self.px(y));
        Bounds::new(left, top, self.px(x + w) - left, self.px(y + h) - top)
    }

    fn fill(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color) {
        self.shapes.push(Shape::Box {
            at: self.bounds(x, y, w, h),
            radius: radius * self.scale,
            color,
        });
    }

    /// A line of one pixel along the inside of a box's edge.
    fn ring(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color) {
        self.shapes.push(Shape::Ring {
            at: self.bounds(x, y, w, h),
            radius: radius * self.scale,
            width: 1.0,
            color,
        });
    }

    /// A line of one pixel from `x`, `y`: `w` to the right, or `h` down.
    fn hair(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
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

    fn line(&mut self, points: &[(f32, f32)], width: f32, color: Color) {
        let s = self.scale;
        self.shapes.push(Shape::Line {
            points: points.iter().map(|(x, y)| (x * s, y * s)).collect(),
            width: width * s,
            color,
        });
    }

    /// A round knob of `size` at `x`, `y`, with its shadow under it and a line round it.
    fn knob(&mut self, x: f32, y: f32, size: f32, color: Color) {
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
    fn width(&mut self, text: &str, size: f32, bold: bool) -> f32 {
        self.fonts.width(text, size * self.scale, bold) as f32 / self.scale
    }

    /// `text` from `x` to the right, the middle of its capitals at `cy`, in at most `room`.
    #[allow(clippy::too_many_arguments)]
    fn text(
        &mut self,
        text: &str,
        x: f32,
        cy: f32,
        size: f32,
        bold: bool,
        color: Color,
        room: f32,
        cut: Cut,
    ) {
        self.write(text, x, cy, size, bold, color, room, cut, false);
    }

    /// `text` ending at `x`, in at most `room`; what does not fit is cut from its start.
    fn text_right(&mut self, text: &str, x: f32, cy: f32, size: f32, color: Color, room: f32) {
        self.write(text, x, cy, size, false, color, room, Cut::Start, true);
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
    ) {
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
