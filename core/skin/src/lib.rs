// SPDX-License-Identifier: GPL-3.0-or-later

//! The skin engine's host for Alpaca: a loaded skin on the desktop ([`Skin`]), the engine with
//! its windows set out apart, and for every window its place on the screen and its pixels.
//!
//! - [`host`] is what the engine asks of an app: pictures decoded, text measured, actions
//!   and switches.
//! - [`render`] turns a window's draw list into pixels, pixel for pixel as Winamp does.
//! - [`fonts`] puts Arial and Tahoma, or what stands in for them, under every skin.
//!
//! The engine is walkit. This crate depends on no other crate of Alpaca: the player a skin
//! drives is handed in as the engine's `Player`, and what the app does before each step as
//! a closure.
//!
//! The engine's viewport is the screen, in layout pixels. The engine moves, docks and snaps
//! the windows in it; the app puts one of its windows where the engine has each one. A window
//! is drawn again only when the engine hands out a new draw list for it.

#![warn(missing_docs)]
#![forbid(unsafe_code)]

pub mod fonts;
pub mod host;
pub mod render;

use std::cell::{Cell, RefCell};
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use walkit::draw::{DrawCmd, Rect};
use walkit::files::{self, LayeredFiles, MemoryFiles, SkinFiles};
use walkit::host::{Clock, SavedSettings, SkinSetup, WindowId};
use walkit::player::Player;
use walkit::runtime::WindowChanges;
use walkit::SkinRuntime;

use crate::fonts::Fonts;
use crate::host::{Assets, Desk, Host, HostAction, MenuHandler};
use crate::render::{damage, draw_window, Canvas, ShapeCache};

/// The largest file read out of an archive, and the most read in all.
const MAX_ENTRY: u64 = 32 * 1024 * 1024;
const MAX_TOTAL: u64 = 128 * 1024 * 1024;

/// [`Skin::step`] says a window moved, opened, closed or changed its place in the order.
pub const MOVED: u32 = 1;
/// [`Skin::step`] says a window's pixels changed.
pub const DRAWN: u32 = 2;

/// Layout pixels either side of its middle within which a dragged equalizer or balance slider
/// snaps to the middle.
const SNAP_REACH: i32 = 2;

/// One window of the skin as the app shows it.
pub struct Window {
    /// The engine's id for it, the same for as long as the skin is loaded.
    pub id: u32,
    /// Where it is in the viewport, in layout pixels.
    pub rect: Rect,
    /// Its pixels, at one or two samples per layout pixel along each axis.
    pub canvas: Canvas,
    /// Counts up every time the pixels are drawn again.
    pub generation: u64,
    /// The part of the window the last drawing changed; the whole window when it drew it all.
    pub changed: Rect,
    /// The draw list the pixels were drawn from.
    cmds: Rc<Vec<DrawCmd>>,
    shapes: ShapeCache,
}

/// What drawing has cost so far.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stats {
    /// Steps in which the engine had something new.
    pub steps: u64,
    /// Windows drawn again.
    pub windows_drawn: u64,
    /// Pixels those drawings covered.
    pub pixels_drawn: u64,
    /// Nanoseconds spent in the engine's tick and draw lists.
    pub engine_nanos: u64,
    /// Nanoseconds spent drawing pixels.
    pub draw_nanos: u64,
}

/// A loaded skin.
pub struct Skin {
    /// The engine running the skin.
    pub runtime: SkinRuntime,
    assets: Rc<RefCell<Assets>>,
    redraw: Rc<Cell<bool>>,
    /// The windows, bottom to top.
    windows: Vec<Window>,
    stats: Stats,
    has_companions: bool,
    desk: Rc<Desk>,
    /// The rows selected in the playlist window, as the skin last said.
    selected: Vec<usize>,
    /// What the app has done before every step: its player moves on there.
    pub before_step: Option<Box<dyn FnMut()>>,
    /// Set when the engine panicked: the skin does nothing more.
    pub broken: bool,
    /// Whether it is a classic skin (`.wsz`), not a modern one.
    pub classic: bool,
}

