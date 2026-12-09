// SPDX-License-Identifier: GPL-3.0-or-later

//! Popup menus, which X has none of. The app draws them (`alpaca_app::MenuPainter`); this
//! shows each menu as a window the window manager leaves alone, and follows the mouse and
//! the keys until the listener picks a command or leaves. As a menu does on every system,
//! it holds the mouse and the keys while it is open, and the caller waits for the pick.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::Duration;

use alpaca_app::{Area, DrawnMenu, MenuItem, MenuPainter, MenuPick};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::xproto::{
    ConnectionExt as _, CreateGCAux, CreateWindowAux, EventMask, Gcontext, GrabMode, GrabStatus,
    ImageFormat, ImageOrder, Window, WindowClass,
};
use x11rb::protocol::Event;
use x11rb::{CURRENT_TIME, NONE};

use super::x11::{self, Server};
use crate::present::{key_label, solid_boxes, solid_runs, Handle};

/// How far a menu that opens from a row lies over the menu the row is in, in pixels.
const OVERLAP: i32 = 4;
/// How long the wait for the mouse is, and how often it is asked for: a menu that opens
/// under a button held down gets the mouse when the button is let go.
const MOUSE_WAIT: Duration = Duration::from_secs(3);
const MOUSE_ASK: Duration = Duration::from_millis(15);

/// The keys a menu answers to, by the number X has for each.
mod key {
    pub(super) const ESCAPE: u32 = 0xff1b;
    pub(super) const RETURN: u32 = 0xff0d;
    pub(super) const ENTER: u32 = 0xff8d;
    pub(super) const SPACE: u32 = 0x0020;
    pub(super) const LEFT: u32 = 0xff51;
    pub(super) const UP: u32 = 0xff52;
    pub(super) const RIGHT: u32 = 0xff53;
    pub(super) const DOWN: u32 = 0xff54;
}

/// What the menus are drawn with, and the painter once a menu was asked for.
struct Look {
    resources: PathBuf,
    dark: bool,
    scale: f32,
    painter: Option<MenuPainter>,
}

thread_local! {
    static LOOK: RefCell<Option<Look>> = const { RefCell::new(None) };
}

/// Says what the app's own menus look like: the fonts under `resources`, `scale` pixels
/// to a unit, dark or light as the system is.
pub(crate) fn look(resources: &Path, scale: f64, dark: bool) {
    LOOK.with_borrow_mut(|look| {
        let same = look.as_ref().is_some_and(|look| {
            look.resources == resources && look.dark == dark && look.scale == scale as f32
        });
        if !same {
            *look = Some(Look {
                resources: resources.to_path_buf(),
                dark,
                scale: scale as f32,
                painter: None,
            });
        }
    });
}

/// Shows `items` as a popup menu at `at` on the desktop, or at the mouse, and gives the
/// number of the command picked; 0 when the listener left without picking.
pub(crate) fn popup(items: &[MenuItem], at: Option<(i32, i32)>, _owner: Handle) -> i32 {
    let Some(server) = x11::server() else {
        eprintln!("alpaca: popup menus are shown on X only");
        return 0;
    };
    LOOK.with_borrow_mut(|look| {
        let look = look.as_mut()?;
        let painter = look
            .painter
            .get_or_insert_with(|| MenuPainter::new(&look.resources, look.dark, look.scale));
        let mut menus = Menus {
            server: &server,
            painter,
            levels: Vec::new(),
            keys: Vec::new(),
            first_key: 0,
        };
        let picked = menus.run(items, at);
        menus.close_from(0);
        let _ = server.conn.ungrab_pointer(CURRENT_TIME);
        let _ = server.conn.ungrab_keyboard(CURRENT_TIME);
        server.done();
        picked
            .map_err(|error| eprintln!("alpaca: the menu: {error}"))
            .ok()
    })
    .unwrap_or(0)
}

type Failed = Box<dyn std::error::Error>;

/// One menu on the screen.
struct Level {
    window: Window,
    gc: Gcontext,
    menu: DrawnMenu,
    /// Its top left corner on the desktop.
    at: (i32, i32),
    /// The row a pick would take.
    lit: Option<usize>,
    /// The row whose menu is open beside it: the next level.
    opened: Option<usize>,
}

impl Level {
    /// The row the desktop's point `x`, `y` is on; `None` beside the menu's rows.
    fn row_at(&self, x: i32, y: i32) -> Option<usize> {
        self.menu.row_at(x - self.at.0, y - self.at.1)
    }

