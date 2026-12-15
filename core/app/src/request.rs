// SPDX-License-Identifier: GPL-3.0-or-later

//! What goes between the app and its shell: the commands' numbers, the menus, what the
//! listener is asked to pick, and what the app asks the shell to do.

use std::path::PathBuf;

/// The numbers of the app's commands, as a menu item carries them.
pub mod command {
    /// Let the listener pick songs to play in place of the playlist.
    pub const OPEN_FILES: i32 = 1;
    /// Let the listener pick songs to add to the playlist.
    pub const ADD_FILES: i32 = 2;
    /// Ask for the address of a radio stream to add.
    pub const ADD_URL: i32 = 3;
    /// Let the listener pick a skin to wear.
    pub const OPEN_SKIN: i32 = 4;
    /// Let the listener pick folders of songs to add.
    pub const ADD_FOLDER: i32 = 5;
    /// Let the listener pick a playlist file to play.
    pub const LOAD_LIST: i32 = 6;
    /// Let the listener say where to write the playlist.
    pub const SAVE_LIST: i32 = 7;
    /// The song before.
    pub const PREVIOUS: i32 = 10;
    /// Play.
    pub const PLAY: i32 = 11;
    /// Pause, or go on.
    pub const PAUSE: i32 = 12;
    /// Stop.
    pub const STOP: i32 = 13;
    /// The next song.
    pub const NEXT: i32 = 14;
    /// Double size, or back to single.
    pub const DOUBLE_SIZE: i32 = 20;
    /// Stay above other apps' windows, or not.
    pub const ON_TOP: i32 = 21;
    /// Show the Effects window.
    pub const EFFECTS: i32 = 22;
    /// Show the visualizer, or stop it: in the skin's visualizer window when it has one, else in
    /// the Milkdrop window.
    pub const VISUALIZER: i32 = 23;
    /// Open the Milkdrop window, or close it.
    pub const MILKDROP_WINDOW: i32 = 29;
    /// Select `MilkDrop` as the active visualization plug-in.
    pub const VIS_PLUGIN_MILKDROP: i32 = 94;
    /// Select Advanced Visualization Studio (AVS) as the active visualization plug-in.
    pub const VIS_PLUGIN_AVS: i32 = 95;
    /// Open or close the AVS visualizer window (activating AVS if needed).
    pub const AVS_WINDOW: i32 = 96;
    /// Toggle random preset picking for AVS.
    pub const AVS_RANDOM_PRESETS: i32 = 97;
    /// Browse AVS presets in a searchable list.
    pub const AVS_PRESETS: i32 = 98;
    /// Choose a custom folder of AVS presets.
    pub const AVS_CHOOSE_PRESETS: i32 = 99;
    /// Import an AVS preset pack (`.zip`) or standalone `.avs` file.
    pub const AVS_IMPORT_PACK: i32 = 1001;
    /// Pick the preset after a stay at random, or the next by name.
    pub const RANDOM_PRESETS: i32 = 63;
    /// Let the listener pick the folder of Milkdrop presets.
    pub const CHOOSE_PRESETS: i32 = 24;
    /// Show who made the app.
    pub const ABOUT: i32 = 25;
    /// End the app.
    pub const QUIT: i32 = 26;
    /// Take the app's windows out of sight.
    pub const HIDE: i32 = 27;
    /// Show the Preferences window.
    pub const PREFERENCES: i32 = 28;
    /// Pick the next song at random, or not.
    pub const SHUFFLE: i32 = 30;
    /// Start the list over after its last song, or not.
    pub const REPEAT: i32 = 31;
    /// Show the time left of the song.
    pub const TIME_REMAINING: i32 = 32;
    /// Show the time played of the song.
    pub const TIME_ELAPSED: i32 = 33;
    /// Take the selected entries out of the playlist.
    pub const REMOVE_SELECTED: i32 = 40;
    /// Keep only the selected entries.
    pub const CROP: i32 = 41;
    /// Empty the playlist.
    pub const CLEAR: i32 = 42;
    /// Take out the entries whose file is gone.
    pub const REMOVE_DEAD: i32 = 43;
    /// Take out the entries that name a file an earlier entry names.
    pub const REMOVE_DUPLICATES: i32 = 44;
    /// Select every entry.
    pub const SELECT_ALL: i32 = 45;
    /// Select no entry.
    pub const SELECT_NONE: i32 = 46;
    /// Select what is not selected, and the other way round.
    pub const SELECT_INVERT: i32 = 47;
    /// Sort the playlist by title.
    pub const SORT_TITLE: i32 = 48;
    /// Sort the playlist by file name.
    pub const SORT_FILENAME: i32 = 49;
    /// Sort the playlist by path and file name.
    pub const SORT_PATH: i32 = 50;
    /// Turn the playlist round.
    pub const REVERSE: i32 = 51;
    /// Put the playlist in a random order.
    pub const RANDOMIZE: i32 = 52;
    /// Show what is known of a file: the first selected entry's, or the current song's.
    pub const FILE_INFO: i32 = 53;
    /// Let the listener say where to write the playlist as a web page.
    pub const HTML_LIST: i32 = 54;
    /// Read the selected files again: their tags and length as they are now.
    pub const REREAD: i32 = 55;
    /// Play the first selected entry.
    pub const PLAY_SELECTED: i32 = 56;
    /// Show the first selected entry's file in its folder.
    pub const REVEAL: i32 = 57;
    /// The classic visualizer as a spectrum analyzer.
    pub const VIS_ANALYZER: i32 = 60;
    /// The classic visualizer as an oscilloscope.
    pub const VIS_SCOPE: i32 = 61;
    /// The classic visualizer off.
    pub const VIS_OFF: i32 = 62;
    /// Back five seconds in the song.
    pub const BACK_5: i32 = 70;
    /// On five seconds in the song.
    pub const FORWARD_5: i32 = 71;
    /// The first song of the list.
    pub const START_OF_LIST: i32 = 72;
    /// The last song of the list.
    pub const END_OF_LIST: i32 = 73;
    /// Ten songs back in the list.
    pub const TRACKS_BACK: i32 = 74;
    /// Ten songs on in the list.
    pub const TRACKS_FORWARD: i32 = 75;
    /// Stop when the song that plays is over, or not after all.
    pub const STOP_AFTER_CURRENT: i32 = 76;
    /// Stop, the sound fading out first.
    pub const STOP_FADE: i32 = 77;
    /// Show the playlist's window, or close it.
    pub const PLAYLIST_EDITOR: i32 = 78;
    /// Show the equalizer's window, or close it.
    pub const EQUALIZER: i32 = 79;
    /// Show the time left where the time played shows, and the other way round.
    pub const TIME_TOGGLE: i32 = 80;
    /// Ask for a song of the playlist by a part of its name, and play it.
    pub const JUMP_TO_FILE: i32 = 81;
    /// Ask for a time in the song, and go there.
    pub const JUMP_TO_TIME: i32 = 82;
    /// Show the skins in a list, to look through and wear one.
    pub const SKIN_BROWSER: i32 = 83;
    /// Browse and download skins from the online Winamp Skin Museum.
    pub const SKIN_MUSEUM: i32 = 90;
    /// Browse and select Milkdrop presets in a searchable list.
    pub const MILKDROP_PRESETS: i32 = 91;
    /// Import a Milkdrop preset pack (`.zip`) or standalone `.milk` file.
    pub const IMPORT_PRESET_PACK: i32 = 92;
    /// Bookmark the first selected entry, or the song that plays.
    pub const BOOKMARK_ADD: i32 = 84;
    /// Show the bookmarks in a list, to play one or take one out.
    pub const BOOKMARKS_EDIT: i32 = 85;
    /// Show the Media Library's window, or close it.
    pub const LIBRARY: i32 = 86;
    /// Play what is picked in the Media Library's window: its tracks, or every track of
    /// the artist, album, folder, genre, playlist or place picked.
    pub const LIBRARY_PLAY: i32 = 87;
    /// Add the same to the playlist.
    pub const LIBRARY_ENQUEUE: i32 = 88;
    /// Show the folder the library's track picked lies in, where it is a file.
    pub const LIBRARY_REVEAL: i32 = 89;
    /// Open File Info for the track picked in the Media Library.
    pub const LIBRARY_INFO: i32 = 93;
    /// Clear the rating of the track picked in the Media Library.
    pub const LIBRARY_RATE_CLEAR: i32 = 110;
    /// Rate the track picked in the Media Library 1 star.
    pub const LIBRARY_RATE_1: i32 = 111;
    /// Rate the track picked in the Media Library 2 stars.
    pub const LIBRARY_RATE_2: i32 = 112;
    /// Rate the track picked in the Media Library 3 stars.
    pub const LIBRARY_RATE_3: i32 = 113;
    /// Rate the track picked in the Media Library 4 stars.
    pub const LIBRARY_RATE_4: i32 = 114;
    /// Rate the track picked in the Media Library 5 stars.
    pub const LIBRARY_RATE_5: i32 = 115;
    /// Play everything the first music source has, and one more for each source after it.
    pub const SOURCE: i32 = 400;
    /// How many sources have a number.
    pub const SOURCES: usize = 50;
    /// Play the first bookmark, and one more for each bookmark after it.
    pub const BOOKMARK: i32 = 500;
    /// How many bookmarks have a number: the menu lists that many.
    pub const BOOKMARKS: usize = 100;
    /// Opacity 100 %, and one more for every 10 % less, down to 40 %.
    pub const OPACITY: i32 = 100;
    /// The first skin the menu offers, and one more for each after it: those that come with
    /// the app by name, then the listener's own by name.
    pub const SKIN: i32 = 200;
    /// How many skins have a number.
    pub const SKINS: usize = 100;
    /// The equalizer set flat, and one more for each factory preset.
    pub const EQ_PRESET: i32 = 300;
    /// The first color theme of the active skin, and one more for each after it.
    pub const COLOR_THEME: i32 = 600;
    /// How many color themes have a number.
    pub const COLOR_THEMES: usize = 100;
    /// The first toggleable option defined by the active skin, and one more for each after it.
    pub const SKIN_OPTION: i32 = 700;
    /// How many skin options have a number.
    pub const SKIN_OPTIONS: usize = 200;
    /// Hand off current playback to the first discovered LAN device, and one more for each peer.
    pub const HANDOFF: i32 = 900;
    /// How many LAN handoff peers have a number.
    pub const HANDOFFS: usize = 50;
}