/// What a skin keeps between runs: what its scripts wrote down for themselves (a drawer left
/// open, a pane's width, the tab shown) and the color theme worn.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Kept {
    /// The skin's settings and its scripts' values, as the engine keeps them.
    pub settings: SavedSettings,
    /// The color theme's name; `None` for the one the skin starts with.
    pub theme: Option<String>,
}

impl Skin {
    /// Opens the skin archive `bytes` named `file_name`, over the files of `base` when it is a
    /// classic skin and over those of `wasabi` when it is a modern one, with `fonts` under
    /// both, on a screen of `viewport` layout pixels, driven by `player`. `beside` is the
    /// folder the skin's file is in, where a skin it builds on is looked for. `kept` is what
    /// the skin kept when it was last worn: its scripts read it as they start.
    #[allow(clippy::too_many_arguments)]
    ///
    /// # Errors
    /// Says why the bytes are not a skin the engine can run.
    pub fn open(
        bytes: Vec<u8>,
        file_name: &str,
        base: Option<MemoryFiles>,
        wasabi: Option<MemoryFiles>,
        fonts: &Rc<Fonts>,
        beside: Option<&Path>,
        viewport: (i32, i32),
        kept: Option<&Kept>,
        player: impl FnOnce(Clock) -> Box<dyn Player>,
    ) -> Result<Skin, String> {
        let archive = unzip(bytes)?;
        let classic = walkit::classic::is_classic(&archive);
        let has_companions = !classic && archive.names().iter().any(|name| name.contains("@2x."));
        // a classic skin lies over the classic base skin, a modern one over the wasabi base
        let under = if classic { base } else { wasabi };
        let siblings = Rc::new(Siblings {
            folder: beside.map(Path::to_path_buf),
            opened: RefCell::new(Vec::new()),
        });
        // the engine and the host each read the files, so the host decodes wasabi-base/...
        // pictures and Arial and Tahoma from under the skin too; the bytes are shared
        let layered = || -> Box<dyn SkinFiles> {
            let skin: Box<dyn SkinFiles> = match &under {
                Some(base) => Box::new(LayeredFiles::new(
                    Box::new(archive.clone()),
                    Box::new(base.clone()),
                )),
                None => Box::new(archive.clone()),
            };
            Box::new(WithFonts {
                skin,
                fonts: fonts.clone(),
                siblings: siblings.clone(),
            })
        };
        let assets = Rc::new(RefCell::new(Assets::new(layered())));
        let redraw = Rc::new(Cell::new(true));
        let desk = Rc::new(Desk::default());
        let host = Host {
            assets: assets.clone(),
            redraw: redraw.clone(),
            desk: desk.clone(),
        };
        let start = Instant::now();
        let clock: Clock = Rc::new(move || start.elapsed().as_millis() as i64);
        // the folder name scripts know the skin by
        let name = Path::new(file_name)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut runtime = SkinRuntime::new(
            layered(),
            Box::new(host),
            player(clock.clone()),
            SkinSetup {
                skin_name: name,
                // the app answers close, minimize, the menus and the clutter bar
                host_actions: true,
                ..SkinSetup::default()
            },
            clock,
        );
        let viewport = (viewport.0.max(1), viewport.1.max(1));
        runtime.set_viewport(viewport.0, viewport.1);
        if let Some(kept) = kept {
            runtime.restore_settings(&kept.settings);
        }
        runtime.load();
        // the visualizer window's frame names the plug-in, as Winamp's does, and not the
        // preset: gen.bmp's font has letters only
        runtime.set_window_title(VIS_CONTAINER, VIS_TITLE);
        if let Some(theme) = kept.and_then(|kept| kept.theme.as_deref()) {
            runtime.select_color_theme(theme);
        }
        // a mouse lands where it points
        runtime.set_pointer_precise(true);
        // a classic skin's equalizer and playlist start shut: open them, so all three windows
        // show (a modern skin has no containers by these names, and nothing opens)
        runtime.open_window("equalizer");
        runtime.open_window("pledit");
        runtime.tick();
        // then the windows are set out apart, each moved on its own as on Winamp's desktop;
        // they keep the spots the stack gave them
        let mut presentation = runtime.presentation();
        presentation.free_windows = true;
        presentation.viewport = viewport;
        // a mouse points at one pixel: a press means what is under it, as in Winamp, and not
        // the control a finger would have meant a few pixels beside it
        presentation.touch_slop = 0;
        // Winamp's classic equalizer and balance snap to the middle within a pixel of it,
        // too little to feel on a trackpad: two either side. Four was tried and held on too
        // long
        presentation.snap_reach = SNAP_REACH;
        runtime.set_presentation(&presentation);
        runtime.tick();
        Ok(Skin {
            runtime,
            assets,
            redraw,
            windows: Vec::new(),
            stats: Stats::default(),
            has_companions,
            desk,
            selected: Vec::new(),
            before_step: None,
            broken: false,
            classic,
        })
    }