    /// Whether the desktop's point `x`, `y` is on the menu.
    fn holds(&self, x: i32, y: i32) -> bool {
        let (w, h) = self.menu.size();
        x >= self.at.0 && x < self.at.0 + w && y >= self.at.1 && y < self.at.1 + h
    }
}

/// The menus open now: the one asked for, and one for every row opened from it.
struct Menus<'a> {
    server: &'a Server,
    painter: &'a mut MenuPainter,
    levels: Vec<Level>,
    /// The key each of the keyboard's keys is, from `first_key` on.
    keys: Vec<u32>,
    first_key: u8,
}

impl Menus<'_> {
    /// Shows the menu and answers the mouse and the keys until a command is picked or the
    /// menu is left: the command's number, or 0.
    fn run(&mut self, items: &[MenuItem], at: Option<(i32, i32)>) -> Result<i32, Failed> {
        let conn = &self.server.conn;
        let root = self.server.screen().root;
        let at = if let Some(at) = at {
            at
        } else {
            let mouse = conn.query_pointer(root)?.reply()?;
            (i32::from(mouse.root_x), i32::from(mouse.root_y))
        };
        self.open(items, at, None)?;
        self.read_keys()?;
        if !self.take_mouse()? {
            return Ok(0);
        }
        loop {
            let picked = match self.server.conn.wait_for_event()? {
                Event::MotionNotify(moved) => {
                    self.mouse_at(i32::from(moved.root_x), i32::from(moved.root_y))?;
                    None
                }
                Event::ButtonPress(press) => {
                    let (x, y) = (i32::from(press.root_x), i32::from(press.root_y));
                    // a press beside the menus leaves them
                    (!self.levels.iter().any(|level| level.holds(x, y))).then_some(0)
                }
                Event::ButtonRelease(release) => {
                    let (x, y) = (i32::from(release.root_x), i32::from(release.root_y));
                    self.mouse_at(x, y)?;
                    self.pick_at(x, y)
                }
                Event::KeyPress(press) => self.key(press.detail)?,
                Event::Expose(shown) if shown.count == 0 => {
                    if let Some(level) = self.levels.iter().position(|l| l.window == shown.window) {
                        self.paint(level)?;
                    }
                    None
                }
                _ => None,
            };
            if let Some(picked) = picked {
                return Ok(picked);
            }
        }
    }

    /// Reads which key each of the keyboard's keys is.
    fn read_keys(&mut self) -> Result<(), Failed> {
        let setup = self.server.conn.setup();
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let asked = self
            .server
            .conn
            .get_keyboard_mapping(first, last.saturating_sub(first).saturating_add(1))?;
        let mapping = asked.reply()?;
        let each = usize::from(mapping.keysyms_per_keycode).max(1);
        self.keys = mapping.keysyms.chunks(each).map(|key| key[0]).collect();
        self.first_key = first;
        Ok(())
    }

    /// Takes the mouse and the keys for the menus. A menu that opens under a button held
    /// down has to wait for the button: until then the window pressed has the mouse. False
    /// when the mouse did not come.
    fn take_mouse(&mut self) -> Result<bool, Failed> {
        let conn = &self.server.conn;
        let window = self.levels[0].window;
        let events =
            EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION;
        let async_ = GrabMode::ASYNC;
        let mut waited = Duration::ZERO;
        loop {
            let asked = conn.grab_pointer(
                true,
                window,
                events,
                async_,
                async_,
                NONE,
                NONE,
                CURRENT_TIME,
            )?;
            match asked.reply()?.status {
                GrabStatus::SUCCESS => break,
                _ if waited >= MOUSE_WAIT => return Ok(false),
                _ => {
                    std::thread::sleep(MOUSE_ASK);
                    waited += MOUSE_ASK;
                }
            }
        }
        // without the keys the menu still works by the mouse
        let _ = conn
            .grab_keyboard(true, window, CURRENT_TIME, async_, async_)?
            .reply();
        Ok(true)
    }

    /// Opens a menu of `items`: at `at`, or beside the row at `beside` of the last menu,
    /// which is given by its left and right edge and its top on the desktop.
    fn open(
        &mut self,
        items: &[MenuItem],
        at: (i32, i32),
        beside: Option<(i32, i32, i32)>,
    ) -> Result<(), Failed> {
        let menu = self.painter.lay_out(items, key_label);
        let (w, h) = menu.size();
        let screen = self.server.screen();
        let bounds = self.server.bounds();
        let (x, y) = place_menu((w, h), at, beside, bounds);
        let conn = &self.server.conn;
        let (window, gc) = (conn.generate_id()?, conn.generate_id()?);
        let made = CreateWindowAux::new()
            .override_redirect(1)
            .save_under(1)
            .event_mask(EventMask::EXPOSURE);
        conn.create_window(
            screen.root_depth,
            window,
            screen.root,
            x as i16,
            y as i16,
            w.max(1) as u16,
            h.max(1) as u16,
            0,
            WindowClass::INPUT_OUTPUT,
            screen.root_visual,
            &made,
        )?;
        conn.create_gc(gc, window, &CreateGCAux::new())?;
        // its round corners are not part of it
        let pixels = self.painter.pixels(&menu, None);
        let rows: Vec<_> = pixels.chunks(w.max(1) as usize).map(solid_runs).collect();
        self.server.shape(window, &solid_boxes(&rows, 1));
        conn.map_window(window)?;
        self.levels.push(Level {
            window,
            gc,
            menu,
            at: (x, y),
            lit: None,
            opened: None,
        });
        self.paint(self.levels.len() - 1)
    }

    /// Closes the menus from the one at `level` on.
    fn close_from(&mut self, level: usize) {
        for closed in self.levels.drain(level.min(self.levels.len())..) {
            let _ = self.server.conn.free_gc(closed.gc);
            let _ = self.server.conn.destroy_window(closed.window);
        }
        if let Some(last) = self.levels.last_mut() {
            last.opened = None;
        }
        let _ = self.server.conn.flush();
    }

    /// Hands the server the pixels of the menu at `level` as it is now.
    fn paint(&mut self, level: usize) -> Result<(), Failed> {
        let Some(shown) = self.levels.get(level) else {
            return Ok(());
        };
        let conn = &self.server.conn;
        let setup = conn.setup();
        let depth = self.server.screen().root_depth;
        let four_bytes = setup
            .pixmap_formats
            .iter()
            .any(|format| format.depth == depth && format.bits_per_pixel == 32);
        if !four_bytes || setup.image_byte_order != ImageOrder::LSB_FIRST {
            return Err("the screen takes pixels in another form than the app draws".into());
        }
        let (w, _) = shown.menu.size();
        let pixels = self.painter.pixels(&shown.menu, shown.lit);
        // as many rows at a time as a request to the server holds
        let row = w.max(1) as usize;
        let rows_a_time = (conn.maximum_request_bytes().saturating_sub(64) / (row * 4)).max(1);
        for (n, part) in pixels.chunks(row * rows_a_time).enumerate() {
            let bytes: Vec<u8> = part.iter().flat_map(|pixel| pixel.to_le_bytes()).collect();
            conn.put_image(
                ImageFormat::Z_PIXMAP,
                shown.window,
                shown.gc,
                w as u16,
                (part.len() / row) as u16,
                0,
                (n * rows_a_time) as i16,
                0,
                depth,
                &bytes,
            )?;
        }
        conn.flush()?;
        Ok(())
    }

    /// The mouse is at `x`, `y` on the desktop: the row under it is lit, a menu its row
    /// opens shows beside it, and menus opened from other rows close.
    fn mouse_at(&mut self, x: i32, y: i32) -> Result<(), Failed> {
        let Some(level) = self.levels.iter().rposition(|level| level.holds(x, y)) else {
            // beside every menu: the last one's row goes dark
            let last = self.levels.len() - 1;
            if self.levels[last].lit.take().is_some() {
                self.paint(last)?;
            }
            return Ok(());
        };
        let row = self.levels[level].row_at(x, y);
        let shown = &self.levels[level];
        let (same_row, same_menu) = (shown.lit == row, shown.opened == row);
        if same_row && (same_menu || level + 1 == self.levels.len()) {
            return Ok(());
        }
        if !same_menu {
            self.close_from(level + 1);
        }
        self.levels[level].lit = row;
        self.paint(level)?;
        if !same_menu {
            self.open_row(level, false)?;
        }
        Ok(())
    }

    /// Opens the menu of the lit row of the menu at `level`, when that row has one; with
    /// `first_lit` its first row is lit, as after a key.
    fn open_row(&mut self, level: usize, first_lit: bool) -> Result<(), Failed> {
        let shown = &self.levels[level];
        let Some(row) = shown.lit else {
            return Ok(());
        };
        let Some(MenuPick::Sub(items)) = shown.menu.pick(row) else {
            return Ok(());
        };
        let items = items.to_vec();
        let frame = shown.menu.row_frame(row);
        let (left, top) = (shown.at.0, shown.at.1 + frame.y);
        self.open(&items, (0, 0), Some((left, left + frame.w, top)))?;
        self.levels[level].opened = Some(row);
        if first_lit {
            let last = self.levels.len() - 1;
            self.levels[last].lit = self.levels[last].menu.next(None, false);
            self.paint(last)?;
        }
        Ok(())
    }

    /// The command of the row at `x`, `y` on the desktop; `None` where there is none to
    /// take: beside the menus, and on a row that opens a menu.
    fn pick_at(&self, x: i32, y: i32) -> Option<i32> {
        let level = self.levels.iter().rev().find(|level| level.holds(x, y))?;
        match level.menu.pick(level.row_at(x, y)?)? {
            MenuPick::Command(id) => Some(id),
            MenuPick::Sub(_) => None,
        }
    }

    /// Answers the key with the keyboard's number `code`: the arrows move through the rows
    /// and in and out of a row's menu, Return and the space bar take the lit row, Escape
    /// closes the last menu. `Some` with the pick, or with 0 once the first menu is closed.
    fn key(&mut self, code: u8) -> Result<Option<i32>, Failed> {
        let which = usize::from(code.saturating_sub(self.first_key));
        let last = self.levels.len() - 1;
        match self.keys.get(which).copied().unwrap_or(0) {
            key::ESCAPE | key::LEFT if last > 0 => self.close_from(last),
            key::ESCAPE => return Ok(Some(0)),
            key @ (key::DOWN | key::UP) => {
                let shown = &mut self.levels[last];
                shown.lit = shown.menu.next(shown.lit, key == key::UP);
                self.paint(last)?;
            }
            key::RIGHT => self.open_row(last, true)?,
            key::RETURN | key::ENTER | key::SPACE => {
                let shown = &self.levels[last];
                match shown.lit.and_then(|row| shown.menu.pick(row)) {
                    Some(MenuPick::Command(id)) => return Ok(Some(id)),
                    Some(MenuPick::Sub(_)) => self.open_row(last, true)?,
                    None => {}
                }
            }
            _ => {}
        }
        Ok(None)
    }
}

