// SPDX-License-Identifier: GPL-3.0-or-later

//! The visualizer as the app sees it: where it shows, which preset, and its keys.
//!
//! It shows in the skin where the skin has a place for it: a classic skin's visualizer window,
//! framed by `gen.bmp`, which the Visualizer command opens and shuts, or wherever a modern skin
//! holds Winamp's visualizer. Otherwise it shows in the Milkdrop window, the shell's, which a
//! double click on the skin's visualizer also opens. A classic skin never needs that window:
//! every way to Milkdrop opens its visualizer window, as Winamp's do. While the Milkdrop window
//! is open the visualizer shows there and not in the skin.

use std::path::{Path, PathBuf};

use walkit::draw::Rect;

use super::milkdrop_packs::{self, PackInfo, STARTER_PACK_NAME};
use super::{seen, App, Area, Request};
use crate::vis;
use alpaca_skin::VIS_CONTAINER;

/// Steps a skin's visualizer window has to show a place for the visualizer once it opens.
pub(super) const OPENING_STEPS: u8 = 3;
/// The visualizer's area in a modern skin's visualizer window just opened is made at least
/// this large, in layout pixels: what a classic skin's shows at its smallest.
const SMALLEST_AREA: (i32, i32) = (256, 198);
/// The size a classic skin's visualizer window opens at the first time, in layout pixels: as
/// Winamp 5.666 opens its Milkdrop plug-in's with the classic base skin.
const WINAMP_VIS_WINDOW: (i32, i32) = (586, 475);
/// The size the Milkdrop window opens at the first time, in points.
const MILKDROP_WINDOW: (i32, i32) = (640, 400);
/// The smallest the Milkdrop window gets, in points.
pub const MILKDROP_SMALLEST: (i32, i32) = (200, 120);

impl App {
    /// The shell opened the Milkdrop window, or it closed. When the visualizer starts showing,
    /// the presets of the folder the listener picked are read and the first one shows.
    pub fn vis_shown(&mut self, open: bool) {
        let was = self.vis_running();
        self.vis_open = open;
        self.tell_switches();
        self.request(Request::Menu);
        if self.vis_running() && !was {
            self.start_vis();
        }
        // the skin shows it again
        if !open && self.vis_area.is_some() {
            self.request(Request::VisArea);
        }
    }

    /// Whether the Milkdrop window is open.
    pub fn vis_open(&self) -> bool {
        self.vis_open
    }

    /// Where the Milkdrop window opens, on the desktop in points: its corner as the system
    /// frames it, and the size of the picture. It is where the listener last had it while a
    /// screen still shows it there, else the middle of the main screen.
    pub fn milkdrop_frame(&self) -> Area {
        let kept = self.settings.get("milk.frame").and_then(|text| {
            let numbers: Vec<i32> = text.split(',').filter_map(|n| n.parse().ok()).collect();
            match numbers[..] {
                [x, y, w, h] => Some(Area::new(
                    x,
                    y,
                    w.max(MILKDROP_SMALLEST.0),
                    h.max(MILKDROP_SMALLEST.1),
                )),
                _ => None,
            }
        });
        kept.filter(|frame| seen(*frame, &self.screens))
            .unwrap_or_else(|| {
                let screen = self.screens[0];
                let (w, h) = MILKDROP_WINDOW;
                Area::new(
                    screen.x + (screen.w - w).max(0) / 2,
                    screen.y + (screen.h - h).max(0) / 2,
                    w,
                    h,
                )
            })
    }

    /// The listener moved or sized the Milkdrop window: kept for when it opens again.
    pub fn set_milkdrop_frame(&mut self, frame: Area) {
        let Area { x, y, w, h } = frame;
        self.settings
            .set("milk.frame", Some(&format!("{x},{y},{w},{h}")));
    }

    /// Whether the visualizer shows anywhere: in the skin or in the Milkdrop window.
    pub fn vis_running(&self) -> bool {
        self.vis_open || self.vis_area.is_some()
    }