    /// Uses the modern skin's double-resolution artwork and text where the screen has
    /// room for it. Layout coordinates, pointer positions and classic sprites stay unchanged.
    pub fn set_high_density(&mut self, high: bool) {
        let density = if high && self.has_companions { 2 } else { 1 };
        if density != self.assets.borrow().density {
            self.assets.borrow_mut().density = density;
            self.refresh();
        }
    }

    /// Number of backing pixels along each axis of a layout pixel.
    pub fn pixel_density(&self) -> i32 {
        self.assets.borrow().density
    }

    /// Sets the screen the windows move on, in layout pixels.
    pub fn set_viewport(&mut self, w: i32, h: i32) {
        let viewport = (w.max(1), h.max(1));
        let mut presentation = self.runtime.presentation();
        if presentation.viewport != viewport {
            presentation.viewport = viewport;
            self.runtime.set_viewport(viewport.0, viewport.1);
            self.runtime.set_presentation(&presentation);
            self.redraw.set(true);
        }
    }

    /// Moves every window by `dx`, `dy`: the arrangement stays, somewhere else on the screen.
    pub fn move_windows(&mut self, dx: i32, dy: i32) {
        for id in self.runtime.window_ids() {
            let rect = self.runtime.window_rect(id);
            self.runtime.place_window(id, rect.left + dx, rect.top + dy);
        }
        self.redraw.set(true);
    }

    /// Puts window `id` with its top left corner at `x`, `y` on the viewport.
    pub fn place_window(&mut self, id: u32, x: i32, y: i32) {
        self.runtime.place_window(WindowId(id), x, y);
        self.redraw.set(true);
    }

