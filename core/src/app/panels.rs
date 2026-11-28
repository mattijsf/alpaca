// SPDX-License-Identifier: GPL-3.0-or-later

//! The windows of controls the app draws itself ([`crate::panel`]): the Preferences and the
//! Effects. A shell that shows them says so ([`App::set_draws_panels`]) and gets them with
//! the skin's windows ([`App::windows`]); the mouse it hands over goes to a panel where one
//! is under it.

use std::time::{Duration, Instant};

use walkit::draw::{DrawCmd, Rect};

use super::screens::Area;
use super::{App, Request};
use crate::host::Assets;
use crate::panel::{Change, Kind, Outcome, Page, Palette, Panel, Spot};
use crate::render::{damage, draw_window, Canvas, ShapeCache};
use crate::skin::{self, font_files};

/// The id of the Preferences window among the windows a shell shows: past every id the
/// engine gives a skin's.
pub const PREFERENCES_WINDOW: u32 = 0x8000_0001;
/// The id of the Effects window.
pub const EFFECTS_WINDOW: u32 = 0x8000_0002;

/// How often a panel's rows are read again with nothing said to have changed.
const ROWS_READ_EVERY: Duration = Duration::from_millis(500);

/// One of the windows the app draws itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Which {
    /// The Preferences.
    Preferences,
    /// The Effects: the rack, a page for each effect.
    Effects,
}

impl Which {
    fn id(self) -> u32 {
        match self {
            Which::Preferences => PREFERENCES_WINDOW,
            Which::Effects => EFFECTS_WINDOW,
        }
    }

