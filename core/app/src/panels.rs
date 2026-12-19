// SPDX-License-Identifier: GPL-3.0-or-later

//! The unified Settings & Effects window drawn directly by the app ([`alpaca_ui::settings`]).
//!
//! A shell receives its frame and pixels through [`App::windows`] and routes pointer, wheel,
//! keyboard, and text events to it like any other overlay window.

use std::time::{Duration, Instant};

use alpaca_prefs::{Route, SettingsModel};
use alpaca_skin as skin;
use alpaca_ui::paint::{damage, draw, Shape};
use alpaca_ui::panel::Palette;
use alpaca_ui::settings::{RackEvent, SettingsOutcome, SettingsView};
use alpaca_ui::text::UiFonts;
use alpaca_ui::{Canvas, Rect};

use super::prefs::TOAST_SHOWS;
use super::screens::Area;
use super::tips::TOOLTIP_WINDOW;
use super::App;

/// The id of the unified Settings & Effects window among the windows a shell shows.
pub const PREFERENCES_WINDOW: u32 = 0x8000_0001;

/// Baseline interval to poll passive state when nothing explicitly marked the window stale.
const ROWS_READ_EVERY: Duration = Duration::from_millis(500);
/// Faster poll interval on the Effects page while audio is playing (peak limiter readout).
const EFFECTS_PLAYING_EVERY: Duration = Duration::from_millis(100);

/// One window a shell shows: one of the skin's, or one the app draws itself.
pub struct View<'a> {
    /// Its id: the engine's for a skin's window, [`PREFERENCES_WINDOW`] and the like for the
    /// app's own.
    pub id: u32,
    /// Where it is on the desktop, in points.
    pub frame: Area,
    /// Its backing width in pixels, including any double-resolution artwork.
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

    /// The points that `units` panel units take.
    pub(super) fn points_of(self, units: i32) -> i32 {
        (units as f32 * self.scale / self.density).round() as i32
    }

    /// The unit of a panel that is `points` points from its corner.
    pub(super) fn units(self, points: i32) -> i32 {
        ((points as f32 + 0.5) * self.density / self.scale).floor() as i32
    }
}

/// The unified Preferences / Effects window hosted by `App`.
pub(super) struct SettingsWindow {
    pub(super) view: SettingsView,
    cached_model: SettingsModel,
    /// Top-left corner on the desktop, in points.
    pub(super) at: (i32, i32),
    canvas: Canvas,
    shapes: Vec<Shape>,
    pub(super) generation: u64,
    changed: Rect,
    /// Grab offset in points while dragging the window by its title bar.
    grab: Option<(i32, i32)>,
    focused: bool,
    active_drawn: bool,
    scale_drawn: f32,
    opened_at: Instant,
}

impl SettingsWindow {
    fn frame(&self, look: Look) -> Area {
        let (w, h) = self.view.pixels(look.scale);
        Area::new(self.at.0, self.at.1, look.points(w), look.points(h))
    }

    fn holds(&self, look: Look, x: i32, y: i32) -> bool {
        let f = self.frame(look);
        x >= f.x && x < f.x + f.w && y >= f.y && y < f.y + f.h
    }

    fn local(&self, look: Look, x: i32, y: i32) -> (i32, i32) {
        (look.units(x - self.at.0), look.units(y - self.at.1))
    }

