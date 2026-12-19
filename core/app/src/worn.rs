// SPDX-License-Identifier: GPL-3.0-or-later

//! The skin worn: wearing one, where its windows are, running it and answering its buttons.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

use super::screens::{self, Area};
use super::skin_player::SkinPlayer;
use super::{command, number_of, pixel, App, Ask, Menu, MenuHandler, Request, DEFAULT_SKIN};
use alpaca_player::{GIVES_UP_AFTER, REQUEST_OPEN_FILES};
use alpaca_skin::host::HostAction;
use alpaca_skin::{self as skin, Skin};

impl App {
    /// The skin worn.
    pub fn skin(&mut self) -> Option<&mut Skin> {
        self.skin.as_deref_mut()
    }

    /// The engine's id of the skin's main window; `None` when no skin is worn or it has none.
    pub fn main_window(&self) -> Option<u32> {
        self.skin.as_ref()?.runtime.main_window().map(|id| id.0)
    }

    /// Window `window` of the skin, by the engine's id, is the one the keys go to now, by
    /// another way than a press on it: the skin shows it as the one in front, and the window
    /// that was as one behind.
    pub fn focus(&mut self, window: u32) {
        let dialog = self.dialog_focus(window);
        let library = self.library_focus(window);
        if self.panel_focus(window) || dialog || library {
            return;
        }
        if let Some(skin) = self.skin.as_mut() {
            skin.runtime.focus_window(Skin::window_id(window));
        }
    }

    /// Whether the app has the keyboard: while another app has it, every window of the skin
    /// is drawn inactive, as Winamp's are, and the window that had the focus shows it again
    /// when the app is active again.
    pub fn set_active(&mut self, active: bool) {
        self.active = active;
        if let Some(skin) = self.skin.as_mut() {
            skin.runtime.set_app_active(active);
        }
    }

