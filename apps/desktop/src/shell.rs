// SPDX-License-Identifier: GPL-3.0-or-later

//! The app's windows on the desktop: one for each window of the skin worn.
//!
//! The shell tells the app where the screens are and starts it. After every step it puts a
//! window where the app has each of the skin's ([`App::frames`]) and hands over the pixels of
//! those that changed, then sleeps until the app next has something to do. The mouse goes to
//! the app in layout pixels ([`App::layout_point`]), the keys by their names. What the app
//! asks of the shell is done in [`Shell::answer`].

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use alpaca_app::{command, menu_items, App, Area, Ask, MediaKey, Menu, Request};
use alpaca_player::Status;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseScrollDelta, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::keyboard::ModifiersState;
use winit::window::{Icon, Theme, WindowId};

use crate::present;

mod checks;
mod cursors;
mod groups;
mod mouse;
mod shown;
mod typing;
mod vis;
mod windows;

use checks::Check;
use shown::{level, Shown};
use windows::Retiring;

/// Lifecycle of a left-button drag: separates widget drags from live-snapping window drags so
/// cluster topology stays frozen until release.
pub(super) enum DragState {
    Idle,
    Pending(u32),
    Widget,
    Window(u32),
}

impl DragState {
    pub(super) fn is_active(&self) -> bool {
        !matches!(self, DragState::Idle)
    }
}

/// The soonest the app is stepped again: a frame of a fast screen.
const SOONEST: Duration = Duration::from_millis(8);
/// How often a song that plays with no window in sight is asked whether it is over.
const UNSEEN_POLL: Duration = Duration::from_millis(500);
/// Fallback ceiling for a newly mapped X11 window waiting on its first `RedrawRequested`.
const STAGING_TIMEOUT: Duration = Duration::from_millis(80);
/// Post-resize grace (~2 frames at 60 Hz) before dropping an absorbed click-through overlay.
const RETIRE_GRACE: Duration = Duration::from_millis(35);
/// Hard ceiling for dropping a retiring overlay if `Resized` never arrives.
const RETIRE_TIMEOUT: Duration = Duration::from_millis(120);
/// Wake interval while staging or retiring X11 transitions are in flight.
const TRANSITION_POLL: Duration = Duration::from_millis(16);

/// What wakes the shell from outside its windows' events.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Wake {
    /// An item of the menu bar was picked: the command's number.
    Command(i32),
    /// The system asked the app to open files: `present::take_opened` has them.
    Opened,
    /// A key for the player from the system's media controls.
    Media(MediaKey),
    /// The system's key for the app's next window was pressed; `true` goes back.
    Cycle(bool),
    /// A key that edits the field being typed in, which the system keeps from a window.
    Edit(present::Edit),
    /// The panel the app asked for is gone: the shell's `picked` has what was picked in it.
    Answered,
}

