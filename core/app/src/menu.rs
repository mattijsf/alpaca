// SPDX-License-Identifier: GPL-3.0-or-later

//! The app's menus as text a shell builds its own from.

use std::path::Path;

use walkit::classic::vis::VisMode;
use walkit::host::OptionEntry;

use super::{command, App, Menu};
use alpaca_i18n::Key;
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
            Menu::Equalizer => self.equalizer_menu(&mut m),
            Menu::Options => self.options(&mut m),
            Menu::Visualization => self.visualization(&mut m),
            // the playlist's buttons, each a stack in Winamp, top to bottom
            Menu::PlaylistAdd => {
                m.item(command::ADD_URL, self.tr(Key::MenuAddUrl), "ctrl+l", false);
                m.item(
                    command::ADD_FOLDER,
                    self.tr(Key::MenuAddFolderPl),
                    "shift+l",
                    false,
                );
                m.item(command::ADD_FILES, self.tr(Key::MenuAddFilesPl), "l", false);
            }
            Menu::PlaylistRemove => self.removals(&mut m, picked, some),
            Menu::PlaylistSelect => {
                m.keyed(
                    command::SELECT_INVERT,
                    self.tr(Key::MenuInvertSelection),
                    "ctrl+i",
                    some,
                );
                m.keyed(
                    command::SELECT_NONE,
                    self.tr(Key::MenuSelectNone),
                    "",
                    picked,
                );
                m.keyed(
                    command::SELECT_ALL,
                    self.tr(Key::MenuSelectAll),
                    "ctrl+a",
                    some,
                );
            }
            Menu::PlaylistMisc => {
                m.sub(self.tr(Key::MenuSortList));
                self.sorts(&mut m, rows > 1);
                m.end();
                m.keyed(
                    command::FILE_INFO,
                    self.tr(Key::MenuFileInfoDots),
                    "alt+3",
                    some,
                );
                m.sub(self.tr(Key::MenuMiscOptions));
                self.misc_options(&mut m, some);
                m.end();
            }
            Menu::PlaylistList => {
                m.keyed(command::CLEAR, self.tr(Key::MenuNewList), "ctrl+n", some);
                m.keyed(
                    command::SAVE_LIST,
                    self.tr(Key::MenuSaveList),
                    "ctrl+s",
                    some,
                );
                m.item(
                    command::LOAD_LIST,
                    self.tr(Key::MenuLoadList),
                    "ctrl+o",
                    false,
                );
            }
            Menu::PlaylistRow => self.playlist_row(&mut m, picked),
            Menu::Sort => self.sorts(&mut m, rows > 1),
            Menu::RemoveMisc => self.remove_misc(&mut m, some, rows > 1),
            Menu::MiscOptions => self.misc_options(&mut m, some),
            Menu::LibraryRow => self.library_row(&mut m),
        }
        m.0
    }

    fn equalizer_menu(&self, m: &mut Lines) {
        m.item(command::EQ_PRESET, self.tr(Key::MenuEqFlat), "", false);
        m.separator();
        for (n, (name, _, _)) in EQ_PRESETS.iter().enumerate() {
            m.item(command::EQ_PRESET + 1 + n as i32, name, "", false);
        }
        m.separator();
        m.item(command::EFFECTS, self.tr(Key::MenuEqMoreEffects), "", false);
    }

    /// Context menu for selected rows in the Media Library.
    fn library_row(&self, m: &mut Lines) {
        // Return plays a track's list from the track on, which this does not
        m.keyed(command::LIBRARY_PLAY, self.tr(Key::MenuPlay), "", true);
        m.keyed(
            command::LIBRARY_ENQUEUE,
            self.tr(Key::CommonEnqueue),
            "shift+return",
            true,
        );
        m.separator();
        let picked_loc = self.library_picked_location();
        let picked_any = picked_loc.is_some();
        m.keyed(
            command::LIBRARY_INFO,
            self.tr(Key::MenuViewFileInfoDots),
            "",
            picked_any,
        );
        if let Some(loc) = picked_loc {
            let current_stars =
                ((u16::from(self.library_rating(Path::new(&loc)).min(100)) + 10) / 20).min(5);
            m.sub("Rating");
            m.item(command::LIBRARY_RATE_5, "★★★★★", "", current_stars == 5);
            m.item(command::LIBRARY_RATE_4, "★★★★", "", current_stars == 4);
            m.item(command::LIBRARY_RATE_3, "★★★", "", current_stars == 3);
            m.item(command::LIBRARY_RATE_2, "★★", "", current_stars == 2);
            m.item(command::LIBRARY_RATE_1, "★", "", current_stars == 1);
            m.separator();
            m.item(
                command::LIBRARY_RATE_CLEAR,
                "Clear Rating",
                "",
                current_stars == 0,
            );
            m.end();
        }
        let file = self.library_picked_file().is_some();
        m.keyed(
            command::LIBRARY_REVEAL,
            self.tr(Key::MenuShowInFolder),
            "",
            file,
        );
    }

    /// Context menu for selected rows in the playlist editor.
    fn playlist_row(&self, m: &mut Lines, picked: bool) {
        m.keyed(
            command::PLAY_SELECTED,
            self.tr(Key::MenuPlayItems),
            "return",
            picked,
        );
        m.separator();
        m.keyed(
            command::REMOVE_SELECTED,
            self.tr(Key::MenuRemoveItems),
            "delete",
            picked,
        );
        m.keyed(
            command::CROP,
            self.tr(Key::MenuCropFiles),
            "ctrl+delete",
            picked,
        );
        m.separator();
        m.keyed(
            command::FILE_INFO,
            self.tr(Key::MenuViewFileInfoDots),
            "alt+3",
            picked,
        );
        m.separator();
        m.keyed(
            command::REVEAL,
            self.tr(Key::MenuExploreFolder),
            "ctrl+f",
            self.selected_file().is_some(),
        );
    }

    /// The menu bar of a system that has one: the app's menu, File, Play, Options, Skins.
    fn bar(&self, m: &mut Lines) {
        // what the playlist's commands would act on
        let rows = self.player.borrow().entries().len();
        let some = rows > 0;
        let picked = !self.selection().is_empty();
        m.sub("Alpaca");
        m.item(command::ABOUT, self.tr(Key::MenuAboutAlpaca), "", false);
        m.separator();
        m.item(
            command::PREFERENCES,
            self.tr(Key::MenuPreferencesEllipsis),
            ",",
            false,
        );
        m.separator();
        m.item(command::QUIT, self.tr(Key::MenuQuitAlpaca), "q", false);
        m.end();
        m.sub(self.tr(Key::MenuFile));
        m.item(command::OPEN_FILES, self.tr(Key::MenuOpenFiles), "o", false);
        m.item(command::ADD_FILES, self.tr(Key::MenuAddFiles), "l", false);
        m.item(
            command::ADD_FOLDER,
            self.tr(Key::MenuAddFolder),
            "shift+l",
            false,
        );
        m.item(
            command::ADD_URL,
            self.tr(Key::MenuAddRadioStream),
            "u",
            false,
        );
        // each music source the listener has: everything it has, played
        for (n, name) in self
            .source_names()
            .iter()
            .take(command::SOURCES)
            .enumerate()
        {
            m.item(
                command::SOURCE + n as i32,
                &self.tr1(Key::MenuPlaySource, name),
                "",
                false,
            );
        }
        m.separator();
        m.item(
            command::LOAD_LIST,
            self.tr(Key::MenuLoadPlaylist),
            "",
            false,
        );
        m.item(
            command::SAVE_LIST,
            self.tr(Key::MenuSavePlaylist),
            "s",
            false,
        );
        m.separator();
        m.item(
            command::OPEN_SKIN,
            self.tr(Key::MenuOpenSkin),
            "shift+o",
            false,
        );
        m.separator();
        self.bookmark_items(m, some);
        m.end();
        // Winamp's keys, with the command key: Z X C V B
        m.sub(self.tr(Key::MenuPlay));
        m.item(command::PREVIOUS, self.tr(Key::MenuPrevious), "z", false);
        m.item(command::PLAY, self.tr(Key::MenuPlay), "x", false);
        m.item(command::PAUSE, self.tr(Key::MenuPause), "c", false);
        m.item(command::STOP, self.tr(Key::MenuStop), "v", false);
        m.item(command::NEXT, self.tr(Key::MenuNext), "b", false);
        m.separator();
        m.item(
            command::JUMP_TO_FILE,
            self.tr(Key::MenuJumpToFileBar),
            "j",
            false,
        );
        m.item(
            command::JUMP_TO_TIME,
            self.tr(Key::MenuJumpToTimeBar),
            "shift+j",
            false,
        );
        m.separator();
        self.modes(m, "r", "shift+s");
        self.handoff_items(m);
        m.end();
        m.sub(self.tr(Key::MenuPlaylist));
        m.item(
            command::SELECT_ALL,
            self.tr(Key::MenuSelectAllBar),
            "a",
            false,
        );
        m.item(
            command::SELECT_NONE,
            self.tr(Key::MenuSelectNoneBar),
            "shift+a",
            false,
        );
        m.item(
            command::SELECT_INVERT,
            self.tr(Key::MenuInvertSelectionBar),
            "i",
            false,
        );
        m.separator();
        self.removals(m, picked, some);
        m.separator();
        m.sub(self.tr(Key::MenuSort));
        self.sorts(m, rows > 1);
        m.end();
        m.plain(command::FILE_INFO, self.tr(Key::MenuFileInfoBar), some);
        m.end();
        self.bar_skins_and_view(m);
    }

    /// Skins and View submenus of the menu bar.
    fn bar_skins_and_view(&self, m: &mut Lines) {
        m.sub(self.tr(Key::MenuSkins));
        m.item(
            command::SKIN_BROWSER,
            self.tr(Key::MenuSkinBrowserBar),
            "",
            false,
        );
        m.item(
            command::SKIN_MUSEUM,
            self.tr(Key::MenuSkinMuseumBar),
            "",
            false,
        );
        m.separator();
        self.skin_items(m);
        self.color_theme_items(m);
        m.end();
        m.sub(self.tr(Key::MenuView));
        m.item(
            command::DOUBLE_SIZE,
            self.tr(Key::MenuDoubleSize),
            "d",
            self.zoom > 1,
        );
        m.item(
            command::ON_TOP,
            self.tr(Key::MenuAlwaysOnTopBar),
            "t",
            self.on_top,
        );
        self.opacities(m);
        m.separator();
        m.item(
            command::EFFECTS,
            self.tr(Key::MenuEffectsEllipsis),
            "e",
            false,
        );
        m.item(
            command::LIBRARY,
            self.tr(Key::MenuMediaLibrary),
            "alt+l",
            self.library_shown(),
        );
        m.item(
            command::VISUALIZER,
            self.tr(Key::MenuVisualizer),
            "shift+k",
            self.vis_running(),
        );
        m.sub(self.tr(Key::MenuVisualization));
        self.visualization(m);
        m.end();
        m.end();
    }

    /// The main menu, as Winamp has it: what a right click shows where nothing has a menu
    /// of its own.
    fn main_menu(&self, m: &mut Lines) {
        let some = !self.player.borrow().entries().is_empty();
        m.item(command::ABOUT, self.tr(Key::MenuAlpacaDots), "", false);
        m.separator();
        m.sub(self.tr(Key::MenuPlay));
        m.item(command::OPEN_FILES, self.tr(Key::MenuFileDots), "l", false);
        m.item(command::ADD_URL, self.tr(Key::MenuUrlDots), "ctrl+l", false);
        m.item(
            command::ADD_FOLDER,
            self.tr(Key::MenuFolderDots),
            "shift+l",
            false,
        );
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
        self.handoff_items(m);
        m.end();
        m.keyed(
            command::FILE_INFO,
            self.tr(Key::MenuViewFileInfoDots),
            "alt+3",
            some,
        );
        m.separator();
        let shown = |container: &str| {
            self.skin.as_ref().is_some_and(|skin| {
                let window = skin.runtime.window_of(container);
                window.is_some_and(|w| skin.windows().iter().any(|s| s.id == w.0))
            })
        };
        m.item(
            command::PLAYLIST_EDITOR,
            self.tr(Key::MenuPlaylistEditor),
            "alt+e",
            shown("pledit"),
        );
        m.item(
            command::LIBRARY,
            self.tr(Key::MenuMediaLibrary),
            "alt+l",
            self.library_shown(),
        );
        m.item(
            command::EQUALIZER,
            self.tr(Key::MenuEqualizer),
            "alt+g",
            shown("equalizer"),
        );
        m.item(
            command::EFFECTS,
            self.tr(Key::MenuEffects),
            "",
            self.effects_shown(),
        );
        m.separator();
        m.sub(self.tr(Key::MenuOptions));
        self.options(m);
        m.end();
        m.sub(self.tr(Key::MenuPlayback));
        self.playback(m);
        m.end();
        m.sub(self.tr(Key::MenuVisualization));
        self.visualization(m);
        m.end();
        m.sub(self.tr(Key::MenuSkins));
        m.item(command::OPEN_SKIN, self.tr(Key::MenuLoadSkin), "", false);
        m.item(
            command::SKIN_BROWSER,
            self.tr(Key::MenuSkinBrowserDots),
            "alt+s",
            false,
        );
        m.item(
            command::SKIN_MUSEUM,
            self.tr(Key::MenuSkinMuseumDots),
            "",
            false,
        );
        m.separator();
        self.skin_items(m);
        self.color_theme_items(m);
        m.end();
        m.separator();
        m.item(command::QUIT, self.tr(Key::MenuExit), "alt+f4", false);
    }

    /// Winamp's Bookmarks menu: bookmark what plays, the list to edit, and the bookmarks
    /// themselves to play.
    fn bookmark_items(&self, m: &mut Lines, some: bool) {
        m.sub(self.tr(Key::MenuBookmarks));
        m.keyed(
            command::BOOKMARK_ADD,
            self.tr(Key::MenuBookmarkCurrent),
            "alt+i",
            some,
        );
        let any = !self.bookmarks().is_empty();
        m.keyed(
            command::BOOKMARKS_EDIT,
            self.tr(Key::MenuEditBookmarks),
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

    /// Discovered LAN Alpaca peers for one-click playback handoff, when any are online.
    fn handoff_items(&self, m: &mut Lines) {
        let peers = self.connect_peers();
        if peers.is_empty() {
            return;
        }
        m.separator();
        m.sub("Handoff to Device");
        for (n, peer) in peers.iter().take(command::HANDOFFS).enumerate() {
            let label = format!("{} ({})", peer.device.name, peer.device.platform)
                .replace(['\t', '\n'], " ");
            m.item(command::HANDOFF + n as i32, &label, "", false);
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
        m.sub(self.tr(Key::MenuOpacity));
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
        m.item(
            command::REPEAT,
            self.tr(Key::MenuRepeat),
            repeat,
            player.repeat(),
        );
        m.item(
            command::SHUFFLE,
            self.tr(Key::MenuShuffle),
            shuffle,
            player.shuffle(),
        );
    }

    /// Winamp's Options: the preferences, the skins, the time shown, the size, and shuffle
    /// and repeat.
    fn options(&self, m: &mut Lines) {
        m.item(
            command::PREFERENCES,
            self.tr(Key::MenuPreferencesDots),
            "ctrl+p",
            false,
        );
        m.sub(self.tr(Key::MenuSkins));
        m.item(command::OPEN_SKIN, self.tr(Key::MenuLoadSkin), "", false);
        m.item(
            command::SKIN_BROWSER,
            self.tr(Key::MenuSkinBrowserDots),
            "alt+s",
            false,
        );
        m.item(
            command::SKIN_MUSEUM,
            self.tr(Key::MenuSkinMuseumDots),
            "",
            false,
        );
        m.separator();
        self.skin_items(m);
        self.color_theme_items(m);
        m.end();
        m.separator();
        // Winamp's Ctrl+T goes to the other of the two
        let left = self.time_remaining();
        m.item(
            command::TIME_ELAPSED,
            self.tr(Key::MenuTimeElapsed),
            "",
            !left,
        );
        m.item(
            command::TIME_REMAINING,
            self.tr(Key::MenuTimeRemaining),
            "",
            left,
        );
        m.separator();
        m.item(
            command::ON_TOP,
            self.tr(Key::MenuAlwaysOnTop),
            "ctrl+a",
            self.on_top,
        );
        m.item(
            command::DOUBLE_SIZE,
            self.tr(Key::MenuDoubleSize),
            "ctrl+d",
            self.zoom > 1,
        );
        self.opacities(m);
        m.separator();
        self.modes(m, "r", "s");
        self.skin_option_items(m);
    }

    /// The active skin's color themes submenu, when the skin defines any.
    fn color_theme_items(&self, m: &mut Lines) {
        let Some(skin) = self.skin.as_ref() else {
            return;
        };
        let themes = skin.runtime.color_themes();
        if themes.is_empty() {
            return;
        }
        let active = skin.runtime.color_theme();
        m.separator();
        m.sub("Color Themes");
        for (n, name) in themes.iter().take(command::COLOR_THEMES).enumerate() {
            m.item(
                command::COLOR_THEME + n as i32,
                name,
                "",
                active == Some(name.as_str()),
            );
        }
        m.end();
    }

    /// The active skin's own options (from its scripts / Wasabi config items), when it defines any.
    fn skin_option_items(&self, m: &mut Lines) {
        fn walk(entries: &[OptionEntry], m: &mut Lines, next: &mut usize) {
            for entry in entries {
                match entry {
                    OptionEntry::Toggle { text, checked, .. } => {
                        if *next < command::SKIN_OPTIONS {
                            let label = text.replace(['\t', '\n'], " ");
                            m.item(command::SKIN_OPTION + *next as i32, &label, "", *checked);
                            *next += 1;
                        }
                    }
                    OptionEntry::Separator => m.separator(),
                    OptionEntry::Submenu { text, entries } => {
                        let label = text.replace(['\t', '\n'], " ");
                        m.sub(&label);
                        walk(entries, m, next);
                        m.end();
                    }
                }
            }
        }
        let Some(skin) = self.skin.as_ref() else {
            return;
        };
        let options = skin.runtime.skin_options();
        if options.entries.is_empty() {
            return;
        }
        m.separator();
        m.sub("Skin Options");
        let mut next = 0;
        walk(&options.entries, m, &mut next);
        m.end();
    }

    /// Winamp's Playback: the transport, and the ways through the song and the list.
    fn playback(&self, m: &mut Lines) {
        m.item(command::PREVIOUS, self.tr(Key::MenuPrevious), "z", false);
        m.item(command::PLAY, self.tr(Key::MenuPlay), "x", false);
        m.item(command::PAUSE, self.tr(Key::MenuPause), "c", false);
        m.item(command::STOP, self.tr(Key::MenuStop), "v", false);
        m.item(command::NEXT, self.tr(Key::MenuNext), "b", false);
        m.separator();
        let after = self.player.borrow().stop_after_current();
        m.item(
            command::STOP_FADE,
            self.tr(Key::MenuStopFade),
            "shift+v",
            false,
        );
        m.item(
            command::STOP_AFTER_CURRENT,
            self.tr(Key::MenuStopAfterCurrent),
            "ctrl+v",
            after,
        );
        m.item(
            command::BACK_5,
            self.tr(Key::MenuBack5Seconds),
            "left",
            false,
        );
        m.item(
            command::FORWARD_5,
            self.tr(Key::MenuFwd5Seconds),
            "right",
            false,
        );
        m.item(
            command::START_OF_LIST,
            self.tr(Key::MenuStartOfList),
            "ctrl+z",
            false,
        );
        m.item(
            command::END_OF_LIST,
            self.tr(Key::MenuEndOfList),
            "ctrl+b",
            false,
        );
        m.item(
            command::TRACKS_BACK,
            self.tr(Key::MenuTenTracksBack),
            "num1",
            false,
        );
        m.item(
            command::TRACKS_FORWARD,
            self.tr(Key::MenuTenTracksFwd),
            "num3",
            false,
        );
        m.item(
            command::JUMP_TO_TIME,
            self.tr(Key::MenuJumpToTime),
            "ctrl+j",
            false,
        );
        m.item(
            command::JUMP_TO_FILE,
            self.tr(Key::MenuJumpToFile),
            "j",
            false,
        );
    }

    /// What takes entries out of the playlist: Winamp's Remove stack, top to bottom.
    fn removals(&self, m: &mut Lines, picked: bool, some: bool) {
        let rows = self.player.borrow().entries().len();
        m.sub(self.tr(Key::MenuRemoveMisc));
        self.remove_misc(m, some, rows > 1);
        m.end();
        m.keyed(
            command::CLEAR,
            self.tr(Key::MenuRemoveAll),
            "ctrl+shift+delete",
            some,
        );
        m.keyed(
            command::CROP,
            self.tr(Key::MenuCropSelected),
            "ctrl+delete",
            picked,
        );
        m.keyed(
            command::REMOVE_SELECTED,
            self.tr(Key::MenuRemoveSelected),
            "delete",
            picked,
        );
    }

    /// The playlist's less common removals.
    fn remove_misc(&self, m: &mut Lines, some: bool, several: bool) {
        m.keyed(
            command::REMOVE_DEAD,
            self.tr(Key::MenuRemoveDead),
            "alt+delete",
            some,
        );
        m.keyed(
            command::REMOVE_DUPLICATES,
            self.tr(Key::MenuRemoveDuplicates),
            "",
            several,
        );
    }

    /// The ways to sort the playlist.
    fn sorts(&self, m: &mut Lines, enabled: bool) {
        m.keyed(
            command::SORT_TITLE,
            self.tr(Key::MenuSortByTitle),
            "ctrl+shift+1",
            enabled,
        );
        m.keyed(
            command::SORT_FILENAME,
            self.tr(Key::MenuSortByFilename),
            "ctrl+shift+2",
            enabled,
        );
        m.keyed(
            command::SORT_PATH,
            self.tr(Key::MenuSortByPath),
            "ctrl+shift+3",
            enabled,
        );
        m.separator();
        m.keyed(
            command::REVERSE,
            self.tr(Key::MenuReverseList),
            "ctrl+r",
            enabled,
        );
        m.keyed(
            command::RANDOMIZE,
            self.tr(Key::MenuRandomizeList),
            "ctrl+shift+r",
            enabled,
        );
    }

    /// The playlist's other options.
    fn misc_options(&self, m: &mut Lines, some: bool) {
        m.keyed(
            command::HTML_LIST,
            self.tr(Key::MenuGenerateHtml),
            "ctrl+alt+g",
            some,
        );
        m.keyed(command::REREAD, self.tr(Key::MenuRereadInfo), "", some);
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

    /// Winamp's visualization menu (aligned with Android's `VisualizationMenu.kt`):
    /// - `Visualization options ▸` (Spectrum Analyzer / Oscilloscope / Off)
    /// - `Start/Stop plug-in` (`Ctrl+Shift+K`)
    /// - `Configure plug-in ▸` (active plug-in's own random / browse / import / folder)
    /// - `Select plug-in ▸` (`AVS` / `Milkdrop`)
    fn visualization(&self, m: &mut Lines) {
        let mode = self.vis_mode();
        let engine = self.vis_engine();
        let is_avs = engine == crate::VisEngine::Avs;
        m.sub("Visualization options");
        m.item(
            command::VIS_ANALYZER,
            self.tr(Key::MenuSpectrumAnalyzerCap),
            "",
            mode == VisMode::Analyzer,
        );
        m.item(
            command::VIS_SCOPE,
            self.tr(Key::MenuOscilloscope),
            "",
            mode == VisMode::Scope,
        );
        m.item(
            command::VIS_OFF,
            self.tr(Key::CommonOff),
            "",
            mode == VisMode::Off,
        );
        m.end();
        m.separator();
        m.winamp(
            command::VISUALIZER,
            self.tr(Key::MenuStartStopPlugin),
            "ctrl+shift+k",
            self.vis_running(),
        );
        m.sub("Configure plug-in");
        m.item(
            if is_avs {
                command::AVS_RANDOM_PRESETS
            } else {
                command::RANDOM_PRESETS
            },
            self.tr(Key::MenuRandomPresets),
            "",
            self.vis_random(),
        );
        m.item(
            if is_avs {
                command::AVS_PRESETS
            } else {
                command::MILKDROP_PRESETS
            },
            "Browse presets...",
            "",
            false,
        );
        m.item(
            if is_avs {
                command::AVS_IMPORT_PACK
            } else {
                command::IMPORT_PRESET_PACK
            },
            self.tr(Key::MenuImportPresetPack),
            "",
            false,
        );
        m.item(
            if is_avs {
                command::AVS_CHOOSE_PRESETS
            } else {
                command::CHOOSE_PRESETS
            },
            "Choose presets folder...",
            "",
            false,
        );
        m.end();
        m.sub("Select plug-in");
        m.item(command::VIS_PLUGIN_AVS, "AVS", "", is_avs);
        m.item(
            command::VIS_PLUGIN_MILKDROP,
            "Milkdrop",
            "",
            engine == crate::VisEngine::Milkdrop,
        );
        m.end();
    }
}