/// One of the app's menus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    /// The menu bar: its top level is the bar's menus.
    Bar = 0,
    /// The same commands as one popup list, for the skin's menu button.
    Popup = 1,
    /// The equalizer's factory presets, for the equalizer window's Presets button.
    Equalizer = 2,
    /// The options: preferences, skins, the time shown, the size, shuffle and repeat.
    Options = 3,
    /// What the visualizer shows.
    Visualization = 4,
    /// A playlist's Add button.
    PlaylistAdd = 5,
    /// A playlist's Remove button.
    PlaylistRemove = 6,
    /// A playlist's Select button.
    PlaylistSelect = 7,
    /// A playlist's Misc button.
    PlaylistMisc = 8,
    /// A playlist's List button.
    PlaylistList = 9,
    /// A right click on a row of the playlist.
    PlaylistRow = 10,
    /// The ways to sort the playlist.
    Sort = 11,
    /// The playlist's less common removals: dead files and duplicates.
    RemoveMisc = 12,
    /// The playlist's other options: as a web page, and reading files again.
    MiscOptions = 13,
    /// A right click on a row of the Media Library's window.
    LibraryRow = 14,
}

impl Menu {
    /// Every menu, in the order of their numbers.
    pub const ALL: [Menu; 15] = [
        Menu::Bar,
        Menu::Popup,
        Menu::Equalizer,
        Menu::Options,
        Menu::Visualization,
        Menu::PlaylistAdd,
        Menu::PlaylistRemove,
        Menu::PlaylistSelect,
        Menu::PlaylistMisc,
        Menu::PlaylistList,
        Menu::PlaylistRow,
        Menu::Sort,
        Menu::RemoveMisc,
        Menu::MiscOptions,
        Menu::LibraryRow,
    ];
}