    /// Where the visualizer shows in the skin: the window, by the engine's id, and the part of
    /// it in layout pixels from its top left corner. `None` while it shows in the Milkdrop
    /// window, or the skin shows none. The shell hears of a change by [`Request::VisArea`].
    pub fn vis_area(&self) -> Option<(u32, Rect)> {
        self.vis_area.filter(|_| !self.vis_open)
    }

    /// The Visualizer command: the skin's visualizer window opens or shuts, or, for a skin
    /// with none, the Milkdrop window.
    pub(super) fn toggle_visualizer(&mut self) {
        if self.vis_open {
            self.request(Request::Vis(false));
            return;
        }
        let showing = self.vis_area.is_some();
        let skin_has_one = self
            .skin
            .as_mut()
            .is_some_and(|skin| skin.show_vis_window(!showing));
        self.vis_window_opening = if skin_has_one && !showing {
            OPENING_STEPS
        } else {
            0
        };
        if !skin_has_one {
            // a modern skin that shows it where it shows it, or one with no place for it
            self.request(Request::Vis(true));
        }
    }

    /// The Milkdrop Window command, also the preference and a double click on the skin's
    /// visualizer. A classic skin shows Milkdrop in its visualizer window, as Winamp does, so
    /// there it is the Visualizer command; other skins open the Milkdrop window.
    pub(super) fn toggle_milkdrop(&mut self) {
        if self.skin.as_ref().is_some_and(|skin| skin.classic) {
            self.toggle_visualizer();
        } else {
            self.request(Request::Vis(!self.vis_open));
        }
    }

    /// Whether Milkdrop shows where the Milkdrop Window command puts it: anywhere, in a
    /// classic skin, else in the Milkdrop window.
    pub(super) fn milkdrop_shown(&self) -> bool {
        if self.skin.as_ref().is_some_and(|skin| skin.classic) {
            self.vis_running()
        } else {
            self.vis_open
        }
    }

    /// Brings the visualizer's place in the skin up to date after a step that changed the
    /// windows. A skin that starts showing it takes it from the Milkdrop window, which closes.
    pub(super) fn follow_vis_area(&mut self) {
        let area = self.skin.as_mut().and_then(|skin| skin.vis_area());
        if area.is_none() && self.vis_window_opening > 0 {
            // a skin whose visualizer window shows no place for it, as Bento's at first: the
            // window shuts again, and the Milkdrop window opens
            self.vis_window_opening -= 1;
            if self.vis_window_opening == 0 {
                if let Some(skin) = self.skin.as_mut() {
                    skin.show_vis_window(false);
                }
                self.request(Request::Vis(true));
            }
        }
        if area == self.vis_area {
            // it may have moved, with its window
            self.keep_vis_window();
            return;
        }
        let was = self.vis_running();
        let appeared = area.is_some() && self.vis_area.is_none();
        self.vis_area = area;
        if appeared && std::mem::take(&mut self.vis_window_opening) > 0 {
            self.put_vis_window();
        } else {
            self.keep_vis_window();
        }
        if appeared && self.vis_open {
            self.request(Request::Vis(false));
        }
        if self.vis_running() != was {
            self.tell_switches();
            self.request(Request::Menu);
            if !was {
                self.start_vis();
            }
        }
        self.request(Request::VisArea);
    }

    /// The key that keeps where the skin's visualizer window is, from its main window's corner.
    fn vis_place_key(&self) -> String {
        format!("visat.{}", self.skin_name())
    }

    /// Where the skin's visualizer window is from the main window's top left corner, and its
    /// size, in layout pixels, when the visualizer shows in it; `None` when it shows elsewhere
    /// or not at all.
    fn vis_window_place(&mut self) -> Option<[i32; 4]> {
        let (window, _) = self.vis_area?;
        let skin = self.skin.as_mut()?;
        if skin.runtime.window_of(VIS_CONTAINER)?.0 != window {
            return None;
        }
        let main = skin.runtime.window_rect(skin.runtime.main_window()?);
        let at = skin
            .runtime
            .window_rect(alpaca_skin::Skin::window_id(window));
        Some([at.left - main.left, at.top - main.top, at.width, at.height])
    }