    /// Runs the engine's timers and animations and brings the windows up to date: their
    /// places, and the pixels of those that changed. Says what changed, [`MOVED`] and [`DRAWN`].
    pub fn step(&mut self) -> u32 {
        if let Some(before) = &mut self.before_step {
            before();
        }
        let began = Instant::now();
        let ticked = self.runtime.tick();
        let asked = self.redraw.replace(false);
        if !ticked && !asked && !self.windows.is_empty() {
            self.stats.engine_nanos += began.elapsed().as_nanos() as u64;
            return 0;
        }
        self.stats.steps += 1;
        let (partial, mut drawn) = if self.windows.is_empty() {
            (false, self.draw_all_windows())
        } else {
            match self.runtime.changed_windows() {
                WindowChanges::Nothing => {
                    self.stats.engine_nanos += began.elapsed().as_nanos() as u64;
                    return 0;
                }
                WindowChanges::Placed if self.apply_placed_only() => {
                    self.stats.engine_nanos += began.elapsed().as_nanos() as u64;
                    return MOVED;
                }
                WindowChanges::Windows(_) => (true, self.runtime.draw_changed_windows()),
                WindowChanges::Placed | WindowChanges::All => (false, self.draw_all_windows()),
            }
        };
        let ids = if partial {
            self.runtime.drawn_window_ids()
        } else {
            drawn.iter().map(|(id, _)| *id).collect()
        };
        self.stats.engine_nanos += began.elapsed().as_nanos() as u64;

        let began = Instant::now();
        let mut flags = 0;
        let mut old = std::mem::take(&mut self.windows);
        let before: Vec<u32> = old.iter().map(|w| w.id).collect();
        let density = self.assets.borrow().density;
        for id in ids {
            let next = drawn
                .iter()
                .position(|(cid, _)| *cid == id)
                .map(|at| drawn.swap_remove(at).1);
            let Some(d) = next else {
                // unchanged window: keep its pixels and draw list, only refresh its place
                if let Some(at) = old.iter().position(|w| w.id == id.0) {
                    let mut window = old.swap_remove(at);
                    let rect = self.runtime.window_rect(id);
                    if window.rect != rect {
                        flags |= MOVED;
                        window.rect = rect;
                    }
                    self.windows.push(window);
                }
                continue;
            };
            // a skin's container for something it never shows comes out one pixel large
            if d.rect.width < 2 || d.rect.height < 2 {
                continue;
            }
            let mut window = match old.iter().position(|w| w.id == id.0) {
                Some(at) => old.swap_remove(at),
                None => Window {
                    id: id.0,
                    rect: d.rect,
                    canvas: Canvas::new(0, 0),
                    generation: 0,
                    changed: Rect::new(0, 0, 0, 0),
                    cmds: Rc::new(Vec::new()),
                    shapes: ShapeCache::default(),
                },
            };
            if window.rect != d.rect {
                flags |= MOVED;
                window.rect = d.rect;
            }
            let (w, h) = (d.rect.width * density, d.rect.height * density);
            let resized = window.canvas.w != w || window.canvas.h != h;
            if resized {
                window.canvas = Canvas::new(w, h);
            }
            // the engine hands out the same list for a window that did not change
            if resized || window.generation == 0 || !Rc::ptr_eq(&window.cmds, &d.cmds) {
                let whole = Rect::new(0, 0, w, h);
                // a list that differs from the last one in a few commands draws only their part
                let part = if resized || window.generation == 0 {
                    None
                } else {
                    damage(&window.cmds, &d.cmds).map(|r| r.scaled(density as f32))
                };
                let nothing = part.is_some_and(|p| p.width <= 0 || p.height <= 0);
                if !nothing {
                    draw_window(
                        &mut window.canvas,
                        &mut self.assets.borrow_mut(),
                        &mut window.shapes,
                        &d.cmds,
                        part,
                    );
                    window.changed = part.map_or(whole, |p| p.cut_to(&whole));
                    window.generation += 1;
                    self.stats.windows_drawn += 1;
                    self.stats.pixels_drawn +=
                        (window.changed.width * window.changed.height).max(0) as u64;
                    flags |= DRAWN;
                }
                window.cmds = d.cmds;
            }
            self.windows.push(window);
        }
        // another order, or a window more or less
        if !self.windows.iter().map(|w| w.id).eq(before) {
            flags |= MOVED;
        }
        self.stats.draw_nanos += began.elapsed().as_nanos() as u64;
        flags
    }

    /// Updates window places in-place when only positions changed, keeping existing pixels.
    fn apply_placed_only(&mut self) -> bool {
        let Some(placed) = self.runtime.take_placed_only() else {
            return false;
        };
        if placed.len() != self.windows.len()
            || !placed
                .iter()
                .all(|(id, _)| self.windows.iter().any(|w| w.id == id.0))
        {
            return false;
        }
        let mut old = std::mem::take(&mut self.windows);
        for (id, rect) in placed {
            let Some(at) = old.iter().position(|w| w.id == id.0) else {
                continue;
            };
            let mut window = old.swap_remove(at);
            window.rect = rect;
            self.windows.push(window);
        }
        true
    }

    /// Draws all visible windows bottom to top with their ids.
    fn draw_all_windows(&mut self) -> Vec<(WindowId, walkit::runtime::DrawnWindow)> {
        let ids = self.runtime.drawn_window_ids();
        let all = self.runtime.draw_windows_owned();
        ids.into_iter().zip(all).collect()
    }

    /// What the skin keeps for the next time it is worn, as it is now.
    pub fn kept(&self) -> Kept {
        Kept {
            settings: self.runtime.saved_settings(),
            theme: self.runtime.color_theme().map(str::to_string),
        }
    }

    /// The windows, bottom to top, as the last [`Skin::step`] left them.
    pub fn windows(&self) -> &[Window] {
        &self.windows
    }