/// Something the listener is asked to pick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// Songs and folders of songs, to play in place of the playlist.
    OpenSongs,
    /// Songs and folders of songs, to add to the playlist.
    AddSongs,
    /// Folders of songs, to add to the playlist.
    AddFolders,
    /// A playlist file, to play.
    LoadList,
    /// Where to write the playlist.
    SaveList,
    /// A skin, to wear.
    Skin,
    /// A folder of Milkdrop presets.
    Presets,
    /// A `.zip` preset pack or standalone `.milk` preset file to import.
    PresetPack,
    /// Where to write the playlist as a web page.
    SaveHtml,
    /// An effect plug-in, to add to the rack.
    Plugin,
    /// A music source plugin archive (`.zip`), to install.
    SourcePlugin,
    /// Folders of music, for the Media Library to keep track of.
    LibraryFolders,
    /// An image file (JPEG, PNG, WebP) to embed as album artwork.
    ArtworkImage,
    /// Where to export an artwork image file.
    ExportArtwork,
}

impl Ask {
    const ALL: [(Ask, &'static str); 14] = [
        (Ask::OpenSongs, "open_songs"),
        (Ask::AddSongs, "add_songs"),
        (Ask::AddFolders, "add_folders"),
        (Ask::LoadList, "load_list"),
        (Ask::SaveList, "save_list"),
        (Ask::Skin, "skin"),
        (Ask::Presets, "presets"),
        (Ask::PresetPack, "preset_pack"),
        (Ask::SaveHtml, "save_html"),
        (Ask::Plugin, "plugin"),
        (Ask::SourcePlugin, "source_plugin"),
        (Ask::LibraryFolders, "library_folders"),
        (Ask::ArtworkImage, "artwork_image"),
        (Ask::ExportArtwork, "export_artwork"),
    ];

    /// The word a shell is given for it.
    pub fn name(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(ask, _)| *ask == self)
            .map_or("", |(_, name)| name)
    }