/// The shell: the app, and a window for each of the skin's.
pub(crate) struct Shell {
    args: Vec<String>,
    resources: PathBuf,
    /// Wakes the event loop, for the menu bar's picks.
    proxy: EventLoopProxy<Wake>,
    app: Option<App>,
    shown: HashMap<u32, Shown>,
    /// Absorbed skin OS windows kept briefly on X11 until the growing merged cluster finishes
    /// its async resize and the compositor presents the merged pixels, eliminating attach gaps.
    retiring: Vec<Retiring>,
    /// winit's id of each OS window, to its group id.
    ids: HashMap<WindowId, u32>,
    /// Every logical app window id mapped to `(group_id, desktop_frame)`.
    members: HashMap<u32, (u32, Area)>,
    /// The OS windows from the bottom up, as last ordered.
    order: Vec<u32>,
    /// Set when every window is to be shown again, whatever the app says changed.
    stale: bool,
    /// Set when an answer to the app changed it: it is stepped again at once.
    answered: bool,
    /// Set while a popup menu is open: the app waits for the pick inside a mouse call, and is
    /// not called again until it has it.
    in_menu: Rc<Cell<bool>>,
    /// The main window's handle, for the menus the skin shows.
    owner: Rc<Cell<present::Handle>>,
    /// What the panel open now was asked for, if one is open.
    asking: Option<Ask>,
    /// What was picked in the panel once it is gone, until the app is given it.
    picked: Rc<RefCell<Option<Vec<String>>>>,
    touch: i32,
    pressed: bool,
    /// When and where the left button last went down, for a double click.
    last_press: Option<(Instant, (i32, i32))>,
    held: ModifiersState,
    /// Where the mouse is on the desktop, as last seen.
    mouse: (i32, i32),
    /// Whether the input now comes from another program, not the system's mouse: see
    /// [`Shell::mouse_at`].
    sent: bool,
    /// The files dropped on a window that the app was not told of yet: the system names
    /// them one at a time, and they are one drop.
    dropped: Vec<String>,
    /// The corner of the window such input counts from, kept while its button is down.
    sent_corner: Option<(i32, i32)>,
    /// Current left-button drag mode (widget or live-snapping window move).
    drag: DragState,
    /// Skin window ids split out of their docked cluster for the duration of the active drag.
    split_out: Vec<u32>,
    /// Latest coalesced `CursorMoved` event, flushed before non-motion input or in `about_to_wait`.
    pending_cursor: Option<(WindowId, u32, winit::dpi::PhysicalPosition<f64>)>,
    /// The skin's window the keys go to, while one of the app's windows has the focus.
    focused: Option<u32>,
    /// Whether the app has the focus, as the app was last told.
    active: bool,
    /// What the command line asked to be done by itself, each at its moment: for checking
    /// the app with nobody at the screen.
    checks: Vec<(Instant, Check)>,
    /// What `--bench` measures and what it knows of the start.
    bench: checks::Bench,
    /// The cursors shown over the skin.
    cursors: cursors::Cursors,
    /// Milkdrop, where it shows.
    vis: vis::Vis,
    /// When the app next has something to do by itself, as last worked out.
    app_due: Option<Instant>,
    /// How sharp the screen is and whether the system is dark, as last seen: what a menu
    /// the app draws itself looks like.
    look: (f64, bool),
    /// The app's icon, where a window shows one.
    icon: Option<Icon>,
}

impl Shell {
    /// The shell for the command line `args`, with what comes with the app in `resources`.
    /// The app is made when the system is ready for windows.
    pub(crate) fn new(args: Vec<String>, resources: PathBuf, proxy: EventLoopProxy<Wake>) -> Shell {
        Shell {
            args,
            resources,
            proxy,
            app: None,
            shown: HashMap::new(),
            retiring: Vec::new(),
            ids: HashMap::new(),
            members: HashMap::new(),
            order: Vec::new(),
            stale: false,
            answered: false,
            in_menu: Rc::default(),
            owner: Rc::default(),
            asking: None,
            picked: Rc::default(),
            touch: 0,
            pressed: false,
            last_press: None,
            held: ModifiersState::empty(),
            mouse: (0, 0),
            sent: false,
            dropped: Vec::new(),
            sent_corner: None,
            drag: DragState::Idle,
            split_out: Vec::new(),
            pending_cursor: None,
            focused: None,
            active: true,
            checks: Vec::new(),
            bench: checks::Bench::default(),
            cursors: cursors::Cursors::default(),
            vis: vis::Vis::default(),
            app_due: None,
            look: (1.0, true),
            icon: None,
        }
    }

    /// Makes the app, wears the first skin and shows it.
    fn start(&mut self, event_loop: &ActiveEventLoop) {
        let began = Instant::now();
        let screens = present::screens(event_loop);
        let main = screens
            .first()
            .copied()
            .unwrap_or(Area::new(0, 0, 1280, 800));
        let mut app = App::new(&self.args, &self.resources, (main.w, main.h));
        if let Some(tag) = present::system_locale() {
            app.set_system_locale(&tag);
        }
        app.set_screens(&screens);
        // the app's windows are at the screen's pixels, dark or light as the system is
        let scale = event_loop
            .primary_monitor()
            .or_else(|| event_loop.available_monitors().next())
            .map_or(1.0, |monitor| monitor.scale_factor());
        app.set_panel_scale(scale as f32, present::density(scale) as f32);
        let dark = event_loop.system_theme() != Some(Theme::Light);
        app.set_dark(dark);
        self.look = (scale, dark);
        present::look(&self.resources, scale, dark);
        // a Mac shows the icon of the app's bundle
        if !cfg!(target_os = "macos") {
            self.icon = alpaca_app::icon(&self.resources)
                .and_then(|icon| Icon::from_rgba(icon.rgba, icon.width, icon.height).ok());
        }
        let (in_menu, owner) = (self.in_menu.clone(), self.owner.clone());
        app.set_menu_handler(Some(Rc::new(move |text: &str| {
            in_menu.set(true);
            let picked = present::popup(&menu_items(text), None, owner.get());
            in_menu.set(false);
            picked
        })));
        self.checks = checks::planned(&app, Instant::now());
        // what the system started the app to open, which the app keeps for its start
        let files = present::take_opened();
        if !files.is_empty() {
            app.open(&files);
        }
        app.guarded((), App::start);
        self.app = Some(app);
        self.pump(event_loop, true);
        self.bench.started(began);
    }

