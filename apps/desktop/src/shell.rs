// SPDX-License-Identifier: GPL-3.0-or-later

//! The app's windows on the desktop: one for each window of the skin worn.
//!
//! The shell tells the app where the screens are and starts it. After every step it puts a
//! window where the app has each of the skin's ([`App::frames`]) and hands over the pixels of
//! those that changed, then sleeps until the app next has something to do. The mouse goes to
//! the app in layout pixels ([`App::layout_point`]), the keys by their names. What the app
//! asks of the shell is done in [`Shell::answer`].

use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use alpaca_app::{command, menu_items, App, Area, Cursor, MediaKey, Menu, Request};
use alpaca_player::Status;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::keyboard::ModifiersState;
use winit::window::{Theme, Window, WindowAttributes, WindowId, WindowLevel};

use crate::keys;
use crate::present::{self, Part, Surface};

mod checks;
mod cursors;
mod vis;

use checks::Check;

/// The soonest the app is stepped again: a frame of a fast screen.
const SOONEST: Duration = Duration::from_millis(8);
/// How often a song that plays with no window in sight is asked whether it is over.
const UNSEEN_POLL: Duration = Duration::from_millis(500);

/// One of the skin's windows as it shows.
struct Shown {
    window: Rc<Window>,
    surface: Surface,
    /// Where it is on the desktop, as last placed.
    frame: Area,
    /// The skin's count of its drawings, as last shown; 0 for never.
    generation: u64,
    /// Set once it has shown pixels and is in sight.
    visible: bool,
    /// How much of it shows over what is behind, in percent, as the app last said.
    opacity: i32,
    /// Whether it only shows, as a tooltip does: it takes no mouse and no keys.
    passive: bool,
}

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
}