    fn of(id: u32) -> Option<Which> {
        [Which::Preferences, Which::Effects]
            .into_iter()
            .find(|which| which.id() == id)
    }
}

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
    which: Which,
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
        // a list of another length is drawn whole, over what was there
        let only = (!whole && part.is_some()).then_some(changed);
        if only.is_none() {
            self.canvas.pixels.fill(0);
        }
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
    /// ([`Request::Preferences`], [`Request::Effects`]).
    pub fn set_draws_panels(&mut self, draws: bool) {
        self.draws_panels = draws;
    }

    /// Shows the Preferences: the app's own window of them where the shell shows those, else
    /// the shell's.
    pub(super) fn show_preferences(&mut self) {
        if self.draws_panels {
            self.show_panel(Which::Preferences);
        } else {
            self.request(Request::Preferences);
        }
    }

    /// Shows the Effects: the app's own window of them where the shell shows those, else the
    /// shell's. The plug-ins are loaded now, if they were not yet.
    pub(super) fn show_effects(&mut self) {
        if self.draws_panels {
            self.load_effects();
            self.show_panel(Which::Effects);
        } else {
            self.request(Request::Effects);
        }
    }

    /// The pages `which` shows, as they are now.
    fn pages_of(&self, which: Which) -> Vec<Page> {
        match which {
            Which::Preferences => self.preference_pages(),
            Which::Effects => self.effect_pages(),
        }
    }

    /// Opens the panel `which`, or brings it to the front when it is open.
    fn show_panel(&mut self, which: Which) {
        for window in &mut self.panels {
            window.focused = false;
        }
        if let Some(at) = self.panels.iter().position(|w| w.which == which) {
            let mut window = self.panels.remove(at);
            window.focused = true;
            self.panels.push(window);
            self.panels_moved = true;
            return;
        }
        let palette = self.palette();
        let pages = self.pages_of(which);
        let panel = match which {
            Which::Preferences => Panel::new("Preferences", pages, palette),
            Which::Effects => Panel::with_side("Effects", pages, palette),
        };
        let (w, h) = panel.size();
        // beside the main window where there is room, else over it, and inside the screen;
        // a second panel a little down and right of the first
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
        let shift = 20 * self.panels.len() as i32;
        x = (x + shift).clamp(0, (vw - w).max(0));
        y = (y + shift).clamp(0, (vh - h).max(0));
        self.panels.push(PanelWindow {
            which,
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

    fn close_panel(&mut self, which: Which) {
        let before = self.panels.len();
        self.panels.retain(|window| window.which != which);
        if self.panels.len() != before {
            self.panels_moved = true;
            if self.panel_pressed == Some(which) {
                self.panel_pressed = None;
            }
        }
    }

    /// Closes the Preferences window, when the app shows it itself.
    pub fn close_preferences(&mut self) {
        self.close_panel(Which::Preferences);
    }

    /// Closes the Effects window, when the app shows it itself.
    pub fn close_effects(&mut self) {
        self.close_panel(Which::Effects);
    }

    /// Whether the app shows its own Preferences window now.
    pub fn preferences_shown(&self) -> bool {
        self.panels.iter().any(|w| w.which == Which::Preferences)
    }

    /// Whether the app shows its own Effects window now.
    pub fn effects_shown(&self) -> bool {
        self.panels.iter().any(|w| w.which == Which::Effects)
    }

    /// The size changes from `old` points a layout pixel to `new`: a panel's corner stays
    /// where it is on the desktop, as the main window's does.
    pub(super) fn panels_zoomed(&mut self, old: i32, new: i32) {
        for window in &mut self.panels {
            window.at = (
                window.at.0 * old / new.max(1),
                window.at.1 * old / new.max(1),
            );
            self.panels_moved = true;
        }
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
        if self.panels.is_empty() {
            return flags;
        }
        // the rows are read again when the app says something changed, and now and then for
        // what changes without it saying so, as shuffle by the skin's own button
        let due = self.panels_read.elapsed() >= ROWS_READ_EVERY;
        if std::mem::take(&mut self.panels_stale) || due {
            self.panels_read = Instant::now();
            let palette = self.palette();
            for at in 0..self.panels.len() {
                let pages = self.pages_of(self.panels[at].which);
                let window = &mut self.panels[at];
                window.panel.set_pages(pages);
                window.panel.palette = palette;
            }
        }
        let active = self.active;
        let mut sized = false;
        for window in &mut self.panels {
            let before = (window.canvas.w, window.canvas.h);
            if window.draw(active) {
                flags |= skin::DRAWN;
                sized |= before != (window.canvas.w, window.canvas.h);
            }
        }
        if sized {
            flags |= skin::MOVED;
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
        for window in self.panels.iter().filter(|w| w.generation > 0) {
            views.push(View {
                id: window.which.id(),
                frame: frame(Rect::new(
                    window.at.0,
                    window.at.1,
                    window.canvas.w,
                    window.canvas.h,
                )),
                w: window.canvas.w,
                h: window.canvas.h,
                pixels: &window.canvas.pixels,
                generation: window.generation,
                changed: window.changed,
            });
        }
        views
    }

    // the mouse on a panel; each says whether a panel took it

    /// The panel at `x`, `y` on the viewport: the one on top there.
    fn panel_under(&self, x: i32, y: i32) -> Option<Which> {
        self.panels
            .iter()
            .rev()
            .find(|window| window.holds(x, y))
            .map(|window| window.which)
    }

    fn panel_mut(&mut self, which: Which) -> Option<&mut PanelWindow> {
        self.panels.iter_mut().find(|w| w.which == which)
    }

    /// Whether a panel is at `x`, `y` on the viewport.
    pub(super) fn panel_at(&self, x: i32, y: i32) -> bool {
        self.panel_under(x, y).is_some()
    }

    /// Does what a row of `which` was set to.
    fn panel_changed(&mut self, which: Which, change: &Change) {
        match which {
            Which::Preferences => self.set_preference(&change.id, &change.value),
            Which::Effects => {
                let page = self.panel_mut(which).map_or(0, |w| w.panel.page());
                self.set_effect_row(page, &change.id, &change.value);
            }
        }
        self.panels_stale = true;
    }

    pub(super) fn panel_down(&mut self, x: i32, y: i32) -> bool {
        let under = self.panel_under(x, y);
        for window in &mut self.panels {
            window.focused = Some(window.which) == under;
        }
        let Some(which) = under else {
            return false;
        };
        // the one pressed comes to the front
        if let Some(at) = self.panels.iter().position(|w| w.which == which) {
            if at + 1 != self.panels.len() {
                let window = self.panels.remove(at);
                self.panels.push(window);
                self.panels_moved = true;
            }
        }
        self.panel_pressed = Some(which);
        let mut change = None;
        if let Some(window) = self.panel_mut(which) {
            let local = (x - window.at.0, y - window.at.1);
            if window.panel.press(local.0, local.1) == Some(Spot::Title) {
                window.grab = Some(local);
            }
            // a slider goes to where it is pressed
            change = window.panel.drag(local.0, local.1);
        }
        if let Some(change) = change {
            self.panel_changed(which, &change);
        }
        true
    }

    pub(super) fn panel_move(&mut self, x: i32, y: i32) -> bool {
        let Some(which) = self.panel_pressed else {
            return false;
        };
        let (vw, vh) = self.viewport();
        let mut change = None;
        let mut moved = false;
        if let Some(window) = self.panel_mut(which) {
            if let Some((gx, gy)) = window.grab {
                // its title stays where a screen shows it
                let (w, _) = window.panel.size();
                let at = ((x - gx).clamp(40 - w, vw - 40), (y - gy).clamp(0, vh - 16));
                moved = at != window.at;
                window.at = at;
            } else {
                change = window.panel.drag(x - window.at.0, y - window.at.1);
            }
        }
        self.panels_moved |= moved;
        if let Some(change) = change {
            self.panel_changed(which, &change);
        }
        true
    }

    pub(super) fn panel_up(&mut self, x: i32, y: i32) -> bool {
        let Some(which) = self.panel_pressed.take() else {
            return false;
        };
        let Some(window) = self.panel_mut(which) else {
            return true;
        };
        window.grab = None;
        match window.panel.release(x - window.at.0, y - window.at.1) {
            Outcome::Nothing => {}
            Outcome::Close => self.close_panel(which),
            Outcome::Changed(change) => self.panel_changed(which, &change),
            Outcome::Choose(row) => self.choose(which, row),
        }
        true
    }

    pub(super) fn panel_hover(&mut self, x: i32, y: i32) -> bool {
        let under = self.panel_under(x, y);
        for window in &mut self.panels {
            if Some(window.which) == under {
                window.panel.hover(x - window.at.0, y - window.at.1);
            } else {
                window.panel.leave();
            }
        }
        under.is_some()
    }

    pub(super) fn panel_leave(&mut self) {
        for window in &mut self.panels {
            window.panel.leave();
        }
    }

    /// The keys go to window `window` now: a panel shows whether that is itself. True when
    /// `window` is a panel.
    pub(super) fn panel_focus(&mut self, window: u32) -> bool {
        let which = Which::of(window);
        for panel in &mut self.panels {
            panel.focused = Some(panel.which) == which;
        }
        which.is_some()
    }

    /// A key pressed in window `window`: Escape closes a panel. True when it was a panel's.
    pub(super) fn panel_key(&mut self, window: u32, key: &str) -> bool {
        match Which::of(window) {
            Some(which) if key == "escape" => {
                self.close_panel(which);
                true
            }
            _ => false,
        }
    }

    /// Lets the listener pick one of the options of the choice at `row` of the panel `which`,
    /// from the system's popup menu where the shell shows those, and sets it. Without a way
    /// to show a menu the next option is taken.
    fn choose(&mut self, which: Which, row: usize) {
        let Some(row) = self
            .panel_mut(which)
            .and_then(|w| w.panel.row(row).cloned())
        else {
            return;
        };
        let Kind::Choice { value, options } = &row.kind else {
            return;
        };
        let now = options.iter().position(|(_, v)| v == value);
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
            if picked != value {
                let change = Change {
                    id: row.id.clone(),
                    value: picked.clone(),
                };
                self.panel_changed(which, &change);
            }
        }
    }

    /// Shows page `page` of the Effects window, when it is open: the effect just added.
    pub(super) fn show_effect_page(&mut self, page: usize) {
        let pages = self.effect_pages();
        if let Some(window) = self.panel_mut(Which::Effects) {
            window.panel.set_pages(pages);
            window.panel.show_page(page);
        }
        self.panels_stale = true;
    }
}