/// Where a menu of `size` opens within `bounds`: at `at`, or beside the parent row `(left,
/// right, top)`, flipped to the other side and shifted inside `bounds` so docks, top bars and
/// screen edges do not clip it.
fn place_menu(
    (w, h): (i32, i32),
    at: (i32, i32),
    beside: Option<(i32, i32, i32)>,
    bounds: Area,
) -> (i32, i32) {
    let max_x = (bounds.x + bounds.w - w).max(bounds.x);
    let max_y = (bounds.y + bounds.h - h).max(bounds.y);
    let (mut x, mut y) = at;
    if let Some((left, right, top)) = beside {
        // prefer the right of the parent row, else the left, else whichever side has more room
        let on_right = right - OVERLAP;
        let on_left = left + OVERLAP - w;
        x = if on_right + w <= bounds.x + bounds.w {
            on_right
        } else if on_left >= bounds.x {
            on_left
        } else if (bounds.x + bounds.w - on_right) >= (left + OVERLAP - bounds.x) {
            on_right
        } else {
            on_left
        };
        y = top;
    }
    (x.clamp(bounds.x, max_x), y.clamp(bounds.y, max_y))
}

#[cfg(test)]
mod tests {
    use super::{place_menu, OVERLAP};
    use alpaca_app::Area;

    #[test]
    fn menus_stay_inside_the_work_area() {
        let bounds = Area::new(66, 32, 598, 486);
        // root menu opened over the dock or near the bottom shifts into the work area
        assert_eq!(place_menu((200, 300), (10, 10), None, bounds), (66, 32));
        assert_eq!(place_menu((200, 300), (500, 400), None, bounds), (464, 218));
        // submenu near the bottom shifts up so its last rows stay visible
        assert_eq!(
            place_menu((220, 260), (0, 0), Some((120, 320, 350)), bounds),
            (320 - OVERLAP, 518 - 260)
        );
        // submenu with no room on the right flips to the left of its parent
        assert_eq!(
            place_menu((200, 180), (0, 0), Some((360, 560, 200)), bounds),
            (360 + OVERLAP - 200, 200)
        );
        // a menu taller than the work area still starts at its top edge
        assert_eq!(place_menu((200, 600), (100, 200), None, bounds), (100, 32));
    }
}