    /// Steps the app and shows what changed, then sleeps until it next has something to do.
    fn pump(&mut self, event_loop: &ActiveEventLoop, force: bool) {
        if self.in_menu.get() {
            return;
        }
        let Some(app) = self.app.as_mut() else {
            return;
        };
        let mut changed = app.guarded(0, App::step);
        self.answer(event_loop);
        // an answer can have changed the app (a pick from a menu, files picked): it is stepped
        // again, and what that asks is answered too
        for _ in 0..3 {
            if !std::mem::take(&mut self.answered) {
                break;
            }
            if let Some(app) = self.app.as_mut() {
                changed |= app.guarded(0, App::step);
            }
            self.answer(event_loop);
        }
        if changed != 0 || force || self.stale {
            self.apply(event_loop);
        }
        if force {
            // the system can have let go of what a window showed (see present::windows)
            self.update_all();
        }
        self.stale = false;
        // the system's editing keys are the field's while one is typed in
        let typing = self
            .focused
            .is_some_and(|window| self.app.as_ref().is_some_and(|app| app.takes_text(window)));
        present::typing(typing);
        self.settle_vis();
        self.tell_now_playing();
        self.schedule(event_loop);
    }

    /// Gives the keys to the next of the app's windows after the one that has them, or
    /// the one before it.
    pub(crate) fn cycle(&mut self, back: bool) {
        let from = self.focused.unwrap_or(u32::MAX);
        let next = self
            .app
            .as_ref()
            .and_then(|app| app.window_after(from, back));
        if let Some((id, shown)) = next
            .and_then(|id| Some((id, self.group_of(id)?)))
            .and_then(|(id, group)| Some((id, self.shown.get(&group)?)))
        {
            present::give_keys(&shown.window);
            // the system says so too, a moment later: the skin shows it now, and a second
            // press before that goes on from here
            self.focused = Some(id);
            if let Some(app) = self.app.as_mut() {
                app.guarded((), |app| app.focus(id));
            }
        }
    }

    /// The OS window group that currently holds the logical window `id`.
    pub(super) fn group_of(&self, id: u32) -> Option<u32> {
        self.members.get(&id).map(|(group, _)| *group)
    }

    /// Tells the system the song that plays, when that changed.
    fn tell_now_playing(&mut self) {
        let change = self.app.as_mut().and_then(App::now_playing_change);
        if let Some(song) = change {
            present::tell_now_playing(song.as_ref());
        }
    }

