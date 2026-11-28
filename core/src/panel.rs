// SPDX-License-Identifier: GPL-3.0-or-later

//! A window of controls the core draws itself: pages of rows, laid out, drawn and answered
//! here, the same on every system. A shell shows its pixels as it shows a skin window's.
//!
//! The rows are of a few kinds ([`Kind`]): a heading, a toggle, a choice, a slider, an action
//! and text to read. What a row means is the app's; a panel only says which row the listener
//! set to what ([`Change`]). It draws with the engine's draw commands, which
//! [`render`](crate::render) turns into pixels with the fonts every skin has, and takes its
//! colors from the skin worn ([`Palette`]).
//!
//! Everything is in layout pixels from the panel's top left corner.

use walkit::classic::genex::{GenexColor, GENEX_COLORS};
use walkit::draw::{Align, DrawCmd, FontDef, Rect, Rgb, TextCmd, VAlign};
use walkit::truetype::{em, Style};

use crate::dsp::describe::json_text;
use crate::host::Assets;

/// How wide a panel's rows are.
pub const WIDTH: i32 = 300;
/// How wide the list of pages is, for a panel that names its pages at its side.
const SIDE_W: i32 = 130;
/// The room over the first row of such a panel.
const SIDE_TOP: i32 = 6;
/// The title strip's height.
const TITLE_H: i32 = 16;
/// The row of tabs under it.
const TABS_H: i32 = 20;
/// A row's height.
const ROW_H: i32 = 20;
/// The room left and right of the rows, and under the last one.
const PAD: i32 = 10;
/// Where a row's control starts, for a row with its label at the left.
const CONTROL_X: i32 = 140;
/// The font size, as a skin gives one: drawn at three quarters of it, 11 pixels.
const FONT_SIZE: i32 = 15;
/// How wide a slider's value is shown.
const VALUE_W: i32 = 52;

/// One page of a panel: a title, shown as its tab, and its rows.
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
    /// The panel's background.
    pub window: Rgb,
    /// Its text.
    pub text: Rgb,
    /// Text that matters less, and the lines between things.
    pub dim: Rgb,
    /// The inside of a box that holds a value: a toggle, a choice, a slider's track.
    pub field: Rgb,
    /// The text in such a box.
    pub field_text: Rgb,
    /// What is on or picked: a toggle's mark, the tab shown, a slider's thumb.
    pub mark: Rgb,
    /// A button's face.
    pub button: Rgb,
    /// A button's text.
    pub button_text: Rgb,
}

impl Default for Palette {
    /// The colors Winamp's media library has where a skin names none.
    fn default() -> Palette {
        Palette {
            window: Rgb(0x0024_243c),
            text: Rgb(0x00ff_ffff),
            dim: Rgb(0x0084_94a5),
            field: Rgb(0),
            field_text: Rgb(0x0000_ff00),
            mark: Rgb(0x0000_ff00),
            button: Rgb(0x0048_4878),
            button_text: Rgb(0x00ff_ffff),
        }
    }
}

impl Palette {
    /// The colors a classic skin's `genex.bmp` gives the windows drawn inside its frames, as
    /// Winamp's media library and its plug-ins take them: a button has the face and the text
    /// of a list's header.
    pub fn of_genex(colors: &[Rgb; GENEX_COLORS]) -> Palette {
        let at = |color: GenexColor| colors[color as usize];
        Palette {
            window: at(GenexColor::WindowBg),
            text: at(GenexColor::WindowFg),
            dim: at(GenexColor::Hilite),
            field: at(GenexColor::ItemBg),
            field_text: at(GenexColor::ItemFg),
            mark: at(GenexColor::ItemFg),
            button: at(GenexColor::ListHeaderBg),
            button_text: at(GenexColor::ListHeaderFont),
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
    /// The title strip, which the panel is dragged by.
    Title,
    /// The close box in the title strip.
    Close,
    /// A page's tab, by the page's place.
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
    /// Whether the pages are named down the left side, not as tabs across the top: for more
    /// pages than a row of tabs holds.
    side: bool,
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
            side: false,
        }
    }

