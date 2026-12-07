// SPDX-License-Identifier: GPL-3.0-or-later

//! The app's menus as text a shell builds its own from.

use std::path::Path;

use walkit::classic::vis::VisMode;

use super::{command, App, Menu};
use alpaca_player::EQ_PRESETS;

/// A menu being spelled out, a line for each item. In the menu bar, whose keys go with the
/// command key, the parts it shares with Winamp's menus leave their Winamp keys out.
struct Lines(String, bool);

impl Lines {
    /// A command: its number, its text, its key and whether it is checked.
    fn item(&mut self, id: i32, text: &str, key: &str, checked: bool) {
        self.0.push_str(&format!(
            "C\t{id}\t{}\t0\t{text}\t{key}\n",
            u8::from(checked)
        ));
    }

    /// A command with one of Winamp's keys and whether it is checked.
    fn winamp(&mut self, id: i32, text: &str, key: &str, checked: bool) {
        let key = if self.1 { "" } else { key };
        self.item(id, text, key, checked);
    }

    /// A command with its key, grayed unless `enabled`.
    fn keyed(&mut self, id: i32, text: &str, key: &str, enabled: bool) {
        let key = if self.1 { "" } else { key };
        self.0.push_str(&format!(
            "C\t{id}\t0\t{}\t{text}\t{key}\n",
            u8::from(!enabled)
        ));
    }

    /// A command with no key and no check, grayed unless `enabled`.
    fn plain(&mut self, id: i32, text: &str, enabled: bool) {
        self.0
            .push_str(&format!("C\t{id}\t0\t{}\t{text}\t\n", u8::from(!enabled)));
    }

    fn separator(&mut self) {
        self.0.push_str("S\n");
    }

    /// A submenu starts; [`Lines::end`] ends it.
    fn sub(&mut self, text: &str) {
        self.0.push_str(&format!(">\t{text}\n"));
    }

    fn end(&mut self) {
        self.0.push_str("<\n");
    }
}

/// One item of a menu, as [`menu_items`] reads it from a menu's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuItem {
    /// A command: its number, its text, its key, whether it is checked and whether it can be
    /// picked. The key is as [`App::menu`] spells it, empty for none.
    Command {
        /// The number the pick goes back as.
        id: i32,
        /// What the item says.
        text: String,
        /// A letter or a sign, with `shift+` before it when Shift is held; empty for none.
        key: String,
        /// Whether it shows a check.
        checked: bool,
        /// Whether it can be picked; a grayed item cannot.
        enabled: bool,
    },
    /// A line between items.
    Separator,
    /// A submenu, with its text and its items.
    Sub {
        /// What the item that opens it says.
        text: String,
        /// Its items.
        items: Vec<MenuItem>,
    },
}

/// The items of a menu given as text, as [`App::menu`] and a skin's menu handler give it, with
/// its submenus as trees: for a shell that builds a menu from items, not from the text. A line
/// it does not know is passed over.
pub fn menu_items(text: &str) -> Vec<MenuItem> {
    let mut stack: Vec<(String, Vec<MenuItem>)> = vec![(String::new(), Vec::new())];
    for line in text.lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        match parts.as_slice() {
            ["C", id, checked, disabled, text, rest @ ..] => {
                if let (Ok(id), Some(items)) = (id.parse(), stack.last_mut()) {
                    items.1.push(MenuItem::Command {
                        id,
                        text: (*text).to_string(),
                        key: rest.first().map_or(String::new(), |k| (*k).to_string()),
                        checked: *checked == "1",
                        enabled: *disabled != "1",
                    });
                }
            }
            ["S", ..] => {
                if let Some(items) = stack.last_mut() {
                    items.1.push(MenuItem::Separator);
                }
            }
            [">", text, ..] => stack.push(((*text).to_string(), Vec::new())),
            ["<", ..] if stack.len() > 1 => {
                if let Some((text, items)) = stack.pop() {
                    if let Some(parent) = stack.last_mut() {
                        parent.1.push(MenuItem::Sub { text, items });
                    }
                }
            }
            _ => {}
        }
    }
    // a submenu the text did not end is ended here
    while stack.len() > 1 {
        if let Some((text, items)) = stack.pop() {
            if let Some(parent) = stack.last_mut() {
                parent.1.push(MenuItem::Sub { text, items });
            }
        }
    }
    stack.pop().map(|(_, items)| items).unwrap_or_default()
}

impl App {
    /// One of the app's menus as items, the same as [`App::menu`] spells out.
    pub fn menu_items(&self, menu: Menu) -> Vec<MenuItem> {
        menu_items(&self.menu(menu))
    }