    /// Does what the app asked: what concerns the windows here, the rest by the system.
    fn answer(&mut self, event_loop: &ActiveEventLoop) {
        let Some(app) = self.app.as_mut() else {
            return;
        };
        for request in app.take_requests() {
            match request {
                Request::Skin => self.reset_skin_windows(),
                Request::Look => {
                    let Some(app) = self.app.as_ref() else {
                        return;
                    };
                    let level = level(app.on_top());
                    for shown in self.shown.values_mut() {
                        shown.window.set_window_level(level);
                        shown.composite.invalidate();
                    }
                    self.order.clear();
                    self.stale = true;
                }
                Request::Quit => {
                    if let Some(app) = self.app.as_mut() {
                        app.guarded((), App::save);
                    }
                    event_loop.exit();
                    return;
                }
                Request::Hide => {
                    if let Some(main) = self.main() {
                        present::hide(&main.window);
                    }
                }
                Request::About => present::about(),
                Request::Popup { menu, at } => {
                    let Some(app) = self.app.as_mut() else {
                        return;
                    };
                    let items = app.menu_items(menu);
                    self.in_menu.set(true);
                    let picked = present::popup(&items, at, self.owner.get());
                    self.in_menu.set(false);
                    if picked > 0 {
                        if let Some(app) = self.app.as_mut() {
                            app.guarded((), |app| app.command(picked));
                        }
                        self.stale = true;
                        self.answered = true;
                    }
                }
                Request::Error(message) => present::message(&message),
                Request::Ask(ask) => {
                    // one panel at a time: a second ask while one is open is let go
                    if self.asking.is_some() {
                        continue;
                    }
                    self.asking = Some(ask);
                    let (picked, proxy) = (self.picked.clone(), self.proxy.clone());
                    // where the panel waits for its answer before it returns, the app is not
                    // called until it is gone; elsewhere the app steps on while it is open
                    self.in_menu.set(true);
                    present::ask(
                        &ask.picker(),
                        self.owner.get(),
                        Box::new(move |answer| {
                            picked.replace(Some(answer));
                            let _ = proxy.send_event(Wake::Answered);
                        }),
                    );
                    self.in_menu.set(false);
                }
                Request::Info(row) => {
                    let text = self.app.as_ref().and_then(|app| app.file_info(row));
                    if let Some(text) = text {
                        let (title, rest) = text.split_once('\n').unwrap_or((&text, ""));
                        self.in_menu.set(true);
                        present::info(title, rest);
                        self.in_menu.set(false);
                    }
                }
                Request::Open(file) => present::open(&file),
                Request::Reveal(file) => present::reveal(&file),
                Request::Copy(text) => present::set_clipboard(&text),
                // the program that opens a file opens a page in the browser
                Request::Browse(page) => present::open(std::path::Path::new(&page)),
                // the menu bar, where the system has one for an app
                Request::Menu => {
                    let Some(app) = self.app.as_ref() else {
                        return;
                    };
                    let proxy = self.proxy.clone();
                    present::menu_bar(
                        &app.menu_items(Menu::Bar),
                        Box::new(move |id| {
                            let _ = proxy.send_event(Wake::Command(id));
                        }),
                    );
                }
                Request::Vis(open) => self.show_milkdrop(event_loop, open),
                // where the skin shows it is looked at when its windows are placed
                Request::VisArea => self.stale = true,
                Request::Preset { file, title, blend } => self.vis.load(file, title, blend),
            }
        }
    }

    /// Applies a new monitor DPI scale factor across `App`, popup menus, and all open windows,
    /// refreshing display bounds so mixed-DPI multi-monitor moves stay sharp on macOS, Windows,
    /// and Linux.
    fn sync_scale(&mut self, event_loop: &ActiveEventLoop, scale_factor: f64) {
        if !scale_factor.is_finite() || scale_factor <= 0.0 {
            return;
        }
        let screens = present::screens(event_loop);
        if let Some(app) = self.app.as_mut() {
            app.set_screens(&screens);
            let density = present::density(scale_factor);
            app.set_panel_scale(scale_factor as f32, density as f32);
        }
        self.look.0 = scale_factor;
        present::look(&self.resources, self.look.0, self.look.1);
        self.stale = true;
    }

    /// Checks whether `window` now resides on a monitor whose scale factor differs from
    /// `self.look.0` and synchronizes panel/menu DPI when it does.
    fn check_window_monitor(&mut self, event_loop: &ActiveEventLoop, window: WindowId) {
        let Some(&id) = self.ids.get(&window) else {
            return;
        };
        let scale = self
            .shown
            .get(&id)
            .and_then(|s| s.window.current_monitor())
            .map(|m| m.scale_factor());
        if let Some(scale) = scale {
            if (scale - self.look.0).abs() > 0.01 {
                self.sync_scale(event_loop, scale);
                self.pump(event_loop, true);
            }
        }
    }
    /// Wakes the shell when the app next has something to do by itself; not at all when it
    /// will not. While no window is in sight the app is not stepped, and a song that plays
    /// is only asked now and then whether it is over.
    fn schedule(&mut self, event_loop: &ActiveEventLoop) {
        let in_sight = self.in_sight();
        let Some(app) = self.app.as_mut() else {
            return;
        };
        let now = Instant::now();
        let wake = if in_sight {
            let due = app.guarded(-1, App::next_due_ms);
            (due >= 0).then(|| now + Duration::from_millis(due as u64).max(SOONEST))
        } else {
            let playing = app.player.borrow().status() == Status::Playing;
            playing.then(|| now + UNSEEN_POLL)
        };
        self.app_due = wake;
        self.sleep(event_loop);
    }

