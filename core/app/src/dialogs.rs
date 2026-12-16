// SPDX-License-Identifier: GPL-3.0-or-later

//! What the app asks the listener in a window of its own ([`alpaca_ui::dialog`]), the same
//! on every system: the address of a radio stream, a song of the playlist to jump to, a
//! time in the song to jump to, a skin to wear. A shell shows the window with the skin's
//! ([`App::windows`]) and hands over the mouse, the keys and what is typed.

use std::time::{Duration, Instant};

use super::accounts::News;
use super::commands::any_number;
use super::screens::Area;
use super::skin_museum::{self, MuseumPage, MuseumSkin};
use super::sources::SourceChoice;
use super::{is_url, App, Request};
use alpaca_skin as skin;
use alpaca_sources::Field as SourceField;
use alpaca_ui::dialog::{Dialog, Entry, Input, Outcome, Spot};
use alpaca_ui::field::Field;
use alpaca_ui::paint::{damage, draw, Shape};
use alpaca_ui::{Canvas, Rect};

/// The id of the dialog among the windows a shell shows.
pub const DIALOG_WINDOW: u32 = 0x8000_0004;

/// How soon a second press on a row follows the first to count as a double click.
const TWICE: Duration = Duration::from_millis(500);
/// How long to wait after typing before querying the Winamp Skin Museum.
const MUSEUM_DEBOUNCE: Duration = Duration::from_millis(350);
/// How many skins to fetch per Winamp Skin Museum page.
const MUSEUM_PAGE_SIZE: u32 = 40;
/// How many rows the wheel moves the list a notch.
const ROWS_A_NOTCH: f32 = 3.0;

/// Live state for the Winamp Skin Museum browser dialog.
#[derive(Default)]
struct MuseumState {
    items: Vec<MuseumSkin>,
    more: bool,
    offset: u32,
    seed: Option<u32>,
    query: String,
    seq: u64,
    pending: Option<(String, Instant)>,
}

/// What a dialog asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Asked {
    /// The address of a radio stream, to add to the playlist.
    Url,
    /// A song of the playlist, found by a part of its name, to play.
    JumpToFile,
    /// A time in the song that plays, to go to.
    JumpToTime,
    /// A skin, looked through in a list and worn as it is chosen.
    Skin,
    /// Online Winamp Skin Museum browser: search, shuffle, download and wear skins.
    SkinMuseum,
    /// Searchable Milkdrop preset browser with live favorite toggling.
    MilkdropPresets,
    /// The bookmarks, to play one or to take one out.
    Bookmarks,
    /// Available built-in sources and installed plugins, to add a source.
    AddSource,
    /// A GitHub repository or release .zip URL to download and install as a plugin.
    InstallSourceUrl,
    /// Confirmation showing where a local plugin archive comes from before installing it.
    ConfirmInstallFile,
    /// Fields a music source asks for to sign in (such as server address, user, password).
    SignIn,
}

/// The dialog as the app shows it.
pub(super) struct DialogWindow {
    asked: Asked,
    dialog: Dialog,
    /// Its top left corner on the desktop, in points.
    at: (i32, i32),
    canvas: Canvas,
    shapes: Vec<Shape>,
    generation: u64,
    changed: Rect,
    /// While it is dragged by its title: where in it the mouse took hold, in points.
    grab: Option<(i32, i32)>,
    /// Whether the mouse went down in it and is still down.
    pressed: bool,
    /// Whether the keys go to it.
    focused: bool,
    /// What the list is searched in: every entry of the playlist, or every skin, in small
    /// letters, and the ones that have what is typed.
    names: Vec<String>,
    found: Vec<usize>,
    /// For the skins: their files' names as the list shows them.
    skins: Vec<String>,
    /// For "Add Source…": the built-in sources and installed plugins listed.
    sources: Vec<SourceChoice>,
    /// For form-based sign-in: the source's id and the ordered field ids.
    sign_in_source: String,
    sign_in_fields: Vec<String>,
    /// For confirming a local plugin archive install: the chosen `.zip` path.
    install_file: Option<std::path::PathBuf>,
    /// For the online Winamp Skin Museum dialog.
    museum: MuseumState,
    /// For the Milkdrop preset browser: the loaded preset files in order.
    preset_files: Vec<std::path::PathBuf>,
    /// The row last pressed, and when.
    last_row: Option<(usize, Instant)>,
}

/// The entries of `names` that have every word of `typed`, whatever its letters' case.
pub(super) fn found(names: &[String], typed: &str) -> Vec<usize> {
    let words: Vec<String> = typed.split_whitespace().map(str::to_lowercase).collect();
    names
        .iter()
        .enumerate()
        .filter(|(_, name)| words.iter().all(|word| name.contains(word.as_str())))
        .map(|(index, _)| index)
        .collect()
}

/// The milliseconds `typed` names as a time in a song: seconds, `minutes:seconds` or
/// `hours:minutes:seconds`. `None` for anything else.
pub(super) fn time_typed(typed: &str) -> Option<i32> {
    let parts: Vec<&str> = typed.trim().split(':').collect();
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    let mut seconds: i64 = 0;
    for part in parts {
        seconds = seconds * 60 + i64::from(part.trim().parse::<u32>().ok()?);
    }
    i32::try_from(seconds * 1000).ok()
}

