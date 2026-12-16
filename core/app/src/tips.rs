// SPDX-License-Identifier: GPL-3.0-or-later

//! The tooltip of what the mouse is on. The skin says what it reads and when
//! ([`App::tooltip`]); a row of a panel that says something of itself has that shown once
//! the mouse has rested on it. The app draws it as a small window just above the mouse,
//! which a shell shows as it shows the others ([`App::windows`]).

use std::time::{Duration, Instant};

use alpaca_skin as skin;
use alpaca_ui::paint::draw;
use alpaca_ui::Canvas;

use super::{App, Area};

/// The id of the tooltip among the windows a shell shows.
pub const TOOLTIP_WINDOW: u32 = 0x8000_0003;

/// The points between the mouse and the tooltip.
const GAP: i32 = 4;
/// How far under the mouse the tooltip goes where there is no room above: past a cursor.
const UNDER: i32 = 22;

/// How long the mouse rests on a row of a panel before what the row says of itself shows.
const REST: Duration = Duration::from_millis(500);
/// How long that shows.
const SHOWS: Duration = Duration::from_secs(10);

/// A row or control on an overlay window the mouse rests on, with its help text.
pub(super) struct Rest {
    /// The window id and a stable identity for the hovered control.
    on: (u32, String),
    text: String,
    since: Instant,
    /// Set by a press: it is not said again until the mouse comes to another row.
    done: bool,
}

/// The tooltip as it shows.
pub(super) struct Tip {
    text: String,
    /// Its top left corner on the desktop, in points.
    pub(super) at: (i32, i32),
    pub(super) canvas: Canvas,
    pub(super) generation: u64,
}

impl App {
    /// The mouse is on control `on` of a window, which says `text` of itself, or on none.
    /// The control it was on already keeps the moment the mouse came to it.
    pub(super) fn rest_on(&mut self, on: Option<((u32, &str), &str)>) {
        match (on, &self.rest) {
            (Some(((win, id), _)), Some(rest)) if rest.on.0 == win && rest.on.1 == id => {}
            (Some(((win, id), text)), _) => {
                self.rest = Some(Rest {
                    on: (win, id.to_string()),
                    text: text.to_string(),
                    since: Instant::now(),
                    done: false,
                });
            }
            (None, _) => self.rest = None,
        }
    }

    /// A press in a panel: what the row under it says of itself goes.
    pub(super) fn rest_done(&mut self) {
        if let Some(rest) = self.rest.as_mut() {
            rest.done = true;
        }
    }

    /// What the row of a panel the mouse rests on says of itself, while it is to show.
    pub(super) fn rest_text(&self) -> Option<&str> {
        let rest = self.rest.as_ref().filter(|rest| !rest.done)?;
        let rested = rest.since.elapsed();
        (rested >= REST && rested < REST + SHOWS).then_some(rest.text.as_str())
    }

    /// Milliseconds until that shows or goes; `None` when neither is to come.
    pub(super) fn rest_due_ms(&self) -> Option<i64> {
        let rest = self.rest.as_ref().filter(|rest| !rest.done)?;
        let rested = rest.since.elapsed();
        let next = if rested < REST { REST } else { REST + SHOWS };
        let left = next.checked_sub(rested)?;
        Some(left.as_millis() as i64 + 1)
    }

    /// Shows the tooltip the skin has now, or takes it away. Says what changed, as
    /// [`Skin::step`](alpaca_skin::Skin::step) does.
    pub(super) fn step_tip(&mut self) -> u32 {
        let text = self.tooltip();
        let shown = self.tip.as_ref().map_or("", |tip| tip.text.as_str());
        if text == shown {
            return 0;
        }
        if text.is_empty() {
            self.tip = None;
            return skin::MOVED;
        }
        let look = self.panel_look;
        let palette = self.palette();
        let mut fonts = match self.ui_fonts.take() {
            Some(fonts) => fonts,
            None => self.ui_fonts(),
        };
        let (w, h, shapes) = alpaca_ui::tip::tip(&mut fonts, &text, &palette, look.scale);
        let mut canvas = Canvas::new(w, h);
        draw(&mut canvas, &mut fonts, &shapes, None);
        self.ui_fonts = Some(fonts);
        self.tips_drawn += 1;
        self.tip = Some(Tip {
            text,
            at: self.tip_place(look.points(w), look.points(h)),
            canvas,
            generation: self.tips_drawn,
        });
        skin::MOVED | skin::DRAWN
    }

    /// Where a tooltip of `w` by `h` points goes: its left edge at the mouse, just above
    /// it, as Winamp places it; under the mouse where the screen ends above, and moved
    /// left where it ends at the right.
    fn tip_place(&self, w: i32, h: i32) -> (i32, i32) {
        let (x, y) = self.hovered;
        let holds = |s: &&Area| x >= s.x && x < s.x + s.w && y >= s.y && y < s.y + s.h;
        let Some(screen) = self.screens.iter().find(holds).or(self.screens.first()) else {
            return (x, y - h - GAP);
        };
        let left = x.min(screen.x + screen.w - w).max(screen.x);
        let above = y - h - GAP;
        let top = if above < screen.y { y + UNDER } else { above };
        (left, top)
    }
}