    /// Sleeps until the soonest of what is due: the app's next step, a check, a moving
    /// cursor's next picture, Milkdrop's next frame, or a staging/retiring window transition.
    fn sleep(&self, event_loop: &ActiveEventLoop) {
        let mut wake = self.app_due;
        let check = self.checks.iter().map(|(at, _)| *at).min();
        let transition = (!self.retiring.is_empty()
            || self.shown.values().any(|s| s.staging.is_some()))
        .then(|| Instant::now() + TRANSITION_POLL);
        for other in [check, self.cursors.due(), self.vis.due(), transition]
            .into_iter()
            .flatten()
        {
            wake = Some(wake.map_or(other, |at| at.min(other)));
        }
        event_loop.set_control_flow(match wake {
            Some(at) => ControlFlow::WaitUntil(at),
            None => ControlFlow::Wait,
        });
    }

    /// The main window, when it shows.
    fn main(&self) -> Option<&Shown> {
        let main = self.app.as_ref()?.main_window()?;
        self.shown.get(&main)
    }

    /// Whether the skin's windows can be seen: not while the main window, which the others
    /// go with, is minimized.
    fn in_sight(&self) -> bool {
        self.main()
            .is_none_or(|main| main.window.is_minimized() != Some(true))
    }
}

impl ApplicationHandler<Wake> for Shell {
    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: Wake) {
        // before the start the files wait where they are: the start takes them
        let Some(app) = self.app.as_mut() else {
            return;
        };
        match event {
            Wake::Command(id) => app.guarded((), |app| app.command(id)),
            Wake::Opened => {
                let files = present::take_opened();
                if !files.is_empty() {
                    app.guarded((), |app| app.open(&files));
                }
                if let Some(main) = self.main() {
                    main.window.set_minimized(false);
                    present::give_keys(&main.window);
                }
            }
            Wake::Media(key) => app.guarded((), |app| app.media_key(key)),
            Wake::Cycle(back) => self.cycle(back),
            Wake::Edit(edit) => self.edit(edit),
            Wake::Answered => {
                let answer = self.picked.take().unwrap_or_default();
                if let (Some(ask), false) = (self.asking.take(), answer.is_empty()) {
                    app.guarded((), |app| app.picked(ask, &answer));
                    self.stale = true;
                }
            }
        }
        self.pump(event_loop, true);
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.app.is_none() {
            self.start(event_loop);
        }
    }

    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        if let StartCause::ResumeTimeReached { .. } = cause {
            self.cursors.step();
            if self.run_checks(event_loop) {
                return;
            }
            let now = Instant::now();
            let asked = self.step_vis(now);
            if !asked && self.app_due.is_none_or(|at| at > now) {
                // a frame of Milkdrop or of a cursor: the app has nothing to do yet
                self.sleep(event_loop);
            } else if asked || self.in_sight() {
                self.pump(event_loop, false);
            } else if let Some(app) = self.app.as_mut() {
                app.player.borrow_mut().poll();
                self.tell_now_playing();
                self.schedule(event_loop);
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, window: WindowId, event: WindowEvent) {
        if self.in_menu.get() {
            return;
        }
        if matches!(event, WindowEvent::CursorMoved { .. }) {
            self.vis.mouse_in = self.vis.is(window);
        }
        let window = if self.vis.is(window) {
            // over the skin, what its window gets is the skin's window's
            let Some(host) = self.skin_window_for(&event) else {
                self.vis_event(event_loop, event);
                return;
            };
            host
        } else {
            window
        };
        let Some(&id) = self.ids.get(&window) else {
            return;
        };
        if !matches!(
            event,
            WindowEvent::CursorMoved { .. } | WindowEvent::Moved(_)
        ) {
            self.flush_pending(event_loop);
        }
        match event {
            WindowEvent::CloseRequested => {
                if let Some(app) = self.app.as_mut() {
                    app.guarded((), |app| app.command(command::QUIT));
                }
                self.pump(event_loop, true);
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.held = modifiers.state();
                let (add, range) = (self.held.control_key(), self.held.shift_key());
                if let Some(app) = self.app.as_mut() {
                    app.guarded((), |app| app.set_modifiers(add, range));
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.sync_scale(event_loop, scale_factor);
                self.pump(event_loop, true);
            }
            WindowEvent::Moved(pos) => {
                self.window_moved(id, pos);
                self.check_window_monitor(event_loop, window);
            }
            WindowEvent::ThemeChanged(theme) => {
                if let Some(app) = self.app.as_mut() {
                    app.set_dark(theme != Theme::Light);
                }
                self.look.1 = theme != Theme::Light;
                present::look(&self.resources, self.look.0, self.look.1);
                self.pump(event_loop, true);
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.pending_cursor = Some((window, id, position));
            }
            WindowEvent::CursorLeft { .. } if !self.pressed => {
                self.cursors.left();
                if let Some(app) = self.app.as_mut() {
                    app.guarded((), App::pointer_leave);
                }
                self.pump(event_loop, false);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                self.mouse_button(event_loop, window, state, button);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let at = self.layout_mouse();
                let (dx, dy, precise) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (x, y, false),
                    MouseScrollDelta::PixelDelta(p) => (p.x as f32, p.y as f32, true),
                };
                if let Some(app) = self.app.as_mut() {
                    app.guarded((), |app| app.wheel_xy(at, dx, dy, precise));
                }
                self.pump(event_loop, true);
                // other rows are under the mouse now
                self.show_cursor(event_loop, window);
            }
            // a key that was down when the window got the keys is told again by some
            // systems: it was another window's
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if event.state == ElementState::Pressed => {
                self.key_pressed(event_loop, id, &event);
            }
            WindowEvent::Focused(focused) => self.focus_changed(event_loop, id, focused),
            WindowEvent::Occluded(_) => self.pump(event_loop, true),
            // on X11/XWayland a resize completes after request_inner_size, so re-applying
            // the XShape, position (in case the WM clamped against the old larger size),
            // and pixels once resized keeps the window exact and unclipped
            WindowEvent::Resized(_) => self.window_resized(id),
            WindowEvent::RedrawRequested => {
                let mut revealed = false;
                if let Some(shown) = self.shown.get_mut(&id).filter(|shown| shown.visible) {
                    if shown.staging.take().is_some() {
                        shown.surface.reveal_painted(shown.opacity);
                        revealed = true;
                    } else {
                        shown.surface.update(shown.frame, shown.opacity);
                    }
                }
                if revealed {
                    self.stale = true;
                    self.pump(event_loop, false);
                }
            }
            // a file dropped on a window: the app is told of all that fell together, once
            // the system has named the last (`about_to_wait`)
            WindowEvent::DroppedFile(file) => {
                self.dropped.push(file.to_string_lossy().into_owned());
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.flush_pending(event_loop);
        let mut revealed_stale = false;
        for shown in self.shown.values_mut() {
            if shown
                .staging
                .is_some_and(|since| since.elapsed() >= STAGING_TIMEOUT)
            {
                shown.staging = None;
                shown.surface.reveal_painted(shown.opacity);
                revealed_stale = true;
            }
        }
        if revealed_stale {
            self.stale = true;
            self.pump(event_loop, false);
        }
        if !self.retiring.is_empty() {
            self.retiring.retain(|r| {
                r.retired_at.elapsed() < RETIRE_TIMEOUT
                    && r.ready_at.is_none_or(|at| at.elapsed() < RETIRE_GRACE)
            });
            if !self.retiring.is_empty() {
                self.sleep(event_loop);
            }
        }
        if !self.dropped.is_empty() {
            let dropped = std::mem::take(&mut self.dropped);
            if let Some(app) = self.app.as_mut() {
                let at = present::drop_point().map(|at| app.layout_point(at.0, at.1));
                app.guarded((), |app| app.drop_at(at, &dropped));
            }
            self.pump(event_loop, true);
        }
        // the app is told when the focus left all of its windows, or came back to one;
        // never deactivate mid-drag while a mouse button is held on our window
        let active = self.focused.is_some() || self.vis.focused || self.pressed;
        if active != self.active && !self.in_menu.get() {
            self.active = active;
            if let Some(app) = self.app.as_mut() {
                app.guarded((), |app| app.set_active(active));
                // what the next run starts from is kept when the app goes to the background
                if !active {
                    app.guarded((), App::save);
                }
            }
            self.pump(event_loop, false);
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        self.vis.end();
        self.retiring.clear();
        self.shown.clear();
    }
}
