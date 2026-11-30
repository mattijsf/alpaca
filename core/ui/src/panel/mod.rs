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
//! The keys work it too ([`Panel::key`]): Tab goes through the list of pages and the rows
//! that can be set, the arrows set what has the keys, Space or Return presses it.
//!
//! Everything is in units from the panel's top left corner: a unit is a point on a screen of
//! the usual sharpness, and [`Panel::draw`] takes how many pixels one is.

mod draw;
mod palette;
mod rows;

pub use palette::Palette;
pub use rows::{Change, Kind, Outcome, Page, Row, Spot};

use crate::Rect;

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
/// The room between two groups of rows when the second has no title.
const HEAD_GAP: i32 = 18;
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
/// How much of its box's color lies over a row that is switched off, of 255.
const OFF_WASH: u8 = 150;
const VALUE_W: i32 = 56;
/// The close button where it is a button with a cross, and where it is the red dot of a Mac.
const CLOSE: i32 = 28;
const CLOSE_DOT: i32 = 12;
/// The sizes of the text.
const TEXT: f32 = 13.0;
const SMALL: f32 = 12.0;
const TITLE: f32 = 18.0;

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
    /// What the keys go to, once Tab was pressed: the list of pages, or a row. A press of
    /// the mouse takes it away again.
    focus: Option<Spot>,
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
            focus: None,
            close_left: cfg!(target_os = "macos"),
        }
    }

    /// Puts the close button at the top left, as a Mac's windows have it, or at the top
    /// right. A new panel has it where the system it is built for has it.
    pub fn set_close_left(&mut self, left: bool) {
        self.close_left = left;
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
            // the keys do not stay on a row of the page that went
            if let Some(Spot::Row(_) | Spot::Tab(_)) = self.focus {
                self.focus = Some(Spot::Tab(page));
            }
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

    /// The row of the page shown that `x`, `y` is in, when it has something to say of
    /// itself: its place and its help.
    pub fn help_at(&self, x: i32, y: i32) -> Option<(usize, &str)> {
        let rows = self.rows();
        let index = layout(rows).iter().position(|rect| inside(*rect, x, y))?;
        let help = rows[index].help.as_str();
        (!help.is_empty()).then_some((index, help))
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
        let row = &self.rows()[index];
        let hit = match &row.kind {
            _ if row.off => false,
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
        self.focus = None;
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

    /// What the keys go to: a page's name in the list, or a row; `None` until Tab is
    /// pressed, and after a press of the mouse.
    pub fn focus(&self) -> Option<Spot> {
        self.focus
    }

    /// The rows of the page shown that the keys can go to: those that can be set or
    /// pressed.
    fn stops(&self) -> Vec<usize> {
        let set = |row: &Row| !row.off && !matches!(row.kind, Kind::Heading | Kind::Text(_));
        let rows = self.rows().iter().enumerate();
        rows.filter(|(_, row)| set(row)).map(|(i, _)| i).collect()
    }

    /// Moves the keys on to the next stop, or back: the list of pages, then each row that
    /// can be set, and round again.
    fn tab(&mut self, back: bool) {
        let mut ring = vec![Spot::Tab(self.page)];
        ring.extend(self.stops().into_iter().map(Spot::Row));
        let at = self
            .focus
            .and_then(|focus| ring.iter().position(|stop| *stop == focus));
        let count = ring.len();
        let next = match (at, back) {
            (Some(at), false) => (at + 1) % count,
            (Some(at), true) => (at + count - 1) % count,
            (None, false) => 0,
            (None, true) => count - 1,
        };
        self.focus = Some(ring[next]);
    }

    /// Answers a key by its name. `tab` and `shift+tab` go through the list of pages and
    /// the rows that can be set. With the keys on the list, `up` and `down` show another
    /// page. On a row, `up` and `down` go to the row before and after, `left` and `right`
    /// set a slider a step lower or higher, a choice to the option before or after and a
    /// switch off or on, and `space` or `return` flips a switch, presses an action or asks
    /// for a choice's options. Until Tab is pressed no other key is the panel's: `None`
    /// says the key was not, and is the caller's to give to something else.
    pub fn key(&mut self, key: &str) -> Option<Outcome> {
        match (key, self.focus) {
            ("tab", _) => self.tab(false),
            ("shift+tab", _) => self.tab(true),
            ("up" | "down", Some(Spot::Tab(_))) => {
                let count = self.pages.len().max(1);
                let step = if key == "up" { count - 1 } else { 1 };
                self.page = (self.page + step) % count;
                self.focus = Some(Spot::Tab(self.page));
            }
            ("up", Some(Spot::Row(_))) => self.tab(true),
            ("down", Some(Spot::Row(_))) => self.tab(false),
            ("left" | "right" | "space" | "return", Some(Spot::Row(index))) => {
                return Some(self.set_by_key(index, key));
            }
            ("left" | "right" | "space" | "return", Some(_)) => {}
            _ => return None,
        }
        Some(Outcome::Nothing)
    }

    /// What a key does to row `index`: see [`Panel::key`].
    fn set_by_key(&self, index: usize, key: &str) -> Outcome {
        let Some(row) = self.rows().get(index) else {
            return Outcome::Nothing;
        };
        let changed = |value: String| {
            Outcome::Changed(Change {
                id: row.id.clone(),
                value,
            })
        };
        let up = key == "right";
        let press = key == "space" || key == "return";
        match &row.kind {
            Kind::Toggle(on) if press => changed(u8::from(!on).to_string()),
            Kind::Toggle(on) if *on != up => changed(u8::from(up).to_string()),
            Kind::Action if press => changed(String::new()),
            Kind::Choice { .. } if press => Outcome::Choose(index),
            Kind::Choice { value, options } => {
                let now = options.iter().position(|(_, v)| v == value).unwrap_or(0);
                let next = if up { now + 1 } else { now.wrapping_sub(1) };
                match options.get(next) {
                    Some((_, picked)) => changed(picked.clone()),
                    None => Outcome::Nothing,
                }
            }
            Kind::Slider {
                value,
                min,
                max,
                step,
                ..
            } if !press => {
                let step = (*step).max(1);
                let next = if up { value + step } else { value - step };
                let next = next.clamp(*min, *max);
                if next == *value {
                    Outcome::Nothing
                } else {
                    changed(next.to_string())
                }
            }
            _ => Outcome::Nothing,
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
}

/// Where the rows of a page are, top to bottom.
fn layout(rows: &[Row]) -> Vec<Rect> {
    let mut y = TOP + 4;
    rows.iter()
        .enumerate()
        .map(|(i, row)| {
            let h = match row.kind {
                Kind::Heading if i == 0 => HEAD_FIRST_H,
                // with no title it only parts the rows after it from those before
                Kind::Heading if row.label.is_empty() => HEAD_GAP,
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
