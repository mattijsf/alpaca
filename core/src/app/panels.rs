// SPDX-License-Identifier: GPL-3.0-or-later

//! The windows of controls the app draws itself ([`crate::panel`]): the Preferences. A shell
//! that shows them says so ([`App::set_draws_panels`]) and gets them with the skin's windows
//! ([`App::windows`]); the mouse it hands over goes to a panel where one is under it.

use std::time::{Duration, Instant};

use walkit::draw::{DrawCmd, Rect};

use super::screens::Area;
use super::{App, Request};
use crate::host::Assets;
use crate::panel::{Kind, Outcome, Palette, Panel, Spot};
use crate::render::{damage, draw_window, Canvas, ShapeCache};
use crate::skin::{self, font_files};

/// The id of the Preferences window among the windows a shell shows: past every id the
/// engine gives a skin's.
pub const PREFERENCES_WINDOW: u32 = 0x8000_0001;

/// How often a panel's rows are read again with nothing said to have changed.
const ROWS_READ_EVERY: Duration = Duration::from_millis(500);

/// One window a shell shows: one of the skin's, or one the app draws itself.
pub struct View<'a> {
    /// Its id: the engine's for a skin's window, [`PREFERENCES_WINDOW`] and the like for the
    /// app's own.
    pub id: u32,
    /// Where it is on the desktop, in points.
    pub frame: Area,
    /// Its width in pixels: a pixel is [`App::zoom`] points.
    pub w: i32,
    /// Its height in pixels.
    pub h: i32,
    /// Its `w * h` pixels, rows top first, `0xAARRGGBB` with the color multiplied by the alpha.
    pub pixels: &'a [u32],
    /// A count that goes up whenever the pixels are drawn again.
    pub generation: u64,
    /// The part of the window the last drawing changed.
    pub changed: Rect,
}

/// A panel as the app shows it: where it is, and its pixels.
pub(super) struct PanelWindow {
    panel: Panel,
    /// Its top left corner on the viewport, in layout pixels.
    at: (i32, i32),
    canvas: Canvas,
    /// The draw list the pixels were drawn from.
    cmds: Vec<DrawCmd>,
    generation: u64,
    changed: Rect,
    /// The fonts it draws with.
    assets: Assets,
    /// While it is dragged by its title: where in it the mouse took hold.
    grab: Option<(i32, i32)>,
    /// Whether the keys go to it: its title shows it.
    focused: bool,
}

impl PanelWindow {
    fn rect(&self) -> Rect {
        let (w, h) = self.panel.size();
        Rect::new(self.at.0, self.at.1, w, h)
    }

    fn holds(&self, x: i32, y: i32) -> bool {
        let r = self.rect();
        x >= r.left && x < r.right() && y >= r.top && y < r.bottom()
    }

    /// Draws the panel again where what it shows changed. True when it did.
    fn draw(&mut self, active: bool) -> bool {
        let (w, h) = self.panel.size();
        let cmds = self.panel.draw(&mut self.assets, active && self.focused);
        let whole = self.canvas.w != w || self.canvas.h != h || self.generation == 0;
        if whole {
            self.canvas = Canvas::new(w, h);
        }
        let part = if whole {
            None
        } else {
            damage(&self.cmds, &cmds)
        };
        let changed = match part {
            Some(part) if part.width <= 0 || part.height <= 0 => return false,
            Some(part) => part,
            None => Rect::new(0, 0, w, h),
        };
        let only = (!whole).then_some(changed);
        draw_window(
            &mut self.canvas,
            &mut self.assets,
            &mut ShapeCache::default(),
            &cmds,
            only,
        );
        self.cmds = cmds;
        self.generation += 1;
        self.changed = changed;
        true
    }
}

impl App {
    /// Says whether the shell shows the windows the app draws itself, which [`App::windows`]
    /// then holds. A shell that does not is asked to show its own
    /// ([`Request::Preferences`]).
    pub fn set_draws_panels(&mut self, draws: bool) {
        self.draws_panels = draws;
    }