    /// One of the app's menus as lines of text, for the shell to build its own from: `C`, the
    /// command's number, 1 when checked, 1 when disabled, the text and the key, with tabs
    /// between, for a command; `S` for a separator; `>` and the text where a submenu starts
    /// and `<` where it ends. In the menu bar a key is a letter or a sign, with `shift+`
    /// before it when Shift is held, and goes with the system's own command key. In every
    /// other menu a key is spelled out whole, as Winamp has it: `ctrl+`, `alt+` and `shift+`
    /// before the key, in that order, a bare key with none, and `left`, `delete`, `num1` and
    /// the like for the keys with no letter. Those keys do what their item does
    /// ([`App::key_in`]).
    pub fn menu(&self, menu: Menu) -> String {
        let mut m = Lines(String::new(), menu == Menu::Bar);
        // what the playlist's commands would act on
        let rows = self.player.borrow().entries().len();
        let some = rows > 0;
        let picked = !self.selection().is_empty();
        match menu {
            Menu::Bar => self.bar(&mut m),
            Menu::Popup => self.main_menu(&mut m),
            Menu::Equalizer => {
                m.item(command::EQ_PRESET, "Flat", "", false);
                m.separator();
                for (n, (name, _, _)) in EQ_PRESETS.iter().enumerate() {
                    m.item(command::EQ_PRESET + 1 + n as i32, name, "", false);
                }
            }
            Menu::Options => self.options(&mut m),
            Menu::Visualization => self.visualization(&mut m),
            // the playlist's buttons, each a stack in Winamp, top to bottom
            Menu::PlaylistAdd => {
                m.item(command::ADD_URL, "Add URL...", "ctrl+l", false);
                m.item(command::ADD_FOLDER, "Add folder...", "shift+l", false);
                m.item(command::ADD_FILES, "Add file(s)...", "l", false);
            }
            Menu::PlaylistRemove => self.removals(&mut m, picked, some),
            Menu::PlaylistSelect => {
                m.keyed(command::SELECT_INVERT, "Invert selection", "ctrl+i", some);
                m.keyed(command::SELECT_NONE, "Select none", "", picked);
                m.keyed(command::SELECT_ALL, "Select all", "ctrl+a", some);
            }
            Menu::PlaylistMisc => {
                m.sub("Sort list");
                Self::sorts(&mut m, rows > 1);
                m.end();
                m.keyed(command::FILE_INFO, "File info...", "alt+3", some);
                m.sub("Misc options");
                Self::misc_options(&mut m, some);
                m.end();
            }
            Menu::PlaylistList => {
                m.keyed(command::CLEAR, "New list", "ctrl+n", some);
                m.keyed(command::SAVE_LIST, "Save list...", "ctrl+s", some);
                m.item(command::LOAD_LIST, "Load list...", "ctrl+o", false);
            }
            Menu::PlaylistRow => {
                m.keyed(command::PLAY_SELECTED, "Play item(s)", "return", picked);
                m.separator();
                m.keyed(command::REMOVE_SELECTED, "Remove item(s)", "delete", picked);
                m.keyed(command::CROP, "Crop files", "ctrl+delete", picked);
                m.separator();
                m.keyed(command::FILE_INFO, "View file info...", "alt+3", picked);
                m.separator();
                m.keyed(
                    command::REVEAL,
                    "Explore item(s) folder",
                    "ctrl+f",
                    self.selected_file().is_some(),
                );
            }
            Menu::Sort => Self::sorts(&mut m, rows > 1),
            Menu::RemoveMisc => Self::remove_misc(&mut m, some, rows > 1),
            Menu::MiscOptions => Self::misc_options(&mut m, some),
            Menu::LibraryRow => {
                // Return plays a track's list from the track on, which this does not
                m.keyed(command::LIBRARY_PLAY, "Play", "", true);
                m.keyed(command::LIBRARY_ENQUEUE, "Enqueue", "shift+return", true);
                m.separator();
                let file = self.library_picked_file().is_some();
                m.keyed(command::LIBRARY_REVEAL, "Show in Folder", "", file);
            }
        }
        m.0
    }

