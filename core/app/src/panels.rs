// SPDX-License-Identifier: GPL-3.0-or-later

//! The windows of controls the app draws itself ([`alpaca_ui::panel`]): the Preferences and the
//! Effects. A shell gets them with the skin's windows ([`App::windows`]); the mouse it
//! hands over goes to a panel where one is under it.
//!
//! A panel is drawn at the screen's own pixels and stays as large as it is however large the
//! skin is shown ([`App::set_panel_scale`]), so its place is kept in points on the desktop,
//! not in the skin's layout pixels.

use std::time::{Duration, Instant};

use super::screens::Area;
use super::tips::TOOLTIP_WINDOW;
use super::App;
use alpaca_skin as skin;
use alpaca_ui::paint::{damage, draw, Shape};
use alpaca_ui::panel::{Change, Kind, Outcome, Page, Palette, Panel, Spot};
use alpaca_ui::text::UiFonts;
use alpaca_ui::{Canvas, Rect};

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
    /// Its width in pixels. A skin's window has a pixel for every [`App::zoom`] points of
    /// its frame; one of the app's own has the screen's pixels.
    pub w: i32,
    /// Its height in pixels.
    pub h: i32,
    /// Its `w * h` pixels, rows top first, `0xAARRGGBB` with the color multiplied by the alpha.
    pub pixels: &'a [u32],
    /// A count that goes up whenever the pixels are drawn again.
    pub generation: u64,
    /// The part of the window the last drawing changed.
    pub changed: Rect,
    /// Whether the window has the system's shadow under it, where the system gives one: the
    /// app's own windows have, a skin's have not.
    pub shadow: bool,
    /// How much of it shows over what is behind, in percent: a skin's window as the listener
    /// set it ([`App::opacity`]), one of the app's own all of it.
    pub opacity: i32,
    /// Whether it only shows: a tooltip, which takes no mouse and no keys and is not the
    /// window in front for having come.
    pub passive: bool,
}

/// How large a panel is shown: the pixels a unit of it is, and the pixels a point of the
/// desktop is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Look {
    pub(super) scale: f32,
    pub(super) density: f32,
}

impl Default for Look {
    fn default() -> Look {
        Look {
            scale: 1.0,
            density: 1.0,
        }
    }
}

impl Look {
    /// The points that `pixels` pixels take.
    pub(super) fn points(self, pixels: i32) -> i32 {
        (pixels as f32 / self.density).ceil() as i32
    }

    /// The points that `units` units of a panel take.
    pub(super) fn points_of(self, units: i32) -> i32 {
        (units as f32 * self.scale / self.density).round() as i32
    }

    /// The unit of a panel that is `points` points from its corner.
    pub(super) fn units(self, points: i32) -> i32 {
        ((points as f32 + 0.5) * self.density / self.scale).floor() as i32
    }
}

/// A panel as the app shows it: where it is, and its pixels.
pub(super) struct PanelWindow {
    which: Which,
    panel: Panel,
    /// Its top left corner on the desktop, in points.
    at: (i32, i32),
    canvas: Canvas,
    /// The shapes the pixels were drawn from.
    shapes: Vec<Shape>,
    generation: u64,
    changed: Rect,
    /// While it is dragged by its title: where in it the mouse took hold, in points.
    grab: Option<(i32, i32)>,
    /// Whether the keys go to it: its title shows it.
    focused: bool,
}

impl PanelWindow {
    /// Where it is on the desktop, in points.
    fn frame(&self, look: Look) -> Area {
        let (w, h) = self.panel.pixels(look.scale);
        Area::new(self.at.0, self.at.1, look.points(w), look.points(h))
    }

    /// Whether the point `x`, `y` of the desktop is on it.
    fn holds(&self, look: Look, x: i32, y: i32) -> bool {
        let f = self.frame(look);
        x >= f.x && x < f.x + f.w && y >= f.y && y < f.y + f.h
    }

    /// The point `x`, `y` of the desktop in the panel's units.
    fn local(&self, look: Look, x: i32, y: i32) -> (i32, i32) {
        (look.units(x - self.at.0), look.units(y - self.at.1))
    }

