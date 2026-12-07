// SPDX-License-Identifier: GPL-3.0-or-later

//! The preferences: what the listener can set, as pages of rows for the Preferences window,
//! and what setting each one does.
//!
//! A row has a kind and no meaning of its own to what draws it: a toggle is a switch, a
//! choice a list of options, a slider a number in a range, an action a button, a text
//! something to read and a heading a title over the rows after it. A change comes back
//! through [`App::set_preference`], and the pages are read again.

use std::path::PathBuf;

use walkit::classic::vis::{AnalyzerStyle, ScopeStyle, VisMode, VisStyle};

use super::{command, App, Ask, Request};
use crate::vis;
use alpaca_ui::panel::{Kind, Page, Row};

fn row(id: &str, label: &str, kind: Kind) -> Row {
    Row {
        id: id.to_string(),
        label: label.to_string(),
        kind,
        off: false,
        help: String::new(),
    }
}

fn heading(label: &str) -> Row {
    row("", label, Kind::Heading)
}

fn toggle(id: &str, label: &str, on: bool) -> Row {
    row(id, label, Kind::Toggle(on))
}

fn action(id: &str, label: &str) -> Row {
    row(id, label, Kind::Action)
}

fn text(label: &str, value: &str) -> Row {
    row("", label, Kind::Text(value.to_string()))
}

/// A list of options, each a name and the value it stands for.
fn choice(id: &str, label: &str, value: &str, options: &[(&str, &str)]) -> Row {
    let options = options
        .iter()
        .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
        .collect();
    row(
        id,
        label,
        Kind::Choice {
            value: value.to_string(),
            options,
        },
    )
}

fn slider(id: &str, label: &str, value: i32, range: (i32, i32, i32), unit: &str) -> Row {
    let (min, max, step) = range;
    row(
        id,
        label,
        Kind::Slider {
            value,
            min,
            max,
            step,
            unit: unit.to_string(),
            text: String::new(),
        },
    )
}

impl App {
    // what a classic skin's own switches are set to, kept in the settings

    /// What a classic skin's visualizer shows.
    pub fn vis_mode(&self) -> VisMode {
        match self.settings.get("vis.mode") {
            Some("scope") => VisMode::Scope,
            Some("off") => VisMode::Off,
            _ => VisMode::Analyzer,
        }
    }

    /// Sets what a classic skin's visualizer shows.
    pub fn set_vis_mode(&mut self, mode: VisMode) {
        let name = match mode {
            VisMode::Analyzer => "analyzer",
            VisMode::Scope => "scope",
            VisMode::Off => "off",
        };
        self.settings.set("vis.mode", Some(name));
        self.apply_switches();
        self.request(Request::Menu);
    }

    /// How a classic skin's analyzer and oscilloscope draw.
    fn vis_style(&self) -> VisStyle {
        let get = |key: &str| self.settings.get(key);
        VisStyle {
            analyzer: match get("vis.analyzer") {
                Some("fire") => AnalyzerStyle::Fire,
                Some("line") => AnalyzerStyle::Line,
                _ => AnalyzerStyle::Normal,
            },
            thin_bars: get("vis.thin") == Some("1"),
            peaks: get("vis.peaks") != Some("0"),
            scope: match get("vis.scope") {
                Some("dots") => ScopeStyle::Dots,
                Some("solid") => ScopeStyle::Solid,
                _ => ScopeStyle::Lines,
            },
        }
    }

    /// Whether a classic skin shows the time left of the song, not the time played.
    pub fn time_remaining(&self) -> bool {
        self.settings.get("time.remaining") == Some("1")
    }

    /// Shows the time left of the song, or the time played.
    pub fn set_time_remaining(&mut self, on: bool) {
        self.settings
            .set("time.remaining", Some(if on { "1" } else { "0" }));
        self.apply_switches();
        self.request(Request::Menu);
    }

    /// Sets the skin worn as the settings say: its visualizer and the time it shows.
    pub(super) fn apply_switches(&mut self) {
        let (mode, style, left) = (self.vis_mode(), self.vis_style(), self.time_remaining());
        if let Some(skin) = self.skin.as_mut() {
            skin.runtime.set_classic_vis_mode(mode);
            skin.runtime.set_classic_vis_style(style);
            skin.runtime.set_classic_time_remaining(left);
            skin.refresh();
        }
    }

    /// Writes down what the listener set on the skin itself: a click on the visualizer goes
    /// to its next mode, a click on the time turns it round.
    pub(super) fn keep_switches(&mut self) {
        let Some(skin) = self.skin.as_ref() else {
            return;
        };
        let mode = match skin.runtime.classic_vis_mode() {
            VisMode::Analyzer => "analyzer",
            VisMode::Scope => "scope",
            VisMode::Off => "off",
        };
        let left = if skin.runtime.classic_time_remaining() {
            "1"
        } else {
            "0"
        };
        self.settings.set("vis.mode", Some(mode));
        self.settings.set("time.remaining", Some(left));
    }

