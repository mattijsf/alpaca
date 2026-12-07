// SPDX-License-Identifier: GPL-3.0-or-later

//! The command line.

use std::path::PathBuf;

use super::is_url;
use alpaca_player::{location_kind, LocationKind};

/// What the command line asks for.
///
/// ```text
/// alpaca [skin.wsz|skin.wal] [song ...] [--modern] [--zoom n] [--volume 0..255]
///        [--effect <id>]       switches on the effect with that id or name; may be given more
///                              than once
///        [--show-vis]          opens the Visualizer window
///        [--presets <folder>]  the Milkdrop presets it shows
///        [--show-effects]      opens the Effects window
///        [--show-prefs]        opens the Preferences window
///        [--base skin.wsz]     a classic skin laid under classic skins, in place of walkit-classic
///        [--wasabi base.zip]   a zip of a wasabi folder laid under modern skins, in place of
///                              Alpaca's own element set
/// ```
///
/// Songs named on the command line play at once. The rest is for checking and measuring, and
/// the shell does it: `--click x,y` and `--press-pref <id>` (each may be given more than once),
/// `--hover x,y`, `--cycle <times>`, `--key <name>` and `--type <text>` (a key pressed
/// in the window that has the keys, and text typed there), `--then-click x,y` (more than
/// once) and `--then-hover x,y` (as the two without `then-`, after the keys and the text:
/// in a window a key opened),
/// `--key-window <id>`, `--quit-after <seconds>`, `--dump <folder>` (after two seconds, or
/// after `--dump-after <seconds>`), `--bench <seconds>`, `--then-skin <file>` and `--hidden`.
#[derive(Debug, Default, Clone)]
pub struct Options {
    /// The skin to wear in place of the one last worn.
    pub skin: Option<PathBuf>,
    /// Songs, folders, playlist files and radio streams.
    pub songs: Vec<String>,
    /// `--volume`: the volume to start at, 0..255.
    pub volume: Option<i32>,
    /// `--modern`: start with the built-in modern skin.
    pub modern: bool,
    /// `--zoom`: points to a layout pixel.
    pub zoom: Option<i32>,
    /// `--base`: a classic skin laid under classic skins.
    pub base: Option<PathBuf>,
    /// `--wasabi`: a zip of a wasabi folder laid under modern skins.
    pub wasabi: Option<PathBuf>,
    /// `--effect`: the effects to switch on, by id or name.
    pub effects: Vec<String>,
    /// `--show-effects`: open the Effects window.
    pub show_effects: bool,
    /// `--show-vis`: open the Visualizer window.
    pub show_vis: bool,
    /// `--show-prefs`: open the Preferences window.
    pub show_prefs: bool,
    /// `--presets`: the folder of Milkdrop presets to show.
    pub presets: Option<PathBuf>,
    /// `--dump`: the folder the shell writes every window into as a picture, before it quits.
    pub dump: Option<String>,
    /// `--dump-after`: the seconds after which the shell writes the pictures, for what
    /// takes its time to show, as a music source's answer; two when not said.
    pub dump_after: Option<String>,
    /// `--bench`: the seconds the shell measures before it quits.
    pub bench: Option<String>,
    /// `--quit-after`: the seconds after which the shell quits as the menu's Quit does.
    pub quit_after: Option<String>,
    /// `--hidden`: the shell hides the app once it is up.
    pub hidden: bool,
    /// `--then-skin`: a skin the shell opens a second after the start.
    pub then_skin: Option<String>,
    /// `--click`: places the shell clicks at, each `x,y` in layout pixels.
    pub clicks: Vec<String>,
    /// `--hover`: the place the shell moves the mouse to, `x,y` in layout pixels.
    pub hover: Option<String>,
    /// `--then-click`: places the shell clicks at after the keys are pressed and the
    /// text is typed, each `x,y` in layout pixels.
    pub late_clicks: Vec<String>,
    /// `--then-hover`: the place the shell moves the mouse to after those clicks.
    pub late_hover: Option<String>,
    /// `--cycle`: how many times the shell goes on to the next of the app's windows.
    pub cycle: Option<String>,
    /// `--key`: keys the shell presses in the window that has the keys, by their names.
    pub keys: Vec<String>,
    /// `--type`: text the shell types into the window that has the keys.
    pub typed: Option<String>,
    /// `--press-pref`: rows of the Preferences window the shell presses, by their id.
    pub pref_presses: Vec<String>,
    /// `--key-window`: the skin's window, by the engine's id, the shell gives the keys to.
    pub key_window: Option<String>,
    /// `--locale`: overrides the UI language (`en`, `de`, `fr`, `nl`, `zh-CN`, or `system`).
    pub locale: Option<String>,
}

impl Options {
    /// Reads the arguments after the program's name.
    pub fn parse(args: &[String]) -> Options {
        let mut options = Options::default();
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let mut value = || args.next().cloned();
            match arg.as_str() {
                "--modern" => options.modern = true,
                "--zoom" => options.zoom = value().and_then(|v| v.parse().ok()),
                "--volume" => options.volume = value().and_then(|v| v.parse().ok()),
                "--dump" => options.dump = value(),
                "--dump-after" => options.dump_after = value(),
                "--show-effects" => options.show_effects = true,
                "--show-vis" => options.show_vis = true,
                "--show-prefs" => options.show_prefs = true,
                "--presets" => options.presets = value().map(|v| whole(&v)),
                "--effect" => options.effects.extend(value()),
                "--base" => options.base = value().map(|v| whole(&v)),
                "--wasabi" => options.wasabi = value().map(|v| whole(&v)),
                "--click" => options.clicks.extend(value()),
                "--hover" => options.hover = value(),
                "--then-click" => options.late_clicks.extend(value()),
                "--then-hover" => options.late_hover = value(),
                "--cycle" => options.cycle = value(),
                "--key" => options.keys.extend(value()),
                "--type" => options.typed = value(),
                "--press-pref" => options.pref_presses.extend(value()),
                "--key-window" => options.key_window = value(),
                "--locale" => options.locale = value(),
                "--bench" => options.bench = value(),
                "--hidden" => options.hidden = true,
                "--then-skin" => options.then_skin = value(),
                "--quit-after" => options.quit_after = value(),
                // unknown, with its value: what a system adds when it starts the app, such as
                // -NSDocumentRevisionsDebugMode YES
                other if other.starts_with('-') && !other.starts_with("--") => {
                    value();
                }
                other if other.starts_with("--") => {}
                location if is_url(location) => options.songs.push(location.to_string()),
                location => {
                    // from the folder the app was started in: kept for the next run, which
                    // may start somewhere else
                    let file = whole(location);
                    if location_kind(&file) == LocationKind::Skin {
                        options.skin = Some(file);
                    } else {
                        options.songs.push(file.to_string_lossy().into_owned());
                    }
                }
            }
        }
        options
    }

    /// Whether this run reads the settings and leaves them: not one that only looks or
    /// measures, which starts from nothing.
    pub(super) fn kept(&self) -> bool {
        self.dump.is_none()
            && self.bench.is_none()
            && self.clicks.is_empty()
            && self.hover.is_none()
            && self.late_clicks.is_empty()
            && self.late_hover.is_none()
            && self.cycle.is_none()
            && self.keys.is_empty()
            && self.typed.is_none()
            && self.pref_presses.is_empty()
            && self.key_window.is_none()
    }
}

/// The path `file` from the root: one given from the folder the app was started in has that
/// folder before it.
fn whole(file: &str) -> PathBuf {
    std::path::absolute(file).unwrap_or_else(|_| PathBuf::from(file))
}
