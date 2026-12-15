// SPDX-License-Identifier: GPL-3.0-or-later

//! The visualizer in the shell: Milkdrop in the Milkdrop window, or over the place a skin
//! has for it.
//!
//! The app says where it shows ([`Request::Vis`](alpaca_app::Request), [`App::vis_area`])
//! and which preset. The shell opens the window, draws the frames and tells the app when a
//! preset's stay is over. In the skin it is a window with no frame over that part of the
//! skin's window, which lets the mouse through to the skin: libprojectM draws with OpenGL
//! into a window's framebuffer, and the skin's windows have none.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use alpaca_app::{App, Area, VisEngine, MILKDROP_SMALLEST};
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowAttributes, WindowId};

use super::{level, Shell};
use crate::avs::Avs;
use crate::keys;
use crate::milkdrop::{Library, Milkdrop};
use crate::present;

/// The most samples a frame takes of what was heard since the last.
const WAVE: usize = 2048;
/// Frames drawn before the one a `--dump` writes, so a preset has moved on from its start.
const DUMP_FRAMES: usize = 60;

/// Where Milkdrop shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// In the Milkdrop window.
    Window,
    /// Over the skin's window with this id.
    Skin(u32),
}

/// Active desktop visualizer backend (`MilkDrop` via GPU or AVS via CPU).
enum VisBackend {
    Milkdrop(Milkdrop),
    Avs(Box<Avs>),
}

impl VisBackend {
    fn engine(&self) -> VisEngine {
        match self {
            Self::Milkdrop(_) => VisEngine::Milkdrop,
            Self::Avs(_) => VisEngine::Avs,
        }
    }

    fn window(&self) -> &Rc<Window> {
        match self {
            Self::Milkdrop(m) => m.window(),
            Self::Avs(a) => a.window(),
        }
    }

    fn resized(&mut self) {
        match self {
            Self::Milkdrop(m) => m.resized(),
            Self::Avs(a) => a.resized(),
        }
    }

    fn load(&mut self, file: &std::path::Path, blend: bool) {
        match self {
            Self::Milkdrop(m) => m.load(file, blend),
            Self::Avs(a) => a.load(file),
        }
    }

    fn frame(&mut self, heard: &[f32]) {
        match self {
            Self::Milkdrop(m) => m.frame(heard),
            Self::Avs(a) => a.frame(heard),
        }
    }

    fn picture(&mut self, heard: &[f32]) -> Option<(i32, i32, Vec<u32>)> {
        match self {
            Self::Milkdrop(m) => m.picture(heard),
            Self::Avs(a) => Some(a.picture(heard)),
        }
    }

    fn cost(&self) -> (u64, Duration) {
        match self {
            Self::Milkdrop(m) => m.cost(),
            Self::Avs(a) => a.cost(),
        }
    }

    fn set_pace(&self, fps: i32, mesh: (i32, i32)) {
        if let Self::Milkdrop(m) = self {
            m.set_pace(fps, mesh);
        }
    }
}

/// Visualizer as the shell shows it (`MilkDrop` or AVS).
#[derive(Default)]
pub(super) struct Vis {
    /// The engine's library, once it was found.
    library: Option<Rc<Library>>,
    /// Why Milkdrop cannot show on this system, once that is known: the engine is not
    /// beside the app, or the system has no OpenGL for it.
    cannot: Option<String>,
    backend: Option<VisBackend>,
    place: Option<Place>,
    /// Where the window over the skin is on the desktop, as last put.
    frame: Area,
    /// Offset of the window over the skin inside its host OS window, as last put.
    inside: (i32, i32),
    /// How much of the window over the skin shows, in percent, as last set.
    opacity: i32,
    /// The preset that shows, for an engine made anew.
    preset: Option<PathBuf>,
    /// The preset to load at the next frame, and whether to blend into it.
    wanted: Option<(PathBuf, bool)>,
    /// The Milkdrop window's title, as the app last gave it.
    title: String,
    /// Frames a second and the warp grid, as the engine was last told.
    pace: (i32, (i32, i32)),
    /// Seconds a preset stays, as the app last said.
    stay: i32,
    next_frame: Option<Instant>,
    next_preset: Option<Instant>,
    /// Whether the system says none of the window can be seen.
    covered: bool,
    /// Whether the Milkdrop window has the keys.
    pub(super) focused: bool,
    /// Whether the mouse was last seen in Milkdrop's window, on a system that sends it
    /// the mouse while it is over the skin.
    pub(super) mouse_in: bool,
}