    /// Window `index` drawn afresh from the draw list it shows, all of it: what its pixels
    /// should be, however many partial drawings made them. For tests.
    pub fn drawn_whole(&self, index: usize) -> Vec<u32> {
        let window = &self.windows[index];
        let mut canvas = Canvas::new(window.canvas.w, window.canvas.h);
        draw_window(
            &mut canvas,
            &mut self.assets.borrow_mut(),
            &mut ShapeCache::default(),
            &window.cmds,
            None,
        );
        canvas.pixels
    }

    /// Milliseconds until the skin next changes by itself: 0 for now, -1 for never.
    pub fn next_due_ms(&mut self) -> i64 {
        if self.redraw.get() {
            return 0;
        }
        match self.runtime.next_due_at() {
            Some(at) => (at - self.runtime.now()).max(0),
            None => -1,
        }
    }

    /// What the skin's buttons asked of the app since the last call. Which rows the playlist
    /// window has selected is noted here ([`Skin::selection`]) and not handed on. After a
    /// pick from the playlist's buttons the engine clears what it shows as selected; the app
    /// still needs the selection for that pick, and sets it afterwards itself, so a selection
    /// that comes after such a pick is let go.
    pub fn take_actions(&mut self) -> Vec<HostAction> {
        let actions = std::mem::take(&mut *self.desk.actions.borrow_mut());
        let mut picked = false;
        actions
            .into_iter()
            .filter(|action| {
                if action.name == "PLAYLIST" {
                    picked = true;
                    return true;
                }
                let selection = matches!(
                    action.name.as_str(),
                    "PLAYLIST_SELECT" | "PLAYLIST_SELECTION"
                );
                if selection && !picked {
                    self.note_selection(action);
                }
                !selection
            })
            .collect()
    }

    /// Notes the rows `action` says are selected.
    fn note_selection(&mut self, action: &HostAction) {
        self.selected = action
            .param
            .as_deref()
            .unwrap_or("")
            .split(',')
            .filter_map(|row| row.trim().parse().ok())
            .collect();
    }

    /// The rows selected in the playlist window, as the skin last said or the app last set.
    pub fn selection(&self) -> &[usize] {
        &self.selected
    }

    /// Shows `rows` as the playlist window's selection: after the app selected all or turned
    /// the selection round, or with none after the list changed under it. A modern skin's
    /// playlist shows one row, the first.
    pub fn set_selection(&mut self, rows: &[usize]) {
        self.selected = rows.to_vec();
        let shown: Vec<i32> = rows.iter().map(|row| *row as i32).collect();
        // a modern skin's list first: it also sets a classic playlist to that one row, and
        // the classic call after it then shows them all
        self.runtime.set_playlist_selection(shown.first().copied());
        self.runtime.set_classic_playlist_selection(&shown);
        self.refresh();
    }

    /// Has the skin read the player and its switches again and draw: after the app changed
    /// something the skin shows without the skin's doing.
    pub fn refresh(&mut self) {
        self.runtime.invalidate();
        self.redraw.set(true);
    }

    /// Tells the skin whether one of the app's switches is on ("doublesize", "ontop"), so the
    /// button for it lights up.
    pub fn set_switch(&mut self, name: &str, on: bool) {
        self.desk.switches.borrow_mut().insert(name.to_string(), on);
        self.runtime.invalidate();
        self.redraw.set(true);
    }

    /// Sets how a skin's popup menu is shown.
    pub fn set_menu_handler(&mut self, handler: Option<MenuHandler>) {
        *self.desk.menu.borrow_mut() = handler;
    }

    /// The skin's pictures and fonts, as the renderer reads them.
    pub fn assets(&self) -> &Rc<RefCell<Assets>> {
        &self.assets
    }

    /// What drawing has cost so far.
    pub fn stats(&self) -> Stats {
        self.stats
    }

    /// The engine's id for window `id`.
    pub fn window_id(id: u32) -> WindowId {
        WindowId(id)
    }