    /// The file name of the skin worn.
    pub fn skin_name(&self) -> String {
        self.worn
            .as_ref()
            .and_then(|file| file.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// The viewport in layout pixels: the part of the screen the main window is on, from
    /// [`App::origin`].
    pub(super) fn viewport(&self) -> (i32, i32) {
        let (x, y) = self.origin();
        (
            (self.view.x + self.view.w - x).div_euclid(self.zoom).max(1),
            (self.view.y + self.view.h - y).div_euclid(self.zoom).max(1),
        )
    }

    /// Every window's top left corner on the desktop in points, by the engine's id, as the
    /// last step left them.
    pub fn places(&self) -> Vec<(u32, (i32, i32))> {
        let (ox, oy) = self.origin();
        let windows = self.skin.as_ref().map_or(&[][..], |skin| skin.windows());
        windows
            .iter()
            .map(|w| {
                (
                    w.id,
                    (ox + w.rect.left * self.zoom, oy + w.rect.top * self.zoom),
                )
            })
            .collect()
    }

    /// Every window of the skin on the desktop, in points, bottom to top, by the engine's id,
    /// as the last step left them: where a shell puts its window for each, `zoom` points to a
    /// layout pixel.
    pub fn frames(&self) -> Vec<(u32, Area)> {
        let (ox, oy) = self.origin();
        let z = self.zoom;
        let windows = self.skin.as_ref().map_or(&[][..], |skin| skin.windows());
        windows
            .iter()
            .map(|w| {
                let r = w.rect;
                let area = Area::new(ox + r.left * z, oy + r.top * z, r.width * z, r.height * z);
                (w.id, area)
            })
            .collect()
    }

    /// The place `x`, `y` on the desktop, in points, as the layout pixel of the viewport it is
    /// in: what the pointer calls take.
    pub fn layout_point(&self, x: i32, y: i32) -> (i32, i32) {
        let (ox, oy) = self.origin();
        (
            (x - ox).div_euclid(self.zoom),
            (y - oy).div_euclid(self.zoom),
        )
    }

    /// Runs `f` on the app and gives its answer. A panic in it, which is the engine's when it
    /// comes from the skin, is reported and gives `fallback`, and the skin worn does nothing
    /// more ([`App::step`] gives 0 for it). A shell makes its calls into the app through this,
    /// so a skin that breaks the engine does not take the app down with it.
    pub fn guarded<T>(&mut self, fallback: T, f: impl FnOnce(&mut App) -> T) -> T {
        match catch_unwind(AssertUnwindSafe(|| f(self))) {
            Ok(answer) => answer,
            Err(payload) => {
                eprintln!("alpaca: {}", panic_text(payload.as_ref()));
                if let Some(skin) = self.skin.as_mut() {
                    skin.broken = true;
                }
                fallback
            }
        }
    }

    /// Every window on the desktop, in points, by the engine's id, as the engine has them
    /// now, and which of them is the main window.
    fn on_desktop(&mut self) -> (Vec<(u32, Area)>, usize) {
        let (zoom, (ox, oy)) = (self.zoom, self.origin());
        let Some(skin) = self.skin.as_mut() else {
            return (Vec::new(), 0);
        };
        let main = skin.runtime.main_window();
        let ids = skin.runtime.window_ids();
        let windows: Vec<(u32, Area)> = ids
            .iter()
            .map(|id| {
                let r = skin.runtime.window_rect(*id);
                let area = Area::new(
                    ox + r.left * zoom,
                    oy + r.top * zoom,
                    r.width * zoom,
                    r.height * zoom,
                );
                (id.0, area)
            })
            .collect();
        let main = main
            .and_then(|main| windows.iter().position(|(id, _)| *id == main.0))
            .unwrap_or(0);
        (windows, main)
    }

    /// Puts the windows `at` places on the desktop, and the viewport on the screen of `view`.
    /// `was` is where they are now.
    fn put(&mut self, was: &[(u32, Area)], at: &[Area], view: Area) {
        let moved = view != self.view;
        self.view = view;
        let (zoom, (ox, oy)) = (self.zoom, self.origin());
        let (w, h) = self.viewport();
        let Some(skin) = self.skin.as_mut() else {
            return;
        };
        skin.set_viewport(w, h);
        for ((id, before), area) in was.iter().zip(at) {
            // a new viewport counts every window from another corner
            if moved || before != area {
                skin.place_window(*id, pixel(area.x - ox, zoom), pixel(area.y - oy, zoom));
            }
        }
        // the engine has a window's new place after a step: the places are asked for next
        skin.step();
    }

    /// Translates the windows in `ids` by `(dx, dy)` desktop points when the window manager
    /// itself placed, clamped, or moved their OS window, keeping the app's coordinates in sync.
    pub fn moved_by(&mut self, ids: &[u32], dx: i32, dy: i32) {
        if (dx, dy) == (0, 0) || ids.is_empty() {
            return;
        }
        let (zoom, (ox, oy)) = (self.zoom, self.origin());
        let (windows, _) = self.on_desktop();
        if let Some(skin) = self.skin.as_mut() {
            let mut moved = false;
            for (id, area) in &windows {
                if ids.contains(id) {
                    skin.place_window(
                        *id,
                        pixel(area.x + dx - ox, zoom),
                        pixel(area.y + dy - oy, zoom),
                    );
                    moved = true;
                }
            }
            if moved {
                skin.step();
            }
        }
        self.move_panels_by(ids, dx, dy);
        if ids.contains(&crate::LIBRARY_WINDOW) {
            self.move_library_by(dx, dy);
        }
        if ids.contains(&crate::DIALOG_WINDOW) {
            self.move_dialog_by(dx, dy);
        }
    }

    /// Keeps every window where a screen shows it, and the viewport on the screen the main
    /// window is on, so that it snaps to that screen's edges and a window opened later opens
    /// there. Nothing is done while the mouse is down. Says whether a window was put
    /// somewhere else.
    pub(super) fn settle(&mut self) -> bool {
        if self.pressed_at.is_some() || self.release.is_some() {
            return false;
        }
        self.unsettled = false;
        let before = std::mem::take(&mut self.before);
        let (windows, main) = self.on_desktop();
        if windows.is_empty() {
            self.view = self.screens[0];
            return false;
        }
        let now: Vec<Area> = windows.iter().map(|(_, area)| *area).collect();
        let at = screens::into_view(&now, main, &self.screens, &before);
        let view = screens::screen_of(at[main], &self.screens)
            .map_or(self.screens[0], |i| self.screens[i]);
        if at == now && view == self.view {
            return false;
        }
        self.put(&windows, &at, view);
        true
    }

    /// The main window's corner on the desktop, in points.
    pub(super) fn main_place(&mut self) -> Option<(i32, i32)> {
        let (zoom, (ox, oy)) = (self.zoom, self.origin());
        let skin = self.skin.as_mut()?;
        let main = skin.runtime.main_window()?;
        let rect = skin.runtime.window_rect(main);
        Some((ox + rect.left * zoom, oy + rect.top * zoom))
    }

    /// Writes down where the player is, for every skin: the main window's corner on the
    /// desktop in points, and the screen it is on, so that a screen gone or moved is seen as
    /// such. And how the skin worn sets its windows out around its main window, for when it is
    /// worn again: each one's corner, and the size they were kept at, since the windows are
    /// that many points apart for each of the skin's pixels.
    pub(super) fn keep_places(&mut self) {
        let places = self.places();
        if places.is_empty() {
            return;
        }
        let prefix = format!("at.{}.", self.skin_name());
        self.settings.clear(&prefix);
        for &(id, (x, y)) in &places {
            self.settings
                .set(&format!("{prefix}{id}"), Some(&format!("{x},{y}")));
        }
        self.settings
            .set(&format!("{prefix}zoom"), Some(&self.zoom.to_string()));
        let main = self.main_window();
        if let Some((_, (x, y))) = places.iter().find(|(id, _)| Some(*id) == main) {
            self.settings.set("corner", Some(&format!("{x},{y}")));
            let Area { x, y, w, h } = self.view;
            self.settings
                .set("screen", Some(&format!("{x},{y},{w},{h}")));
        }
    }

    /// Writes down what the skin worn keeps for itself: what its scripts wrote down (a
    /// drawer left open, a pane's width, the tab shown) and its color theme, for when it is
    /// worn again.
    pub(super) fn keep_skin_state(&mut self) {
        let Some(skin) = self.skin.as_ref() else {
            return;
        };
        let kept = skin.kept();
        let prefix = format!("kept.{}.", self.skin_name());
        self.settings.clear(&prefix);
        self.settings
            .set(&format!("{prefix}theme"), kept.theme.as_deref());
        for (name, value) in &kept.settings.attributes {
            self.settings.set(&format!("{prefix}a.{name}"), Some(value));
        }
        for (name, value) in &kept.settings.strings {
            self.settings.set(&format!("{prefix}s.{name}"), Some(value));
        }
        for (name, value) in &kept.settings.ints {
            self.settings
                .set(&format!("{prefix}i.{name}"), Some(&value.to_string()));
        }
    }

    /// What the skin with the file name `name` kept when it was last worn; nothing for one
    /// never worn.
    fn kept_skin_state(&self, name: &str) -> skin::Kept {
        let prefix = format!("kept.{name}.");
        let mut kept = skin::Kept::default();
        for key in self.settings.keys(&prefix) {
            let Some(value) = self.settings.get(key) else {
                continue;
            };
            let rest = &key[prefix.len()..];
            if rest == "theme" {
                kept.theme = Some(value.to_string());
            } else if let Some(name) = rest.strip_prefix("a.") {
                kept.settings
                    .attributes
                    .insert(name.to_string(), value.to_string());
            } else if let Some(name) = rest.strip_prefix("s.") {
                kept.settings
                    .strings
                    .insert(name.to_string(), value.to_string());
            } else if let Some(name) = rest.strip_prefix("i.") {
                if let Ok(value) = value.parse() {
                    kept.settings.ints.insert(name.to_string(), value);
                }
            }
        }
        kept
    }

    /// Wears the skin at `file` in place of the one worn, with its windows where they were
    /// when it was last worn, or else with its main window where the last skin's was. When it
    /// does not open, the skin worn stays and the shell is asked to say why.
    pub fn wear(&mut self, file: &Path) -> bool {
        match self.open_skin(file) {
            Ok(()) => true,
            Err(message) => {
                self.request(Request::Error(message));
                false
            }
        }
    }

    fn open_skin(&mut self, file: &Path) -> Result<(), String> {
        let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let name = file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        // under a classic skin lies walkit-classic, which gives the pictures a skin leaves out;
        // under a modern one Alpaca's element set; under both Arial and Tahoma
        let base = self
            .options
            .base
            .clone()
            .unwrap_or_else(|| self.builtin(DEFAULT_SKIN));
        let base = std::fs::read(base).ok().map(skin::unzip).transpose()?;
        let wasabi = match &self.options.wasabi {
            Some(zip) => std::fs::read(zip).ok().map(skin::unzip).transpose()?,
            None => Some(skin::read_folder(&self.resources.join("wasabi"))),
        };
        let fonts = self.fonts.clone();
        let player = self.player.clone();
        let quiet = self.vis_quiet.clone();
        // the skin worn goes: what it kept is written down first, also for when the skin
        // opened is the same one again
        if self.skin.is_some() {
            self.keep_skin_state();
        }
        let kept = self.kept_skin_state(&name);
        let mut skin = Skin::open(
            bytes,
            &name,
            base,
            wasabi,
            &fonts,
            file.parent(),
            self.viewport(),
            Some(&kept),
            |_| Box::new(SkinPlayer(player, quiet)),
        )?;
        let moving = self.player.clone();
        skin.before_step = Some(Box::new(move || moving.borrow_mut().poll()));
        // its places are kept too, as the engine has them now: a window moved since the last
        // step shows at its new place after the engine's next one
        if let Some(old) = self.skin.as_mut() {
            old.step();
            self.keep_places();
            self.keep_switches();
            self.main_corner = self.main_place();
        }
        // the visualizer showed in the old skin's windows: it shows in the new one's, if it
        // has a visualizer window. A classic skin takes it from the Milkdrop window too, which
        // closes once it shows in the skin.
        let vis_in_skin = self.vis_area.take().is_some() || (self.vis_open && skin.classic);
        self.vis_unsure = true;
        if vis_in_skin {
            // placed as when the Visualizer command opens it
            self.vis_window_opening = if skin.show_vis_window(true) {
                super::visualizer::OPENING_STEPS
            } else {
                0
            };
            self.request(Request::VisArea);
        }
        skin.set_vis_title(self.vis_engine().window_title());
        self.skin = Some(Box::new(skin));
        self.worn = Some(file.to_path_buf());
        // the new skin's list starts at its top, and is brought to the current song again
        self.followed = None;
        self.give_menu_handler();
        self.tell_switches();
        self.apply_switches();

        self.update_skin_density();
        self.put_back_places(&name);
        self.request(Request::Skin);
        self.request(Request::Menu);
        Ok(())
    }

    /// Puts the windows of the skin just worn, the one with the file name `name`: its main
    /// window where the player was, whatever skin it was then, in this run or the last; the
    /// others as far from it in the skin's own pixels as they were when this skin was last
    /// worn, whatever the size was then (in points they would be twice as far apart, or half,
    /// after a change of the size), else as the skin sets them out. The first start opens a
    /// little in from the main screen's top left corner. Then every window is kept where a
    /// screen shows it.
    fn put_back_places(&mut self, name: &str) {
        let prefix = format!("at.{name}.");
        let kept: Vec<(u32, (i32, i32))> = self
            .settings
            .keys(&prefix)
            .into_iter()
            .filter_map(|key| {
                let id = key[prefix.len()..].parse().ok()?;
                Some((id, parse_point(self.settings.get(key)?)?))
            })
            .collect();
        let kept_zoom = number_of(&self.settings, &format!("{prefix}zoom"))
            .filter(|zoom| *zoom >= 1)
            .unwrap_or(1);
        let zoom = self.zoom;
        let main_screen = self.screens[0];
        let (windows, main) = self.on_desktop();
        let Some(&(main_id, anchor)) = windows.get(main) else {
            return;
        };
        let kept_main = kept
            .iter()
            .find(|(id, _)| *id == main_id)
            .map(|(_, at)| *at);
        let (corner, before) = match self.main_corner.take() {
            Some(corner) => (Some(corner), Vec::new()),
            None => self.kept_corner(name, main_id),
        };
        let corner = corner.unwrap_or((main_screen.x + 120, main_screen.y + 80));
        let at: Vec<Area> = windows
            .iter()
            .map(|(id, area)| {
                let kept = kept.iter().find(|(kept, _)| kept == id).map(|(_, at)| *at);
                let (x, y) = match (kept_main, kept) {
                    (Some(from), Some(at)) => (
                        corner.0 + pixel(at.0 - from.0, kept_zoom) * zoom,
                        corner.1 + pixel(at.1 - from.1, kept_zoom) * zoom,
                    ),
                    // where the skin sets it out from the main window
                    _ => (corner.0 + area.x - anchor.x, corner.1 + area.y - anchor.y),
                };
                Area::new(x, y, area.w, area.h)
            })
            .collect();
        let at = screens::into_view(&at, main, &self.screens, &before);
        let view =
            screens::screen_of(at[main], &self.screens).map_or(main_screen, |i| self.screens[i]);
        self.put(&windows, &at, view);
        self.unsettled = false;
        self.before.clear();
    }

    /// Where the last run left the player: the main window's corner on the desktop, and the
    /// screen it was on. Settings from before the place was one for every skin have it by
    /// skin, under the skin `name` with the main window `main`; those from before the screens
    /// were known count from the main screen's top left corner.
    fn kept_corner(&self, name: &str, main: u32) -> (Option<(i32, i32)>, Vec<Area>) {
        let screen = |key: &str| self.settings.get(key).and_then(parse_area);
        if let Some(corner) = self.settings.get("corner").and_then(parse_point) {
            return (Some(corner), screen("screen").into_iter().collect());
        }
        let prefix = format!("at.{name}.");
        let kept = screen(&format!("{prefix}screen"));
        let (sx, sy) = match kept {
            Some(_) => (0, 0),
            None => (self.screens[0].x, self.screens[0].y),
        };
        let corner = self
            .settings
            .get(&format!("{prefix}{main}"))
            .and_then(parse_point)
            .map(|(x, y)| (x + sx, y + sy));
        (corner, kept.into_iter().collect())
    }

    /// Sets how the skin's own popup menus are shown, for this skin and every one after it.
    /// The handler is called from inside a mouse call and must not call the app.
    pub fn set_menu_handler(&mut self, handler: Option<MenuHandler>) {
        self.menu_handler = handler;
        self.give_menu_handler();
    }

    fn give_menu_handler(&mut self) {
        let handler = self.menu_handler.clone();
        if let Some(skin) = self.skin.as_mut() {
            let shown = self.menu_shown.clone();
            skin.set_menu_handler(handler.map(|show| -> alpaca_skin::host::MenuHandler {
                Box::new(move |menu| {
                    shown.set(true);
                    show(menu)
                })
            }));
        }
    }

    /// Tells the skin which of the app's switches are on, so its buttons show them.
    pub(super) fn tell_switches(&mut self) {
        let (double, on_top, vis, ml) = (
            self.zoom > 1,
            self.on_top,
            self.vis_running(),
            self.library_shown(),
        );
        let random = self.vis_random();
        // while Milkdrop shows, the skin's own visualizers get silence, as in Winamp
        self.vis_quiet.set(vis);
        if let Some(skin) = self.skin.as_mut() {
            skin.set_switch("doublesize", double);
            skin.set_switch("ontop", on_top);
            skin.set_switch("vis", vis);
            skin.set_switch("ml", ml);
            // a modern skin's Random button for the visualizer (Winamp Modern's)
            skin.set_switch("visrandom", random);
        }
    }

    /// Runs the skin and answers what its buttons asked for. Says what changed, as
    /// [`Skin::step`] does; nothing once the skin broke ([`App::guarded`]).
    pub fn step(&mut self) -> u32 {
        if self.skin.as_ref().is_some_and(|skin| skin.broken) {
            return 0;
        }
        if self.playlist_due == 1 {
            self.playlist_due = 0;
            self.put_back_playlist();
        }
        self.let_go_when_due();
        self.fade_step();
        let mut flags = self.skin.as_mut().map_or(0, |skin| skin.step());
        self.step_connect();
        self.follow_accounts();
        flags |= self.step_panels();
        flags |= self.step_library();
        flags |= self.step_info();
        flags |= self.step_dialog();
        flags |= self.step_tip();
        // after a drag, or when the screens changed: the windows are kept in view, stepped
        // again where they were put elsewhere, so the shell has their places now
        if (flags & skin::MOVED != 0 || self.unsettled) && self.settle() {
            flags |= skin::MOVED;
        }
        if flags != 0 || std::mem::take(&mut self.vis_unsure) || self.vis_window_opening > 0 {
            self.follow_vis_area();
        }
        if self.playlist_due == 2 {
            self.playlist_due = 1;
        }
        self.follow_the_song();
        // files of the playlist that were not read show what they are once they are
        if self.player.borrow_mut().take_filled() {
            self.refresh_skin();
        }
        // a few songs in a row could not be played: the player stopped, and the listener
        // is told why
        if self.player.borrow_mut().take_gave_up() {
            let why = self.player.borrow().failure().map(|failure| failure.says());
            let told = format!(
                "Stopped: {GIVES_UP_AFTER} songs in a row could not be played.\n\n{}",
                why.unwrap_or_default()
            );
            self.request(Request::Error(told));
        }
        if self.player.borrow_mut().take_requests() & REQUEST_OPEN_FILES != 0 {
            self.request(Request::Ask(Ask::OpenSongs));
        }
        // seed DB/catalog rating onto the current entry if it wasn't read from file tags
        if let Some(path) = self
            .player
            .borrow()
            .entry()
            .filter(|e| e.rating == 0)
            .map(|e| e.path.clone())
        {
            let db_rating = self.library_rating(&path);
            if db_rating > 0 {
                self.player
                    .borrow_mut()
                    .set_rating_for_path(&path, db_rating);
            }
        }
        let rating_requests = self.player.borrow_mut().take_rating_requests();
        for (path, rating) in rating_requests {
            self.persist_skin_rating(&path, rating);
        }
        let actions = self
            .skin
            .as_mut()
            .map(|skin| skin.take_actions())
            .unwrap_or_default();
        for action in actions {
            self.asked(&action);
        }
        flags
    }

    /// Milliseconds until the app next has something to do by itself, and so until the next
    /// [`App::step`]: 0 for now, -1 for never. It is the skin's own clock, now while the
    /// playlist waits to be put back, the moment a release held back is told, and the
    /// moment a panel's tooltip comes or goes.
    pub fn next_due_ms(&mut self) -> i64 {
        if self.playlist_due > 0 {
            return 0;
        }
        // a stop that fades is stepped as a screen draws
        if self.fade.is_some() {
            return 16;
        }
        let skin = self.skin.as_mut().map_or(-1, |skin| skin.next_due_ms());
        // a release held back is told when its press has shown long enough, and a row of
        // a panel says what it is for once the mouse has rested on it
        [
            self.release_due_ms(),
            self.rest_due_ms(),
            self.settings_due_ms(),
            self.library_due_ms(),
            self.scan_due_ms(),
            self.accounts_due_ms(),
            // files read on a thread are taken over as they come
            self.player.borrow().reading().then_some(100),
            // LAN Connect polls inbound handoffs & remote commands even when paused/idle
            self.connect_due_ms(),
            // what is said of a song that could not be played goes again by itself
            self.player
                .borrow()
                .trouble(crate::TROUBLE_SHOWS)
                .map(|_| 500),
        ]
        .into_iter()
        .flatten()
        .fold(skin, |soonest, due| {
            if soonest < 0 || due < soonest {
                due
            } else {
                soonest
            }
        })
    }

    /// Answers something a button of the skin asked of the app: `action` is what the engine
    /// handed its host, by Winamp's names.
    pub fn asked(&mut self, action: &HostAction) {
        let (ox, oy) = self.origin();
        let at = action
            .at
            .map(|(x, y)| (ox + x * self.zoom, oy + y * self.zoom));
        let popup = |menu: Menu| Request::Popup { menu, at };
        match (action.name.as_str(), action.param.as_deref()) {
            ("CLOSE", _) => self.request(Request::Quit),
            ("MINIMIZE", _) => self.request(Request::Hide),
            ("DOUBLESIZE", _) => self.command(command::DOUBLE_SIZE),
            ("ALWAYS_ON_TOP", _) => self.command(command::ON_TOP),
            // the clutter bar's O, I and V
            ("MENU", Some("alpaca:effects")) => self.command(command::EFFECTS),
            ("MENU", Some("wa5:options")) => self.request(popup(Menu::Options)),
            ("TRACKINFO", _) => {
                let player = self.player.borrow();
                let row = player.index();
                let any = !player.entries().is_empty();
                drop(player);
                if any {
                    self.show_file_info(row);
                }
            }
            ("VIS_MENU", _) => self.request(popup(Menu::Visualization)),
            // a double click on the visualizer asks for Milkdrop
            ("VIS_FS", _) => {
                if !self.milkdrop_shown() {
                    self.toggle_milkdrop();
                }
            }
            ("MENU" | "SYSMENU" | "CONTROLMENU", _) => self.request(popup(Menu::Popup)),
            ("ABOUT", _) => self.request(Request::About),
            ("TOGGLE" | "SHOW", Some("vis")) => self.command(command::VISUALIZER),
            ("TOGGLE" | "SHOW", Some("ml")) => self.command(command::LIBRARY),
            // a classic skin's visualizer window's buttons
            ("VIS_NEXT", _) if self.vis_running() => {
                self.vis_key("right");
            }
            ("VIS_PREV", _) if self.vis_running() => {
                self.vis_key("left");
            }
            // the Random button: on or off, as it now shows
            ("VIS_RANDOM", on) => self.set_vis_random(on == Some("1")),
            ("EQ_PRESETS", _) => self.request(popup(Menu::Equalizer)),
            // a modern skin's playlist buttons: the app shows the menu for each
            ("PE_ADD", _) => self.request(popup(Menu::PlaylistAdd)),
            ("PE_REM", _) => self.request(popup(Menu::PlaylistRemove)),
            ("PE_SEL", _) => self.request(popup(Menu::PlaylistSelect)),
            ("PE_MISC", _) => self.request(popup(Menu::PlaylistMisc)),
            ("PE_LIST", _) => self.request(popup(Menu::PlaylistList)),
            // a right click on a row: the menu is about that row, unless it is one of several
            // selected
            ("PLAYLIST_MENU", row) => {
                if let Some(row) = row.and_then(|row| row.trim().parse::<usize>().ok()) {
                    if !self.selection().contains(&row) {
                        self.select(&[row]);
                    }
                }
                self.request(popup(Menu::PlaylistRow));
            }
            // a classic playlist's bottom buttons: the skin drew the menu, and this is the pick
            ("PLAYLIST", Some(pick)) => match pick {
                "add_file" => self.command(command::ADD_FILES),
                "add_dir" => self.command(command::ADD_FOLDER),
                "add_url" => self.command(command::ADD_URL),
                "remove_selected" => self.command(command::REMOVE_SELECTED),
                "crop" => self.command(command::CROP),
                "remove_all" | "list_new" => self.command(command::CLEAR),
                "remove_misc" => self.request(popup(Menu::RemoveMisc)),
                "select_all" => self.command(command::SELECT_ALL),
                "select_none" => self.command(command::SELECT_NONE),
                "select_invert" => self.command(command::SELECT_INVERT),
                "sort" => self.request(popup(Menu::Sort)),
                "file_info" => self.command(command::FILE_INFO),
                "misc_options" => self.request(popup(Menu::MiscOptions)),
                "list_load" => self.command(command::LOAD_LIST),
                "list_save" => self.command(command::SAVE_LIST),
                _ => {}
            },
            _ => {}
        }
    }
}

/// A place kept as `x,y`.
pub(super) fn parse_point(text: &str) -> Option<(i32, i32)> {
    let (x, y) = text.split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

/// A rectangle kept as `x,y,w,h`.
fn parse_area(text: &str) -> Option<Area> {
    let mut parts = text.split(',').map(|part| part.trim().parse::<i32>().ok());
    let mut next = || parts.next().flatten();
    Some(Area::new(next()?, next()?, next()?, next()?))
}

/// The text of a panic's payload.
pub fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "the engine stopped".into())
}