    // the Milkdrop window's settings

    /// Seconds a Milkdrop preset stays before the next one blends in.
    pub fn vis_stay(&self) -> i32 {
        let kept = self.settings.get("milk.stay").and_then(|v| v.parse().ok());
        kept.unwrap_or(vis::STAY_SECONDS as i32).clamp(5, 600)
    }

    /// Frames a second the Milkdrop window draws.
    pub fn vis_fps(&self) -> i32 {
        match self.settings.get("milk.fps") {
            Some("60") => 60,
            _ => 30,
        }
    }

    /// The grid Milkdrop warps the picture on, columns by rows: the fine one follows a
    /// preset's warp more closely, the coarse one costs less.
    pub fn vis_mesh(&self) -> (i32, i32) {
        match self.settings.get("milk.mesh") {
            Some("coarse") => (24, 16),
            _ => (48, 32),
        }
    }

    /// The folder of Milkdrop presets the listener picked.
    fn presets_folder(&self) -> Option<PathBuf> {
        self.options
            .presets
            .clone()
            .or_else(|| self.settings.get("presets").map(PathBuf::from))
    }

    // the window

    /// The preferences as pages of rows: what the listener can set, by kind, with what each
    /// is set to now.
    pub fn preference_pages(&self) -> Vec<Page> {
        let page = |title: &str, rows: Vec<Row>| Page {
            title: title.to_string(),
            lit: false,
            rows,
        };
        vec![
            page("Look", self.look_rows()),
            page("Playback", self.playback_rows()),
            page("Visualizer", self.visualizer_rows()),
            page("Effects", self.effects_rows()),
            page("Library", self.library_rows()),
            page("Sources", self.sources_rows()),
            page("About", self.about_rows()),
        ]
    }