    /// The same with its pages named down the left side, as Winamp's preferences name
    /// theirs, for more pages than a row of tabs holds.
    pub fn with_side(title: &str, pages: Vec<Page>, palette: Palette) -> Panel {
        Panel {
            side: true,
            ..Panel::new(title, pages, palette)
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

    /// Where the rows start across: past the list of pages, when that is at the side.
    fn left(&self) -> i32 {
        if self.side {
            SIDE_W
        } else {
            0
        }
    }

    /// Where the first row starts down: under the title and the tabs.
    fn top(&self) -> i32 {
        TITLE_H + if self.side { SIDE_TOP } else { TABS_H }
    }

    /// The panel's size: wide enough for a row, as high as its longest page.
    pub fn size(&self) -> (i32, i32) {
        let mut rows = self.pages.iter().map(|p| p.rows.len()).max().unwrap_or(0);
        if self.side {
            rows = rows.max(self.pages.len());
        }
        (self.left() + WIDTH, self.top() + rows as i32 * ROW_H + PAD)
    }

    fn rows(&self) -> &[Row] {
        self.pages.get(self.page).map_or(&[], |p| &p.rows)
    }

    /// Where row `index` of a page is.
    pub fn row_rect(&self, index: usize) -> Rect {
        Rect::new(
            self.left() + PAD,
            self.top() + index as i32 * ROW_H,
            WIDTH - 2 * PAD,
            ROW_H,
        )
    }

    /// Where a row's control starts, for a row with its label at the left.
    fn control_x(&self) -> i32 {
        self.left() + CONTROL_X
    }

    /// Where the name of page `index` is: one of the tabs, which share the width, or a line
    /// of the list at the side.
    pub fn tab_rect(&self, index: usize) -> Rect {
        let i = index as i32;
        if self.side {
            return Rect::new(1, self.top() + i * ROW_H, SIDE_W - 2, ROW_H);
        }
        let count = self.pages.len().max(1) as i32;
        let left = |i: i32| PAD + (WIDTH - 2 * PAD) * i / count;
        Rect::new(left(i), TITLE_H, left(i + 1) - left(i), TABS_H)
    }

    /// Where the close box is.
    pub fn close_rect(&self) -> Rect {
        Rect::new(self.size().0 - 13, 3, 9, 9)
    }

    /// A slider's track in its row `row`: its value runs from the left end to the right.
    pub fn track(&self, row: Rect) -> Rect {
        let x = self.control_x();
        Rect::new(x, row.top, row.right() - VALUE_W - x, ROW_H)
    }

    /// The part of the panel at `x`, `y` that answers the mouse; `None` for the rest.
    pub fn spot(&self, x: i32, y: i32) -> Option<Spot> {
        let (w, h) = self.size();
        if x < 0 || y < 0 || x >= w || y >= h {
            return None;
        }
        if y < TITLE_H {
            return Some(if inside(self.close_rect(), x, y) {
                Spot::Close
            } else {
                Spot::Title
            });
        }
        if y < self.top() || x < self.left() {
            return (0..self.pages.len())
                .find(|i| inside(self.tab_rect(*i), x, y))
                .map(Spot::Tab);
        }
        let index = ((y - self.top()) / ROW_H) as usize;
        let row = self.rows().get(index)?;
        let rect = self.row_rect(index);
        let hit = match &row.kind {
            Kind::Heading | Kind::Text(_) => false,
            Kind::Toggle(_) => inside(rect, x, y),
            Kind::Choice { .. } | Kind::Slider { .. } => {
                x >= self.control_x() - 4 && x < rect.right()
            }
            Kind::Action => x >= rect.left && x < rect.right(),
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

    /// What the panel shows now, as draw commands for a window of [`Panel::size`]. `active`
    /// says whether it is the window the keys go to: its title shows it.
    pub fn draw(&self, assets: &mut Assets, active: bool) -> Vec<DrawCmd> {
        let p = self.palette;
        let (w, h) = self.size();
        let mut out = Pen {
            cmds: Vec::new(),
            assets,
        };
        out.fill(Rect::new(0, 0, w, h), p.window);
        // the frame: a line all round, and the title strip
        out.frame(Rect::new(0, 0, w, h), p.dim);
        out.fill(Rect::new(1, 1, w - 2, TITLE_H - 1), p.field);
        let title = if active { p.field_text } else { p.dim };
        out.text(
            &self.title,
            Rect::new(PAD, 1, w - 2 * PAD, TITLE_H - 1),
            Align::Center,
            title,
            true,
        );
        let close = self.close_rect();
        let lit = self.over(Spot::Close);
        out.cross(close, if lit { p.field_text } else { p.dim });
        out.fill(Rect::new(1, TITLE_H, w - 2, 1), p.dim);
        // the pages' names: the one shown is marked, and one whose page is on has a mark
        for (i, page) in self.pages.iter().enumerate() {
            let rect = self.tab_rect(i);
            let shown = i == self.page;
            let over = self.over(Spot::Tab(i));
            if self.side {
                if shown {
                    out.fill(rect, p.field);
                }
                let color = match (shown, over) {
                    (true, _) => p.field_text,
                    (false, true) => p.text,
                    (false, false) => p.dim,
                };
                let name = Rect::new(rect.left + 7, rect.top, rect.width - 20, rect.height);
                out.text(&page.title, name, Align::Left, color, false);
                if page.lit {
                    let mark = Rect::new(rect.right() - 10, rect.top + ROW_H / 2 - 2, 5, 5);
                    out.fill(mark, p.mark);
                }
            } else {
                let color = if shown || over { p.text } else { p.dim };
                out.text(&page.title, rect, Align::Center, color, shown);
                if shown {
                    let line = Rect::new(rect.left + 4, rect.bottom() - 3, rect.width - 8, 1);
                    out.fill(line, p.mark);
                }
            }
        }
        if self.side {
            out.fill(
                Rect::new(SIDE_W - 1, TITLE_H + 1, 1, h - TITLE_H - 2),
                p.dim,
            );
        } else {
            out.fill(Rect::new(PAD, TITLE_H + TABS_H - 1, w - 2 * PAD, 1), p.dim);
        }
        for (i, row) in self.rows().iter().enumerate() {
            self.draw_row(&mut out, i, row);
        }
        out.cmds
    }

    /// Whether `spot` is under the mouse, or held by it.
    fn over(&self, spot: Spot) -> bool {
        match self.pressed {
            Some(pressed) => pressed == spot && self.hover == Some(spot),
            None => self.hover == Some(spot),
        }
    }

    fn draw_row(&self, out: &mut Pen, index: usize, row: &Row) {
        let p = self.palette;
        let rect = self.row_rect(index);
        let control = self.control_x();
        let lit = self.over(Spot::Row(index));
        let held = self.pressed == Some(Spot::Row(index)) && lit;
        let label = Rect::new(rect.left, rect.top, control - rect.left - 6, ROW_H);
        match &row.kind {
            Kind::Heading => {
                out.text(&row.label, rect, Align::Left, p.field_text, true);
                let width = out.width(&row.label, true);
                let line = Rect::new(
                    rect.left + width + 6,
                    rect.top + ROW_H / 2,
                    rect.width - width - 6,
                    1,
                );
                out.fill(line, p.dim);
            }
            Kind::Toggle(on) => {
                let b = Rect::new(rect.left, rect.top + 4, 11, 11);
                out.fill(b, p.field);
                out.frame(b, if lit { p.text } else { p.dim });
                if *on != held {
                    out.fill(Rect::new(b.left + 3, b.top + 3, 5, 5), p.mark);
                }
                let text = Rect::new(rect.left + 17, rect.top, rect.width - 17, ROW_H);
                out.text(&row.label, text, Align::Left, p.text, false);
            }
            Kind::Choice { value, options } => {
                out.text(&row.label, label, Align::Left, p.text, false);
                let b = Rect::new(control, rect.top + 2, rect.right() - control, ROW_H - 4);
                out.fill(b, p.field);
                out.frame(b, if lit { p.text } else { p.dim });
                // a value that is none of the options shows as it is
                let name = options
                    .iter()
                    .find(|(_, v)| v == value)
                    .map_or(value.as_str(), |(name, _)| name.as_str());
                let text = Rect::new(b.left + 5, b.top, b.width - 20, b.height);
                out.text(name, text, Align::Left, p.field_text, false);
                // an arrow down: three lines, each shorter than the one over it
                let (ax, ay) = (b.right() - 11, b.top + b.height / 2 - 1);
                for i in 0..3 {
                    out.fill(Rect::new(ax + i, ay + i, 5 - 2 * i, 1), p.field_text);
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
                out.text(&row.label, label, Align::Left, p.text, false);
                let value = match self.dragged {
                    Some((dragged, value)) if dragged == index => value,
                    _ => *value,
                };
                let track = self.track(rect);
                let line = Rect::new(track.left, rect.top + ROW_H / 2 - 1, track.width, 3);
                out.fill(line, p.field);
                out.frame(line, p.dim);
                let span = (max - min).max(1);
                let at = track.left + (track.width - 7) * (value - min).clamp(0, span) / span;
                let thumb = Rect::new(at, rect.top + 4, 7, 12);
                out.fill(thumb, p.mark);
                out.frame(thumb, if lit { p.text } else { p.dim });
                let shown = Rect::new(rect.right() - VALUE_W, rect.top, VALUE_W, ROW_H);
                let said = if text.is_empty() {
                    format!("{value}{unit}")
                } else {
                    text.clone()
                };
                out.text(&said, shown, Align::Right, p.text, false);
            }
            Kind::Action => {
                let width = out.width(&row.label, false) + 18;
                let b = Rect::new(rect.left, rect.top + 2, width.min(rect.width), ROW_H - 4);
                out.fill(b, if held { p.field } else { p.button });
                out.frame(b, if lit { p.text } else { p.dim });
                out.text(&row.label, b, Align::Center, p.button_text, false);
            }
            Kind::Text(value) => {
                out.text(&row.label, label, Align::Left, p.text, false);
                // a long path shows its end
                let text = Rect::new(control, rect.top, rect.right() - control, ROW_H);
                let fits = out.width(value, false) <= text.width;
                let align = if fits { Align::Left } else { Align::Right };
                out.text(value, text, align, p.dim, false);
            }
        }
    }
}

fn inside(rect: Rect, x: i32, y: i32) -> bool {
    x >= rect.left && x < rect.right() && y >= rect.top && y < rect.bottom()
}

/// Collects a panel's draw commands, with the fonts to measure text by.
struct Pen<'a> {
    cmds: Vec<DrawCmd>,
    assets: &'a mut Assets,
}

impl Pen<'_> {
    fn fill(&mut self, rect: Rect, color: Rgb) {
        if rect.width > 0 && rect.height > 0 {
            self.cmds.push(DrawCmd::Fill {
                rect,
                color,
                alpha: 255,
            });
        }
    }

    /// A line of one pixel all round `rect`, inside it.
    fn frame(&mut self, rect: Rect, color: Rgb) {
        let Rect {
            left,
            top,
            width,
            height,
        } = rect;
        self.fill(Rect::new(left, top, width, 1), color);
        self.fill(Rect::new(left, top + height - 1, width, 1), color);
        self.fill(Rect::new(left, top + 1, 1, height - 2), color);
        self.fill(Rect::new(left + width - 1, top + 1, 1, height - 2), color);
    }

    /// A cross from corner to corner of `rect`, which is square.
    fn cross(&mut self, rect: Rect, color: Rgb) {
        for i in 1..rect.width - 1 {
            self.fill(Rect::new(rect.left + i, rect.top + i, 1, 1), color);
            let other = rect.left + rect.width - 1 - i;
            if other != rect.left + i {
                self.fill(Rect::new(other, rect.top + i, 1, 1), color);
            }
        }
    }

    /// How wide `text` draws.
    fn width(&mut self, text: &str, bold: bool) -> i32 {
        let Some(face) = self.assets.face(Some(&font()), bold, Style::Classic) else {
            return 0;
        };
        let px = em(Style::Classic, FONT_SIZE);
        face.font
            .width(text, Style::Classic, px, i32::from(face.fake_bold))
    }

    /// `text` in `rect`, in the middle of its height.
    fn text(&mut self, text: &str, rect: Rect, align: Align, color: Rgb, bold: bool) {
        if text.is_empty() || rect.width <= 0 {
            return;
        }
        let Some(face) = self.assets.face(Some(&font()), bold, Style::Classic) else {
            return;
        };
        let px = em(Style::Classic, FONT_SIZE);
        let width = face
            .font
            .width(text, Style::Classic, px, i32::from(face.fake_bold));
        let (ascent, descent) = face.font.line(Style::Classic, px);
        let x = match align {
            Align::Left => rect.left,
            Align::Center => rect.left + (rect.width - width) / 2,
            Align::Right => rect.right() - width,
        };
        let baseline =
            rect.top as f32 + ((rect.height as f32 - ascent - descent) / 2.0).floor() + ascent;
        self.cmds.push(DrawCmd::Text(Box::new(TextCmd {
            text: text.to_string(),
            font: Some(font()),
            size: FONT_SIZE,
            color,
            rect,
            align,
            scroll: 0,
            alpha: 255,
            valign: VAlign::Center,
            bold,
            shadow: None,
            shadow_dx: 0,
            shadow_dy: 0,
            smooth: false,
            x: x as f32,
            baseline,
        })));
    }
}

/// Tahoma, or what stands in for it: the font of Winamp's own windows of controls.
fn font() -> FontDef {
    FontDef::new("tahoma", "")
}