/// The shell: the app, and a window for each of the skin's.
pub(crate) struct Shell {
    args: Vec<String>,
    resources: PathBuf,
    /// Wakes the event loop, for the menu bar's picks.
    proxy: EventLoopProxy<Wake>,
    app: Option<App>,
    shown: HashMap<u32, Shown>,
    /// winit's id of each window, to the skin's.
    ids: HashMap<WindowId, u32>,
    /// The skin's windows from the bottom up, as last ordered.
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
    /// The corner of the window such input counts from, kept while its button is down.
    sent_corner: Option<(i32, i32)>,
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
            ids: HashMap::new(),
            order: Vec::new(),
            stale: false,
            answered: false,
            in_menu: Rc::default(),
            owner: Rc::default(),
            touch: 0,
            pressed: false,
            last_press: None,
            held: ModifiersState::empty(),
            mouse: (0, 0),
            sent: false,
            sent_corner: None,
            focused: None,
            active: true,
            checks: Vec::new(),
            bench: checks::Bench::default(),
            cursors: cursors::Cursors::default(),
            vis: vis::Vis::default(),
            app_due: None,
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
        app.set_screens(&screens);
        // the app's windows are at the screen's pixels, dark or light as the system is
        let scale = event_loop
            .primary_monitor()
            .or_else(|| event_loop.available_monitors().next())
            .map_or(1.0, |monitor| monitor.scale_factor());
        app.set_panel_scale(scale as f32, present::density(scale) as f32);
        app.set_dark(event_loop.system_theme() != Some(Theme::Light));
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
        if let Some((id, shown)) = next.and_then(|id| Some((id, self.shown.get(&id)?))) {
            present::give_keys(&shown.window);
            // the system says so too, a moment later: the skin shows it now, and a second
            // press before that goes on from here
            self.focused = Some(id);
            if let Some(app) = self.app.as_mut() {
                app.guarded((), |app| app.focus(id));
            }
        }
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
                Request::Skin => {
                    self.vis.skin_changed();
                    self.cursors.forget();
                    self.shown.clear();
                    self.ids.clear();
                    self.order.clear();
                    self.stale = true;
                }
                Request::Look => {
                    let Some(app) = self.app.as_ref() else {
                        return;
                    };
                    let level = level(app.on_top());
                    for shown in self.shown.values_mut() {
                        shown.window.set_window_level(level);
                        shown.generation = 0;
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
                    // the panel runs its own loop: the app is not called until it is gone
                    self.in_menu.set(true);
                    let answer = present::ask(&ask.picker(), self.owner.get());
                    self.in_menu.set(false);
                    if let (Some(app), false) = (self.app.as_mut(), answer.is_empty()) {
                        app.guarded((), |app| app.picked(ask, &answer));
                        self.stale = true;
                        self.answered = true;
                    }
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

    /// Puts a window where the app has each of the skin's and shows the pixels that changed.
    fn apply(&mut self, event_loop: &ActiveEventLoop) {
        let Some(app) = self.app.as_mut() else {
            return;
        };
        // the skin's windows and the ones the app draws itself, bottom to top
        let views = app.windows();
        let frames: Vec<(u32, Area)> = views.iter().map(|v| (v.id, v.frame)).collect();
        let shadows: Vec<u32> = views.iter().filter(|v| v.shadow).map(|v| v.id).collect();
        let passive: Vec<u32> = views.iter().filter(|v| v.passive).map(|v| v.id).collect();
        drop(views);
        let on_top = app.on_top();
        let main = app.main_window();
        // windows that went
        self.shown
            .retain(|id, _| frames.iter().any(|(frame_id, _)| frame_id == id));
        self.ids.retain(|_, id| frames.iter().any(|(f, _)| f == id));
        // the main window first: the others are owned by it
        let mut new: Vec<(u32, Area)> = frames
            .iter()
            .filter(|(id, _)| !self.shown.contains_key(id))
            .copied()
            .collect();
        new.sort_by_key(|(id, _)| Some(*id) != main);
        for (id, frame) in new {
            let owner = main
                .filter(|main| *main != id)
                .and_then(|main| self.shown.get(&main))
                .map(|main| present::handle(&main.window));
            let only_shows = passive.contains(&id);
            let Some(mut shown) = make_window(event_loop, frame, on_top, owner, only_shows) else {
                continue;
            };
            shown.surface.set_shadow(shadows.contains(&id));
            self.ids.insert(shown.window.id(), id);
            self.shown.insert(id, shown);
        }
        if let Some(main) = main.and_then(|id| self.shown.get(&id)) {
            self.owner.set(present::handle(&main.window));
        }
        self.place(&frames, main);
        let Some(app) = self.app.as_ref() else {
            return;
        };
        for window in app.windows() {
            let (id, frame) = (&window.id, &window.frame);
            let Some(shown) = self.shown.get_mut(id) else {
                continue;
            };
            let opacity = window.opacity;
            let faded = shown.opacity != opacity;
            shown.opacity = opacity;
            if shown.generation != window.generation {
                // the drawing right after the one shown differs from it only where it says
                let next = shown.generation != 0 && shown.generation + 1 == window.generation;
                let c = window.changed;
                let changed = next.then_some(Part {
                    x: c.left,
                    y: c.top,
                    w: c.width,
                    h: c.height,
                });
                // a skin's window has a pixel for every few points, the app's own windows
                // the screen's pixels
                let zoom = (frame.w / window.w.max(1)).max(1);
                shown.surface.show(
                    window.pixels,
                    window.w,
                    window.h,
                    zoom,
                    changed,
                    *frame,
                    opacity,
                );
                shown.generation = window.generation;
                shown.frame = *frame;
            } else if shown.frame != *frame {
                shown.surface.place(*frame);
                shown.frame = *frame;
            } else if faded && shown.visible {
                shown.surface.update(*frame, opacity);
            }
            if !shown.visible {
                if shown.passive {
                    present::show_passive(&shown.window);
                } else {
                    shown.window.set_visible(true);
                }
                shown.visible = true;
                shown.surface.update(*frame, opacity);
            }
        }
        // every window in sight is in the group around the main one
        if let Some(lead) = main.and_then(|id| self.shown.get(&id)) {
            let lead = present::handle(&lead.window);
            for (id, shown) in &self.shown {
                if Some(*id) != main && shown.visible {
                    present::hold(lead, present::handle(&shown.window));
                }
            }
        }
        // bottom to top, as the skin has them; a tooltip is above them as it comes
        let ids: Vec<u32> = frames
            .iter()
            .map(|(id, _)| *id)
            .filter(|id| !passive.contains(id))
            .collect();
        if ids != self.order {
            let handles: Vec<present::Handle> = ids
                .iter()
                .filter_map(|id| self.shown.get(id))
                .map(|shown| present::handle(&shown.window))
                .collect();
            present::order(&handles);
            self.order = ids;
        }
        self.follow_vis(event_loop);
    }

    /// Moves the windows to their frames, the main window first. Where the system moves a
    /// group's other windows along with the main one, as the Mac does, a window the engine
    /// does not move along is let go of before the move; `apply` takes it back after it.
    fn place(&mut self, frames: &[(u32, Area)], main: Option<u32>) {
        let lead = main.and_then(|id| self.shown.get(&id));
        let to = frames.iter().find(|(id, _)| Some(*id) == main);
        let mut moved = false;
        if let (Some(lead), Some((_, to))) = (lead, to) {
            let (dx, dy) = (to.x - lead.frame.x, to.y - lead.frame.y);
            moved = (dx, dy) != (0, 0);
            let lead = present::handle(&lead.window);
            for (id, frame) in frames {
                let Some(shown) = self.shown.get(id).filter(|_| Some(*id) != main) else {
                    continue;
                };
                let along = shown.frame.moved(dx, dy);
                if moved && (frame.x, frame.y) != (along.x, along.y) {
                    present::let_go(lead, present::handle(&shown.window));
                }
            }
        }
        let mut order: Vec<&(u32, Area)> = frames.iter().collect();
        order.sort_by_key(|(id, _)| Some(*id) != main);
        for (id, frame) in order {
            let Some(shown) = self.shown.get_mut(id).filter(|shown| shown.visible) else {
                continue;
            };
            // when the main window moved, again for one that went along with it: it is
            // there already
            if moved || (shown.frame.x, shown.frame.y) != (frame.x, frame.y) {
                shown.surface.place(*frame);
                (shown.frame.x, shown.frame.y) = (frame.x, frame.y);
            }
        }
    }

    /// Gives the system every window's pixels again, as they are.
    fn update_all(&mut self) {
        for shown in self.shown.values_mut() {
            shown.surface.update(shown.frame, shown.opacity);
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
    /// cursor's next picture, Milkdrop's next frame.
    fn sleep(&self, event_loop: &ActiveEventLoop) {
        let mut wake = self.app_due;
        let check = self.checks.iter().map(|(at, _)| *at).min();
        for other in [check, self.cursors.due(), self.vis.due()]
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

    /// The mouse's place on the desktop for an event at `at` in `window`. It is where the
    /// system has the mouse, which stays right while a window moves under it. Input that
    /// another program sends the window (a check, a remote hand) comes while the system's
    /// mouse is somewhere else: then the place is the event's own, and stays so until the
    /// button that went down with it is up.
    fn mouse_at(&mut self, window: WindowId, at: PhysicalPosition<f64>) -> (i32, i32) {
        let pressed = self.pressed;
        let held_at = self.sent_corner;
        let in_window = self
            .ids
            .get(&window)
            .and_then(|id| self.shown.get(id))
            .map(|shown| {
                let density = present::density(shown.window.scale_factor());
                let frame = shown.frame;
                // sent input counts from the window, which may move under a press: its
                // corner stays where it was when the button went down
                let corner = held_at.filter(|_| pressed).unwrap_or((frame.x, frame.y));
                let point = (
                    corner.0 + (at.x / density) as i32,
                    corner.1 + (at.y / density) as i32,
                );
                (frame, corner, point)
            });
        let system = present::cursor();
        if !self.pressed {
            self.sent = match (system, in_window) {
                (Some(mouse), Some((frame, _, _))) => !present::holds(frame, mouse),
                _ => false,
            };
            self.sent_corner = in_window.map(|(_, corner, _)| corner);
        }
        let point = match (self.sent, system, in_window) {
            (false, Some(mouse), _) => Some(mouse),
            (_, _, Some((_, _, point))) => Some(point),
            _ => None,
        };
        if let Some(point) = point {
            self.mouse = point;
        }
        self.mouse
    }

    /// The mouse's place as the app takes it, in layout pixels. The app is told the point
    /// as well, for its own windows.
    fn layout_mouse(&mut self) -> (i32, i32) {
        let mouse = if self.sent {
            self.mouse
        } else {
            present::cursor().unwrap_or(self.mouse)
        };
        self.app.as_mut().map_or((0, 0), |app| {
            app.set_pointer_point(mouse.0, mouse.1);
            app.layout_point(mouse.0, mouse.1)
        })
    }

    /// Shows the cursor the app names for the mouse's place.
    fn show_cursor(&mut self, event_loop: &ActiveEventLoop, window: WindowId) {
        let (x, y) = self.layout_mouse();
        let shown = self.ids.get(&window).and_then(|id| self.shown.get(id));
        let (Some(app), Some(shown)) = (self.app.as_mut(), shown) else {
            return;
        };
        let cursor = app.guarded(Cursor::Arrow, |app| app.cursor_at(x, y));
        self.cursors.show(event_loop, app, &shown.window, cursor);
    }

    fn mouse_button(
        &mut self,
        event_loop: &ActiveEventLoop,
        window: WindowId,
        state: ElementState,
        button: MouseButton,
    ) {
        let (x, y) = self.layout_mouse();
        let (add, range) = (self.held.control_key(), self.held.shift_key());
        let Some(app) = self.app.as_mut() else {
            return;
        };
        match (button, state) {
            (MouseButton::Left, ElementState::Pressed) => {
                self.touch += 1;
                self.pressed = true;
                let touch = self.touch;
                let (within, reach) = present::double_click();
                let double = self.last_press.is_some_and(|(when, (px, py))| {
                    when.elapsed() <= within && (px - x).abs() <= reach && (py - y).abs() <= reach
                });
                self.last_press = if double {
                    None
                } else {
                    Some((Instant::now(), (x, y)))
                };
                app.guarded((), |app| {
                    app.set_modifiers(add, range);
                    app.pointer_down(x, y, touch);
                    if double {
                        app.double_click(x, y, touch);
                    }
                });
            }
            (MouseButton::Left, ElementState::Released) if self.pressed => {
                self.pressed = false;
                app.guarded((), |app| app.pointer_up(x, y));
            }
            (MouseButton::Right, ElementState::Pressed) => {
                self.touch += 1;
                let touch = self.touch;
                app.guarded((), |app| app.right_click(x, y, touch));
            }
            _ => return,
        }
        self.pump(event_loop, false);
        self.show_cursor(event_loop, window);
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
                app.guarded((), |app| app.open(&files));
            }
            Wake::Media(key) => app.guarded((), |app| app.media_key(key)),
            Wake::Cycle(back) => self.cycle(back),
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
        match event {
            WindowEvent::CloseRequested => {
                if let Some(app) = self.app.as_mut() {
                    app.guarded((), |app| app.command(command::QUIT));
                }
                self.pump(event_loop, true);
            }
            WindowEvent::ModifiersChanged(modifiers) => self.held = modifiers.state(),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Some(app) = self.app.as_mut() {
                    let density = present::density(scale_factor);
                    app.set_panel_scale(scale_factor as f32, density as f32);
                }
                self.pump(event_loop, true);
            }
            WindowEvent::ThemeChanged(theme) => {
                if let Some(app) = self.app.as_mut() {
                    app.set_dark(theme != Theme::Light);
                }
                self.pump(event_loop, true);
            }
            WindowEvent::CursorMoved { position, .. } => {
                let mouse = self.mouse_at(window, position);
                let pressed = self.pressed;
                let Some(app) = self.app.as_mut() else {
                    return;
                };
                app.set_pointer_point(mouse.0, mouse.1);
                let (x, y) = app.layout_point(mouse.0, mouse.1);
                if pressed {
                    app.guarded((), |app| app.pointer_move(x, y));
                } else {
                    app.guarded((), |app| app.hover(x, y));
                }
                self.pump(event_loop, false);
                self.show_cursor(event_loop, window);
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
                let (delta, precise) = match delta {
                    MouseScrollDelta::LineDelta(_, y) => (y, false),
                    MouseScrollDelta::PixelDelta(p) => (p.y as f32, true),
                };
                if let Some(app) = self.app.as_mut() {
                    app.guarded((), |app| app.wheel(at, delta, precise));
                }
                self.pump(event_loop, true);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                if let Some(back) = keys::cycles(&event, self.held) {
                    self.cycle(back);
                    self.pump(event_loop, true);
                    return;
                }
                let Some(key) = keys::name(&event, self.held) else {
                    return;
                };
                let took = self
                    .app
                    .as_mut()
                    .is_some_and(|app| app.guarded(false, |app| app.key_in(id, &key)));
                if took {
                    self.pump(event_loop, true);
                }
            }
            WindowEvent::Focused(true) => {
                self.focused = Some(id);
                if let Some(app) = self.app.as_mut() {
                    app.guarded((), |app| app.focus(id));
                }
                self.pump(event_loop, false);
            }
            WindowEvent::Focused(false) => {
                if self.focused == Some(id) {
                    self.focused = None;
                }
            }
            WindowEvent::Occluded(_) => self.pump(event_loop, true),
            // a file dropped on a window: a song to play, or a skin to wear
            WindowEvent::DroppedFile(file) => {
                let dropped = [file.to_string_lossy().into_owned()];
                if let Some(app) = self.app.as_mut() {
                    app.guarded((), |app| app.open(&dropped));
                }
                self.pump(event_loop, true);
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // the app is told when the focus left all of its windows, or came back to one
        let active = self.focused.is_some() || self.vis.focused;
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
        self.shown.clear();
    }
}

/// A window for one of the skin's at `frame`: no frame of the system's, out of sight until it
/// has its pixels. The others are owned by the main window, as Winamp's are: they have no
/// button on the taskbar, and are minimized and come back with it.
fn make_window(
    event_loop: &ActiveEventLoop,
    frame: Area,
    on_top: bool,
    owner: Option<present::Handle>,
    passive: bool,
) -> Option<Shown> {
    let attributes = WindowAttributes::default()
        .with_title("Alpaca")
        .with_decorations(false)
        .with_resizable(false)
        .with_visible(false)
        .with_active(!passive)
        .with_window_level(level(on_top || passive))
        .with_position(present::position(frame.x, frame.y))
        .with_inner_size(present::size(frame.w, frame.h));
    let attributes = owned_by(attributes, owner);
    let window = match event_loop.create_window(attributes) {
        Ok(window) => Rc::new(window),
        Err(error) => {
            eprintln!("alpaca: a window did not open: {error}");
            return None;
        }
    };
    let surface = Surface::new(&window);
    Some(Shown {
        window,
        surface,
        frame,
        generation: 0,
        visible: false,
        opacity: 100,
        passive,
    })
}

#[cfg(windows)]
fn owned_by(attributes: WindowAttributes, owner: Option<present::Handle>) -> WindowAttributes {
    use winit::platform::windows::WindowAttributesExtWindows;
    match owner {
        Some(owner) => attributes.with_owner_window(owner),
        None => attributes,
    }
}

// not grouped elsewhere yet
#[cfg(not(windows))]
fn owned_by(attributes: WindowAttributes, _owner: Option<present::Handle>) -> WindowAttributes {
    attributes
}

fn level(on_top: bool) -> WindowLevel {
    if on_top {
        WindowLevel::AlwaysOnTop
    } else {
        WindowLevel::Normal
    }
}
