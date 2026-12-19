// SPDX-License-Identifier: GPL-3.0-or-later

//! Alpaca's app, the part behind every shell: what it starts with, its menu, what each
//! command does, what the skin's buttons ask for, and what it keeps for the next run. It
//! ties the other crates together: the player, the effects, the sources, the skin engine's
//! host and the windows the app draws itself. A shell depends on this crate and on nothing
//! behind it, but for the types of the player it reads.
//!
//! A shell is the part written for one system. It shows the skin's windows, hands over the
//! mouse and the keys, and draws the menu this module describes ([`App::menu`]); a pick comes
//! back as a number ([`App::command`]). What only the system can do, the app asks of the shell
//! as a [`Request`]: quit, hide, let the listener pick a file, show a menu at a place. The
//! answer to a pick comes back through [`App::picked`]. Nothing here knows its system.
//!
//! Places on the screen are in points on the desktop, from a corner the shell picks, with y
//! down: a layout pixel of the skin is [`App::zoom`] points. The shell says where its screens
//! are ([`App::set_screens`]); the app keeps every window where one of them shows it.

#![warn(missing_docs)]
#![forbid(unsafe_code)]

pub mod settings;
pub mod vis;

mod accounts;
pub mod avs_host;
mod bookmarks;
mod checks;
mod commands;
mod connect;
mod dialogs;
mod effects;
mod icon;
mod info;
mod install;
mod library;
mod menu;
mod milkdrop_packs;
mod now_playing;
mod options;
mod panels;
mod playlist;
mod pointer;
mod popup;
mod prefs;
mod request;
mod screens;
mod skin_museum;
mod skin_player;
mod sources;
mod tips;
mod ui_fonts;
mod update;
mod visualizer;
mod worn;

pub use avs_host::{CorePackImages, CoreTextPainter};
pub use bookmarks::Bookmark;
pub use checks::{milkdrop_line, Cost, Picture, Run};
pub use dialogs::DIALOG_WINDOW;
pub use icon::{icon, Icon};
pub use info::INFO_WINDOW;
pub use library::LIBRARY_WINDOW;
pub use menu::{menu_items, MenuItem};
pub use now_playing::{MediaKey, NowPlaying};
pub use options::Options;
pub use panels::{View, PREFERENCES_WINDOW};
pub use pointer::{Cursor, CursorImage, SkinCursor};
pub use popup::{DrawnMenu, MenuPainter, MenuPick};
pub use request::{command, Ask, Menu, Picker, Request};
pub use screens::{into_view, seen, Area};
pub use skin_player::SkinPlayer;
pub use tips::TOOLTIP_WINDOW;
pub use vis::VisEngine;
pub use visualizer::MILKDROP_SMALLEST;
pub use worn::panic_text;

/// How long the windows say that a song could not be played, and why.
pub(crate) const TROUBLE_SHOWS: std::time::Duration = std::time::Duration::from_secs(8);

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::playlist::{kept_line, KEPT_FILES};
use crate::settings::Settings;
use crate::vis::Presets;
use alpaca_player::{location_kind, Entry, LocationKind, Player, Status};
use alpaca_skin::fonts::Fonts;
use alpaca_skin::Skin;

/// The skin shown when none is asked for, which also lies under every classic skin.
const DEFAULT_SKIN: &str = "walkit-classic.wsz";
/// The skin `--modern` shows.
const MODERN_SKIN: &str = "walkit-modern.wal";

/// Shows a menu given as text and gives the number picked, 0 for none.
pub type MenuHandler = Rc<dyn Fn(&str) -> i32>;