    /// Writes down where the visualizer window is and how large, for when it opens again.
    fn keep_vis_window(&mut self) {
        if let Some([dx, dy, w, h]) = self.vis_window_place() {
            let key = self.vis_place_key();
            self.settings.set(&key, Some(&format!("{dx},{dy},{w},{h}")));
        }
    }

    /// Puts the visualizer window just opened where it was last and at the size it had, or,
    /// the first time, against the main window's right edge, its tops level. A classic skin's
    /// opens at the size Winamp's opens at; a window that opens at its smallest, as Winamp3's
    /// does, is made large enough to see the visualizer in.
    fn put_vis_window(&mut self) {
        let kept: Option<Vec<i32>> = self.settings.get(&self.vis_place_key()).and_then(|text| {
            let numbers: Vec<i32> = text
                .split(',')
                .filter_map(|n| n.trim().parse().ok())
                .collect();
            (numbers.len() == 4).then_some(numbers)
        });
        let Some((window, area)) = self.vis_area else {
            return;
        };
        let Some(skin) = self.skin.as_mut() else {
            return;
        };
        let Some(main) = skin.runtime.main_window() else {
            return;
        };
        let main = skin.runtime.window_rect(main);
        let id = alpaca_skin::Skin::window_id(window);
        let (w, h) = skin.runtime.window_size(id);
        let (dx, dy, size) = match kept.as_deref() {
            Some(&[dx, dy, w, h]) => (dx, dy, (w, h)),
            _ if skin.classic => (main.width, 0, WINAMP_VIS_WINDOW),
            _ => (
                main.width,
                0,
                (
                    w + (SMALLEST_AREA.0 - area.width).max(0),
                    h + (SMALLEST_AREA.1 - area.height).max(0),
                ),
            ),
        };
        if size != (w, h) {
            skin.runtime.resize_window(id, size.0, size.1);
        }
        skin.place_window(window, main.left + dx, main.top + dy);
        // kept in view at the next step, as after a drag
        self.unsettled = true;
    }

    /// Folder where managed Milkdrop preset packs are stored (`<config>/Milkdrop`).
    pub(super) fn milkdrop_root(&self) -> Option<PathBuf> {
        self.config.as_ref().map(|config| config.join("Milkdrop"))
    }

    /// Ensures the built-in starter pack is seeded on disk and returns all installed packs.
    pub(super) fn milkdrop_packs(&self) -> Vec<PackInfo> {
        let Some(root) = self.milkdrop_root() else {
            return Vec::new();
        };
        let _ = milkdrop_packs::ensure_starter_pack(&root);
        milkdrop_packs::list_packs(&root)
    }