    /// Draws the panel again where what it shows changed. True when it did.
    fn draw(&mut self, fonts: &mut UiFonts, active: bool, scale: f32) -> bool {
        let (w, h) = self.panel.pixels(scale);
        let shapes = self.panel.draw(fonts, active && self.focused, scale);
        let whole = self.canvas.w != w || self.canvas.h != h || self.generation == 0;
        if whole {
            self.canvas = Canvas::new(w, h);
        }
        let part = if whole {
            None
        } else {
            damage(&self.shapes, &shapes)
        };
        let changed = match part {
            Some(part) if part.width <= 0 || part.height <= 0 => return false,
            Some(part) => part.cut_to(&Rect::new(0, 0, w, h)),
            None => Rect::new(0, 0, w, h),
        };
        draw(&mut self.canvas, fonts, &shapes, Some(changed));
        self.shapes = shapes;
        self.generation += 1;
        self.changed = changed;
        true
    }
}

impl App {
    /// Says how sharp the screen is, for the windows the app draws itself: `scale` pixels to
    /// a unit of theirs, which is how much larger than on a screen of the usual sharpness the
    /// system shows everything, and `density` pixels to a point of the desktop as the shell
    /// counts points. A Mac has both the same, 2 on its sharp screens; where a point is a
    /// pixel the density is 1. Until it is said both are 1.
    ///
    /// Said before the first skin is worn, it also chooses the skin's size for a listener
    /// who never chose one: double where a point of the desktop is a pixel and the system
    /// shows everything half as large again or more, as a sharp screen on Windows and
    /// Linux does. On a Mac a point is already as large as the system wants it.
    pub fn set_panel_scale(&mut self, scale: f32, density: f32) {
        let look = Look {
            scale: scale.clamp(0.5, 8.0),
            density: density.clamp(0.5, 8.0),
        };
        if std::mem::take(&mut self.zoom_open) && self.skin.is_none() {
            self.zoom = if look.scale / look.density >= 1.5 {
                2
            } else {
                1
            };
        }
        if look != self.panel_look {
            self.panel_look = look;
            self.panels_moved = true;
            self.panels_stale = true;
            self.dialog_moved = true;
            self.info_moved = true;
        }
    }

    /// Says whether the system shows its windows dark: the app's own are then dark too, else
    /// light. Dark until it is said.
    pub fn set_dark(&mut self, dark: bool) {
        if dark != self.dark {
            self.dark = dark;
            self.panels_stale = true;
        }
    }

    /// Says where on the desktop the mouse is, in points, for the pointer call that follows:
    /// the app's own windows are finer than a layout pixel of a skin shown large. Without it
    /// they take the layout pixel's corner.
    pub fn set_pointer_point(&mut self, x: i32, y: i32) {
        self.mouse = Some((x, y));
    }

    /// The point of the desktop a pointer call's layout pixel `x`, `y` stands for: the one
    /// the shell last said, when that is in this pixel.
    pub(super) fn point(&self, x: i32, y: i32) -> (i32, i32) {
        let (ox, oy) = self.origin();
        self.mouse
            .filter(|at| self.layout_point(at.0, at.1) == (x, y))
            .unwrap_or((ox + x * self.zoom, oy + y * self.zoom))
    }

    /// Shows the Preferences window.
    pub(super) fn show_preferences(&mut self) {
        self.show_panel(Which::Preferences);
    }