/// The app.
pub struct App {
    /// The player every skin shows and drives.
    pub player: Rc<RefCell<Player>>,
    /// What is kept between runs.
    pub settings: Settings,
    /// What the command line asked for.
    pub options: Options,
    /// The Visualizer's presets.
    pub presets: Presets,
    skin: Option<Box<Skin>>,
    /// The folder of what comes with the app: `skins`, `wasabi`, `fonts` and `plugins`.
    resources: PathBuf,
    /// The fonts under every skin: Arial and Tahoma from the system, else the stand-ins in
    /// `resources`; read once, for every skin worn.
    fonts: Rc<Fonts>,
    /// The app's own folder, where the listener's plug-ins are.
    config: Option<PathBuf>,
    /// The songs and streams the listener bookmarked.
    bookmarks: Vec<Bookmark>,
    /// The part of each screen the windows move on, on the desktop: the main screen first.
    screens: Vec<Area>,
    /// The screen the engine has as its viewport: the one the main window is on.
    view: Area,
    /// The screens as they were before they last changed, until the windows were kept in view
    /// on the new ones.
    before: Vec<Area>,
    /// Set when the windows are to be kept in view at the next step: after a drag, a change of
    /// the size or of the screens.
    unsettled: bool,
    zoom: i32,
    /// Whether the size is still to be chosen from how sharp the screen is: the listener
    /// has not chosen one.
    zoom_open: bool,
    on_top: bool,
    /// How much of the windows shows over what is behind them, in percent.
    opacity: i32,
    vis_open: bool,
    /// Set while Milkdrop shows: the skin's own visualizers get silence.
    vis_quiet: Rc<Cell<bool>>,
    /// Where the skin shows the visualizer, as of the last step ([`App::vis_area`]).
    vis_area: Option<(u32, walkit::draw::Rect)>,
    /// Set when the skin changed: the next step looks again where it shows the visualizer.
    vis_unsure: bool,
    /// Set when the Visualizer command opened the skin's visualizer window, to the steps left
    /// for it to show a place for the visualizer.
    vis_window_opening: u8,
    /// The skin file worn.
    worn: Option<PathBuf>,
    /// Where the main window of the skin before this one was, for the next to open at.
    main_corner: Option<(i32, i32)>,
    requests: Vec<Request>,
    menu_handler: Option<MenuHandler>,
    effects_loaded: bool,
    /// The ids of the plug-ins the listener added, which can be removed again.
    own: BTreeSet<String>,
    /// Last route displayed inside the unified Settings & Effects window.
    last_prefs_route: alpaca_prefs::Route,
    /// Disclosure toggle for Local Music advanced settings.
    local_advanced_expanded: bool,
    /// Disclosure toggle for Visualizer Classic skin & performance settings.
    vis_advanced_expanded: bool,
    /// Listener-saved parameter snapshots per plugin id for Effects Rack Save/Restore.
    remembered_effects: std::collections::BTreeMap<String, Vec<f32>>,
    /// Parameter values captured immediately before the last Reset to Defaults action.
    last_effect_reset: Option<(usize, Vec<f32>)>,
    /// Optional ephemeral confirmation toast with Undo action and creation timestamp.
    prefs_toast: Option<(alpaca_prefs::ToastVm, std::time::Instant)>,
    started: bool,
    /// What the system asked to open before the app was up.
    waiting: Vec<String>,
    /// 2 from the start until the first step, 1 until the second, which puts the playlist
    /// back; then 0.
    playlist_due: u8,
    /// What is left of the wheel's turns over the playlist, in rows, short of a whole one.
    wheel_rows: f32,
    /// The same for the volume, in its steps.
    wheel_volume: f32,
    /// The song that was current when the playlist was last brought to it.
    followed: Option<usize>,
    /// The row the keys with Shift select from, as Winamp's playlist counts them: the row
    /// the last key without Shift went to.
    key_anchor: Option<usize>,
    /// When the mouse went down, while it is down.
    pressed_at: Option<std::time::Instant>,
    /// A release the skin has not been told of yet: the press was too short to be seen.
    release: Option<pointer::Release>,
    /// Set once the listener's music sources were looked for.
    sources_found: bool,
    /// Set when the skin showed a menu of its own, by the handler: a right click that showed
    /// none gets the main menu.
    menu_shown: Rc<Cell<bool>>,
    /// A stop that fades: when it began, and the volume to put back when it is done.
    fade: Option<(std::time::Instant, i32)>,
    /// The unified Preferences & Effects window while open.
    settings_window: Option<panels::SettingsWindow>,
    /// Set when the Settings window came, went or moved: the next step says so.
    panels_moved: bool,
    /// Whether the pointer is held down on the Settings window.
    panel_pressed: bool,
    /// The window that asks for something, while it is open, and whether it came, went or
    /// moved since the last step.
    dialog: Option<dialogs::DialogWindow>,
    dialog_moved: bool,
    /// The File Info Viewer & Editor window, while open.
    info: Option<info::InfoHost>,
    info_moved: bool,
    /// Whether the app has the keyboard, as the shell last said.
    active: bool,
    /// Set when what a panel's rows show may have changed: the next step reads them again.
    panels_stale: bool,
    seen_eq_version: u64,
    /// When the panels' rows were last read.
    panels_read: std::time::Instant,
    /// How large the panels are shown.
    panel_look: panels::Look,
    /// Whether the system shows its windows dark, as the shell last said: the panels follow.
    dark: bool,
    /// The fonts the panels are written in, once one was drawn.
    ui_fonts: Option<alpaca_ui::text::UiFonts>,
    /// Where the mouse is on the desktop in points, when the shell says so with its pointer
    /// calls.
    mouse: Option<(i32, i32)>,
    /// Where the mouse last was with no button down, on the desktop in points.
    hovered: (i32, i32),
    /// What the system was last told of the song that plays.
    told: Option<now_playing::Told>,
    /// The tooltip, while one shows.
    tip: Option<tips::Tip>,
    /// The Media Library: its index, its scan and its window.
    library: library::Library,
    /// Who is signed in at the music sources, and the sign-in that runs.
    accounts: accounts::Accounts,
    /// The row of a panel the mouse rests on that has something to say of itself.
    rest: Option<tips::Rest>,
    /// How many tooltips were drawn.
    tips_drawn: u64,
    /// OS locale tag supplied by the desktop shell (e.g. `"nl-NL"`, `"de-DE"`).
    system_locale: Option<String>,
    /// LAN Connect node for device discovery, remote control, and playback handoff.
    connect: connect::Connect,
    /// Whether `App::start` should automatically start LAN Connect discovery (true in `App::new`,
    /// false in `App::with` so unit tests stay isolated unless they call `start_connect`).
    auto_connect: bool,
}