    /// Shows the Preferences: the app's own window of them where the shell shows those, else
    /// the shell's.
    pub(super) fn show_preferences(&mut self) {
        if !self.draws_panels {
            self.request(Request::Preferences);
            return;
        }
        if self.preferences_panel.is_some() {
            return;
        }
        let palette = self.palette();
        let panel = Panel::new("Preferences", self.preference_pages(), palette);
        let (w, h) = panel.size();
        // beside the main window where there is room, else over it, and inside the screen
        let (vw, vh) = self.viewport();
        let main = self.skin.as_ref().and_then(|skin| {
            let main = skin.runtime.main_window()?;
            skin.windows().iter().find(|window| window.id == main.0)
        });
        let (mut x, mut y) = main.map_or(((vw - w) / 2, (vh - h) / 2), |main| {
            (main.rect.right() + 10, main.rect.top)
        });
        if x + w > vw {
            x = main.map_or(0, |main| main.rect.left - w - 10);
        }
        x = x.clamp(0, (vw - w).max(0));
        y = y.clamp(0, (vh - h).max(0));
        self.preferences_panel = Some(PanelWindow {
            panel,
            at: (x, y),
            canvas: Canvas::new(0, 0),
            cmds: Vec::new(),
            generation: 0,
            changed: Rect::new(0, 0, 0, 0),
            assets: Assets::new(font_files(&self.fonts)),
            grab: None,
            focused: true,
        });
        self.panels_moved = true;
    }

    /// Closes the Preferences window, when the app shows it itself.
    pub fn close_preferences(&mut self) {
        if self.preferences_panel.take().is_some() {
            self.panels_moved = true;
            self.panel_pressed = false;
        }
    }

    /// The size changes from `old` points a layout pixel to `new`: a panel's corner stays
    /// where it is on the desktop, as the main window's does.
    pub(super) fn panels_zoomed(&mut self, old: i32, new: i32) {
        if let Some(window) = self.preferences_panel.as_mut() {
            window.at = (
                window.at.0 * old / new.max(1),
                window.at.1 * old / new.max(1),
            );
            self.panels_moved = true;
        }
    }

    /// Whether the app shows its own Preferences window now.
    pub fn preferences_shown(&self) -> bool {
        self.preferences_panel.is_some()
    }

    /// The colors a panel takes from the skin worn: a classic skin's `genex.bmp`, as Winamp
    /// gives them to what is drawn in its own frames; else the media library's own.
    fn palette(&mut self) -> Palette {
        match self.skin.as_mut() {
            Some(skin) if skin.classic => Palette::of_genex(&skin.runtime.classic_genex_colors()),
            _ => Palette::default(),
        }
    }

    /// Brings the panels up to date with what they show and draws those that changed. Says
    /// what changed, as [`Skin::step`](crate::skin::Skin::step) does.
    pub(super) fn step_panels(&mut self) -> u32 {
        let mut flags = 0;
        if std::mem::take(&mut self.panels_moved) {
            flags |= skin::MOVED;
        }
        if self.preferences_panel.is_none() {
            return flags;
        }
        // the rows are read again when the app says something changed, and now and then for
        // what changes without it saying so, as shuffle by the skin's own button
        let due = self.panels_read.elapsed() >= ROWS_READ_EVERY;
        if std::mem::take(&mut self.panels_stale) || due {
            let (pages, palette) = (self.preference_pages(), self.palette());
            self.panels_read = Instant::now();
            if let Some(window) = self.preferences_panel.as_mut() {
                window.panel.set_pages(pages);
                window.panel.palette = palette;
            }
        }
        let active = self.active;
        if let Some(window) = self.preferences_panel.as_mut() {
            if window.draw(active) {
                flags |= skin::DRAWN;
            }
        }
        flags
    }