    fn draw(&mut self, fonts: &mut UiFonts, active: bool, scale: f32) -> bool {
        let (w, h) = self.view.pixels(scale);
        let shapes = self.view.draw(fonts, active && self.focused, scale);
        self.active_drawn = active;
        self.scale_drawn = scale;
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
    /// Sets display scaling (`scale` pixel density factor and `density` desktop points factor)
    /// for app-drawn windows.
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
            self.update_skin_density();
            self.panels_moved = true;
            self.panels_stale = true;
            self.dialog_moved = true;
            self.info_moved = true;
        }
    }

    /// Render at two samples per layout pixel on Retina or at an even integer zoom.
    pub(super) fn update_skin_density(&mut self) {
        if let Some(skin) = self.skin.as_mut() {
            skin.set_high_density(self.panel_look.density >= 1.5 || self.zoom % 2 == 0);
        }
    }

    /// Sets light or dark theme appearance for app-drawn windows.
    pub fn set_dark(&mut self, dark: bool) {
        if dark != self.dark {
            self.dark = dark;
            self.panels_stale = true;
        }
    }

    /// Sets the exact pointer coordinate in desktop points for the pointer event that follows.
    pub fn set_pointer_point(&mut self, x: i32, y: i32) {
        self.mouse = Some((x, y));
    }

    /// Converts a skin layout-pixel point `(x, y)` into desktop points.
    pub(super) fn point(&self, x: i32, y: i32) -> (i32, i32) {
        let (ox, oy) = self.origin();
        self.mouse
            .filter(|at| self.layout_point(at.0, at.1) == (x, y))
            .unwrap_or((ox + x * self.zoom, oy + y * self.zoom))
    }

    /// Opens or focuses the unified Preferences window at its current route.
    pub(super) fn show_preferences(&mut self) {
        if matches!(
            self.last_prefs_route,
            Route::AddSource | Route::SourceDetail(_)
        ) {
            self.ensure_accounts_asked();
        }
        if let Some(window) = self.settings_window.as_mut() {
            window.focused = true;
            self.panels_moved = true;
            self.panels_stale = true;
            return;
        }
        let palette = self.palette();
        let model = self.settings_model();
        let mut view = SettingsView::new(model.clone(), palette);
        let look = self.panel_look;
        let area = self.view;
        let max_w = look.units((area.w - 40).max(520));
        let max_h = look.units((area.h - 60).max(380)).min(700);
        view.set_max_size(max_w, max_h);
        let (w, h) = view.pixels(look.scale);
        let (w, h) = (look.points(w), look.points(h));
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
        let middle = (area.x + (area.w - w) / 2, area.y + (area.h - h) / 2);
        let (mut x, mut y) = main.map_or(middle, |main| (main.x + main.w + 10, main.y));
        if x + w > area.x + area.w {
            x = main.map_or(area.x, |main| main.x - w - 10);
        }
        x = x.clamp(area.x, (area.x + area.w - w).max(area.x));
        y = y.clamp(area.y, (area.y + area.h - h).max(area.y));
        self.settings_window = Some(SettingsWindow {
            view,
            cached_model: model,
            at: (x, y),
            canvas: Canvas::new(0, 0),
            shapes: Vec::new(),
            generation: 0,
            changed: Rect::new(0, 0, 0, 0),
            grab: None,
            focused: true,
            active_drawn: self.active,
            scale_drawn: look.scale,
            opened_at: Instant::now(),
        });
        self.panels_read = Instant::now();
        self.panels_moved = true;
    }

    /// Opens the unified Preferences window directly on Sound -> Effects & EQ.
    pub(super) fn show_effects(&mut self) {
        self.load_effects();
        self.last_prefs_route = Route::Effects;
        self.panels_stale = true;
        self.show_preferences();
    }

    /// Switches to Effects and expands the newly added effect at `index`.
    pub(super) fn show_effect_page(&mut self, index: usize) {
        let id = self
            .player
            .borrow()
            .rack
            .effects()
            .get(index)
            .map(|e| e.plugin.info.id.clone());
        self.show_effects();
        if let (Some(id), Some(window)) = (id, self.settings_window.as_mut()) {
            window.view.set_effect_expanded(&id, true);
        }
    }

    /// Closes the Preferences window when open.
    pub fn close_preferences(&mut self) {
        if self.settings_window.take().is_some() {
            self.panels_moved = true;
            self.panel_pressed = false;
        }
    }

    /// Closes the Effects view (closes the unified window if Effects or Plug-ins is active).
    pub fn close_effects(&mut self) {
        if self.effects_shown() {
            self.close_preferences();
        }
    }

    /// Whether the unified Preferences window is open.
    pub fn preferences_shown(&self) -> bool {
        self.settings_window.is_some()
    }

    /// Whether the unified Preferences window is open and showing Effects or Plug-ins.
    pub fn effects_shown(&self) -> bool {
        self.settings_window.is_some()
            && matches!(self.last_prefs_route, Route::Effects | Route::Plugins)
    }

    /// Color palette matching dark or light mode.
    pub(super) fn palette(&self) -> Palette {
        if self.dark {
            Palette::dark()
        } else {
            Palette::light()
        }
    }

    /// Milliseconds until the next animation frame, toast expiry, or playing rack refresh.
    pub(super) fn settings_due_ms(&self) -> Option<i64> {
        let mut soonest: Option<i64> = None;
        if let Some((_, at)) = &self.prefs_toast {
            let left = TOAST_SHOWS
                .checked_sub(at.elapsed())
                .map_or(0, |d| d.as_millis() as i64 + 1);
            soonest = Some(soonest.map_or(left, |cur| cur.min(left)));
        }
        if let Some(window) = &self.settings_window {
            if let Some(ms) = window.view.next_due_ms() {
                soonest = Some(soonest.map_or(ms, |cur| cur.min(ms)));
            }
            if matches!(self.last_prefs_route, Route::Effects)
                && self.player.borrow().status() == alpaca_player::Status::Playing
            {
                let left = EFFECTS_PLAYING_EVERY
                    .checked_sub(self.panels_read.elapsed())
                    .map_or(1, |d| d.as_millis() as i64 + 1);
                soonest = Some(soonest.map_or(left, |cur| cur.min(left)));
            }
        }
        soonest
    }

    /// Refreshes and draws the Preferences window when needed.
    pub(super) fn step_panels(&mut self) -> u32 {
        let mut flags = 0;
        if std::mem::take(&mut self.panels_moved) {
            flags |= skin::MOVED;
        }
        if self.settings_window.is_none() {
            return flags;
        }
        if let Some((_, at)) = &self.prefs_toast {
            if at.elapsed() >= TOAST_SHOWS {
                self.prefs_toast = None;
                self.panels_stale = true;
            }
        }
        let eq_version = self.player.borrow().eq_version();
        if eq_version != self.seen_eq_version {
            self.seen_eq_version = eq_version;
            self.panels_stale = true;
        }
        let poll = if matches!(self.last_prefs_route, Route::Effects)
            && self.player.borrow().status() == alpaca_player::Status::Playing
        {
            EFFECTS_PLAYING_EVERY
        } else {
            ROWS_READ_EVERY
        };
        let stale = std::mem::take(&mut self.panels_stale) || self.panels_read.elapsed() >= poll;
        if stale {
            self.panels_read = Instant::now();
            let palette = self.palette();
            let model = self.settings_model();
            let look = self.panel_look;
            let area = self.view;
            if let Some(window) = self.settings_window.as_mut() {
                window.view.set_palette(palette);
                let max_w = look.units((area.w - 40).max(520));
                let max_h = look.units((area.h - 60).max(380)).min(700);
                window.view.set_max_size(max_w, max_h);
                if window.cached_model != model {
                    window.cached_model = model.clone();
                    window.view.set_model(model);
                }
            }
        }

        let active = self.active;
        let scale = self.panel_look.scale;
        let needs_draw = {
            let Some(window) = self.settings_window.as_mut() else {
                return flags;
            };
            let now_ms = window.opened_at.elapsed().as_millis() as u64;
            window.view.tick(now_ms);
            window.generation == 0
                || window.view.needs_draw()
                || window.active_drawn != active
                || window.scale_drawn != scale
        };
        if !needs_draw {
            return flags;
        }

        let mut fonts = match self.ui_fonts.take() {
            Some(fonts) => fonts,
            None => self.ui_fonts(),
        };
        let (drawn, sized) = if let Some(window) = self.settings_window.as_mut() {
            let before = (window.canvas.w, window.canvas.h);
            let drawn = window.draw(&mut fonts, active, scale);
            let sized = drawn && before != (window.canvas.w, window.canvas.h);
            (drawn, sized)
        } else {
            (false, false)
        };
        self.ui_fonts = Some(fonts);
        if drawn {
            flags |= skin::DRAWN;
        }
        if sized {
            flags |= skin::MOVED;
        }
        flags
    }

    /// Every window the shell shows, bottom to top.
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
        if let Some(window) = self.settings_window.as_ref().filter(|w| w.generation > 0) {
            views.push(View {
                id: PREFERENCES_WINDOW,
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
        if ids.contains(&PREFERENCES_WINDOW) {
            if let Some(window) = &mut self.settings_window {
                window.at.0 += dx;
                window.at.1 += dy;
            }
        }
        self.move_info_by(ids, dx, dy);
    }

    /// The window keyboard focus moves to next or previous via system cycling.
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

    /// Whether the Preferences window lies under viewport layout pixel `(x, y)`.
    pub(super) fn panel_at(&self, x: i32, y: i32) -> bool {
        let (x, y) = self.point(x, y);
        let look = self.panel_look;
        self.settings_window
            .as_ref()
            .is_some_and(|w| w.holds(look, x, y))
    }

    pub(super) fn panel_down(&mut self, x: i32, y: i32) -> bool {
        let (x, y) = self.point(x, y);
        let look = self.panel_look;
        let under = self
            .settings_window
            .as_ref()
            .is_some_and(|w| w.holds(look, x, y));
        if let Some(window) = self.settings_window.as_mut() {
            window.focused = under;
        }
        if !under {
            return false;
        }
        self.rest_done();
        self.panel_pressed = true;
        let outcome = if let Some(window) = self.settings_window.as_mut() {
            let local = window.local(look, x, y);
            if window.view.press(local.0, local.1) {
                window.grab = Some((x - window.at.0, y - window.at.1));
                None
            } else {
                window.view.drag(local.0, local.1)
            }
        } else {
            None
        };
        if let Some(outcome) = outcome {
            self.apply_settings_outcome(outcome);
        }
        true
    }

    pub(super) fn panel_move(&mut self, x: i32, y: i32) -> bool {
        if !self.panel_pressed {
            return false;
        }
        let (x, y) = self.point(x, y);
        let look = self.panel_look;
        let area = self.view;
        let mut outcome = None;
        let mut moved = false;
        if let Some(window) = self.settings_window.as_mut() {
            if let Some((gx, gy)) = window.grab {
                let w = window.frame(look).w;
                let at = (
                    (x - gx).clamp(area.x + 40 - w, area.x + area.w - 40),
                    (y - gy).clamp(area.y, area.y + area.h - 16),
                );
                moved = at != window.at;
                window.at = at;
            } else {
                let local = window.local(look, x, y);
                outcome = window.view.drag(local.0, local.1);
            }
        }
        self.panels_moved |= moved;
        if let Some(outcome) = outcome {
            self.apply_settings_outcome(outcome);
        }
        true
    }

    pub(super) fn panel_up(&mut self, x: i32, y: i32) -> bool {
        if !self.panel_pressed {
            return false;
        }
        self.panel_pressed = false;
        let (x, y) = self.point(x, y);
        let look = self.panel_look;
        let Some(window) = self.settings_window.as_mut() else {
            return true;
        };
        window.grab = None;
        let local = window.local(look, x, y);
        let outcome = window.view.release(local.0, local.1);
        self.apply_settings_outcome(outcome);
        true
    }

    /// Passes Shift fine-drag state to the open Settings window.
    pub(super) fn panel_fine(&mut self, fine: bool) {
        if let Some(window) = self.settings_window.as_mut() {
            window.view.set_fine(fine);
        }
    }

    /// Double click at viewport layout pixel `(x, y)` on the Settings window.
    pub(super) fn panel_double_click(&mut self, x: i32, y: i32) -> bool {
        let (x, y) = self.point(x, y);
        let look = self.panel_look;
        let under = self
            .settings_window
            .as_ref()
            .is_some_and(|w| w.holds(look, x, y));
        if !under {
            return false;
        }
        self.panel_pressed = false;
        let outcome = if let Some(window) = self.settings_window.as_mut() {
            window.grab = None;
            let local = window.local(look, x, y);
            window.view.double_click(local.0, local.1)
        } else {
            SettingsOutcome::Nothing
        };
        self.apply_settings_outcome(outcome);
        true
    }

    /// Mouse wheel or trackpad scroll at viewport layout pixel `at` over the Settings window.
    pub(super) fn panel_wheel(&mut self, at: (i32, i32), dx: f32, dy: f32, precise: bool) -> bool {
        let (x, y) = self.point(at.0, at.1);
        let look = self.panel_look;
        let Some(window) = self.settings_window.as_mut() else {
            return false;
        };
        if !window.holds(look, x, y) {
            return false;
        }
        let scale = if precise {
            look.density / look.scale
        } else {
            1.0
        };
        let local = window.local(look, x, y);
        window
            .view
            .wheel(local.0, local.1, dx * scale, dy * scale, precise);
        true
    }

    pub(super) fn panel_hover(&mut self, x: i32, y: i32) -> bool {
        let (x, y) = self.point(x, y);
        let look = self.panel_look;
        let mut rests = None;
        let under = self
            .settings_window
            .as_ref()
            .is_some_and(|w| w.holds(look, x, y));
        if let Some(window) = self.settings_window.as_mut() {
            if under {
                let local = window.local(look, x, y);
                window.view.hover(local.0, local.1);
                rests = window.view.help_at(local.0, local.1);
            } else {
                window.view.leave();
            }
        }
        self.rest_on(
            rests
                .as_ref()
                .map(|(spot, help)| ((PREFERENCES_WINDOW, spot.as_str()), help.as_str())),
        );
        under
    }

    pub(super) fn panel_leave(&mut self) {
        if let Some(window) = self.settings_window.as_mut() {
            window.view.leave();
        }
        self.rest_on(None);
    }

    /// Updates focus highlight when the OS focuses window `window`.
    pub(super) fn panel_focus(&mut self, window: u32) -> bool {
        let focused = window == PREFERENCES_WINDOW;
        if let Some(win) = self.settings_window.as_mut() {
            win.focused = focused;
        }
        self.info_focus(window);
        focused || window == super::INFO_WINDOW
    }

    /// Handles a key press targeted at window `window`.
    pub(super) fn panel_key(&mut self, window: u32, key: &str) -> bool {
        if window != PREFERENCES_WINDOW {
            return false;
        }
        let Some(outcome) = self.settings_window.as_mut().and_then(|w| w.view.key(key)) else {
            return false;
        };
        self.apply_settings_outcome(outcome);
        true
    }

    /// Whether `window` currently has an active text field in Settings.
    pub(super) fn settings_takes_text(&self, window: u32) -> bool {
        window == PREFERENCES_WINDOW
            && self
                .settings_window
                .as_ref()
                .is_some_and(|w| w.view.takes_text())
    }

    /// Inserts typed text into the focused Settings inline field.
    pub(super) fn settings_type_text(&mut self, text: &str) -> bool {
        self.settings_window
            .as_mut()
            .is_some_and(|w| w.view.type_text(text))
    }

    /// Returns selected text in the focused Settings inline field (if non-secret).
    pub(super) fn settings_selected_text(&self) -> Option<String> {
        let text = self.settings_window.as_ref()?.view.selected_text();
        (!text.is_empty()).then_some(text)
    }

    fn apply_settings_outcome(&mut self, outcome: SettingsOutcome) {
        match outcome {
            SettingsOutcome::Nothing => {}
            SettingsOutcome::Close => self.close_preferences(),
            SettingsOutcome::Navigate(route) => {
                if matches!(route, Route::Effects | Route::Plugins) {
                    self.load_effects();
                }
                if matches!(route, Route::AddSource | Route::SourceDetail(_)) {
                    self.ensure_accounts_asked();
                }
                self.last_prefs_route = route;
                self.panels_stale = true;
            }
            SettingsOutcome::Changed { id, value } => {
                self.set_preference(&id, &value);
            }
            SettingsOutcome::Choose { id, value, options } => {
                self.choose_setting(&id, &value, &options);
            }
            SettingsOutcome::Rack(event) => self.apply_rack_event(&event),
            SettingsOutcome::SubmitSignIn { source_id, values } => {
                self.submit_sign_in(&source_id, values);
            }
            SettingsOutcome::StartSignIn { source_id } => self.sign_in(&source_id),
            SettingsOutcome::CancelSignIn { .. } => self.cancel_sign_in(),
            SettingsOutcome::SignOut { source_id } => self.sign_out(&source_id),
            SettingsOutcome::SetSourceSetting {
                source_id,
                setting_id,
                value,
            } => {
                self.set_source_setting(&source_id, &setting_id, &value);
            }
            SettingsOutcome::CheckSourceUpdate { source_id } => {
                self.start_check_plugin_update(&source_id);
            }
            SettingsOutcome::RemoveSource { source_id } => {
                if self.remove_source(&source_id) {
                    self.last_prefs_route = Route::LocalMusic;
                    self.panels_stale = true;
                }
            }
            SettingsOutcome::UndoToast => self.undo_effect_reset(),
            SettingsOutcome::DismissToast => {
                self.prefs_toast = None;
                self.panels_stale = true;
            }
        }
    }

    fn choose_setting(&mut self, id: &str, value: &str, options: &[(String, String)]) {
        if options.is_empty() {
            return;
        }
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
            None => Some(now.map_or(0, |i| (i + 1) % options.len())),
        };
        let Some((_, picked)) = picked.and_then(|i| options.get(i)) else {
            return;
        };
        if picked == value {
            return;
        }
        if let Some(rest) = id.strip_prefix("rack.choice.") {
            if let Some((ei, pi)) = rest.split_once('.') {
                if let (Ok(effect_index), Ok(param_index), Ok(val)) = (
                    ei.parse::<usize>(),
                    pi.parse::<usize>(),
                    picked.parse::<f32>(),
                ) {
                    self.apply_rack_event(&RackEvent::SetParam {
                        effect_index,
                        param_index,
                        value: val,
                    });
                }
            }
            return;
        }
        if let Some(rest) = id.strip_prefix("source.set.") {
            if let Some((source_id, setting_id)) = rest.split_once('/') {
                self.set_source_setting(source_id, setting_id, picked);
            }
            return;
        }
        self.set_preference(id, picked);
    }
}