impl App {
    /// The app as the command line `args` (without the program's name) and the settings of
    /// the last run make it, with what comes with it in the folder `resources`, on one screen
    /// of `screen` points with its top left corner at the desktop's; [`App::set_screens`]
    /// says where the screens are. Nothing shows until [`App::start`].
    pub fn new(args: &[String], resources: &Path, screen: (i32, i32)) -> App {
        let mut app = App::with(
            Options::parse(args),
            resources,
            screen,
            settings::config_dir(),
            Player::new(alpaca_audio::open),
        );
        app.auto_connect = true;
        app
    }

    /// The same with the parts given: the app's own folder `config`, and the player.
    pub fn with(
        options: Options,
        resources: &Path,
        screen: (i32, i32),
        config: Option<PathBuf>,
        player: Player,
    ) -> App {
        let settings = match &config {
            Some(dir) if options.kept() => {
                let old = settings::carry_over_old_folder(dir);
                let mut settings = Settings::open(dir);
                if let Some(old) = old {
                    settings.moved_folder(&old, dir);
                }
                settings
            }
            _ => Settings::none(),
        };
        let number = |key: &str| settings.get(key).and_then(|v| v.parse::<f64>().ok());
        let chosen = options.zoom.or(number("zoom").map(|z| z as i32));
        // a listener who never chose a size gets the one the screen asks for, once the
        // shell says how sharp it is; a run that only looks or measures stays single
        let zoom_open = chosen.is_none() && options.kept();
        let zoom = chosen.unwrap_or(1).max(1);
        // kept as a part of one before it was kept in percent
        let opacity = match number("opacity") {
            Some(part) if part <= 1.0 => (part * 100.0).round() as i32,
            Some(percent) => percent as i32,
            None => 100,
        };
        let mut app = App {
            player: Rc::new(RefCell::new(player)),
            presets: Presets::default(),
            skin: None,
            resources: resources.to_path_buf(),
            fonts: Rc::new(Fonts::new(&resources.join("fonts"))),
            bookmarks: bookmarks::kept(config.as_deref().filter(|_| options.kept())),
            config,
            screens: vec![Area::new(0, 0, screen.0.max(1), screen.1.max(1))],
            view: Area::new(0, 0, screen.0.max(1), screen.1.max(1)),
            before: Vec::new(),
            unsettled: false,
            zoom,
            zoom_open,
            on_top: settings.get("ontop") == Some("1"),
            opacity: if opacity >= 20 { opacity.min(100) } else { 100 },
            vis_open: false,
            vis_quiet: Rc::default(),
            vis_area: None,
            vis_unsure: false,
            vis_window_opening: 0,
            worn: None,
            main_corner: None,
            requests: Vec::new(),
            menu_handler: None,
            effects_loaded: false,
            own: BTreeSet::new(),
            last_prefs_route: alpaca_prefs::Route::LocalMusic,
            local_advanced_expanded: false,
            vis_advanced_expanded: false,
            remembered_effects: std::collections::BTreeMap::new(),
            last_effect_reset: None,
            prefs_toast: None,
            started: false,
            waiting: Vec::new(),
            playlist_due: 0,
            wheel_rows: 0.0,
            wheel_volume: 0.0,
            followed: None,
            key_anchor: None,
            pressed_at: None,
            release: None,
            sources_found: false,
            menu_shown: Rc::default(),
            fade: None,
            settings_window: None,
            panels_moved: false,
            panel_pressed: false,
            dialog: None,
            dialog_moved: false,
            info: None,
            info_moved: false,
            active: true,
            panels_stale: false,
            seen_eq_version: 0,
            panels_read: std::time::Instant::now(),
            panel_look: panels::Look::default(),
            dark: true,
            ui_fonts: None,
            mouse: None,
            hovered: (0, 0),
            told: None,
            tip: None,
            library: library::Library::default(),
            accounts: accounts::Accounts::default(),
            rest: None,
            tips_drawn: 0,
            system_locale: None,
            connect: connect::Connect::default(),
            auto_connect: false,
            settings,
            options,
        };
        {
            let mut player = app.player.borrow_mut();
            let volume = app.options.volume.or(number_of(&app.settings, "volume"));
            if let Some(volume) = volume {
                player.set_volume(volume.clamp(0, 255));
            }
            if let Some(state) = app.settings.get("player") {
                player.restore(state);
            }
        }
        // the plug-ins are loaded at the start only when one was left on, so it is heard at once
        let left_on = app.settings.get("effects").is_some_and(|state| {
            state
                .lines()
                .any(|line| line.split('\t').nth(1) == Some("1"))
        });
        if left_on {
            app.load_effects();
        }
        for id in app.options.effects.clone() {
            app.switch_on(&id);
        }
        app
    }