    /// What the word `name` asks for, as [`Ask::name`] gives it.
    pub fn from_name(name: &str) -> Option<Ask> {
        Self::ALL
            .iter()
            .find(|(_, n)| *n == name)
            .map(|(ask, _)| *ask)
    }
}

/// How the listener picks what an [`Ask`] asks for: what the system's panel for it lets them
/// choose, so every shell asks the same way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picker {
    /// Files or folders that are there.
    Open {
        /// Whether files can be picked.
        files: bool,
        /// Whether folders can be picked.
        folders: bool,
        /// Whether more than one can be picked.
        many: bool,
        /// The file name endings that can be picked, lowercase, without the dot; none for
        /// any file.
        endings: &'static [&'static str],
        /// What the panel is for, in a few words.
        title: &'static str,
    },
    /// A file to write.
    Save {
        /// The file name ending it gets.
        ending: &'static str,
        /// The name the panel starts with.
        name: &'static str,
        /// What the panel is for.
        title: &'static str,
    },
}

impl Ask {
    /// How the listener picks it.
    pub fn picker(self) -> Picker {
        use alpaca_player::{AUDIO_TYPES, LIST_TYPES, SKIN_TYPES};
        let open = |files, folders, many, endings, title| Picker::Open {
            files,
            folders,
            many,
            endings,
            title,
        };
        match self {
            Ask::OpenSongs => open(true, true, true, &AUDIO_TYPES, "Open Files"),
            Ask::AddSongs => open(true, true, true, &AUDIO_TYPES, "Add Files"),
            Ask::AddFolders => open(false, true, true, &[], "Add Folder"),
            Ask::LibraryFolders => open(false, true, true, &[], "Add Folder to the Library"),
            Ask::LoadList => open(true, false, false, &LIST_TYPES, "Load Playlist"),
            Ask::Skin => open(true, false, false, &SKIN_TYPES, "Open Skin"),
            Ask::Plugin => open(true, false, false, &["lua"], "Add Plug-in"),
            Ask::SourcePlugin => open(true, false, false, &["zip"], "Install Music Source"),
            Ask::Presets => open(
                false,
                true,
                false,
                &[],
                "A folder of Milkdrop presets (.milk files)",
            ),
            Ask::PresetPack => open(
                true,
                false,
                false,
                &["zip", "milk"],
                "Import Milkdrop Preset Pack (.zip or .milk)",
            ),
            Ask::SaveList => Picker::Save {
                ending: "m3u8",
                name: "Playlist.m3u8",
                title: "Save Playlist",
            },
            Ask::SaveHtml => Picker::Save {
                ending: "html",
                name: "Playlist.html",
                title: "Save Playlist as a Web Page",
            },
            Ask::ArtworkImage => open(
                true,
                false,
                false,
                &["jpg", "jpeg", "png", "webp"],
                "Choose Artwork Image",
            ),
            Ask::ExportArtwork => Picker::Save {
                ending: "jpg",
                name: "Cover.jpg",
                title: "Export Artwork",
            },
        }
    }
}