impl Vis {
    /// Whether `window` is the one the visualizer shows in.
    pub(super) fn is(&self, window: WindowId) -> bool {
        self.backend
            .as_ref()
            .is_some_and(|backend| backend.window().id() == window)
    }

    /// Visualizer's window while the mouse is in it: the skin's cursor for that place has
    /// to be set on it, since it is the window the system asks.
    pub(super) fn under_mouse(&self) -> Option<&Rc<Window>> {
        self.backend
            .as_ref()
            .filter(|_| self.mouse_in)
            .map(VisBackend::window)
    }

    /// When it next has a frame to draw or a preset to change; `None` while it rests.
    pub(super) fn due(&self) -> Option<Instant> {
        match (self.next_frame, self.next_preset) {
            (Some(frame), Some(preset)) => Some(frame.min(preset)),
            (frame, preset) => frame.or(preset),
        }
    }

    /// Frames drawn so far and the seconds they took, for `--bench`.
    pub(super) fn cost(&self) -> (u64, f64) {
        self.backend.as_ref().map_or((0, 0.0), |backend| {
            let (frames, spent) = backend.cost();
            (frames, spent.as_secs_f64())
        })
    }

    /// The app asked for the preset at `file`, with `title` for the visualizer window.
    pub(super) fn load(&mut self, file: PathBuf, title: String, blend: bool) {
        self.preset = Some(file.clone());
        self.wanted = Some((file, blend));
        if let (Some(Place::Window), Some(backend)) = (self.place, &self.backend) {
            backend.window().set_title(&title);
        }
        self.title = title;
    }

    /// Ends Milkdrop, its window with it.
    pub(super) fn end(&mut self) {
        *self = Vis {
            library: self.library.take(),
            cannot: self.cannot.take(),
            preset: self.preset.take(),
            title: std::mem::take(&mut self.title),
            ..Vis::default()
        };
    }

    /// The skin's windows are made anew. Milkdrop over one of them ends with it, before
    /// the window goes: where its window is inside the skin's, the system takes the two
    /// away together.
    pub(super) fn skin_changed(&mut self) {
        if let Some(Place::Skin(_)) = self.place {
            self.end();
        }
    }
}

impl Shell {
    /// The folders libprojectM is looked for in: the `Frameworks` of a Mac's app bundle,
    /// beside the program, and where `vis/build-projectm.sh` leaves it in the repository.
    fn engine_folders() -> Vec<PathBuf> {
        let beside = std::env::current_exe()
            .ok()
            .and_then(|program| program.parent().map(PathBuf::from));
        let mut folders = Vec::new();
        if let Some(beside) = beside {
            folders.push(beside.join("../Frameworks"));
            folders.push(beside.join("lib"));
            folders.push(beside);
        }
        folders.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../vis/lib"));
        folders
    }

    /// Puts the active visualizer engine into a new window with `attributes`, starting it when
    /// it does not run.
    fn milkdrop_into(
        &mut self,
        event_loop: &ActiveEventLoop,
        attributes: WindowAttributes,
    ) -> bool {
        let wanted_engine = self
            .app
            .as_ref()
            .map_or(VisEngine::Milkdrop, App::vis_engine);
        if self
            .vis
            .backend
            .as_ref()
            .is_some_and(|b| b.engine() != wanted_engine)
        {
            self.vis.backend = None;
        }
        if wanted_engine == VisEngine::Avs {
            let moved = match self.vis.backend.as_mut() {
                Some(VisBackend::Avs(avs)) => avs.move_to(event_loop, attributes),
                _ => match Avs::open(event_loop, attributes) {
                    Ok(avs) => {
                        if let (Some(file), None) = (&self.vis.preset, &self.vis.wanted) {
                            self.vis.wanted = Some((file.clone(), false));
                        }
                        self.vis.pace = (0, (0, 0));
                        self.vis.backend = Some(VisBackend::Avs(Box::new(avs)));
                        Ok(())
                    }
                    Err(error) => {
                        self.vis_cannot(&format!("AVS cannot show here: {error}."));
                        return false;
                    }
                },
            };
            if let Err(error) = &moved {
                eprintln!("alpaca: AVS stays where it is: {error}");
            }
            return moved.is_ok();
        }
        if self.vis.cannot.is_some() {
            return false;
        }
        if self.vis.library.is_none() {
            self.vis.library = Library::find(&Shell::engine_folders());
        }
        let Some(library) = self.vis.library.clone() else {
            self.vis_cannot(
                "The Milkdrop engine, libprojectM, is not beside the app.\n\n\
                 Build it with vis/build-projectm.sh, then build the app again.",
            );
            return false;
        };
        let moved = match self.vis.backend.as_mut() {
            Some(VisBackend::Milkdrop(milkdrop)) => milkdrop.move_to(event_loop, attributes),
            _ => match Milkdrop::open(&library, event_loop, attributes) {
                Ok(milkdrop) => {
                    // an engine made anew starts on the preset that shows, and is told
                    // its pace
                    if let (Some(file), None) = (&self.vis.preset, &self.vis.wanted) {
                        self.vis.wanted = Some((file.clone(), false));
                    }
                    self.vis.pace = (0, (0, 0));
                    self.vis.backend = Some(VisBackend::Milkdrop(milkdrop));
                    Ok(())
                }
                Err(error) => {
                    self.vis_cannot(&format!("Milkdrop cannot show here: {error}."));
                    return false;
                }
            },
        };
        if let Err(error) = &moved {
            eprintln!("alpaca: Milkdrop stays where it is: {error}");
        }
        moved.is_ok()
    }