    /// Where the skin shows the visualizer: the window, by the engine's id, and the part of it
    /// in layout pixels from its top left corner. A classic skin shows it in its visualizer
    /// window, framed by `gen.bmp`, while that is open; a modern skin where it holds Winamp's
    /// visualizer (Winamp Modern's drawer in its visualizer mode). `None` when it shows none.
    /// Up to date as of the last [`Skin::step`].
    pub fn vis_area(&mut self) -> Option<(u32, Rect)> {
        let area = self.runtime.vis_rect()?;
        let (x, y) = (area.left + area.width / 2, area.top + area.height / 2);
        let inside = |w: &&Window| {
            let r = w.rect;
            x >= r.left && x < r.left + r.width && y >= r.top && y < r.top + r.height
        };
        // the visualizer window when the area is in it, even under others, as when it opens
        // over the main window before it is placed; else the top window there
        let holder = self.runtime.window_of(VIS_CONTAINER).map(|w| w.0);
        let window = self
            .windows
            .iter()
            .find(|w| Some(w.id) == holder && inside(w))
            .or_else(|| self.windows.iter().rev().find(inside))?;
        let inside = Rect::new(
            area.left - window.rect.left,
            area.top - window.rect.top,
            area.width,
            area.height,
        )
        .cut_to(&Rect::new(0, 0, window.rect.width, window.rect.height));
        (inside.width > 0 && inside.height > 0).then_some((window.id, inside))
    }

    /// How many things the skin's buttons asked of the app that it has not taken yet.
    pub fn asked(&self) -> usize {
        self.desk.actions.borrow().len()
    }

    /// Whether the skin shows the window of `container` now: `pledit`, `equalizer` and the
    /// like. `None` when the skin has no such container.
    pub fn window_shown(&mut self, container: &str) -> Option<bool> {
        let window = self.runtime.window_of(container)?;
        Some(self.runtime.window_ids().contains(&window))
    }

    /// Opens the window of `container`, or closes it when it shows. False when the skin has
    /// no such container.
    pub fn toggle_window(&mut self, container: &str) -> bool {
        let done = match self.window_shown(container) {
            Some(true) => self.runtime.close_window(container),
            Some(false) => self.runtime.open_window(container),
            None => false,
        };
        self.redraw.set(true);
        done
    }

    /// Opens a classic skin's visualizer window, or closes it. False when the skin has none,
    /// as a modern skin has not.
    pub fn show_vis_window(&mut self, open: bool) -> bool {
        let done = if open {
            self.runtime.open_window(VIS_CONTAINER)
        } else {
            self.runtime.close_window(VIS_CONTAINER)
        };
        self.redraw.set(true);
        done
    }

    /// Sets the classic skin's visualizer window title bar text (e.g. `"Milkdrop"` or `"AVS"`).
    pub fn set_vis_title(&mut self, title: &str) {
        self.runtime.set_window_title(VIS_CONTAINER, title);
        self.redraw.set(true);
    }
}

/// The container of a classic skin's visualizer window, as the engine names it.
pub const VIS_CONTAINER: &str = "avs";
/// The visualizer window's title.
const VIS_TITLE: &str = "Milkdrop";

/// The skins beside the one opened, for a skin that builds on another: Winamp's Bento reads
/// its scripts and pictures from `../Big Bento/`, the skin installed next to it.
struct Siblings {
    /// The folder the opened skin's file is in.
    folder: Option<PathBuf>,
    /// The siblings asked for so far, by the name the skin used: their files, or `None` for
    /// one that is not there.
    opened: RefCell<Vec<(String, Option<MemoryFiles>)>>,
}

impl Siblings {
    /// The file a path like `../Big Bento/scripts/main.maki` names, from the archive or the
    /// folder of that name beside the opened skin.
    fn read(&self, path: &str) -> Option<Rc<[u8]>> {
        // also as Winamp spells its skins folder: @SKINSPATH@\Big Bento\scripts\notifier.maki
        let path = path.replace('\\', "/");
        let rest = path.strip_prefix("../").or_else(|| {
            let lower = path.to_lowercase();
            lower
                .starts_with("@skinspath@/")
                .then(|| &path["@skinspath@/".len()..])
        })?;
        let (name, inner) = rest.split_once('/')?;
        let key = name.to_lowercase();
        let mut opened = self.opened.borrow_mut();
        if !opened.iter().any(|(known, _)| *known == key) {
            let files = self.find(&key);
            opened.push((key.clone(), files));
        }
        let (_, files) = opened.iter().find(|(known, _)| *known == key)?;
        files.as_ref()?.read(inner)
    }