    /// The menu bar of a system that has one: the app's menu, File, Play, Options, Skins.
    fn bar(&self, m: &mut Lines) {
        // what the playlist's commands would act on
        let rows = self.player.borrow().entries().len();
        let some = rows > 0;
        let picked = !self.selection().is_empty();
        m.sub("Alpaca");
        m.item(command::ABOUT, "About Alpaca", "", false);
        m.separator();
        m.item(command::PREFERENCES, "Preferences…", ",", false);
        m.separator();
        m.item(command::QUIT, "Quit Alpaca", "q", false);
        m.end();
        m.sub("File");
        m.item(command::OPEN_FILES, "Open Files…", "o", false);
        m.item(command::ADD_FILES, "Add Files…", "l", false);
        m.item(command::ADD_FOLDER, "Add Folder…", "shift+l", false);
        m.item(command::ADD_URL, "Add Radio Stream…", "u", false);
        // each music source the listener has: everything it has, played
        for (n, name) in self
            .source_names()
            .iter()
            .take(command::SOURCES)
            .enumerate()
        {
            m.item(
                command::SOURCE + n as i32,
                &format!("Play {name}"),
                "",
                false,
            );
        }
        m.separator();
        m.item(command::LOAD_LIST, "Load Playlist…", "", false);
        m.item(command::SAVE_LIST, "Save Playlist…", "s", false);
        m.separator();
        m.item(command::OPEN_SKIN, "Open Skin…", "shift+o", false);
        m.separator();
        self.bookmark_items(m, some);
        m.end();
        // Winamp's keys, with the command key: Z X C V B
        m.sub("Play");
        m.item(command::PREVIOUS, "Previous", "z", false);
        m.item(command::PLAY, "Play", "x", false);
        m.item(command::PAUSE, "Pause", "c", false);
        m.item(command::STOP, "Stop", "v", false);
        m.item(command::NEXT, "Next", "b", false);
        m.separator();
        m.item(command::JUMP_TO_FILE, "Jump to File…", "j", false);
        m.item(command::JUMP_TO_TIME, "Jump to Time…", "shift+j", false);
        m.separator();
        self.modes(m, "r", "shift+s");
        m.end();
        m.sub("Playlist");
        m.item(command::SELECT_ALL, "Select All", "a", false);
        m.item(command::SELECT_NONE, "Select None", "shift+a", false);
        m.item(command::SELECT_INVERT, "Invert Selection", "i", false);
        m.separator();
        self.removals(m, picked, some);
        m.separator();
        m.sub("Sort");
        Self::sorts(m, rows > 1);
        m.end();
        m.plain(command::FILE_INFO, "File Info…", some);
        m.end();
        m.sub("Skins");
        m.item(command::SKIN_BROWSER, "Skin Browser…", "", false);
        m.item(command::SKIN_MUSEUM, "Skin Museum…", "", false);
        m.separator();
        self.skin_items(m);
        m.end();
        m.sub("View");
        m.item(command::DOUBLE_SIZE, "Double Size", "d", self.zoom > 1);
        m.item(command::ON_TOP, "Always on Top", "t", self.on_top);
        self.opacities(m);
        m.separator();
        m.item(command::EFFECTS, "Effects…", "e", false);
        m.item(
            command::LIBRARY,
            "Media Library",
            "alt+l",
            self.library_shown(),
        );
        m.item(
            command::VISUALIZER,
            "Visualizer",
            "shift+k",
            self.vis_running(),
        );
        m.sub("Visualization");
        self.visualization(m);
        m.end();
        m.end();
    }

    /// The main menu, as Winamp has it: what a right click shows where nothing has a menu
    /// of its own.
    fn main_menu(&self, m: &mut Lines) {
        let some = !self.player.borrow().entries().is_empty();
        m.item(command::ABOUT, "Alpaca...", "", false);
        m.separator();
        m.sub("Play");
        m.item(command::OPEN_FILES, "File...", "l", false);
        m.item(command::ADD_URL, "URL...", "ctrl+l", false);
        m.item(command::ADD_FOLDER, "Folder...", "shift+l", false);
        // each music source the listener has: everything it has, played
        let sources = self.source_names();
        if !sources.is_empty() {
            m.separator();
        }
        for (n, name) in sources.iter().take(command::SOURCES).enumerate() {
            m.item(command::SOURCE + n as i32, name, "", false);
        }
        m.separator();
        self.bookmark_items(m, some);
        m.end();
        m.keyed(command::FILE_INFO, "View file info...", "alt+3", some);
        m.separator();
        let shown = |container: &str| {
            self.skin.as_ref().is_some_and(|skin| {
                let window = skin.runtime.window_of(container);
                window.is_some_and(|w| skin.windows().iter().any(|s| s.id == w.0))
            })
        };
        m.item(
            command::PLAYLIST_EDITOR,
            "Playlist Editor",
            "alt+e",
            shown("pledit"),
        );
        m.item(
            command::LIBRARY,
            "Media Library",
            "alt+l",
            self.library_shown(),
        );
        m.item(command::EQUALIZER, "Equalizer", "alt+g", shown("equalizer"));
        m.item(command::EFFECTS, "Effects", "", self.effects_shown());
        m.separator();
        m.sub("Options");
        self.options(m);
        m.end();
        m.sub("Playback");
        self.playback(m);
        m.end();
        m.sub("Visualization");
        self.visualization(m);
        m.end();
        m.sub("Skins");
        m.item(command::OPEN_SKIN, "Load skin...", "", false);
        m.item(command::SKIN_BROWSER, "Skin browser...", "alt+s", false);
        m.item(command::SKIN_MUSEUM, "Skin museum...", "", false);
        m.separator();
        self.skin_items(m);
        m.end();
        m.separator();
        m.item(command::QUIT, "Exit", "alt+f4", false);
    }