    /// Shows the Effects window. The plug-ins are loaded now, if they were not yet.
    pub(super) fn show_effects(&mut self) {
        self.load_effects();
        self.show_panel(Which::Effects);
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
        let mut panel = match which {
            Which::Preferences => Panel::new(self.tr(alpaca_i18n::Key::PrefsTitle), pages, palette),
            Which::Effects => {
                Panel::new(self.tr(alpaca_i18n::Key::PrefsPageEffects), pages, palette)
            }
        };
        let look = self.panel_look;
        let view = self.view;
        if which == Which::Effects {
            let max_w = look.units((view.w - 40).max(520));
            let max_h = look.units((view.h - 60).max(380)).min(680);
            panel.set_max_size(max_w, max_h);
        }
        let (w, h) = panel.pixels(look.scale);
        let (w, h) = (look.points(w), look.points(h));
        // beside the main window where there is room, else over it, and inside the screen;
        // a second panel a little down and right of the first
        let (ox, oy) = self.origin();
        let z = self.zoom;
        let main = self.skin.as_ref().and_then(|skin| {
            let main = skin.runtime.main_window()?;
            let window = skin.windows().iter().find(|window| window.id == main.0)?;
            let r = window.rect;
            Some(Area::new(
                ox + r.left * z,
                oy + r.top * z,
                r.width * z,
                r.height * z,
            ))
        });
        let middle = (view.x + (view.w - w) / 2, view.y + (view.h - h) / 2);
        let (mut x, mut y) = main.map_or(middle, |main| (main.x + main.w + 10, main.y));
        if x + w > view.x + view.w {
            x = main.map_or(view.x, |main| main.x - w - 10);
        }
        let shift = 20 * self.panels.len() as i32;
        x = (x + shift).clamp(view.x, (view.x + view.w - w).max(view.x));
        y = (y + shift).clamp(view.y, (view.y + view.h - h).max(view.y));
        self.panels.push(PanelWindow {
            which,
            panel,
            at: (x, y),
            canvas: Canvas::new(0, 0),
            shapes: Vec::new(),
            generation: 0,
            changed: Rect::new(0, 0, 0, 0),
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

    /// The colors of the app's own windows: dark or light, as the system is.
    pub(super) fn palette(&self) -> Palette {
        if self.dark {
            Palette::dark()
        } else {
            Palette::light()
        }
    }

    /// Brings the panels up to date with what they show and draws those that changed. Says
    /// what changed, as [`Skin::step`](alpaca_skin::Skin::step) does.
    pub(super) fn step_panels(&mut self) -> u32 {
        let mut flags = 0;
        if std::mem::take(&mut self.panels_moved) {
            flags |= skin::MOVED;
        }
        if self.panels.is_empty() {
            return flags;
        }
        let eq_version = self.player.borrow().eq_version();
        if eq_version != self.seen_eq_version {
            self.seen_eq_version = eq_version;
            self.panels_stale = true;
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
        let scale = self.panel_look.scale;
        let mut fonts = match self.ui_fonts.take() {
            Some(fonts) => fonts,
            None => self.ui_fonts(),
        };
        let mut sized = false;
        for window in &mut self.panels {
            let before = (window.canvas.w, window.canvas.h);
            if window.draw(&mut fonts, active, scale) {
                flags |= skin::DRAWN;
                sized |= before != (window.canvas.w, window.canvas.h);
            }
        }
        self.ui_fonts = Some(fonts);
        if sized {
            flags |= skin::MOVED;
        }
        flags
    }

    /// Every window the shell shows, bottom to top: the skin's as the last step left them,
    /// then the app's own, which lie over them, the dialog over those, and the tooltip over all. Each with where it is on the desktop in
    /// points and its pixels.
    pub fn windows(&self) -> Vec<View<'_>> {
        let (ox, oy) = self.origin();
        let z = self.zoom;
        let frame = |r: walkit::draw::Rect| {
            Area::new(ox + r.left * z, oy + r.top * z, r.width * z, r.height * z)
        };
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
                changed: Rect::new(
                    window.changed.left,
                    window.changed.top,
                    window.changed.width,
                    window.changed.height,
                ),
                shadow: false,
                opacity: self.opacity,
                passive: false,
            })
            .collect();
        let look = self.panel_look;
        for window in self.panels.iter().filter(|w| w.generation > 0) {
            views.push(View {
                id: window.which.id(),
                frame: Area::new(
                    window.at.0,
                    window.at.1,
                    look.points(window.canvas.w),
                    look.points(window.canvas.h),
                ),
                w: window.canvas.w,
                h: window.canvas.h,
                pixels: &window.canvas.pixels,
                generation: window.generation,
                changed: window.changed,
                shadow: true,
                opacity: 100,
                passive: false,
            });
        }
        views.extend(self.library_view());
        views.extend(self.info_view());
        views.extend(self.dialog_view());
        if let Some(tip) = &self.tip {
            views.push(View {
                id: TOOLTIP_WINDOW,
                frame: Area::new(
                    tip.at.0,
                    tip.at.1,
                    look.points(tip.canvas.w),
                    look.points(tip.canvas.h),
                ),
                w: tip.canvas.w,
                h: tip.canvas.h,
                pixels: &tip.canvas.pixels,
                generation: tip.generation,
                changed: Rect::new(0, 0, tip.canvas.w, tip.canvas.h),
                shadow: true,
                opacity: 100,
                passive: true,
            });
        }
        views
    }

    /// Translates any open panel windows whose ids appear in `ids` by `(dx, dy)` points.
    pub(super) fn move_panels_by(&mut self, ids: &[u32], dx: i32, dy: i32) {
        for panel in &mut self.panels {
            if ids.contains(&panel.which.id()) {
                panel.at.0 += dx;
                panel.at.1 += dy;
            }
        }
        self.move_info_by(ids, dx, dy);
    }

    /// The window the keys go to after `from` when the listener goes through the app's
    /// windows, with Ctrl+Tab as in Winamp or the system's key for it: the skin's from the
    /// top of the screen down, then the app's own as they lie; `back` goes the other way.
    /// From a window that is none of them it is the first, or the last going back. `None`
    /// while fewer than two windows show.
    pub fn window_after(&self, from: u32, back: bool) -> Option<u32> {
        let views = self.windows();
        let taking = views.iter().filter(|view| !view.passive);
        let (mut skin, own): (Vec<&View<'_>>, Vec<&View<'_>>) =
            taking.partition(|view| view.id < PREFERENCES_WINDOW);
        skin.sort_by_key(|view| (view.frame.y, view.frame.x));
        let order: Vec<u32> = skin.iter().chain(&own).map(|view| view.id).collect();
        let count = order.len();
        if count < 2 {
            return None;
        }
        let next = match (order.iter().position(|id| *id == from), back) {
            (Some(at), false) => (at + 1) % count,
            (Some(at), true) => (at + count - 1) % count,
            (None, false) => 0,
            (None, true) => count - 1,
        };
        Some(order[next])
    }

    // the mouse on a panel; each says whether a panel took it

    /// The panel at the point `x`, `y` of the desktop: the one on top there.
    fn panel_under(&self, x: i32, y: i32) -> Option<Which> {
        let look = self.panel_look;
        self.panels
            .iter()
            .rev()
            .find(|window| window.holds(look, x, y))
            .map(|window| window.which)
    }

    fn panel_mut(&mut self, which: Which) -> Option<&mut PanelWindow> {
        self.panels.iter_mut().find(|w| w.which == which)
    }

    /// Whether a panel is at `x`, `y` on the viewport, in layout pixels as the pointer calls
    /// take places.
    pub(super) fn panel_at(&self, x: i32, y: i32) -> bool {
        let (x, y) = self.point(x, y);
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
        let (x, y) = self.point(x, y);
        let look = self.panel_look;
        let under = self.panel_under(x, y);
        for window in &mut self.panels {
            window.focused = Some(window.which) == under;
        }
        let Some(which) = under else {
            return false;
        };
        self.rest_done();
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
            let local = window.local(look, x, y);
            if window.panel.press(local.0, local.1) == Some(Spot::Title) {
                window.grab = Some((x - window.at.0, y - window.at.1));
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
        let (x, y) = self.point(x, y);
        let look = self.panel_look;
        let view = self.view;
        let mut change = None;
        let mut moved = false;
        if let Some(window) = self.panel_mut(which) {
            if let Some((gx, gy)) = window.grab {
                // its top stays where a screen shows it
                let w = window.frame(look).w;
                let at = (
                    (x - gx).clamp(view.x + 40 - w, view.x + view.w - 40),
                    (y - gy).clamp(view.y, view.y + view.h - 16),
                );
                moved = at != window.at;
                window.at = at;
            } else {
                let local = window.local(look, x, y);
                change = window.panel.drag(local.0, local.1);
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
        let (x, y) = self.point(x, y);
        let look = self.panel_look;
        let Some(window) = self.panel_mut(which) else {
            return true;
        };
        window.grab = None;
        let local = window.local(look, x, y);
        match window.panel.release(local.0, local.1) {
            Outcome::Nothing => {}
            Outcome::Close => self.close_panel(which),
            Outcome::Changed(change) => self.panel_changed(which, &change),
            Outcome::Choose(row) => self.choose(which, row),
            Outcome::ChooseCell(row, col, sub) => self.choose_cell(which, row, col, sub),
        }
        true
    }

    /// Passes Shift fine-drag state to every open panel.
    pub(super) fn panel_fine(&mut self, fine: bool) {
        for window in &mut self.panels {
            window.panel.set_fine(fine);
        }
    }

    /// Double click at viewport layout pixel `x`, `y` on a panel: resets sliders/faders.
    pub(super) fn panel_double_click(&mut self, x: i32, y: i32) -> bool {
        let (x, y) = self.point(x, y);
        let look = self.panel_look;
        let Some(which) = self.panel_under(x, y) else {
            return false;
        };
        self.panel_pressed = None;
        let outcome = self.panel_mut(which).map_or(Outcome::Nothing, |window| {
            window.grab = None;
            let local = window.local(look, x, y);
            window.panel.double_click(local.0, local.1)
        });
        match outcome {
            Outcome::Changed(change) => self.panel_changed(which, &change),
            Outcome::Choose(row) => self.choose(which, row),
            Outcome::ChooseCell(row, col, sub) => self.choose_cell(which, row, col, sub),
            Outcome::Close => self.close_panel(which),
            Outcome::Nothing => {}
        }
        true
    }

    /// Mouse wheel or trackpad scroll at viewport layout pixel `at` over a panel.
    pub(super) fn panel_wheel(&mut self, at: (i32, i32), dx: f32, dy: f32, precise: bool) -> bool {
        let (x, y) = self.point(at.0, at.1);
        let look = self.panel_look;
        let Some(which) = self.panel_under(x, y) else {
            return false;
        };
        let scale = if precise {
            look.density / look.scale
        } else {
            1.0
        };
        let change = self.panel_mut(which).and_then(|window| {
            let local = window.local(look, x, y);
            window
                .panel
                .wheel(local.0, local.1, dx * scale, dy * scale, precise)
        });
        if let Some(change) = change {
            self.panel_changed(which, &change);
        }
        true
    }

    pub(super) fn panel_hover(&mut self, x: i32, y: i32) -> bool {
        let (x, y) = self.point(x, y);
        let look = self.panel_look;
        let under = self.panel_under(x, y);
        let mut rests = None;
        for window in &mut self.panels {
            if Some(window.which) == under {
                let local = window.local(look, x, y);
                window.panel.hover(local.0, local.1);
                let said = window.panel.help_at(local.0, local.1);
                rests = said.map(|(row, help)| {
                    let on = (window.which, window.panel.page(), row);
                    (on, help.to_string())
                });
            } else {
                window.panel.leave();
            }
        }
        self.rest_on(rests.as_ref().map(|(on, help)| (*on, help.as_str())));
        under.is_some()
    }

    pub(super) fn panel_leave(&mut self) {
        for window in &mut self.panels {
            window.panel.leave();
        }
        self.rest_on(None);
    }

    /// The keys go to window `window` now: a panel shows whether that is itself. True when
    /// `window` is a panel.
    pub(super) fn panel_focus(&mut self, window: u32) -> bool {
        let which = Which::of(window);
        for panel in &mut self.panels {
            panel.focused = Some(panel.which) == which;
        }
        self.info_focus(window);
        which.is_some() || window == super::INFO_WINDOW
    }

    /// A key pressed in window `window`. In a panel Escape closes it, and Tab, the arrows,
    /// Space and Return work its rows ([`Panel::key`]). True when the panel took the key;
    /// its other keys are the player's.
    pub(super) fn panel_key(&mut self, window: u32, key: &str) -> bool {
        let Some(which) = Which::of(window) else {
            return false;
        };
        if key == "escape" {
            self.close_panel(which);
            return true;
        }
        let outcome = self.panel_mut(which).and_then(|w| w.panel.key(key));
        match outcome {
            None => return false,
            Some(Outcome::Changed(change)) => self.panel_changed(which, &change),
            Some(Outcome::Choose(row)) => self.choose(which, row),
            Some(Outcome::ChooseCell(row, col, sub)) => self.choose_cell(which, row, col, sub),
            Some(Outcome::Close) => self.close_panel(which),
            Some(Outcome::Nothing) => {}
        }
        true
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
        self.choose_row(which, &row);
    }

    fn choose_cell(&mut self, which: Which, row: usize, col: usize, sub: usize) {
        let Some(row) = self
            .panel_mut(which)
            .and_then(|w| w.panel.cell_row(row, col, sub).cloned())
        else {
            return;
        };
        self.choose_row(which, &row);
    }

    fn choose_row(&mut self, which: Which, row: &alpaca_ui::panel::Row) {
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