    /// The files of the skin called `name` beside the opened one: a folder, or a `.wal` or
    /// `.zip` archive, its name compared without case and without spaces.
    fn find(&self, name: &str) -> Option<MemoryFiles> {
        let plain = |s: &str| s.to_lowercase().replace([' ', '_', '-'], "");
        let wanted = plain(name);
        for entry in std::fs::read_dir(self.folder.as_ref()?).ok()?.flatten() {
            let path = entry.path();
            let stem = path.file_stem().map(|s| plain(&s.to_string_lossy()))?;
            if stem != wanted {
                continue;
            }
            if path.is_dir() {
                return Some(read_tree(&path));
            }
            let archive = path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("wal") || e.eq_ignore_ascii_case("zip"));
            if archive {
                if let Some(files) = std::fs::read(&path).ok().and_then(|b| unzip(b).ok()) {
                    return Some(files);
                }
            }
        }
        None
    }
}

/// The files under the folder `dir`, by their paths from it.
fn read_tree(dir: &Path) -> MemoryFiles {
    fn walk(root: &Path, dir: &Path, files: &mut MemoryFiles) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, files);
            } else if let (Ok(inner), Ok(bytes)) = (path.strip_prefix(root), std::fs::read(&path)) {
                files.insert(&inner.to_string_lossy(), bytes);
            }
        }
    }
    let mut files = MemoryFiles::new();
    walk(dir, dir, &mut files);
    files
}

/// A skin's files with the fonts where the engine looks for them, at `fonts/` ([`Fonts`]), and
/// the skins beside it at `../<name>/`. A file of the skin's own by the same path comes first.
struct WithFonts {
    skin: Box<dyn SkinFiles>,
    fonts: Rc<Fonts>,
    siblings: Rc<Siblings>,
}

impl SkinFiles for WithFonts {
    fn read(&self, path: &str) -> Option<Rc<[u8]>> {
        self.skin
            .read(path)
            .or_else(|| self.fonts.read(path))
            .or_else(|| self.siblings.read(path))
    }

    fn names(&self) -> Vec<String> {
        let mut names = self.skin.names();
        names.extend(self.fonts.names());
        names
    }
}

/// The fonts every skin has, as a skin's files with nothing else in them: for what the app
/// draws itself.
pub fn font_files(fonts: &Rc<Fonts>) -> Box<dyn SkinFiles> {
    Box::new(WithFonts {
        skin: Box::new(MemoryFiles::new()),
        fonts: fonts.clone(),
        siblings: Rc::new(Siblings {
            folder: None,
            opened: RefCell::new(Vec::new()),
        }),
    })
}

/// The files of the folder `dir`, by their names: a set of files to lay under a skin.
pub fn read_folder(dir: &Path) -> MemoryFiles {
    let mut files = MemoryFiles::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return files;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if let (true, Some(name), Ok(bytes)) =
            (path.is_file(), path.file_name(), std::fs::read(&path))
        {
            files.insert(&name.to_string_lossy(), bytes);
        }
    }
    files
}

/// The files of a zip archive in memory. A skin zipped inside a folder has that folder
/// stripped.
///
/// # Errors
/// Says why the bytes are not a zip archive.
pub fn unzip(bytes: Vec<u8>) -> Result<MemoryFiles, String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let mut all = MemoryFiles::new();
    let mut names = Vec::new();
    let mut total = 0;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        // the sizes an archive claims can lie: count what comes out
        let mut bytes = Vec::new();
        let read = entry
            .by_ref()
            .take(MAX_ENTRY + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())? as u64;
        if read > MAX_ENTRY {
            continue;
        }
        total += read;
        if total > MAX_TOTAL {
            return Err("the archive is too large".into());
        }
        // a name the archive spells in no encoding the reader knows is read as it can be
        let name = match entry.name() {
            Ok(name) => name.into_owned(),
            Err(_) => String::from_utf8_lossy(entry.name_raw()).into_owned(),
        };
        all.insert(&name, bytes);
        names.push(name);
    }
    let folder = files::skin_folder(names.iter().map(String::as_str)).unwrap_or_default();
    Ok(all.in_folder(&folder))
}