    /// Starred Milkdrop preset paths that still exist on disk.
    pub(super) fn milkdrop_favorites(&self) -> Vec<PathBuf> {
        self.settings
            .get("milk.favorites")
            .map(|raw| {
                raw.lines()
                    .filter(|line| !line.trim().is_empty())
                    .map(PathBuf::from)
                    .filter(|path| path.is_file())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Whether `path` is starred as a favorite Milkdrop preset.
    pub(super) fn is_favorite_preset(&self, path: &Path) -> bool {
        self.milkdrop_favorites().iter().any(|p| p == path)
    }

    /// Stars or unstars `path` in the Milkdrop favorites list. Returns the new starred state.
    pub(super) fn toggle_favorite_preset(&mut self, path: &Path) -> bool {
        let mut favs = self.milkdrop_favorites();
        let starred = if let Some(pos) = favs.iter().position(|p| p == path) {
            favs.remove(pos);
            false
        } else if path.is_file() {
            favs.push(path.to_path_buf());
            favs.sort_by(|a, b| vis::by_name(&a.to_string_lossy(), &b.to_string_lossy()));
            true
        } else {
            return false;
        };
        let joined: Vec<String> = favs
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        let joined = joined.join("\n");
        self.settings.set(
            "milk.favorites",
            if joined.is_empty() {
                None
            } else {
                Some(&joined)
            },
        );
        if self.settings.get("milk.source") == Some("favorites") {
            if favs.is_empty() {
                self.settings
                    .set("milk.source", Some(&format!("pack:{STARTER_PACK_NAME}")));
            }
            self.load_active_presets();
            if self.vis_running() {
                self.show_preset(false);
            }
        }
        self.panels_stale = true;
        starred
    }

    /// Stars or unstars the currently shown Milkdrop preset.
    pub(super) fn toggle_favorite_current_preset(&mut self) {
        if let Some(current) = self.presets.current().map(Path::to_path_buf) {
            self.toggle_favorite_preset(&current);
        }
    }

    /// Active preset source identifier: `"custom"`, `"favorites"`, or `"pack:<name>"`.
    pub(super) fn milkdrop_source_id(&self) -> String {
        if self.options.presets.is_some() {
            return "custom".into();
        }
        if let Some(saved) = self.settings.get("milk.source") {
            if saved == "favorites" && !self.milkdrop_favorites().is_empty() {
                return "favorites".into();
            }
            if saved == "custom" && self.settings.get("presets").is_some() {
                return "custom".into();
            }
            if let Some(pack) = saved.strip_prefix("pack:") {
                if self.milkdrop_packs().iter().any(|p| p.name == pack) {
                    return saved.to_string();
                }
            }
        }
        if self
            .settings
            .get("presets")
            .map(PathBuf::from)
            .is_some_and(|p| p.exists())
        {
            return "custom".into();
        }
        format!("pack:{STARTER_PACK_NAME}")
    }

    /// Loads presets from the active source into [`App::presets`] without changing the
    /// currently playing preset if it is still part of that source.
    pub(super) fn load_active_presets(&mut self) {
        let prev = self.presets.current().map(Path::to_path_buf);
        if let Some(cli) = self.options.presets.clone() {
            self.presets.read(&cli);
        } else {
            let source = self.milkdrop_source_id();
            if source == "favorites" {
                self.presets.set_files(self.milkdrop_favorites());
            } else if source == "custom" {
                if let Some(folder) = self
                    .settings
                    .get("presets")
                    .map(PathBuf::from)
                    .filter(|f| f.exists())
                {
                    self.presets.read(&folder);
                }
            } else if let Some(pack_name) = source.strip_prefix("pack:") {
                if let Some(pack) = self
                    .milkdrop_packs()
                    .into_iter()
                    .find(|p| p.name == pack_name)
                {
                    self.presets.read(&pack.dir);
                }
            }
        }
        if let Some(prev) = prev {
            self.presets.select_path(&prev);
        }
        self.presets.random = self.vis_random();
    }

    /// Ensures presets are loaded before browsing them in a dialog.
    pub(super) fn ensure_presets_loaded(&mut self) {
        if self.presets.is_empty() {
            self.load_active_presets();
        }
    }

    /// Switches the active Milkdrop preset source and shows its first preset if Milkdrop is open.
    pub(super) fn set_milkdrop_source(&mut self, source: &str) {
        self.settings.set("milk.source", Some(source));
        self.load_active_presets();
        self.presets.go(0);
        if self.vis_running() {
            self.show_preset(false);
        }
        self.panels_stale = true;
    }

    /// Imports a `.zip` preset pack or standalone `.milk` file into `<config>/Milkdrop/`,
    /// switches to it, and shows it in Milkdrop.
    pub(super) fn import_milkdrop_pack(&mut self, path: &Path) {
        let Some(root) = self.milkdrop_root() else {
            self.request(Request::Error("No settings folder on this system".into()));
            return;
        };
        let is_milk = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("milk"));
        let imported = if is_milk {
            milkdrop_packs::import_milk_file(&root, path).map(|(pack, file)| (pack, Some(file)))
        } else {
            milkdrop_packs::import_zip(&root, path).map(|(pack, _, _)| (pack, None))
        };
        match imported {
            Ok((pack, chosen_file)) => {
                self.settings
                    .set("milk.source", Some(&format!("pack:{pack}")));
                self.load_active_presets();
                if let Some(file) = chosen_file {
                    self.presets.select_path(&file);
                } else {
                    self.presets.go(0);
                }
                self.panels_stale = true;
                if self.vis_running() {
                    self.show_preset(false);
                } else {
                    self.toggle_visualizer();
                }
            }
            Err(why) => self.request(Request::Error(why)),
        }
    }

    /// Deletes the currently selected user-imported Milkdrop pack and falls back to the starter pack.
    pub(super) fn delete_selected_milkdrop_pack(&mut self) {
        let Some(root) = self.milkdrop_root() else {
            return;
        };
        let source = self.milkdrop_source_id();
        let Some(pack_name) = source.strip_prefix("pack:") else {
            return;
        };
        if let Err(why) = milkdrop_packs::delete_pack(&root, pack_name) {
            self.request(Request::Error(why));
            return;
        }
        self.set_milkdrop_source(&format!("pack:{STARTER_PACK_NAME}"));
    }

    /// The visualizer starts showing: the presets are read and the first one shows.
    fn start_vis(&mut self) {
        self.load_active_presets();
        self.show_preset(false);
    }

    pub(super) fn show_preset(&mut self, blend: bool) {
        if let Some(file) = self.presets.current() {
            let request = Request::Preset {
                file: file.to_path_buf(),
                title: self.presets.title(),
                blend,
            };
            self.request(request);
        }
    }

    /// Whether the preset after a stay is one at random, as the listener set it.
    pub fn vis_random(&self) -> bool {
        self.settings.get("milk.random") == Some("1")
    }

    /// Picks the preset after a stay at random, or the next by name; kept for the next run.
    pub(super) fn set_vis_random(&mut self, on: bool) {
        self.settings
            .set("milk.random", Some(if on { "1" } else { "0" }));
        self.presets.random = on;
        self.tell_switches();
        self.request(Request::Menu);
    }

    /// The skin's window the visualizer has to itself, by the engine's id: a classic skin's
    /// visualizer window, or a modern skin's (Winamp Modern's); not one the visualizer shares
    /// with the player, as Winamp Modern's drawer.
    pub(super) fn vis_window(&mut self) -> Option<u32> {
        let (window, _) = self.vis_area()?;
        let own = self.skin.as_mut()?.runtime.window_of(VIS_CONTAINER)?.0;
        (own == window).then_some(window)
    }

    /// A key for the visualizer, by its name ([`vis::Presets::key`]). False for a key that is
    /// not one of its own.
    pub fn vis_key(&mut self, key: &str) -> bool {
        if key == "f" {
            self.toggle_favorite_current_preset();
            return true;
        }
        match self.presets.key(key) {
            vis::Key::Changed => self.show_preset(true),
            vis::Key::Taken => {}
            vis::Key::Other => return false,
        }
        true
    }

    /// A preset's stay ([`vis::STAY_SECONDS`]) is over: the next one blends in, unless the
    /// listener holds the one shown.
    pub fn vis_tick(&mut self) {
        if self.presets.pass() {
            self.show_preset(true);
        }
    }

    /// The listener picked a folder of presets: they show, the first one now.
    pub(super) fn presets_picked(&mut self, folder: &Path) {
        self.presets.read(folder);
        if self.vis_running() {
            self.show_preset(false);
        } else {
            self.toggle_visualizer();
        }
    }
}