    /// The skin worn among those there are, and the windows' size, place in front and
    /// opacity.
    fn look_rows(&self) -> Vec<Row> {
        let worn = self.skin_name();
        let skins = self.skins();
        let mut skin_options: Vec<(String, String)> = skins
            .iter()
            .map(|file| {
                let name = std::path::Path::new(file)
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned());
                (name.unwrap_or_default(), file.clone())
            })
            .collect();
        if !worn.is_empty() && !skins.contains(&worn) {
            // a skin of the listener's own, picked from a file
            skin_options.push((worn.clone(), worn.clone()));
        }
        let skin_options: Vec<(&str, &str)> = skin_options
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        vec![
            heading("Skin"),
            choice("skin", "Skin", &worn, &skin_options),
            action("skin.museum", "Browse Skin Museum…"),
            action("skin.open", "Open Skin File…"),
            action("skins.reveal", "Show Skins Folder"),
            heading("Windows"),
            toggle("double", "Double size", self.zoom > 1),
            toggle("ontop", "Always on top", self.on_top),
            slider("opacity", "Opacity", self.opacity, (40, 100, 10), "%"),
        ]
    }

    /// Shuffle, repeat and which time a classic skin shows.
    fn playback_rows(&self) -> Vec<Row> {
        let player = self.player.borrow();
        vec![
            heading("Playlist"),
            toggle("shuffle", "Shuffle", player.shuffle()),
            toggle("repeat", "Repeat", player.repeat()),
            heading("Time"),
            choice(
                "time",
                "Show (classic skins)",
                if self.time_remaining() {
                    "remaining"
                } else {
                    "elapsed"
                },
                &[("Time elapsed", "elapsed"), ("Time remaining", "remaining")],
            ),
        ]
    }

    /// What a classic skin's visualizer shows, and the Milkdrop window's presets and cost.
    fn visualizer_rows(&self) -> Vec<Row> {
        let style = self.vis_style();
        let mode = match self.vis_mode() {
            VisMode::Analyzer => "analyzer",
            VisMode::Scope => "scope",
            VisMode::Off => "off",
        };
        let mut rows = vec![
            heading("In a classic skin"),
            choice(
                "vis.mode",
                "Shows",
                mode,
                &[
                    ("Spectrum analyzer", "analyzer"),
                    ("Oscilloscope", "scope"),
                    ("Nothing", "off"),
                ],
            ),
            choice(
                "vis.analyzer",
                "Analyzer colors",
                match style.analyzer {
                    AnalyzerStyle::Normal => "normal",
                    AnalyzerStyle::Fire => "fire",
                    AnalyzerStyle::Line => "line",
                },
                &[("Normal", "normal"), ("Fire", "fire"), ("Line", "line")],
            ),
            choice(
                "vis.thin",
                "Analyzer bars",
                if style.thin_bars { "1" } else { "0" },
                &[("Thick", "0"), ("Thin", "1")],
            ),
            toggle("vis.peaks", "Analyzer peaks", style.peaks),
            choice(
                "vis.scope",
                "Oscilloscope",
                match style.scope {
                    ScopeStyle::Dots => "dots",
                    ScopeStyle::Lines => "lines",
                    ScopeStyle::Solid => "solid",
                },
                &[("Dots", "dots"), ("Lines", "lines"), ("Solid", "solid")],
            ),
        ];
        rows.extend(self.milkdrop_rows());
        rows
    }

    /// The Milkdrop window's preset packs, browser, favorites, and rendering settings.
    fn milkdrop_rows(&self) -> Vec<Row> {
        let source = self.milkdrop_source_id();
        let packs = self.milkdrop_packs();
        let favorites = self.milkdrop_favorites();
        let mut source_options: Vec<(String, String)> = packs
            .iter()
            .map(|p| {
                (
                    format!("{} ({})", p.name, p.count),
                    format!("pack:{}", p.name),
                )
            })
            .collect();
        if !favorites.is_empty() {
            source_options.push((
                format!("Favorites ({})", favorites.len()),
                "favorites".into(),
            ));
        }
        if self.presets_folder().is_some() {
            source_options.push(("Custom folder".into(), "custom".into()));
        }
        let source_refs: Vec<(&str, &str)> = source_options
            .iter()
            .map(|(label, val)| (label.as_str(), val.as_str()))
            .collect();
        let current_preset = self.presets.current();
        let current_fav = current_preset.is_some_and(|p| self.is_favorite_preset(p));
        let mut fav_row = action(
            "milk.favorite",
            if current_fav {
                "Unfavorite Current Preset"
            } else {
                "Favorite Current Preset"
            },
        );
        fav_row.off = current_preset.is_none();
        let removable_pack = source
            .strip_prefix("pack:")
            .is_some_and(|name| packs.iter().any(|p| p.name == name && !p.built_in));
        let mut rows = vec![
            heading("Milkdrop window"),
            toggle(
                "milk.open",
                "Show the Visualizer window",
                self.milkdrop_shown(),
            ),
            choice("milk.source", "Preset source", &source, &source_refs),
            action("milk.browse", "Browse Presets…"),
            action("milk.import", "Import Preset Pack…"),
            fav_row,
        ];
        if removable_pack {
            rows.push(action("milk.delete_pack", "Remove Selected Pack"));
        }
        rows.extend([
            text(
                "Presets folder",
                &folder(self.presets_folder()).unwrap_or_else(|| "None chosen".into()),
            ),
            action("milk.choose", "Choose Presets Folder…"),
            toggle("milk.random", "Pick presets at random", self.vis_random()),
            slider(
                "milk.stay",
                "A preset stays",
                self.vis_stay(),
                (5, 120, 5),
                "s",
            ),
            choice(
                "milk.fps",
                "Frames a second",
                &self.vis_fps().to_string(),
                &[("30", "30"), ("60", "60")],
            ),
            choice(
                "milk.mesh",
                "Warp detail",
                if self.vis_mesh() == (24, 16) {
                    "coarse"
                } else {
                    "fine"
                },
                &[("Fine", "fine"), ("Coarse, costs less", "coarse")],
            ),
        ]);
        rows
    }

    /// The way to the Effects window, the output peak limiter, and the listener's own plug-ins.
    fn effects_rows(&self) -> Vec<Row> {
        let (limiter_on, holding_db, clipped_recently) = self.player.borrow().rack.peak_reading();
        let status = super::effects::peak_status_text(limiter_on, holding_db, clipped_recently);
        vec![
            heading("Output"),
            toggle("effects.limiter", "Peak limiter (−1 dBFS)", limiter_on),
            text("Limiter status", &status),
            heading("Effects rack"),
            action("effects.open", "Show Effects…"),
            text(
                "Your plug-ins",
                &folder(self.plugins_folder()).unwrap_or_else(|| "No folder on this system".into()),
            ),
            action("plugins.reveal", "Show Plug-ins Folder"),
        ]
    }

    /// The app's version, update check, and where its settings are kept.
    fn about_rows(&self) -> Vec<Row> {
        use super::update::Status;
        let mut rows = vec![text("Alpaca", env!("CARGO_PKG_VERSION"))];
        let mut check_btn = action("update.check", "Check for Updates");
        match self.accounts.app_update() {
            Status::Idle => {}
            Status::Checking => {
                rows.push(text("Updates", "Checking…"));
                check_btn.off = true;
            }
            Status::UpToDate => rows.push(text("Updates", "Up to date")),
            Status::Available(latest) => {
                rows.push(text(
                    "Updates",
                    &format!("Version {} is available", latest.version),
                ));
                rows.push(action("update.open", "Download Update…"));
            }
            Status::Failed(why) => rows.push(text("Updates", why)),
        }
        rows.push(check_btn);
        rows.push(text(
            "Settings",
            &folder(self.config.clone()).unwrap_or_else(|| "Not kept on this system".into()),
        ));
        rows.push(action("settings.reveal", "Show Settings Folder"));
        rows
    }

    /// Starts an off-main-thread check against `https://alpaca.fm/update.json`.
    fn check_app_update(&mut self) {
        use super::update::{self, Status};
        if matches!(self.accounts.app_update(), Status::Checking) {
            return;
        }
        self.accounts.set_app_update(Status::Checking);
        self.panels_stale = true;
        self.accounts.start("", move || {
            let status = update::check(update::UPDATE_URL, env!("CARGO_PKG_VERSION"));
            super::accounts::News::AppUpdate(status)
        });
    }

    /// Sets the preference `id` to `value` as a row's [`Row::value`] spells values out, or does
    /// the action `id`. What it does not know it leaves alone.
    pub fn set_preference(&mut self, id: &str, value: &str) {
        if self.set_library_row(id) || self.set_source_row(id, value) {
            return;
        }
        let on = value == "1";
        match id {
            "skin" => {
                if let Some(file) = self.skin_file(value) {
                    self.wear(&file);
                }
            }
            "skin.museum" => self.command(command::SKIN_MUSEUM),
            "skin.open" => self.command(command::OPEN_SKIN),
            "double" => self.set_zoom(if on { 2 } else { 1 }),
            "ontop" => self.set_on_top(on),
            "opacity" => {
                if let Ok(percent) = value.parse::<f64>() {
                    self.set_opacity(percent.round() as i32);
                }
            }
            "shuffle" => {
                if self.player.borrow().shuffle() != on {
                    self.command(command::SHUFFLE);
                }
            }
            "repeat" => {
                if self.player.borrow().repeat() != on {
                    self.command(command::REPEAT);
                }
            }
            "time" => self.set_time_remaining(value == "remaining"),
            "vis.mode" => self.set_vis_mode(match value {
                "scope" => VisMode::Scope,
                "off" => VisMode::Off,
                _ => VisMode::Analyzer,
            }),
            "vis.analyzer" | "vis.thin" | "vis.peaks" | "vis.scope" => {
                self.settings.set(id, Some(value));
                self.apply_switches();
            }
            "milk.random" => self.set_vis_random(on),
            "milk.open" => {
                if self.milkdrop_shown() != on {
                    self.command(command::MILKDROP_WINDOW);
                }
            }
            "milk.source" => self.set_milkdrop_source(value),
            "milk.browse" => self.command(command::MILKDROP_PRESETS),
            "milk.import" => self.command(command::IMPORT_PRESET_PACK),
            "milk.favorite" => self.toggle_favorite_current_preset(),
            "milk.delete_pack" => self.delete_selected_milkdrop_pack(),
            "milk.choose" => self.request(Request::Ask(Ask::Presets)),
            "milk.stay" => {
                if let Ok(seconds) = value.parse::<f64>() {
                    let seconds = (seconds.round() as i32).clamp(5, 600);
                    self.settings.set(id, Some(&seconds.to_string()));
                }
            }
            "milk.fps" => self
                .settings
                .set(id, Some(if value == "60" { "60" } else { "30" })),
            "milk.mesh" => self
                .settings
                .set(id, Some(if value == "coarse" { "coarse" } else { "fine" })),
            "effects.limiter" => {
                self.load_effects();
                self.player.borrow_mut().rack.set_limiter_on(on);
                self.keep_effects();
            }
            "effects.open" => self.show_effects(),
            "plugins.reveal" => {
                if let Some(folder) = self.plugins_folder() {
                    // the folder is made when the first plug-in is added: make it now
                    let _ = std::fs::create_dir_all(&folder);
                    self.request(Request::Reveal(folder));
                }
            }
            "skins.reveal" => {
                if let Some(folder) = self.skins_folder() {
                    // the folder is the listener's to fill: it is there from the first look
                    let _ = std::fs::create_dir_all(&folder);
                    self.request(Request::Reveal(folder));
                }
            }
            "settings.reveal" => {
                if let Some(folder) = self.config.clone() {
                    self.request(Request::Reveal(folder));
                }
            }
            "update.check" => self.check_app_update(),
            "update.open" => {
                if let super::update::Status::Available(latest) = self.accounts.app_update() {
                    let page = latest.page.clone();
                    self.request(Request::Browse(page));
                }
            }
            _ => {}
        }
    }
}

/// A folder's path as text to show, when there is one.
fn folder(path: Option<PathBuf>) -> Option<String> {
    path.map(|p| p.to_string_lossy().into_owned())
}