    /// Winamp's Bookmarks menu: bookmark what plays, the list to edit, and the bookmarks
    /// themselves to play.
    fn bookmark_items(&self, m: &mut Lines, some: bool) {
        m.sub("Bookmarks");
        m.keyed(command::BOOKMARK_ADD, "Bookmark current", "alt+i", some);
        let any = !self.bookmarks().is_empty();
        m.keyed(
            command::BOOKMARKS_EDIT,
            "Edit bookmarks...",
            "ctrl+alt+i",
            any,
        );
        if any {
            m.separator();
        }
        for (n, bookmark) in self.bookmarks().iter().take(command::BOOKMARKS).enumerate() {
            m.item(command::BOOKMARK + n as i32, &bookmark.title, "", false);
        }
        m.end();
    }

    /// The skins that come with the app, then the listener's own under a line, the one
    /// worn checked.
    fn skin_items(&self, m: &mut Lines) {
        let worn = self.skin_name();
        let builtin = self.builtin_skins().len();
        for (n, file) in self.skins().iter().enumerate() {
            if n == builtin {
                m.separator();
            }
            let name = Path::new(file)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned());
            m.item(
                command::SKIN + n as i32,
                &name.unwrap_or_default(),
                "",
                *file == worn,
            );
        }
    }

    /// The Opacity submenu: 100 % down to 40 %.
    fn opacities(&self, m: &mut Lines) {
        m.sub("Opacity");
        for step in 0..=6 {
            let percent = 100 - step * 10;
            m.item(
                command::OPACITY + step,
                &format!("{percent} %"),
                "",
                self.opacity == percent,
            );
        }
        m.end();
    }

    /// Repeat and shuffle, with the keys given.
    fn modes(&self, m: &mut Lines, repeat: &str, shuffle: &str) {
        let player = self.player.borrow();
        m.item(command::REPEAT, "Repeat", repeat, player.repeat());
        m.item(command::SHUFFLE, "Shuffle", shuffle, player.shuffle());
    }

    /// Winamp's Options: the preferences, the skins, the time shown, the size, and shuffle
    /// and repeat.
    fn options(&self, m: &mut Lines) {
        m.item(command::PREFERENCES, "Preferences...", "ctrl+p", false);
        m.sub("Skins");
        m.item(command::OPEN_SKIN, "Load skin...", "", false);
        m.item(command::SKIN_BROWSER, "Skin browser...", "alt+s", false);
        m.item(command::SKIN_MUSEUM, "Skin museum...", "", false);
        m.separator();
        self.skin_items(m);
        m.end();
        m.separator();
        // Winamp's Ctrl+T goes to the other of the two
        let left = self.time_remaining();
        m.item(command::TIME_ELAPSED, "Time elapsed", "", !left);
        m.item(command::TIME_REMAINING, "Time remaining", "", left);
        m.separator();
        m.item(command::ON_TOP, "Always On Top", "ctrl+a", self.on_top);
        m.item(command::DOUBLE_SIZE, "Double Size", "ctrl+d", self.zoom > 1);
        self.opacities(m);
        m.separator();
        self.modes(m, "r", "s");
    }

    /// Winamp's Playback: the transport, and the ways through the song and the list.
    fn playback(&self, m: &mut Lines) {
        m.item(command::PREVIOUS, "Previous", "z", false);
        m.item(command::PLAY, "Play", "x", false);
        m.item(command::PAUSE, "Pause", "c", false);
        m.item(command::STOP, "Stop", "v", false);
        m.item(command::NEXT, "Next", "b", false);
        m.separator();
        let after = self.player.borrow().stop_after_current();
        m.item(command::STOP_FADE, "Stop w/ fadeout", "shift+v", false);
        m.item(
            command::STOP_AFTER_CURRENT,
            "Stop after current",
            "ctrl+v",
            after,
        );
        m.item(command::BACK_5, "Back 5 seconds", "left", false);
        m.item(command::FORWARD_5, "Fwd 5 seconds", "right", false);
        m.item(command::START_OF_LIST, "Start of list", "ctrl+z", false);
        m.item(command::END_OF_LIST, "End of list", "ctrl+b", false);
        m.item(command::TRACKS_BACK, "10 tracks back", "num1", false);
        m.item(command::TRACKS_FORWARD, "10 tracks fwd", "num3", false);
        m.item(command::JUMP_TO_TIME, "Jump to time...", "ctrl+j", false);
        m.item(command::JUMP_TO_FILE, "Jump to file...", "j", false);
    }

    /// What takes entries out of the playlist: Winamp's Remove stack, top to bottom.
    fn removals(&self, m: &mut Lines, picked: bool, some: bool) {
        let rows = self.player.borrow().entries().len();
        m.sub("Remove misc");
        Self::remove_misc(m, some, rows > 1);
        m.end();
        m.keyed(command::CLEAR, "Remove all", "ctrl+shift+delete", some);
        m.keyed(command::CROP, "Crop selected", "ctrl+delete", picked);
        m.keyed(
            command::REMOVE_SELECTED,
            "Remove selected",
            "delete",
            picked,
        );
    }

    /// The playlist's less common removals.
    fn remove_misc(m: &mut Lines, some: bool, several: bool) {
        m.keyed(
            command::REMOVE_DEAD,
            "Remove all dead files",
            "alt+delete",
            some,
        );
        m.keyed(
            command::REMOVE_DUPLICATES,
            "Remove duplicate entries",
            "",
            several,
        );
    }

    /// The ways to sort the playlist.
    fn sorts(m: &mut Lines, enabled: bool) {
        m.keyed(
            command::SORT_TITLE,
            "Sort list by title",
            "ctrl+shift+1",
            enabled,
        );
        m.keyed(
            command::SORT_FILENAME,
            "Sort list by filename",
            "ctrl+shift+2",
            enabled,
        );
        m.keyed(
            command::SORT_PATH,
            "Sort list by path and filename",
            "ctrl+shift+3",
            enabled,
        );
        m.separator();
        m.keyed(command::REVERSE, "Reverse list", "ctrl+r", enabled);
        m.keyed(
            command::RANDOMIZE,
            "Randomize list",
            "ctrl+shift+r",
            enabled,
        );
    }

    /// The playlist's other options.
    fn misc_options(m: &mut Lines, some: bool) {
        m.keyed(
            command::HTML_LIST,
            "Generate HTML playlist",
            "ctrl+alt+g",
            some,
        );
        m.keyed(command::REREAD, "Read extended info on selection", "", some);
    }

    /// The command the key `key` stands for in `menu` and the menus inside it, when the
    /// item it is on can be picked: Winamp's keys are the ones its menus show.
    pub(super) fn shortcut(&self, menu: Menu, key: &str) -> Option<i32> {
        fn find(items: &[MenuItem], key: &str) -> Option<i32> {
            items.iter().find_map(|item| match item {
                MenuItem::Command {
                    id,
                    key: its,
                    enabled: true,
                    ..
                } if its == key => Some(*id),
                MenuItem::Sub { items, .. } => find(items, key),
                _ => None,
            })
        }
        if key.is_empty() {
            return None;
        }
        find(&self.menu_items(menu), key)
    }

    /// What a classic skin's visualizer shows, and the Milkdrop window.
    fn visualization(&self, m: &mut Lines) {
        let mode = self.vis_mode();
        m.winamp(
            command::VISUALIZER,
            "Start/Stop plug-in",
            "ctrl+shift+k",
            self.vis_running(),
        );
        m.separator();
        m.item(
            command::VIS_ANALYZER,
            "Spectrum Analyzer",
            "",
            mode == VisMode::Analyzer,
        );
        m.item(
            command::VIS_SCOPE,
            "Oscilloscope",
            "",
            mode == VisMode::Scope,
        );
        m.item(command::VIS_OFF, "Off", "", mode == VisMode::Off);
        m.separator();
        m.item(
            command::MILKDROP_WINDOW,
            "Milkdrop Window",
            "",
            self.milkdrop_shown(),
        );
        m.item(
            command::RANDOM_PRESETS,
            "Random Presets",
            "",
            self.vis_random(),
        );
        m.item(
            command::MILKDROP_PRESETS,
            "Browse Milkdrop presets...",
            "",
            false,
        );
        m.item(
            command::IMPORT_PRESET_PACK,
            "Import preset pack...",
            "",
            false,
        );
        m.item(
            command::CHOOSE_PRESETS,
            "Choose Milkdrop presets...",
            "",
            false,
        );
    }
}
