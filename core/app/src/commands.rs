// SPDX-License-Identifier: GPL-3.0-or-later

//! What each command does, and what the listener's picks lead to.

use std::path::Path;

use walkit::classic::vis::VisMode;

use super::dialogs::Asked;
use super::{is_url, App, Ask, Menu, Request};
use alpaca_player::{location_kind, LocationKind, EQ_PRESETS};

/// How long a stop with a fade takes.
const FADE_SECONDS: f32 = 1.5;

impl App {
    /// Does the command with number `id`: what a pick from a menu, or a key that stands for
    /// one, asks for. A command that needs a selection or a song does nothing without one.
    #[expect(
        clippy::too_many_lines,
        reason = "an arm for each command, all in one place"
    )]
    pub fn command(&mut self, id: i32) {
        use super::command::{
            ABOUT, ADD_FILES, ADD_FOLDER, ADD_URL, CHOOSE_PRESETS, CLEAR, CROP, DOUBLE_SIZE,
            EFFECTS, EQ_PRESET, FILE_INFO, HIDE, HTML_LIST, LOAD_LIST, MILKDROP_WINDOW, NEXT,
            ON_TOP, OPACITY, OPEN_FILES, OPEN_SKIN, PAUSE, PLAY, PLAY_SELECTED, PREFERENCES,
            PREVIOUS, QUIT, RANDOMIZE, RANDOM_PRESETS, REMOVE_DEAD, REMOVE_DUPLICATES,
            REMOVE_SELECTED, REPEAT, REREAD, REVEAL, REVERSE, SAVE_LIST, SELECT_ALL, SELECT_INVERT,
            SELECT_NONE, SHUFFLE, SKIN, SORT_FILENAME, SORT_PATH, SORT_TITLE, STOP, TIME_ELAPSED,
            TIME_REMAINING, VISUALIZER, VIS_ANALYZER, VIS_OFF, VIS_SCOPE,
        };
        use super::command::{
            BACK_5, BOOKMARKS_EDIT, BOOKMARK_ADD, END_OF_LIST, EQUALIZER, FORWARD_5,
            IMPORT_PRESET_PACK, JUMP_TO_FILE, JUMP_TO_TIME, LIBRARY, MILKDROP_PRESETS,
            PLAYLIST_EDITOR, SKIN_BROWSER, SKIN_MUSEUM, START_OF_LIST, STOP_AFTER_CURRENT,
            STOP_FADE, TIME_TOGGLE, TRACKS_BACK, TRACKS_FORWARD,
        };
        let skins = SKIN..SKIN + super::command::SKINS as i32;
        let sources =
            super::command::SOURCE..super::command::SOURCE + super::command::SOURCES as i32;
        let presets = EQ_PRESET..=EQ_PRESET + EQ_PRESETS.len() as i32;
        let bookmarks =
            super::command::BOOKMARK..super::command::BOOKMARK + super::command::BOOKMARKS as i32;
        let color_themes = super::command::COLOR_THEME
            ..super::command::COLOR_THEME + super::command::COLOR_THEMES as i32;
        let skin_options = super::command::SKIN_OPTION
            ..super::command::SKIN_OPTION + super::command::SKIN_OPTIONS as i32;
        let handoffs =
            super::command::HANDOFF..super::command::HANDOFF + super::command::HANDOFFS as i32;
        match id {
            id if bookmarks.contains(&id) => {
                self.play_bookmark((id - super::command::BOOKMARK) as usize);
            }
            id if sources.contains(&id) => {
                self.play_source((id - super::command::SOURCE) as usize);
            }
            OPEN_FILES => self.request(Request::Ask(Ask::OpenSongs)),
            ADD_FILES => self.request(Request::Ask(Ask::AddSongs)),
            ADD_URL => self.ask(Asked::Url),
            JUMP_TO_FILE => self.ask(Asked::JumpToFile),
            JUMP_TO_TIME => self.ask(Asked::JumpToTime),
            SKIN_BROWSER => self.ask(Asked::Skin),
            SKIN_MUSEUM => self.ask(Asked::SkinMuseum),
            MILKDROP_PRESETS => {
                self.set_vis_engine(crate::VisEngine::Milkdrop);
                self.ask(Asked::MilkdropPresets);
            }
            super::command::AVS_PRESETS => {
                self.set_vis_engine(crate::VisEngine::Avs);
                self.ask(Asked::MilkdropPresets);
            }
            IMPORT_PRESET_PACK => {
                self.set_vis_engine(crate::VisEngine::Milkdrop);
                self.request(Request::Ask(Ask::PresetPack));
            }
            super::command::AVS_IMPORT_PACK => {
                self.set_vis_engine(crate::VisEngine::Avs);
                self.request(Request::Ask(Ask::PresetPack));
            }
            BOOKMARK_ADD => self.bookmark_current(),
            BOOKMARKS_EDIT => self.ask(Asked::Bookmarks),
            OPEN_SKIN => self.request(Request::Ask(Ask::Skin)),
            ADD_FOLDER => self.request(Request::Ask(Ask::AddFolders)),
            LOAD_LIST => self.request(Request::Ask(Ask::LoadList)),
            SAVE_LIST => self.request(Request::Ask(Ask::SaveList)),
            HTML_LIST => self.request(Request::Ask(Ask::SaveHtml)),
            PREVIOUS => self.player.borrow_mut().previous(),
            PLAY => self.player.borrow_mut().play(),
            PAUSE => self.player.borrow_mut().pause(),
            STOP => self.player.borrow_mut().stop(),
            NEXT => self.player.borrow_mut().next(),
            SHUFFLE => {
                let on = !self.player.borrow().shuffle();
                self.player.borrow_mut().set_shuffle(on);
                self.modes_changed();
            }
            REPEAT => {
                let on = !self.player.borrow().repeat();
                self.player.borrow_mut().set_repeat(on);
                self.modes_changed();
            }
            TIME_REMAINING => self.set_time_remaining(true),
            TIME_ELAPSED => self.set_time_remaining(false),
            DOUBLE_SIZE => self.set_zoom(if self.zoom == 1 { 2 } else { 1 }),
            ON_TOP => self.set_on_top(!self.on_top),
            EFFECTS => self.show_effects(),
            LIBRARY => self.show_library(!self.library_shown()),
            super::command::LIBRARY_PLAY
            | super::command::LIBRARY_ENQUEUE
            | super::command::LIBRARY_REVEAL
            | super::command::LIBRARY_INFO
            | super::command::LIBRARY_RATE_CLEAR..=super::command::LIBRARY_RATE_5 => {
                self.library_command(id);
            }
            PREFERENCES => self.show_preferences(),
            VISUALIZER => self.toggle_visualizer(),
            MILKDROP_WINDOW => self.toggle_plugin_window(crate::VisEngine::Milkdrop),
            super::command::AVS_WINDOW => self.toggle_plugin_window(crate::VisEngine::Avs),
            super::command::VIS_PLUGIN_MILKDROP => {
                self.set_vis_engine(crate::VisEngine::Milkdrop);
                if !self.vis_running() {
                    self.toggle_visualizer();
                }
            }
            super::command::VIS_PLUGIN_AVS => {
                self.set_vis_engine(crate::VisEngine::Avs);
                if !self.vis_running() {
                    self.toggle_visualizer();
                }
            }
            RANDOM_PRESETS => self.set_vis_random_for(
                crate::VisEngine::Milkdrop,
                !self.vis_random_for(crate::VisEngine::Milkdrop),
            ),
            super::command::AVS_RANDOM_PRESETS => self.set_vis_random_for(
                crate::VisEngine::Avs,
                !self.vis_random_for(crate::VisEngine::Avs),
            ),
            super::command::AVS_CHOOSE_PRESETS => {
                self.set_vis_engine(crate::VisEngine::Avs);
                self.request(Request::Ask(Ask::Presets));
            }
            BACK_5 | FORWARD_5 => {
                let mut player = self.player.borrow_mut();
                let at = player.position_ms();
                player.seek_to(if id == BACK_5 {
                    at.saturating_sub(5000)
                } else {
                    at.saturating_add(5000)
                });
            }
            START_OF_LIST | END_OF_LIST | TRACKS_BACK | TRACKS_FORWARD => {
                let mut player = self.player.borrow_mut();
                let last = player.entries().len().saturating_sub(1);
                let to = match id {
                    START_OF_LIST => 0,
                    END_OF_LIST => last,
                    TRACKS_BACK => player.index().saturating_sub(10),
                    _ => (player.index() + 10).min(last),
                };
                if !player.entries().is_empty() {
                    player.play_index(to);
                }
            }
            STOP_AFTER_CURRENT => {
                let on = !self.player.borrow().stop_after_current();
                self.player.borrow_mut().set_stop_after_current(on);
                self.request(Request::Menu);
            }
            STOP_FADE => self.stop_with_fade(),
            PLAYLIST_EDITOR | EQUALIZER => {
                let container = if id == EQUALIZER {
                    "equalizer"
                } else {
                    "pledit"
                };
                if let Some(skin) = self.skin.as_mut() {
                    skin.toggle_window(container);
                }
                self.request(Request::Menu);
            }
            TIME_TOGGLE => self.set_time_remaining(!self.time_remaining()),
            VIS_ANALYZER => self.set_vis_mode(VisMode::Analyzer),
            VIS_SCOPE => self.set_vis_mode(VisMode::Scope),
            VIS_OFF => self.set_vis_mode(VisMode::Off),
            CHOOSE_PRESETS => self.request(Request::Ask(Ask::Presets)),
            ABOUT => self.request(Request::About),
            QUIT => self.request(Request::Quit),
            HIDE => self.request(Request::Hide),
            REMOVE_SELECTED => {
                let rows = self.selection();
                self.change_list(|player| player.remove(&rows));
            }
            CROP => {
                let rows = self.selection();
                if !rows.is_empty() {
                    self.change_list(|player| player.crop(&rows));
                }
            }
            CLEAR => self.change_list(|player| player.clear()),
            REMOVE_DEAD => self.change_list(|player| {
                player.remove_dead();
            }),
            REMOVE_DUPLICATES => self.change_list(|player| {
                player.remove_duplicates();
            }),
            SORT_TITLE => self.change_list(|player| player.sort_by_title()),
            SORT_FILENAME => self.change_list(|player| player.sort_by_filename()),
            SORT_PATH => self.change_list(|player| player.sort_by_path()),
            REVERSE => self.change_list(|player| player.reverse()),
            RANDOMIZE => {
                let seed = any_number();
                self.change_list(|player| player.randomize(seed));
            }
            SELECT_ALL => {
                let rows: Vec<usize> = (0..self.player.borrow().entries().len()).collect();
                self.select(&rows);
            }
            SELECT_NONE => self.select(&[]),
            SELECT_INVERT => {
                let selected = self.selection();
                let rows: Vec<usize> = (0..self.player.borrow().entries().len())
                    .filter(|row| !selected.contains(row))
                    .collect();
                self.select(&rows);
            }
            FILE_INFO => {
                if let Some(row) = self.row_in_question() {
                    self.show_file_info(row);
                }
            }
            REREAD => {
                // the selection's files, or every file with nothing selected
                let mut rows = self.selection();
                if rows.is_empty() {
                    rows = (0..self.player.borrow().entries().len()).collect();
                }
                self.player.borrow_mut().reread(&rows);
                self.refresh_skin();
            }
            PLAY_SELECTED => {
                if let Some(&row) = self.selection().first() {
                    self.player.borrow_mut().play_index(row);
                }
            }
            REVEAL => {
                if let Some(file) = self.selected_file() {
                    self.request(Request::Reveal(file));
                }
            }
            id if (OPACITY..=OPACITY + 6).contains(&id) => {
                self.set_opacity(100 - (id - OPACITY) * 10);
            }
            id if skins.contains(&id) => {
                let name = self.skins().into_iter().nth((id - SKIN) as usize);
                if let Some(file) = name.and_then(|name| self.skin_file(&name)) {
                    self.wear(&file);
                }
            }
            id if presets.contains(&id) => {
                // the first is flat, the rest the factory presets in order
                let preset = usize::try_from(id - EQ_PRESET - 1).ok();
                self.player.borrow_mut().apply_eq_preset(preset);
                self.panels_stale = true;
            }
            id if color_themes.contains(&id) => {
                self.select_color_theme_index((id - super::command::COLOR_THEME) as usize);
            }
            id if skin_options.contains(&id) => {
                self.toggle_skin_option_index((id - super::command::SKIN_OPTION) as usize);
            }
            id if handoffs.contains(&id) => {
                self.handoff_to_peer_index((id - super::command::HANDOFF) as usize);
            }
            _ => {}
        }
    }

    /// Selects the `index`-th color theme of the active skin, if any.
    fn select_color_theme_index(&mut self, index: usize) {
        let name = self
            .skin
            .as_ref()
            .and_then(|s| s.runtime.color_themes().get(index).cloned());
        if let Some(name) = name {
            self.select_color_theme(&name);
        }
    }

    /// Selects color theme `name` on the active skin and persists it.
    pub(super) fn select_color_theme(&mut self, name: &str) {
        let changed = self.skin.as_mut().is_some_and(|skin| {
            let before = skin.runtime.color_theme().map(str::to_string);
            skin.runtime.select_color_theme(name);
            let after = skin.runtime.color_theme().map(str::to_string);
            if before == after {
                false
            } else {
                skin.refresh();
                true
            }
        });
        if changed {
            self.keep_skin_state();
            self.panels_stale = true;
            self.request(Request::Menu);
        }
    }

    /// Toggles the `index`-th toggleable skin option (in menu traversal order).
    fn toggle_skin_option_index(&mut self, index: usize) {
        use walkit::host::{OptionEntry, OptionKey};
        fn find_key(entries: &[OptionEntry], target: usize, next: &mut usize) -> Option<OptionKey> {
            for entry in entries {
                match entry {
                    OptionEntry::Toggle { key, .. } => {
                        if *next == target {
                            return Some(key.clone());
                        }
                        *next += 1;
                    }
                    OptionEntry::Separator => {}
                    OptionEntry::Submenu { entries, .. } => {
                        if let Some(found) = find_key(entries, target, next) {
                            return Some(found);
                        }
                    }
                }
            }
            None
        }
        let key = self.skin.as_ref().and_then(|skin| {
            let opts = skin.runtime.skin_options();
            let mut next = 0;
            find_key(&opts.entries, index, &mut next)
        });
        if let Some(key) = key {
            let toggled = self.skin.as_mut().is_some_and(|skin| {
                let ok = skin.runtime.toggle_skin_option(&key);
                if ok {
                    skin.refresh();
                }
                ok
            });
            if toggled {
                self.keep_skin_state();
                self.panels_stale = true;
                self.request(Request::Menu);
            }
        }
    }

    /// Answers a key, by its name. `delete` takes the selected entries out of the playlist and
    /// `return` plays the first of them, as in Winamp's playlist; the rest are Winamp's own
    /// keys, which the player knows ([`Player::key`](alpaca_player::Player::key)). False for
    /// a key that is none of these.
    pub fn key(&mut self, key: &str) -> bool {
        match key {
            "delete" => self.command(super::command::REMOVE_SELECTED),
            "return" => self.command(super::command::PLAY_SELECTED),
            "ctrl+t" => self.command(super::command::TIME_TOGGLE),
            _ => match self.shortcut(Menu::Popup, key) {
                // the keys Winamp's main menu shows beside its items
                Some(id) => self.command(id),
                None => return self.player.borrow_mut().key(key),
            },
        }
        true
    }

    /// Stops the song, the sound fading out over a moment first, as Winamp's Stop w/ fadeout.
    pub(super) fn stop_with_fade(&mut self) {
        let player = self.player.borrow();
        if player.status() == alpaca_player::Status::Playing && self.fade.is_none() {
            self.fade = Some((std::time::Instant::now(), player.volume()));
        }
    }

    /// Brings the sound down while a stop fades, and stops when it is out. True while one
    /// fades.
    pub(super) fn fade_step(&mut self) -> bool {
        let Some((began, volume)) = self.fade else {
            return false;
        };
        let part = began.elapsed().as_secs_f32() / FADE_SECONDS;
        let mut player = self.player.borrow_mut();
        if part >= 1.0 {
            player.stop();
            player.set_volume(volume);
            self.fade = None;
            return false;
        }
        player.set_volume((volume as f32 * (1.0 - part)) as i32);
        true
    }

    /// Shuffle or repeat changed: the skin's buttons and the menu bar show it.
    fn modes_changed(&mut self) {
        self.refresh_skin();
        self.request(Request::Menu);
    }

    /// What the listener picked when asked: files and folders by their paths, the address of
    /// a radio stream as text. Nothing picked is no call, or an empty `answer`.
    pub fn picked(&mut self, ask: Ask, answer: &[String]) {
        let paths: Vec<std::path::PathBuf> = answer.iter().map(std::path::PathBuf::from).collect();
        if self.handle_info_picked(ask, &paths) {
            return;
        }
        let Some(first) = answer.first() else {
            return;
        };
        match ask {
            Ask::OpenSongs | Ask::LoadList => self.play(answer),
            Ask::AddSongs | Ask::AddFolders => {
                self.add(answer);
            }
            Ask::SaveList => {
                let saved = self.player.borrow().save_list(Path::new(first));
                if let Err(message) = saved {
                    self.request(Request::Error(message));
                }
            }
            Ask::SaveHtml => match std::fs::write(first, self.html_list()) {
                // the page opens in the browser, as Winamp's does
                Ok(()) => self.request(Request::Open(first.into())),
                Err(e) => self.request(Request::Error(format!("{first}: {e}"))),
            },
            Ask::Skin => {
                self.wear(Path::new(first));
            }
            Ask::Plugin => match self.add_plugin(Path::new(first)) {
                Ok(index) => self.show_effect_page(index),
                Err(reason) => self.request(Request::Error(format!("{first}: {reason}"))),
            },
            Ask::SourcePlugin => self.ask_confirm_install_file(Path::new(first)),
            Ask::LibraryFolders => self.add_library_folders(answer),
            Ask::Presets => {
                self.settings.set("presets", Some(first));
                self.settings.set("milk.source", Some("custom"));
                self.presets_picked(Path::new(first));
            }
            Ask::PresetPack => {
                self.import_milkdrop_pack(Path::new(first));
            }
            Ask::ArtworkImage | Ask::ExportArtwork => {}
        }
    }

    /// What the system asks the app to open: a skin is worn; songs, folders of songs,
    /// playlist files and radio streams take the playlist's place and play. Before
    /// [`App::start`] it waits for the start.
    pub fn open(&mut self, locations: &[String]) {
        if !self.started || self.playlist_due > 0 {
            self.waiting.extend_from_slice(locations);
            return;
        }
        let rest = self.wear_from(locations);
        if !rest.is_empty() {
            self.play(&rest);
        }
    }

    /// What was dropped on a window in one go, at `at` on the viewport in layout pixels
    /// when the shell knows where. A skin among it is worn. Over the playlist, its window
    /// or a list of the skin, the rest joins the playlist, as in Winamp's playlist editor;
    /// anywhere else it takes the playlist's place and plays, as [`App::open`] has it.
    pub fn drop_at(&mut self, at: Option<(i32, i32)>, locations: &[String]) {
        if !at.is_some_and(|at| self.playlist_at(at)) {
            self.open(locations);
            return;
        }
        let rest = self.wear_from(locations);
        if !rest.is_empty() {
            self.add(&rest);
        }
    }

    /// Wears the first skin among `locations` and gives the rest.
    fn wear_from(&mut self, locations: &[String]) -> Vec<String> {
        let is_skin = |location: &String| {
            !is_url(location) && location_kind(Path::new(location)) == LocationKind::Skin
        };
        if let Some(skin) = locations.iter().find(|l| is_skin(l)) {
            self.wear(Path::new(skin));
        }
        locations.iter().filter(|l| !is_skin(l)).cloned().collect()
    }

    /// Adds songs, folders of songs, playlist files and radio streams to the playlist; how
    /// many entries joined.
    pub fn add(&mut self, locations: &[String]) -> usize {
        let paths: Vec<&Path> = locations.iter().map(Path::new).collect();
        let added = self.player.borrow_mut().add_locations(&paths);
        self.refresh_skin();
        added
    }

    /// Empties the playlist, adds `locations` and plays the first.
    pub fn play(&mut self, locations: &[String]) {
        self.change_list(|player| player.clear());
        if self.add(locations) > 0 {
            self.player.borrow_mut().play_index(0);
        }
    }
}

/// A number to pick at random by. Any will do: the clock's is never the same twice.
pub(crate) fn any_number() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64)
}