/// A length in milliseconds as a playlist shows it: `3:07`, `1:02:03`; empty for none.
fn length(ms: i32) -> String {
    if ms <= 0 {
        return String::new();
    }
    let seconds = ms / 1000;
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

impl App {
    fn dialog_for(&self, asked: Asked) -> Option<Dialog> {
        let palette = self.palette();
        let dialog = match asked {
            Asked::Url => {
                let hint = "The address of the stream, starting with http:// or https://";
                let mut dialog = Dialog::new("Add a radio stream", hint, "Add", false, palette);
                dialog.placeholder = "https://".into();
                dialog
            }
            Asked::JumpToFile => {
                let hint = "Type a part of the song's name";
                Dialog::new("Jump to file", hint, "Jump", true, palette)
            }
            Asked::Skin => {
                let hint = "The arrows wear a skin as they go; type to find one";
                let mut dialog = Dialog::new("Skin browser", hint, "Done", true, palette);
                dialog.cancel = false;
                dialog
            }
            Asked::SkinMuseum => {
                let hint = "Type to search, Return wears skin, Ctrl+R shuffles";
                let mut dialog = Dialog::new("Winamp Skin Museum", hint, "Wear", true, palette);
                dialog.placeholder = "Search 100,000+ skins…".into();
                dialog.busy = true;
                dialog.status = "Loading Winamp Skin Museum…".into();
                dialog
            }
            Asked::MilkdropPresets => {
                let title = if self.vis_engine() == crate::VisEngine::Avs {
                    "AVS presets"
                } else {
                    "Milkdrop presets"
                };
                let hint = "Type to find, Return loads preset, Ctrl+F toggles favorite";
                Dialog::new(title, hint, "Load", true, palette)
            }
            Asked::Bookmarks => {
                let hint = "Return plays one; Delete, with nothing typed, takes it out";
                Dialog::new("Bookmarks", hint, "Play", true, palette)
            }
            Asked::AddSource => {
                let hint = "Pick a built-in source to add, or see installed plugins";
                Dialog::new("Add a music source", hint, "Add", true, palette)
            }
            Asked::InstallSourceUrl => {
                let hint = "GitHub repo or .zip URL — runs as a program on this computer";
                let mut dialog =
                    Dialog::new("Install a music source", hint, "Install", false, palette);
                dialog.placeholder = "https://github.com/owner/repo".into();
                dialog
            }
            Asked::ConfirmInstallFile | Asked::SignIn => return None,
            Asked::JumpToTime => {
                let player = self.player.borrow();
                let hint = format!(
                    "Minutes and seconds, as in 1:30; the song is {} long",
                    length(player.length_ms().max(0))
                );
                let mut dialog = Dialog::new("Jump to time", &hint, "Jump", false, palette);
                dialog.placeholder = length(player.position_ms().max(1000));
                dialog
            }
        };
        Some(dialog)
    }

    /// Opens the dialog that asks for `asked`, in place of one that is open.
    pub(super) fn ask(&mut self, asked: Asked) {
        let Some(mut dialog) = self.dialog_for(asked) else {
            return;
        };
        let skins = match asked {
            Asked::Skin => self.skins(),
            _ => Vec::new(),
        };
        let preset_files = match asked {
            Asked::MilkdropPresets => {
                self.ensure_presets_loaded();
                self.presets.files().to_vec()
            }
            _ => Vec::new(),
        };
        let sources = match asked {
            Asked::AddSource => self.source_choices(),
            _ => Vec::new(),
        };
        let names: Vec<String> = match asked {
            Asked::JumpToFile => {
                let player = self.player.borrow();
                let named = |entry: &alpaca_player::Entry| {
                    let file = entry.path.file_name().unwrap_or_default().to_string_lossy();
                    format!("{} {file}", entry.title).to_lowercase()
                };
                player.entries().iter().map(named).collect()
            }
            Asked::Skin => skins.iter().map(|skin| skin.to_lowercase()).collect(),
            Asked::MilkdropPresets => preset_files
                .iter()
                .map(|file| super::milkdrop_packs::preset_title(file).to_lowercase())
                .collect(),
            Asked::Bookmarks => self.bookmark_names(),
            Asked::AddSource => sources
                .iter()
                .map(|choice| format!("{} {}", choice.name, choice.aside).to_lowercase())
                .collect(),
            _ => Vec::new(),
        };
        let all: Vec<usize> = (0..names.len()).collect();
        dialog.set_rows(all.len());
        // the skin worn or preset shown is the one chosen at first
        let worn = self.skin_name();
        if let Some(row) = skins.iter().position(|skin| *skin == worn) {
            dialog.choose_row(row);
        }
        if asked == Asked::MilkdropPresets {
            if let Some(cur) = self.presets.current() {
                if let Some(row) = preset_files.iter().position(|p| p == cur) {
                    dialog.choose_row(row);
                }
            }
        }
        // in the middle of the screen the main window is on
        let look = self.panel_look;
        let (w, h) = dialog.pixels(look.scale);
        let (w, h) = (look.points(w), look.points(h));
        let view = self.view;
        let at = (
            view.x + (view.w - w).max(0) / 2,
            view.y + (view.h - h).max(0) / 3,
        );
        self.dialog = Some(DialogWindow {
            asked,
            dialog,
            at,
            canvas: Canvas::new(0, 0),
            shapes: Vec::new(),
            generation: 0,
            changed: Rect::new(0, 0, 0, 0),
            grab: None,
            pressed: false,
            focused: true,
            names,
            found: all,
            skins,
            sources,
            sign_in_source: String::new(),
            sign_in_fields: Vec::new(),
            install_file: None,
            museum: MuseumState::default(),
            preset_files,
            last_row: None,
        });
        self.panel_focus(DIALOG_WINDOW);
        self.dialog_moved = true;
        if asked == Asked::SkinMuseum {
            self.start_museum_fetch("", 0, false, None);
        }
    }

    /// Opens a form dialog asking the listener for `fields` to sign in to source `source_id`.
    pub(super) fn ask_sign_in(
        &mut self,
        source_id: &str,
        source_name: &str,
        fields: &[SourceField],
    ) {
        let palette = self.palette();
        let field_ids: Vec<String> = fields.iter().map(|f| f.id.clone()).collect();
        let inputs: Vec<Input> = fields
            .iter()
            .map(|f| Input::new(&f.label, &f.placeholder, f.secret, &f.value))
            .collect();
        let title = format!("Sign in to {source_name}");
        let dialog = Dialog::form(
            &title,
            "Tab moves between fields",
            "Sign In",
            inputs,
            palette,
        );
        let look = self.panel_look;
        let (w, h) = dialog.pixels(look.scale);
        let (w, h) = (look.points(w), look.points(h));
        let view = self.view;
        let at = (
            view.x + (view.w - w).max(0) / 2,
            view.y + (view.h - h).max(0) / 3,
        );
        self.dialog = Some(DialogWindow {
            asked: Asked::SignIn,
            dialog,
            at,
            canvas: Canvas::new(0, 0),
            shapes: Vec::new(),
            generation: 0,
            changed: Rect::new(0, 0, 0, 0),
            grab: None,
            pressed: false,
            focused: true,
            names: Vec::new(),
            found: Vec::new(),
            skins: Vec::new(),
            sources: Vec::new(),
            sign_in_source: source_id.to_string(),
            sign_in_fields: field_ids,
            install_file: None,
            museum: MuseumState::default(),
            preset_files: Vec::new(),
            last_row: None,
        });
        self.panel_focus(DIALOG_WINDOW);
        self.dialog_moved = true;
    }

    /// Opens a confirmation dialog showing where `archive` comes from and warning that a
    /// plugin runs as a program on this computer before installing it.
    pub(super) fn ask_confirm_install_file(&mut self, archive: &std::path::Path) {
        let palette = self.palette();
        let path_str = archive.to_string_lossy().into_owned();
        let hint = "A plugin runs as a program on this computer.";
        let dialog = Dialog::form(
            "Install music source?",
            hint,
            "Install",
            vec![Input::new("Archive", "", false, &path_str)],
            palette,
        );
        let look = self.panel_look;
        let (w, h) = dialog.pixels(look.scale);
        let (w, h) = (look.points(w), look.points(h));
        let view = self.view;
        let at = (
            view.x + (view.w - w).max(0) / 2,
            view.y + (view.h - h).max(0) / 3,
        );
        self.dialog = Some(DialogWindow {
            asked: Asked::ConfirmInstallFile,
            dialog,
            at,
            canvas: Canvas::new(0, 0),
            shapes: Vec::new(),
            generation: 0,
            changed: Rect::new(0, 0, 0, 0),
            grab: None,
            pressed: false,
            focused: true,
            names: Vec::new(),
            found: Vec::new(),
            skins: Vec::new(),
            sources: Vec::new(),
            sign_in_source: String::new(),
            sign_in_fields: Vec::new(),
            install_file: Some(archive.to_path_buf()),
            museum: MuseumState::default(),
            preset_files: Vec::new(),
            last_row: None,
        });
        self.panel_focus(DIALOG_WINDOW);
        self.dialog_moved = true;
    }

    /// Starts a background Winamp Skin Museum fetch for `query` at `offset`.
    fn start_museum_fetch(&mut self, query: &str, offset: u32, append: bool, seed: Option<u32>) {
        let Some(window) = self
            .dialog
            .as_mut()
            .filter(|w| w.asked == Asked::SkinMuseum)
        else {
            return;
        };
        window.museum.seq = window.museum.seq.wrapping_add(1);
        let seq = window.museum.seq;
        window.museum.pending = None;
        window.museum.seed = seed;
        window.dialog.busy = true;
        window.dialog.status = if query.is_empty() {
            if append {
                "Loading more skins…".into()
            } else if seed.is_some() {
                "Shuffling skins…".into()
            } else {
                "Loading Winamp Skin Museum…".into()
            }
        } else {
            format!("Searching for \"{query}\"…")
        };
        let query_arg = query.to_string();
        self.accounts.start("", move || {
            let result = skin_museum::fetch_page(
                (!query_arg.is_empty()).then_some(query_arg.as_str()),
                offset,
                MUSEUM_PAGE_SIZE,
                seed,
            );
            News::MuseumPage {
                seq,
                append,
                query: query_arg,
                result,
            }
        });
    }

    /// Updates the Winamp Skin Museum dialog when a browse or search request completes.
    pub(super) fn finish_museum_page(
        &mut self,
        seq: u64,
        append: bool,
        query: String,
        result: Result<MuseumPage, String>,
    ) {
        let Some(window) = self
            .dialog
            .as_mut()
            .filter(|w| w.asked == Asked::SkinMuseum && w.museum.seq == seq)
        else {
            return;
        };
        window.dialog.busy = false;
        match result {
            Ok(page) => {
                window.museum.query = query;
                window.museum.more = page.more;
                window.museum.offset = page.offset.saturating_add(page.items.len() as u32);
                if append {
                    window.museum.items.extend(page.items);
                } else {
                    window.museum.items = page.items;
                }
                let rows = window.museum.items.len() + usize::from(window.museum.more);
                window.dialog.set_rows(rows);
                window.dialog.status = if window.museum.items.is_empty() {
                    "No skins found".into()
                } else if window.museum.query.is_empty() {
                    format!(
                        "Showing {} of {} skins",
                        window.museum.items.len(),
                        page.total
                    )
                } else {
                    format!(
                        "{} skins matching \"{}\"",
                        window.museum.items.len(),
                        window.museum.query
                    )
                };
            }
            Err(why) => {
                window.dialog.status = why;
            }
        }
    }

    /// Wears a skin downloaded from the Winamp Skin Museum and refreshes menus and panels.
    pub(super) fn finish_museum_install(
        &mut self,
        name: &str,
        result: Result<std::path::PathBuf, String>,
    ) {
        let status = match result {
            Ok(path) => {
                if self.wear(&path) {
                    self.request(Request::Menu);
                    self.panels_stale = true;
                    format!("Wearing {name}")
                } else {
                    format!("Could not open {name}")
                }
            }
            Err(why) => why,
        };
        if let Some(window) = self
            .dialog
            .as_mut()
            .filter(|w| w.asked == Asked::SkinMuseum)
        {
            window.dialog.busy = false;
            window.dialog.status = status;
        }
    }

    /// Handles Return / Wear inside the Winamp Skin Museum dialog without closing it.
    fn museum_submit(&mut self) {
        let action = self.dialog.as_ref().and_then(|w| {
            if w.asked != Asked::SkinMuseum {
                return None;
            }
            let typed = w.dialog.field.text().trim().to_string();
            if w.museum.pending.is_some() || typed != w.museum.query {
                return Some((Some(typed), None, false));
            }
            let row = w.dialog.chosen()?;
            if row == w.museum.items.len() && w.museum.more {
                return Some((None, None, true));
            }
            w.museum
                .items
                .get(row)
                .cloned()
                .map(|skin| (None, Some(skin), false))
        });
        let Some((new_query, skin, load_more)) = action else {
            return;
        };
        if let Some(query) = new_query {
            self.start_museum_fetch(&query, 0, false, None);
            return;
        }
        if load_more {
            let (query, offset, seed) = self.dialog.as_ref().map_or_else(
                || (String::new(), 0, None),
                |w| (w.museum.query.clone(), w.museum.offset, w.museum.seed),
            );
            self.start_museum_fetch(&query, offset, true, seed);
            return;
        }
        let Some(skin) = skin else {
            return;
        };
        let Some(dir) = self.skins_folder() else {
            if let Some(w) = self.dialog.as_mut() {
                w.dialog.status = "No Skins folder on this system".into();
            }
            return;
        };
        let local = dir.join(skin_museum::safe_skin_filename(&skin.filename, &skin.md5));
        if local.is_file() {
            if self.wear(&local) {
                self.request(Request::Menu);
                self.panels_stale = true;
                if let Some(w) = self.dialog.as_mut() {
                    w.dialog.status = format!("Wearing {}", skin.display_name);
                }
            }
            return;
        }
        if let Some(w) = self.dialog.as_mut() {
            w.dialog.busy = true;
            w.dialog.status = format!("Downloading {}…", skin.display_name);
        }
        let name = skin.display_name.clone();
        self.accounts.start("", move || {
            let result = skin_museum::download_skin(&dir, &skin);
            News::MuseumInstalled { name, result }
        });
    }

    /// Shuffles the Winamp Skin Museum catalog with a fresh random seed.
    fn museum_shuffle(&mut self) -> bool {
        let Some(window) = self
            .dialog
            .as_mut()
            .filter(|w| w.asked == Asked::SkinMuseum)
        else {
            return false;
        };
        window.dialog.field = Field::default();
        let seed = ((any_number() as u32) ^ 0x9E37_79B9).max(1);
        self.start_museum_fetch("", 0, false, Some(seed));
        true
    }

    /// Toggles the favorite star on the highlighted preset in the Milkdrop preset browser.
    fn toggle_dialog_preset_favorite(&mut self) -> bool {
        let chosen = self.dialog.as_ref().and_then(|w| {
            if w.asked != Asked::MilkdropPresets {
                return None;
            }
            let row = w.dialog.chosen()?;
            let idx = *w.found.get(row)?;
            w.preset_files.get(idx).cloned()
        });
        let Some(path) = chosen else {
            return false;
        };
        let starred = self.toggle_favorite_preset(&path);
        let title = super::milkdrop_packs::preset_title(&path);
        if let Some(w) = self.dialog.as_mut() {
            w.dialog.status = if starred {
                format!("Starred {title}")
            } else {
                format!("Unstarred {title}")
            };
        }
        true
    }

    /// Updates or closes the sign-in form dialog when source `source_id`'s sign-in finishes.
    pub(super) fn finish_sign_in_dialog(
        &mut self,
        source_id: &str,
        done: &Result<(), String>,
        stopped: bool,
    ) {
        let matches = self
            .dialog
            .as_ref()
            .is_some_and(|w| w.asked == Asked::SignIn && w.sign_in_source == source_id);
        if !matches {
            return;
        }
        match done {
            Ok(()) => self.close_dialog(),
            Err(_) if stopped => self.close_dialog(),
            Err(why) => {
                if let Some(window) = self.dialog.as_mut() {
                    window.dialog.busy = false;
                    window.dialog.status.clone_from(why);
                }
            }
        }
    }

    /// Whether the dialog is open.
    pub fn dialog_shown(&self) -> bool {
        self.dialog.is_some()
    }

    /// Closes the dialog without an answer.
    pub fn close_dialog(&mut self) {
        if self.dialog.take().is_some() {
            self.dialog_moved = true;
        }
    }

    /// Whether what is typed in window `window` goes into a field: a shell then hands
    /// typed text to [`App::type_text`] before it names a key.
    pub fn takes_text(&self, window: u32) -> bool {
        (window == DIALOG_WINDOW && self.dialog.is_some())
            || (window == super::LIBRARY_WINDOW && self.library_shown())
            || self.info_takes_text(window)
            || self.settings_takes_text(window)
    }

    /// The listener typed `text` in window `window`, or pasted it. False when the window
    /// has no field for it.
    pub fn type_text(&mut self, window: u32, text: &str) -> bool {
        if !self.takes_text(window) {
            return false;
        }
        if window == super::INFO_WINDOW {
            return self.info_type_text(text);
        }
        if window == super::LIBRARY_WINDOW {
            return self.library_typed(text);
        }
        if window == super::PREFERENCES_WINDOW {
            return self.settings_type_text(text);
        }
        let outcome = self
            .dialog
            .as_mut()
            .map_or(Outcome::Nothing, |window| window.dialog.typed(text));
        self.dialog_did(outcome);
        true
    }

    /// The text selected in the dialog's field, for a shell to copy; empty for none or
    /// when a secret (password) field has focus.
    pub fn selected_text(&self) -> String {
        let dialogs = self.dialog.as_ref().map(|window| {
            if window.dialog.active_secret() {
                String::new()
            } else {
                window.dialog.active_field().selected().to_string()
            }
        });
        dialogs
            .or_else(|| self.info_selected_text())
            .or_else(|| self.library_selected())
            .or_else(|| self.settings_selected_text())
            .unwrap_or_default()
    }

    /// Does what an answer of the dialog asks for.
    fn dialog_did(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Nothing => {}
            // in the skins, the one chosen is worn as the listener goes through them
            Outcome::Changed => {
                if let Some(skin) = self.skin_chosen() {
                    self.wear_named(&skin);
                }
            }
            Outcome::Typed => {
                if let Some(window) = self.dialog.as_mut() {
                    if window.asked == Asked::SkinMuseum {
                        let query = window.dialog.field.text().trim().to_string();
                        window.museum.pending = Some((query, Instant::now()));
                    } else if !window.names.is_empty() {
                        window.found = found(&window.names, window.dialog.field.text());
                        window.dialog.set_rows(window.found.len());
                    }
                }
            }
            Outcome::Cancel => {
                let was_signing = self
                    .dialog
                    .as_ref()
                    .is_some_and(|w| w.asked == Asked::SignIn && w.dialog.busy);
                self.close_dialog();
                if was_signing {
                    self.cancel_sign_in();
                }
            }
            Outcome::Done => {
                if self
                    .dialog
                    .as_ref()
                    .is_some_and(|w| w.asked == Asked::SkinMuseum)
                {
                    self.museum_submit();
                    return;
                }
                if self
                    .dialog
                    .as_ref()
                    .is_some_and(|w| w.asked == Asked::SignIn)
                {
                    let submitted = self.dialog.as_mut().map(|window| {
                        window.dialog.busy = true;
                        window.dialog.status = "Signing in…".into();
                        let pairs: Vec<(String, String)> = window
                            .sign_in_fields
                            .iter()
                            .cloned()
                            .zip(window.dialog.values())
                            .collect();
                        (window.sign_in_source.clone(), pairs)
                    });
                    if let Some((source_id, pairs)) = submitted {
                        self.submit_sign_in(&source_id, pairs);
                    }
                    return;
                }
                let Some(window) = self.dialog.take() else {
                    return;
                };
                self.dialog_moved = true;
                self.finish_dialog(window);
            }
        }
    }

    /// Applies the accepted answer of a closed dialog `window`.
    fn finish_dialog(&mut self, window: DialogWindow) {
        let typed = window.dialog.field.text().trim().to_string();
        match window.asked {
            Asked::Url => self.add_url(&typed),
            Asked::JumpToFile => {
                let row = window.dialog.chosen().and_then(|row| window.found.get(row));
                if let Some(index) = row {
                    self.player.borrow_mut().play_index(*index);
                }
            }
            Asked::JumpToTime => {
                if let Some(ms) = time_typed(&typed) {
                    self.player.borrow_mut().seek_to(ms);
                }
            }
            Asked::Skin => {
                let row = window.dialog.chosen().and_then(|row| window.found.get(row));
                if let Some(skin) = row.and_then(|index| window.skins.get(*index)) {
                    self.wear_named(&skin.clone());
                }
            }
            Asked::MilkdropPresets => {
                let row = window.dialog.chosen().and_then(|row| window.found.get(row));
                if let Some(path) = row.and_then(|index| window.preset_files.get(*index)) {
                    if self.presets.select_path(path) {
                        if self.vis_running() {
                            self.show_preset(true);
                        } else {
                            self.toggle_visualizer();
                        }
                    }
                }
            }
            Asked::Bookmarks => {
                let row = window.dialog.chosen().and_then(|row| window.found.get(row));
                if let Some(index) = row {
                    self.play_bookmark(*index);
                }
            }
            Asked::AddSource => {
                let row = window.dialog.chosen().and_then(|row| window.found.get(row));
                if let Some(choice) = row.and_then(|index| window.sources.get(*index)) {
                    if choice.addable && self.add_builtin_source(&choice.id) {
                        self.sign_in(&choice.id);
                    }
                }
            }
            Asked::InstallSourceUrl => {
                if !typed.is_empty() {
                    self.start_install_source_github(&typed);
                }
            }
            Asked::ConfirmInstallFile => {
                if let Some(path) = window.install_file {
                    self.install_source_from_file(&path);
                }
            }
            Asked::SignIn | Asked::SkinMuseum => {}
        }
    }

    /// Every bookmark as the list of bookmarks is searched: its title and where it is, in
    /// small letters.
    fn bookmark_names(&self) -> Vec<String> {
        let named = |kept: &super::Bookmark| format!("{} {}", kept.title, kept.location);
        self.bookmarks()
            .iter()
            .map(|kept| named(kept).to_lowercase())
            .collect()
    }

    /// Takes the bookmark chosen in the list of bookmarks out, when nothing is typed: with
    /// text in the field, Delete is the field's. True when a bookmark went.
    fn delete_bookmark_chosen(&mut self) -> bool {
        let chosen = self.dialog.as_ref().and_then(|window| {
            let idle = window.asked == Asked::Bookmarks && window.dialog.field.text().is_empty();
            let row = window.dialog.chosen().filter(|_| idle)?;
            Some((row, *window.found.get(row)?))
        });
        let Some((row, index)) = chosen else {
            return false;
        };
        self.remove_bookmark(index);
        let names = self.bookmark_names();
        if let Some(window) = self.dialog.as_mut() {
            window.found = (0..names.len()).collect();
            window.names = names;
            window.dialog.set_rows(window.found.len());
            window.dialog.choose_row(row);
        }
        true
    }

    /// The skin chosen in the list of skins, by its file's name, while that dialog is open.
    fn skin_chosen(&self) -> Option<String> {
        let window = self.dialog.as_ref().filter(|w| w.asked == Asked::Skin)?;
        let index = window.found.get(window.dialog.chosen()?)?;
        window.skins.get(*index).cloned()
    }

    /// Wears the skin the menu offers as `name`, unless it is the one worn.
    fn wear_named(&mut self, name: &str) {
        if name == self.skin_name() {
            return;
        }
        if let Some(file) = self.skin_file(name) {
            self.wear(&file);
        }
    }

    /// Adds the radio stream at `address` to the playlist, and plays it when the list was
    /// empty. Anything that is no such address is left out.
    pub(super) fn add_url(&mut self, address: &str) {
        let address = address.trim();
        if !is_url(address) {
            return;
        }
        let was_empty = self.player.borrow().entries().is_empty();
        if self.add(&[address.to_string()]) > 0 && was_empty {
            self.player.borrow_mut().play_index(0);
        }
    }

    /// Draws the dialog again where what it shows changed. Says what changed, as
    /// [`Skin::step`](alpaca_skin::Skin::step) does.
    pub(super) fn step_dialog(&mut self) -> u32 {
        let mut flags = 0;
        if std::mem::take(&mut self.dialog_moved) {
            flags |= skin::MOVED;
        }
        let due_museum = self.dialog.as_ref().and_then(|w| {
            if w.asked != Asked::SkinMuseum {
                return None;
            }
            let (query, at) = w.museum.pending.as_ref()?;
            (at.elapsed() >= MUSEUM_DEBOUNCE).then(|| query.clone())
        });
        if let Some(query) = due_museum {
            self.start_museum_fetch(&query, 0, false, None);
        }
        let Some(mut window) = self.dialog.take() else {
            return flags;
        };
        window.dialog.palette = self.palette();
        let scale = self.panel_look.scale;
        let active = self.active && window.focused;
        let mut fonts = match self.ui_fonts.take() {
            Some(fonts) => fonts,
            None => self.ui_fonts(),
        };
        let (w, h) = window.dialog.pixels(scale);
        let shapes = self.dialog_shapes(&mut window, &mut fonts, active, scale);
        let whole = window.canvas.w != w || window.canvas.h != h || window.generation == 0;
        if whole {
            window.canvas = Canvas::new(w, h);
            flags |= skin::MOVED;
        }
        let part = if whole {
            None
        } else {
            damage(&window.shapes, &shapes)
        };
        let all = Rect::new(0, 0, w, h);
        let changed = match part {
            Some(part) if part.width <= 0 || part.height <= 0 => None,
            Some(part) => Some(part.cut_to(&all)),
            None => Some(all),
        };
        if let Some(changed) = changed {
            draw(&mut window.canvas, &mut fonts, &shapes, Some(changed));
            window.shapes = shapes;
            window.generation += 1;
            window.changed = changed;
            flags |= skin::DRAWN;
        }
        self.ui_fonts = Some(fonts);
        self.dialog = Some(window);
        flags
    }

    /// Renders the vector shapes for `window`'s dialog list and controls.
    fn dialog_shapes(
        &self,
        window: &mut DialogWindow,
        fonts: &mut alpaca_ui::text::UiFonts,
        active: bool,
        scale: f32,
    ) -> Vec<Shape> {
        let player = self.player.borrow();
        let entries = player.entries();
        let (found, skins) = (&window.found, &window.skins);
        let song = |row: usize| {
            let entry = found
                .get(row)
                .and_then(|index| Some((index, entries.get(*index)?)));
            entry.map_or(Entry::default(), |(index, entry)| Entry {
                text: format!("{}. {}", index + 1, entry.title),
                aside: length(entry.info.length_ms),
            })
        };
        let skin = |row: usize| {
            let file = found.get(row).and_then(|index| skins.get(*index));
            file.map_or(Entry::default(), |file| {
                let (name, kind) = file.rsplit_once('.').unwrap_or((file, ""));
                let modern = kind.eq_ignore_ascii_case("wal");
                Entry {
                    text: name.to_string(),
                    aside: if modern { "modern" } else { "classic" }.to_string(),
                }
            })
        };
        let bookmarks = &self.bookmarks;
        let bookmark = |row: usize| {
            let kept = found.get(row).and_then(|index| bookmarks.get(*index));
            kept.map_or(Entry::default(), |kept| Entry {
                text: kept.title.clone(),
                aside: String::new(),
            })
        };
        let sources = &window.sources;
        let source = |row: usize| {
            let choice = found.get(row).and_then(|index| sources.get(*index));
            choice.map_or(Entry::default(), |choice| Entry {
                text: choice.name.clone(),
                aside: choice.aside.clone(),
            })
        };
        let skins_dir = self.skins_folder();
        let museum_items = &window.museum.items;
        let museum_more = window.museum.more;
        let museum = |row: usize| {
            if row == museum_items.len() && museum_more {
                return Entry {
                    text: "Load more skins…".into(),
                    aside: "next page".into(),
                };
            }
            museum_items.get(row).map_or(Entry::default(), |item| {
                let installed = skins_dir.as_ref().is_some_and(|dir| {
                    dir.join(skin_museum::safe_skin_filename(&item.filename, &item.md5))
                        .is_file()
                });
                Entry {
                    text: item.display_name.clone(),
                    aside: if installed { "installed" } else { "museum" }.into(),
                }
            })
        };
        let favs = if window.asked == Asked::MilkdropPresets {
            self.milkdrop_favorites()
        } else {
            Vec::new()
        };
        let preset_files = &window.preset_files;
        let milkdrop_preset = |row: usize| {
            let file = found.get(row).and_then(|index| preset_files.get(*index));
            file.map_or(Entry::default(), |file| {
                let starred = favs.iter().any(|p| p == file);
                Entry {
                    text: super::milkdrop_packs::preset_title(file),
                    aside: if starred { "★" } else { "" }.into(),
                }
            })
        };
        let row: &dyn Fn(usize) -> Entry = match window.asked {
            Asked::Skin => &skin,
            Asked::SkinMuseum => &museum,
            Asked::MilkdropPresets => &milkdrop_preset,
            Asked::Bookmarks => &bookmark,
            Asked::AddSource => &source,
            _ => &song,
        };
        window.dialog.draw(fonts, active, scale, row)
    }

    /// The dialog as a window for the shell: its id, its frame, its pixels.
    pub(super) fn dialog_view(&self) -> Option<super::View<'_>> {
        let window = self
            .dialog
            .as_ref()
            .filter(|window| window.generation > 0)?;
        let look = self.panel_look;
        Some(super::View {
            id: DIALOG_WINDOW,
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
        })
    }

    /// Translates the open dialog window by `(dx, dy)` points.
    pub(super) fn move_dialog_by(&mut self, dx: i32, dy: i32) {
        if let Some(window) = self.dialog.as_mut() {
            window.at.0 += dx;
            window.at.1 += dy;
        }
    }

    // the mouse and the keys on the dialog; each says whether the dialog took it

    /// The point `x`, `y` of the viewport, in layout pixels, in the dialog's units; `None`
    /// when the dialog is not there.
    fn dialog_local(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        let window = self.dialog.as_ref()?;
        let (x, y) = self.point(x, y);
        let look = self.panel_look;
        let frame = Area::new(
            window.at.0,
            window.at.1,
            look.points(window.canvas.w),
            look.points(window.canvas.h),
        );
        let inside = x >= frame.x && x < frame.x + frame.w && y >= frame.y && y < frame.y + frame.h;
        inside.then(|| (look.units(x - frame.x), look.units(y - frame.y)))
    }

    /// Whether the dialog is at `x`, `y` on the viewport, in layout pixels.
    pub(super) fn dialog_at(&self, x: i32, y: i32) -> bool {
        self.dialog_local(x, y).is_some()
    }

    pub(super) fn dialog_down(&mut self, x: i32, y: i32) -> bool {
        let Some(local) = self.dialog_local(x, y) else {
            if let Some(window) = self.dialog.as_mut() {
                window.focused = false;
            }
            return false;
        };
        let point = self.point(x, y);
        let scale = self.panel_look.scale;
        let mut fonts = match self.ui_fonts.take() {
            Some(fonts) => fonts,
            None => self.ui_fonts(),
        };
        if let Some(window) = self.dialog.as_mut() {
            window.focused = true;
            window.pressed = true;
            if window.dialog.press(&mut fonts, local.0, local.1, scale) == Some(Spot::Title) {
                window.grab = Some((point.0 - window.at.0, point.1 - window.at.1));
            }
        }
        self.ui_fonts = Some(fonts);
        self.panel_focus(DIALOG_WINDOW);
        true
    }

    pub(super) fn dialog_move(&mut self, x: i32, y: i32) -> bool {
        if !self.dialog.as_ref().is_some_and(|window| window.pressed) {
            return false;
        }
        let point = self.point(x, y);
        let (look, view) = (self.panel_look, self.view);
        let mut fonts = match self.ui_fonts.take() {
            Some(fonts) => fonts,
            None => self.ui_fonts(),
        };
        let mut moved = false;
        if let Some(window) = self.dialog.as_mut() {
            if let Some((gx, gy)) = window.grab {
                // its top stays where a screen shows it
                let w = look.points(window.canvas.w);
                let at = (
                    (point.0 - gx).clamp(view.x + 40 - w, view.x + view.w - 40),
                    (point.1 - gy).clamp(view.y, view.y + view.h - 16),
                );
                moved = at != window.at;
                window.at = at;
            } else {
                let local = (
                    look.units(point.0 - window.at.0),
                    look.units(point.1 - window.at.1),
                );
                window.dialog.drag(&mut fonts, local.0, local.1, look.scale);
            }
        }
        self.ui_fonts = Some(fonts);
        self.dialog_moved |= moved;
        true
    }

    pub(super) fn dialog_up(&mut self, x: i32, y: i32) -> bool {
        let point = self.point(x, y);
        let look = self.panel_look;
        let Some(window) = self.dialog.as_mut().filter(|window| window.pressed) else {
            return false;
        };
        window.pressed = false;
        window.grab = None;
        let local = (
            look.units(point.0 - window.at.0),
            look.units(point.1 - window.at.1),
        );
        // a row pressed twice in a short while is taken, as by a double click
        let row = match window.dialog.spot(local.0, local.1) {
            Some(Spot::Row(row)) => Some(row),
            _ => None,
        };
        let again = match (row, window.last_row) {
            (Some(row), Some((last, when))) => row == last && when.elapsed() <= TWICE,
            _ => false,
        };
        window.last_row = row.map(|row| (row, Instant::now()));
        let outcome = window.dialog.release(local.0, local.1, again);
        self.dialog_did(outcome);
        true
    }

    pub(super) fn dialog_hover(&mut self, x: i32, y: i32) -> bool {
        let local = self.dialog_local(x, y);
        if let Some(window) = self.dialog.as_mut() {
            match local {
                Some((x, y)) => window.dialog.hover(x, y),
                None => window.dialog.leave(),
            };
        }
        local.is_some()
    }

    pub(super) fn dialog_leave(&mut self) {
        if let Some(window) = self.dialog.as_mut() {
            window.dialog.leave();
        }
    }

    /// The wheel turned over the dialog: its list moves. True when the dialog is under `at`.
    pub(super) fn dialog_wheel(&mut self, at: (i32, i32), delta: f32, precise: bool) -> bool {
        if self.dialog_local(at.0, at.1).is_none() {
            return false;
        }
        // up is towards the list's start; a trackpad's points are a row every 24
        let rows = if precise {
            -delta / 24.0
        } else {
            -delta * ROWS_A_NOTCH
        };
        let whole = rows.round() as i32;
        if let Some(window) = self.dialog.as_mut().filter(|_| whole != 0) {
            window.dialog.wheel(whole);
        }
        true
    }

    /// The keys go to window `window` now: the dialog shows whether that is itself.
    pub(super) fn dialog_focus(&mut self, window: u32) -> bool {
        if let Some(dialog) = self.dialog.as_mut() {
            dialog.focused = window == DIALOG_WINDOW;
        }
        window == DIALOG_WINDOW
    }

    /// A key pressed in window `window`. True when the window is the dialog, which takes
    /// every key while it has them.
    pub(super) fn dialog_key(&mut self, window: u32, key: &str) -> bool {
        if window != DIALOG_WINDOW {
            return false;
        }
        if key == "delete" && self.delete_bookmark_chosen() {
            return true;
        }
        if key == "ctrl+r" && self.museum_shuffle() {
            return true;
        }
        if key == "ctrl+f" && self.toggle_dialog_preset_favorite() {
            return true;
        }
        let outcome = self
            .dialog
            .as_mut()
            .map_or(Outcome::Nothing, |window| window.dialog.key(key));
        self.dialog_did(outcome);
        true
    }
}