    /// Milkdrop cannot show on this system, for the reason `why`: kept, so it is not tried
    /// again at every step.
    fn vis_cannot(&mut self, why: &str) {
        eprintln!("alpaca: {}", why.replace('\n', " "));
        self.vis.cannot = Some(why.to_string());
    }

    /// Opens the Milkdrop window or closes it, as the app asked, and tells the app so.
    pub(super) fn show_milkdrop(&mut self, event_loop: &ActiveEventLoop, open: bool) {
        let shown = self.vis.place == Some(Place::Window);
        if open && !shown {
            let Some(frame) = self.app.as_ref().map(App::milkdrop_frame) else {
                return;
            };
            let attributes = WindowAttributes::default()
                .with_title(self.vis.title.as_str())
                .with_position(present::position(frame.x, frame.y))
                .with_inner_size(present::size(frame.w, frame.h))
                .with_min_inner_size(present::size(MILKDROP_SMALLEST.0, MILKDROP_SMALLEST.1));
            if !self.milkdrop_into(event_loop, attributes) {
                // the listener asked for the window: they are told why it stays away
                if let Some(why) = &self.vis.cannot {
                    present::message(why);
                }
                return;
            }
            // winit takes the place a window is made at as its frame's corner on one
            // system and as its picture's on another: said again, it is the frame's on all
            if let Some(backend) = &self.vis.backend {
                let at = present::position(frame.x, frame.y);
                backend.window().set_outer_position(at);
            }
            self.vis.place = Some(Place::Window);
            self.vis.covered = false;
        } else if !open && shown {
            self.vis.place = None;
            self.vis.focused = false;
            if let Some(backend) = &self.vis.backend {
                backend.window().set_visible(false);
            }
        }
        if let Some(app) = self.app.as_mut() {
            app.guarded((), |app| app.vis_shown(open && self.vis.place.is_some()));
        }
        self.answered = true;
        self.stale = true;
    }