    /// Supplies the host OS locale tag (e.g. `"nl-NL"`, `"de-DE"`), used when the listener's
    /// language preference is `"system"`.
    pub fn set_system_locale(&mut self, tag: &str) {
        let before = self.locale();
        self.system_locale = Some(tag.to_string());
        if self.locale() != before {
            self.ui_fonts = None;
        }
        self.panels_stale = true;
        if self.started {
            self.request(Request::Menu);
        }
    }

    /// Active UI locale resolved from `--locale`, persisted `"locale"` preference, and OS locale.
    pub fn locale(&self) -> alpaca_i18n::Locale {
        let pref = self
            .options
            .locale
            .as_deref()
            .or_else(|| self.settings.get("locale"));
        alpaca_i18n::Locale::resolve(pref, self.system_locale.as_deref())
    }

    /// Raw persisted locale preference (`"system"` or an explicit BCP-47 locale code).
    pub(crate) fn locale_preference(&self) -> &str {
        self.options
            .locale
            .as_deref()
            .or_else(|| self.settings.get("locale"))
            .filter(|v| !v.is_empty())
            .unwrap_or("system")
    }

    /// Persists the listener's chosen UI language (`"system"` or a locale code) and refreshes
    /// menus and panels immediately.
    pub fn set_locale_preference(&mut self, code: &str) {
        let before = self.locale();
        let normalized = match code.trim() {
            "" | "system" => "system",
            other => alpaca_i18n::Locale::from_tag(other).code(),
        };
        self.settings.set("locale", Some(normalized));
        if self.locale() != before {
            self.ui_fonts = None;
        }
        self.panels_stale = true;
        self.request(Request::Menu);
    }

