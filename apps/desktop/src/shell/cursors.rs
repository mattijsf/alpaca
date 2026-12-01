// SPDX-License-Identifier: GPL-3.0-or-later

//! The cursor over the skin: the system's for what a press would size, or one the skin
//! brings, made into the system's kind once and stepped through its pictures when it moves.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use alpaca_app::{App, Cursor, SkinCursor};
use winit::event_loop::ActiveEventLoop;
use winit::window::{CursorIcon, CustomCursor, Window, WindowId};

/// The shortest a step of a moving cursor shows: a frame of a screen.
const SHORTEST_STEP: Duration = Duration::from_millis(16);

/// A skin's cursor as the system shows it: each step's picture and how long it shows.
type Steps = Vec<(CustomCursor, Duration)>;

/// A cursor that moves, as it shows now.
struct Moving {
    window: Rc<Window>,
    slot: u32,
    step: usize,
    /// When its next step shows.
    due: Instant,
}

/// The cursors shown over the skin's windows.
#[derive(Default)]
pub(super) struct Cursors {
    /// The cursors of the skin worn that were shown so far, by their number.
    made: HashMap<u32, Steps>,
    /// The window the mouse is in and the cursor it shows there.
    shown: Option<(WindowId, Cursor)>,
    moving: Option<Moving>,
}

impl Cursors {
    /// Another skin is worn: its cursors are other ones.
    pub(super) fn forget(&mut self) {
        *self = Cursors::default();
    }

    /// Shows `cursor` over `window`.
    pub(super) fn show(
        &mut self,
        event_loop: &ActiveEventLoop,
        app: &mut App,
        window: &Rc<Window>,
        cursor: Cursor,
    ) {
        if self.shown == Some((window.id(), cursor)) {
            return;
        }
        self.shown = Some((window.id(), cursor));
        self.moving = None;
        let icon = match cursor {
            Cursor::Arrow => CursorIcon::Default,
            Cursor::Hand => CursorIcon::Pointer,
            Cursor::LeftRight => CursorIcon::EwResize,
            Cursor::UpDown => CursorIcon::NsResize,
            Cursor::Diagonal => CursorIcon::NwseResize,
            Cursor::OtherDiagonal => CursorIcon::NeswResize,
            Cursor::Skin(slot) => {
                let steps = self.made.entry(slot).or_insert_with(|| {
                    let cursor = app.guarded(None, |app| app.skin_cursor(slot));
                    cursor.map_or(Steps::new(), |cursor| made(event_loop, &cursor))
                });
                if let Some((first, shows)) = steps.first() {
                    window.set_cursor(first.clone());
                    if steps.len() > 1 {
                        self.moving = Some(Moving {
                            window: window.clone(),
                            slot,
                            step: 0,
                            due: Instant::now() + *shows,
                        });
                    }
                    return;
                }
                // a picture the system does not take
                CursorIcon::Default
            }
        };
        window.set_cursor(icon);
    }

    /// The mouse left the window it was in.
    pub(super) fn left(&mut self) {
        self.shown = None;
        self.moving = None;
    }

    /// When a cursor that moves shows its next picture.
    pub(super) fn due(&self) -> Option<Instant> {
        self.moving.as_ref().map(|moving| moving.due)
    }

    /// Shows the next picture of a cursor that moves, when its moment has come.
    pub(super) fn step(&mut self) {
        let Some(moving) = self.moving.as_mut() else {
            return;
        };
        let now = Instant::now();
        let Some(steps) = self.made.get(&moving.slot).filter(|_| moving.due <= now) else {
            return;
        };
        moving.step = (moving.step + 1) % steps.len().max(1);
        if let Some((picture, shows)) = steps.get(moving.step) {
            moving.window.set_cursor(picture.clone());
            moving.due = now + *shows;
        }
    }
}

/// The skin's cursor as the system's kind: a picture for each step. Empty when the system
/// takes none of them.
fn made(event_loop: &ActiveEventLoop, cursor: &SkinCursor) -> Steps {
    let small = |n: u32| u16::try_from(n).ok();
    let pictures: Vec<Option<CustomCursor>> = cursor
        .images
        .iter()
        .map(|image| {
            let (w, h) = (small(image.width)?, small(image.height)?);
            let (x, y) = (small(image.tip.0)?, small(image.tip.1)?);
            let source = CustomCursor::from_rgba(image.rgba.clone(), w, h, x, y).ok()?;
            Some(event_loop.create_custom_cursor(source))
        })
        .collect();
    cursor
        .steps
        .iter()
        .filter_map(|(image, ms)| {
            let picture = pictures.get(*image)?.clone()?;
            let shows = Duration::from_millis(u64::from(*ms)).max(SHORTEST_STEP);
            Some((picture, shows))
        })
        .collect()
}