    /// Keeps the visualizer over the skin's place for it (or reopens the standalone window when
    /// the listener switched engines). Called once the skin's windows are where they belong.
    pub(super) fn follow_vis(&mut self, event_loop: &ActiveEventLoop) {
        if self.vis.place == Some(Place::Window) {
            let mismatch = self.app.as_ref().is_some_and(|app| {
                self.vis
                    .backend
                    .as_ref()
                    .is_some_and(|b| b.engine() != app.vis_engine())
            });
            if mismatch {
                self.vis.place = None;
                self.show_milkdrop(event_loop, true);
            }
            return;
        }
        let Some(app) = self.app.as_ref() else {
            return;
        };
        let (zoom, on_top) = (app.zoom().max(1), app.on_top());
        let spot = app.vis_area().and_then(|(host, part)| {
            let &(group, host_frame) = self.members.get(&host)?;
            let shown = self.shown.get(&group).filter(|shown| shown.visible)?;
            let frame = Area::new(
                host_frame.x + part.left * zoom,
                host_frame.y + part.top * zoom,
                part.width * zoom,
                part.height * zoom,
            );
            let inside = (frame.x - shown.frame.x, frame.y - shown.frame.y);
            Some((group, frame, inside, shown.window.clone(), shown.opacity))
        });
        let Some((host, frame, inside, host_window, opacity)) = spot else {
            self.vis.place = None;
            return;
        };
        let engine_mismatch = self
            .vis
            .backend
            .as_ref()
            .is_some_and(|b| b.engine() != app.vis_engine());
        if self.vis.place != Some(Place::Skin(host)) || engine_mismatch {
            // what happens there is the skin's (see `skin_window_for`): a drag moves its
            // window, a double click asks for the Milkdrop window
            let attributes = WindowAttributes::default()
                .with_title("Alpaca")
                .with_decorations(false)
                .with_resizable(false)
                .with_visible(false)
                .with_active(false)
                .with_window_level(level(on_top))
                .with_inner_size(present::size(frame.w, frame.h));
            let attributes = present::over(attributes, &host_window, frame, inside);
            if !self.milkdrop_into(event_loop, attributes) {
                return;
            }
            if let Some(backend) = &self.vis.backend {
                present::show_over(backend.window());
                let owner = present::handle(&host_window);
                present::hold(owner, present::handle(backend.window()));
            }
            self.vis.place = Some(Place::Skin(host));
            self.vis.frame = frame;
            self.vis.inside = inside;
            self.vis.opacity = 100;
        } else if let (true, Some(backend)) = (
            frame != self.vis.frame || inside != self.vis.inside,
            &mut self.vis.backend,
        ) {
            let window = backend.window().clone();
            window.set_outer_position(present::over_place(frame, inside));
            if (frame.w, frame.h) != (self.vis.frame.w, self.vis.frame.h) {
                let _ = window.request_inner_size(present::size(frame.w, frame.h));
                backend.resized();
            }
            self.vis.frame = frame;
            self.vis.inside = inside;
        }
        // as much of it shows as of the skin's window it is in
        if let (true, Some(backend)) = (opacity != self.vis.opacity, &self.vis.backend) {
            present::fade(backend.window(), opacity);
            self.vis.opacity = opacity;
        }
    }

    /// Brings the visualizer's pace and timers up to date after a step: it draws while it
    /// can be seen, and ends when it shows nowhere.
    pub(super) fn settle_vis(&mut self) {
        let Some(place) = self.vis.place else {
            if self.vis.backend.is_some() {
                self.vis.end();
            }
            return;
        };
        let (Some(app), Some(backend)) = (self.app.as_ref(), self.vis.backend.as_ref()) else {
            return;
        };
        let pace = (app.vis_fps(), app.vis_mesh());
        if pace != self.vis.pace {
            backend.set_pace(pace.0, pace.1);
            self.vis.pace = pace;
        }
        let stay = app.vis_stay();
        let seen = match place {
            Place::Window => !self.vis.covered && backend.window().is_minimized() != Some(true),
            Place::Skin(_) => self.in_sight(),
        };
        let now = Instant::now();
        if seen {
            self.vis.next_frame.get_or_insert(now);
            if self.vis.next_preset.is_none() || stay != self.vis.stay {
                self.vis.next_preset = Some(now + Duration::from_secs(stay.max(1) as u64));
            }
        } else {
            (self.vis.next_frame, self.vis.next_preset) = (None, None);
        }
        self.vis.stay = stay;
    }

    /// Draws a frame when one is due. True when a preset's stay ended: the app then has
    /// something to ask.
    pub(super) fn step_vis(&mut self, now: Instant) -> bool {
        let (Some(app), Some(backend)) = (self.app.as_mut(), self.vis.backend.as_mut()) else {
            return false;
        };
        if let Some(at) = self.vis.next_frame.filter(|at| *at <= now) {
            if let Some((file, blend)) = self.vis.wanted.take() {
                backend.load(&file, blend);
            }
            let heard = app.player.borrow_mut().take_wave(WAVE);
            backend.frame(&heard);
            let every = Duration::from_secs_f64(1.0 / f64::from(self.vis.pace.0.max(1)));
            // a frame that came late is not made up for
            let next = at + every;
            self.vis.next_frame = Some(if next <= now { now + every } else { next });
        }
        if self.vis.next_preset.is_some_and(|at| at <= now) {
            app.guarded((), App::vis_tick);
            let stay = Duration::from_secs(self.vis.stay.max(1) as u64);
            self.vis.next_preset = Some(now + stay);
            return true;
        }
        false
    }