    /// Every window the shell shows, bottom to top: the skin's as the last step left them,
    /// then the app's own, which lie over them. Each with where it is on the desktop in
    /// points and its pixels.
    pub fn windows(&self) -> Vec<View<'_>> {
        let (ox, oy) = self.origin();
        let z = self.zoom;
        let frame = |r: Rect| Area::new(ox + r.left * z, oy + r.top * z, r.width * z, r.height * z);
        let skin = self.skin.as_ref().map_or(&[][..], |skin| skin.windows());
        let mut views: Vec<View<'_>> = skin
            .iter()
            .map(|window| View {
                id: window.id,
                frame: frame(window.rect),
                w: window.canvas.w,
                h: window.canvas.h,
                pixels: &window.canvas.pixels,
                generation: window.generation,
                changed: window.changed,
            })
            .collect();
        if let Some(window) = self.preferences_panel.as_ref().filter(|w| w.generation > 0) {
            views.push(View {
                id: PREFERENCES_WINDOW,
                frame: frame(window.rect()),
                w: window.canvas.w,
                h: window.canvas.h,
                pixels: &window.canvas.pixels,
                generation: window.generation,
                changed: window.changed,
            });
        }
        views
    }

    // the mouse on a panel; each says whether the panel took it

    /// Whether a panel is at `x`, `y` on the viewport.
    pub(super) fn panel_at(&self, x: i32, y: i32) -> bool {
        self.preferences_panel
            .as_ref()
            .is_some_and(|window| window.holds(x, y))
    }

    pub(super) fn panel_down(&mut self, x: i32, y: i32) -> bool {
        let Some(window) = self.preferences_panel.as_mut().filter(|w| w.holds(x, y)) else {
            if let Some(window) = self.preferences_panel.as_mut() {
                window.focused = false;
            }
            return false;
        };
        let local = (x - window.at.0, y - window.at.1);
        window.focused = true;
        if window.panel.press(local.0, local.1) == Some(Spot::Title) {
            window.grab = Some(local);
        }
        self.panel_pressed = true;
        true
    }

    pub(super) fn panel_move(&mut self, x: i32, y: i32) -> bool {
        if !self.panel_pressed {
            return false;
        }
        let (vw, vh) = self.viewport();
        if let Some(window) = self.preferences_panel.as_mut() {
            if let Some((gx, gy)) = window.grab {
                // its title stays where a screen shows it
                let (w, _) = window.panel.size();
                let at = ((x - gx).clamp(40 - w, vw - 40), (y - gy).clamp(0, vh - 16));
                if at != window.at {
                    window.at = at;
                    self.panels_moved = true;
                }
            } else {
                window.panel.drag(x - window.at.0, y - window.at.1);
            }
        }
        true
    }

    pub(super) fn panel_up(&mut self, x: i32, y: i32) -> bool {
        if !std::mem::take(&mut self.panel_pressed) {
            return false;
        }
        let Some(window) = self.preferences_panel.as_mut() else {
            return true;
        };
        window.grab = None;
        match window.panel.release(x - window.at.0, y - window.at.1) {
            Outcome::Nothing => {}
            Outcome::Close => self.close_preferences(),
            Outcome::Changed(change) => {
                self.set_preference(&change.id, &change.value);
                self.panels_stale = true;
            }
            Outcome::Choose(row) => self.choose(row),
        }
        true
    }

    pub(super) fn panel_hover(&mut self, x: i32, y: i32) -> bool {
        let Some(window) = self.preferences_panel.as_mut() else {
            return false;
        };
        if window.holds(x, y) {
            window.panel.hover(x - window.at.0, y - window.at.1);
            true
        } else {
            window.panel.leave();
            false
        }
    }

    pub(super) fn panel_leave(&mut self) {
        if let Some(window) = self.preferences_panel.as_mut() {
            window.panel.leave();
        }
    }

    /// The keys go to window `window` now: a panel shows whether that is itself. True when
    /// `window` is a panel.
    pub(super) fn panel_focus(&mut self, window: u32) -> bool {
        let mine = window == PREFERENCES_WINDOW;
        if let Some(panel) = self.preferences_panel.as_mut() {
            panel.focused = mine;
        }
        mine
    }

    /// Lets the listener pick one of the options of the choice at `row` of the Preferences,
    /// from the system's popup menu where the shell shows those, and sets it. Without a way
    /// to show a menu the next option is taken.
    fn choose(&mut self, row: usize) {
        let Some(window) = self.preferences_panel.as_ref() else {
            return;
        };
        let Some(row) = window.panel.row(row) else {
            return;
        };
        let Kind::Choice { value, options } = &row.kind else {
            return;
        };
        let (id, value, options) = (row.id.clone(), value.clone(), options.clone());
        let now = options.iter().position(|(_, v)| *v == value);
        let picked = match &self.menu_handler {
            Some(show) => {
                let lines: String = options
                    .iter()
                    .enumerate()
                    .map(|(i, (name, _))| {
                        let checked = u8::from(Some(i) == now);
                        let name = name.replace(['\t', '\n'], " ");
                        format!("C\t{}\t{checked}\t0\t{name}\n", i + 1)
                    })
                    .collect();
                usize::try_from(show(&lines))
                    .ok()
                    .and_then(|n| n.checked_sub(1))
            }
            None => Some(now.map_or(0, |i| (i + 1) % options.len().max(1))),
        };
        if let Some((_, picked)) = picked.and_then(|i| options.get(i)) {
            if *picked != value {
                self.set_preference(&id, picked);
                self.panels_stale = true;
            }
        }
    }
}