    /// Looks up a static localized string for the active [`App::locale`].
    pub(crate) fn tr(&self, key: alpaca_i18n::Key) -> &'static str {
        alpaca_i18n::tr(self.locale(), key)
    }

    /// Formats a localized string containing `{0}` for the active [`App::locale`].
    pub(crate) fn tr1(&self, key: alpaca_i18n::Key, arg0: &str) -> String {
        alpaca_i18n::fmt1(self.locale(), key, arg0)
    }

    /// Wears the first skin. The playlist comes back at the second [`App::step`] after it, so
    /// the skin shows before the songs are read.
    pub fn start(&mut self) {
        // shuffle picks other songs than at the last run
        self.player.borrow_mut().stir(commands::any_number());
        self.find_sources();
        if self.auto_connect && self.options.kept() {
            self.start_connect();
        }
        let builtin = self.builtin(if self.options.modern {
            MODERN_SKIN
        } else {
            DEFAULT_SKIN
        });
        // a skin the app no longer comes with, as Alpaca Dark, gives way to the default
        let last = || Some(PathBuf::from(self.settings.get("skin")?)).filter(|kept| kept.exists());
        let skin = self
            .options
            .skin
            .clone()
            .or_else(|| if self.options.modern { None } else { last() })
            .unwrap_or_else(|| builtin.clone());
        if !self.wear(&skin) && skin != builtin {
            // the skin asked for does not open: the app still shows itself
            self.wear(&builtin);
        }
        self.started = true;
        // the songs are read after the first step, so the skin shows before them
        self.playlist_due = 2;
        if self.options.show_vis {
            self.toggle_visualizer();
        }
        if self.options.show_effects {
            self.show_effects();
        }
        if self.options.show_prefs {
            self.show_preferences();
        }
        self.request(Request::Menu);
    }

    /// Puts the playlist back: the songs the command line names play, else those the system
    /// asked to open, else the playlist is as it was left, at the song it was at, not playing.
    fn put_back_playlist(&mut self) {
        let waiting = std::mem::take(&mut self.waiting);
        if !self.options.songs.is_empty() {
            self.open(&self.options.songs.clone());
        } else if !waiting.is_empty() {
            self.open(&waiting);
        } else {
            let songs = self.settings.get("songs").unwrap_or("").to_string();
            let kept_tracks = self.kept_source_tracks();
            let kept_files = self.kept_files();
            let mut unknown = Vec::new();
            let mut player = self.player.borrow_mut();
            for song in songs.lines() {
                if song.contains("/v1/stream/") {
                    continue;
                }
                let location = Path::new(song);
                if let Some(entry) = kept_tracks.get(song) {
                    // a source's track, as the list had it
                    player.add_entry(entry.clone());
                } else if is_url(song) {
                    player.add_location(location);
                } else if alpaca_sources::parts(location).is_none() {
                    // no file is opened here, where a slow disk or the system asking may
                    // hold the start: it shows what the list showed of it, and one the
                    // list kept nothing of is read on a thread
                    let entry = kept_files.get(song).cloned().unwrap_or_else(|| {
                        unknown.push(location.to_path_buf());
                        Entry::unread(location, &Entry::name_of(location), 0)
                    });
                    player.add_entry(entry);
                }
            }
            player.select(number_of(&self.settings, "song").unwrap_or(0).max(0) as usize);
            player.read_later(unknown);
        }
        // what changed in the library's folders and at the sources since the last run is
        // found now, unless a scan already ran or is already underway in this session
        if self.library_has_music() && !self.library_scanning() && !self.library_scanned() {
            self.scan_library();
        }
    }

    /// A file that comes with the app's skins, by its name.
    fn builtin(&self, name: &str) -> PathBuf {
        self.resources.join("skins").join(name)
    }

    /// The skins that come with the app: their file names, in order.
    pub fn builtin_skins(&self) -> Vec<String> {
        // Keep the two original menu commands and the browser's initial selection stable.
        let mut names = skins_in(&self.resources.join("skins"));
        names.sort_by_key(|name| !matches!(name.as_str(), DEFAULT_SKIN | MODERN_SKIN));
        names
    }

    /// Where the listener's own skins are kept: in the app's folder, beside its settings.
    /// A skin file put there is in the menu the next time the menu is made.
    pub fn skins_folder(&self) -> Option<PathBuf> {
        self.config.as_ref().map(|config| config.join("Skins"))
    }

    /// The listener's own skins, from [`App::skins_folder`]: their file names, in order. One
    /// with the name of a skin that comes with the app is left out, and no more are named
    /// than the menu has numbers for.
    pub fn own_skins(&self) -> Vec<String> {
        let builtin = self.builtin_skins();
        let mut names = self
            .skins_folder()
            .map(|folder| skins_in(&folder))
            .unwrap_or_default();
        names.retain(|name| !builtin.contains(name));
        names.truncate(command::SKINS.saturating_sub(builtin.len()));
        names
    }

    /// The skins the menu offers, in its order: those that come with the app, then the
    /// listener's own.
    pub fn skins(&self) -> Vec<String> {
        let mut names = self.builtin_skins();
        names.extend(self.own_skins());
        names
    }

    /// The file of the skin the menu offers as `name`.
    pub(crate) fn skin_file(&self, name: &str) -> Option<PathBuf> {
        if self.builtin_skins().iter().any(|file| file == name) {
            return Some(self.builtin(name));
        }
        let folder = self.skins_folder()?;
        self.own_skins()
            .iter()
            .any(|file| file == name)
            .then(|| folder.join(name))
    }

    fn request(&mut self, request: Request) {
        // one is enough of those that only say something changed
        let again = matches!(request, Request::Skin | Request::Look | Request::Menu);
        // what these tell the shell changed, a panel's rows show too
        self.panels_stale |= again;
        if !(again && self.requests.contains(&request)) {
            self.requests.push(request);
        }
    }

    /// What the app asked of the shell since the last call, in order.
    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    // the look

    /// Points to a layout pixel: 2 is Winamp's double size.
    pub fn zoom(&self) -> i32 {
        self.zoom
    }

    /// Whether the windows stay above other apps' windows.
    pub fn on_top(&self) -> bool {
        self.on_top
    }

    /// How much of the windows shows over what is behind them, in percent: 20 to 100.
    pub fn opacity(&self) -> i32 {
        self.opacity
    }

    /// Sets how many points a layout pixel is. The main window's corner stays where it is.
    pub fn set_zoom(&mut self, zoom: i32) {
        if zoom == self.zoom || zoom < 1 {
            return;
        }
        let corner = self.main_place();
        self.zoom = zoom;
        self.update_skin_density();
        let (w, h) = self.viewport();
        let (ox, oy) = self.origin();
        if let Some(skin) = self.skin.as_mut() {
            skin.set_viewport(w, h);
            // the engine first puts its windows where they fit the screen now
            skin.step();
            if let (Some(main), Some((x, y))) = (skin.runtime.main_window(), corner) {
                let rect = skin.runtime.window_rect(main);
                skin.move_windows(
                    pixel(x - ox, zoom) - rect.left,
                    pixel(y - oy, zoom) - rect.top,
                );
            }
        }
        // twice as large, a window can reach past what the screens show
        self.unsettled = true;
        self.tell_switches();
        self.request(Request::Look);
        self.request(Request::Menu);
    }

    /// Keeps the windows above other apps' windows, or not.
    pub fn set_on_top(&mut self, on_top: bool) {
        self.on_top = on_top;
        self.tell_switches();
        self.request(Request::Look);
        self.request(Request::Menu);
    }

    /// Sets how much of the windows shows over what is behind them, in percent: 20 to 100.
    pub fn set_opacity(&mut self, percent: i32) {
        self.opacity = percent.clamp(20, 100);
        self.request(Request::Look);
        self.request(Request::Menu);
    }

    /// The screens are now `screens`: the part of each that the windows move on, on the
    /// desktop, the main screen first. A shell says so before the start and whenever a screen
    /// comes, goes, moves or changes its size. At the next [`App::step`] every window that no
    /// screen shows any more comes back into view, a group docked together as one. An empty
    /// list changes nothing.
    pub fn set_screens(&mut self, screens: &[Area]) {
        let screens: Vec<Area> = screens
            .iter()
            .copied()
            .filter(|s| s.w > 0 && s.h > 0)
            .collect();
        if screens.is_empty() || screens == self.screens {
            return;
        }
        let before = std::mem::replace(&mut self.screens, screens);
        if self.skin.is_none() {
            self.view = self.screens[0];
            return;
        }
        // the windows were last kept in view on the screens of before the first change
        if self.before.is_empty() {
            self.before = before;
        }
        self.unsettled = true;
    }

    /// The screens, as the shell last said: the main one first.
    pub fn screens(&self) -> &[Area] {
        &self.screens
    }

    /// Where the viewport's top left corner is on the desktop, in points: a window the engine
    /// has at `x`, `y` in layout pixels is at `origin + (x, y) * zoom`. It is the top left of
    /// the screen the main window is on, on a whole layout pixel of the desktop, and moves
    /// when the main window goes to another screen.
    pub fn origin(&self) -> (i32, i32) {
        let up = |v: i32| (v + self.zoom - 1).div_euclid(self.zoom) * self.zoom;
        (up(self.view.x), up(self.view.y))
    }

    // between runs

    /// Keeps what the next run starts from, and writes the settings file.
    pub fn save(&mut self) {
        self.keep_library_frame();
        self.tell_plays_at_the_end();
        let worn = self
            .worn
            .as_ref()
            .map(|file| file.to_string_lossy().into_owned());
        self.settings.set("skin", worn.as_deref());
        self.settings.set("zoom", Some(&self.zoom.to_string()));
        self.settings
            .set("ontop", Some(if self.on_top { "1" } else { "0" }));
        self.settings
            .set("opacity", Some(&self.opacity.to_string()));
        {
            let player = self.player.borrow();
            let songs: Vec<String> = player
                .entries()
                .iter()
                .map(|e| e.path.to_string_lossy().into_owned())
                // Ephemeral LAN Connect stream tokens expire when the sender closes; never
                // persist them across restarts as dead raw URLs.
                .filter(|s| !s.contains("/v1/stream/"))
                .collect();
            self.settings
                .set("volume", Some(&player.volume().to_string()));
            self.settings.set("songs", Some(&songs.join("\n")));
            // a source's track keeps what the list shows of it: nothing is asked at a start
            let tracks: Vec<String> = player
                .entries()
                .iter()
                .filter(|e| alpaca_sources::parts(&e.path).is_some())
                .map(|e| kept_line(&e.path, e.info.length_ms, &e.title))
                .collect();
            self.settings
                .set("sources.tracks", Some(&tracks.join("\n")));
            // and a file what the list shows of it, so that no file is opened at a start
            let files: Vec<String> = player
                .entries()
                .iter()
                .filter(|e| !is_url(&e.path.to_string_lossy()))
                .filter(|e| alpaca_sources::parts(&e.path).is_none())
                .filter(|e| e.read || e.info.length_ms > 0)
                .map(|e| kept_line(&e.path, e.info.length_ms, &e.title))
                .collect();
            self.settings.set(KEPT_FILES, Some(&files.join("\n")));
            self.settings.set("song", Some(&player.index().to_string()));
            self.settings.set("player", Some(&player.state()));
        }
        self.keep_places();
        self.keep_switches();
        self.keep_skin_state();
        self.keep_effects();
        if let Err(message) = self.settings.save() {
            eprintln!("alpaca: {message}");
        }
    }

    /// What the app would keep for the next run, in a line: for `--quit-after`.
    pub fn summary(&self) -> String {
        let player = self.player.borrow();
        let status = match player.status() {
            Status::Stopped => 0,
            Status::Playing => 1,
            Status::Paused => 2,
        };
        let mut windows: Vec<String> = self
            .places()
            .iter()
            .map(|(_, (x, y))| format!("{x},{y}"))
            .collect();
        windows.sort();
        format!(
            "skin {} zoom {} on top {} opacity {} volume {} songs {} at {} status {status} position {} ms windows {windows:?}",
            self.skin_name(),
            self.zoom,
            self.on_top,
            self.opacity,
            player.volume(),
            player.entries().len(),
            player.index(),
            player.position_ms(),
        )
    }
}

/// `points` as whole layout pixels of `zoom` points each, the nearest.
fn pixel(points: i32, zoom: i32) -> i32 {
    (f64::from(points) / f64::from(zoom)).round() as i32
}

/// The whole number kept under `key`.
fn number_of(settings: &Settings, key: &str) -> Option<i32> {
    settings.get(key).and_then(|v| v.parse().ok())
}

/// Whether `location` is the address of a radio stream.
fn is_url(location: &str) -> bool {
    let lower = location.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// The skin files in `folder`: their names, ordered as a file browser has them.
fn skins_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.retain(|name| {
        !name.starts_with('.') && location_kind(Path::new(name)) == LocationKind::Skin
    });
    names.sort_by(|a, b| crate::vis::by_name(a, b));
    names
}