/// What the app asks of its shell: the things only the system can do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// End the app.
    Quit,
    /// Take the app's windows out of sight.
    Hide,
    /// Show who made the app.
    About,
    /// Let the listener pick; the answer goes to [`App::picked`](super::App::picked).
    Ask(Ask),
    /// Show one of the app's menus as a popup at a place on the screen, or at the mouse
    /// without one; the pick goes to [`App::command`](super::App::command).
    Popup {
        /// Which menu.
        menu: Menu,
        /// Where its top left corner goes, in points on the desktop; `None` for at the mouse.
        at: Option<(i32, i32)>,
    },
    /// Another skin is worn: the windows of the one before are gone.
    Skin,
    /// The size, the opacity or staying on top changed: every window is to be shown again.
    Look,
    /// The menu bar changed.
    Menu,
    /// Show what is known of the playlist's entry at this row
    /// ([`App::file_info`](super::App::file_info)).
    Info(usize),
    /// Open this file with whatever the system opens it with.
    Open(PathBuf),
    /// Show this file in its folder.
    Reveal(PathBuf),
    /// Copy text to the system clipboard.
    Copy(String),
    /// Open this page on the web in the listener's browser: an `http` or `https` address.
    Browse(String),
    /// Open the Milkdrop window, or close it; [`App::vis_shown`](super::App::vis_shown) says when it is done.
    Vis(bool),
    /// Where the skin shows the visualizer changed ([`App::vis_area`](super::App::vis_area)).
    VisArea,
    /// Show this preset in the Visualizer window, blending into it or cutting to it, with
    /// this title on the window.
    Preset {
        /// The preset's file.
        file: PathBuf,
        /// The window's title while it shows.
        title: String,
        /// Whether to blend into it; false cuts to it.
        blend: bool,
    },
    /// Tell the listener something went wrong.
    Error(String),
}

impl Request {
    /// The request as a line of text, its parts with tabs between, for a log: `quit`,
    /// `hide`, `about`, `ask` and what, `popup` with the menu's number and the place when
    /// there is one, `skin`, `look`, `menu`, `info` with the playlist's row, `open` and
    /// `reveal` with a file, `browse` with a page's address, `vis` with 1 or 0, `visarea`, `preset` with 1 for blending,
    /// the title and the file, `error` and the message.
    pub fn line(&self) -> String {
        let plain = |text: &str| text.replace(['\t', '\n'], " ");
        match self {
            Request::Quit => "quit".into(),
            Request::Hide => "hide".into(),
            Request::About => "about".into(),
            Request::Ask(ask) => format!("ask\t{}", ask.name()),
            Request::Popup {
                menu,
                at: Some((x, y)),
            } => format!("popup\t{}\t{x}\t{y}", *menu as i32),
            Request::Popup { menu, at: None } => format!("popup\t{}", *menu as i32),
            Request::Skin => "skin".into(),
            Request::Look => "look".into(),
            Request::Menu => "menu".into(),
            Request::Info(row) => format!("info\t{row}"),
            Request::Open(file) => format!("open\t{}", file.to_string_lossy()),
            Request::Reveal(file) => format!("reveal\t{}", file.to_string_lossy()),
            Request::Copy(text) => format!("copy\t{}", plain(text)),
            Request::Browse(page) => format!("browse\t{}", plain(page)),
            Request::Vis(open) => format!("vis\t{}", u8::from(*open)),
            Request::VisArea => "visarea".into(),
            Request::Preset { file, title, blend } => {
                format!(
                    "preset\t{}\t{}\t{}",
                    u8::from(*blend),
                    plain(title),
                    file.to_string_lossy()
                )
            }
            Request::Error(message) => format!("error\t{}", plain(message)),
        }
    }
}