    /// A frame of the visualizer as a picture, after some that let the preset move on: width,
    /// height and `0xAARRGGBB` from the top row down. For `--dump`.
    pub(super) fn vis_picture(&mut self) -> Option<(i32, i32, Vec<u32>)> {
        let (app, backend) = (self.app.as_ref()?, self.vis.backend.as_mut()?);
        if let Some((file, blend)) = self.vis.wanted.take() {
            backend.load(&file, blend);
        }
        for _ in 0..DUMP_FRAMES {
            backend.frame(&app.player.borrow_mut().take_wave(WAVE));
        }
        backend.picture(&app.player.borrow_mut().take_wave(WAVE))
    }

    /// The skin's window that `event` in Milkdrop's window belongs to: the one Milkdrop is
    /// over, for the mouse, the keys and the focus. `None` for what is the window's own, and
    /// for everything in the Milkdrop window. A system that lets the mouse through such a
    /// window sends none of these in the first place.
    pub(super) fn skin_window_for(&self, event: &WindowEvent) -> Option<WindowId> {
        let Some(Place::Skin(host)) = self.vis.place else {
            return None;
        };
        let own = matches!(
            event,
            WindowEvent::Resized(_)
                | WindowEvent::Moved(_)
                | WindowEvent::ScaleFactorChanged { .. }
                | WindowEvent::Occluded(_)
                | WindowEvent::CloseRequested
                | WindowEvent::Destroyed
                | WindowEvent::RedrawRequested
        );
        let shown = self.shown.get(&host).filter(|_| !own)?;
        Some(shown.window.id())
    }

    /// What happened to the window Milkdrop shows in.
    pub(super) fn vis_event(&mut self, event_loop: &ActiveEventLoop, event: WindowEvent) {
        let in_window = self.vis.place == Some(Place::Window);
        match event {
            WindowEvent::CloseRequested if in_window => {
                self.show_milkdrop(event_loop, false);
                self.pump(event_loop, true);
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                if let Some(backend) = &mut self.vis.backend {
                    backend.resized();
                }
                self.keep_milkdrop_frame();
                // the picture follows the edge as it is dragged
                self.vis.next_frame = self.vis.next_frame.map(|_| Instant::now());
                self.step_vis(Instant::now());
                self.sleep(event_loop);
            }
            WindowEvent::Moved(_) => self.keep_milkdrop_frame(),
            WindowEvent::ModifiersChanged(modifiers) => self.held = modifiers.state(),
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if in_window && event.state == ElementState::Pressed => {
                if let Some(back) = keys::cycles(&event, self.held) {
                    self.cycle(back);
                } else if let Some(key) = keys::name(&event, self.held) {
                    if key == "escape" {
                        self.show_milkdrop(event_loop, false);
                    } else if let Some(app) = self.app.as_mut() {
                        // its own keys change the preset; the rest are the player's, as in
                        // the main window
                        let main = app.main_window().unwrap_or(0);
                        app.guarded(false, |app| app.vis_key(&key) || app.key_in(main, &key));
                    }
                }
                self.pump(event_loop, true);
            }
            WindowEvent::Occluded(covered) => {
                self.vis.covered = covered;
                self.settle_vis();
                self.sleep(event_loop);
            }
            WindowEvent::Focused(focused) if in_window => self.vis.focused = focused,
            _ => {}
        }
    }

    /// Tells the app where the visualizer window is, for when it opens again.
    fn keep_milkdrop_frame(&mut self) {
        let (Some(Place::Window), Some(backend)) = (self.vis.place, &self.vis.backend) else {
            return;
        };
        let window = backend.window();
        let density = present::density(window.scale_factor());
        let (Ok(at), size) = (window.outer_position(), window.inner_size()) else {
            return;
        };
        let points = |pixels: f64| (pixels / density).round() as i32;
        let frame = Area::new(
            points(f64::from(at.x)),
            points(f64::from(at.y)),
            points(f64::from(size.width)),
            points(f64::from(size.height)),
        );
        if let Some(app) = self.app.as_mut().filter(|_| frame.w > 0 && frame.h > 0) {
            app.set_milkdrop_frame(frame);
        }
    }
}
