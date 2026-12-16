// SPDX-License-Identifier: GPL-3.0-or-later

//! The preferences: what the listener can set, built into a unified [`SettingsModel`] and
//! updated via [`App::set_preference`].

use std::path::{Path, PathBuf};
use std::time::Duration;

use alpaca_prefs::{
    build_settings_model, Capabilities, PlaybackSnapshot, PrefsSnapshot, PresetPackOption, Route,
    SettingsModel, SkinOption, SkinsSnapshot, UpdateSnapshot, VisualizerSnapshot,
};
use walkit::classic::vis::{AnalyzerStyle, ScopeStyle, VisMode, VisStyle};

use super::{command, App, Ask, Request};
use crate::vis;

/// Duration an undo confirmation toast stays visible.
pub(super) const TOAST_SHOWS: Duration = Duration::from_secs(5);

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
        self.panels_stale = true;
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
        self.panels_stale = true;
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

    /// Seconds a preset stays before the next one blends in (stored per visualization plug-in).
    pub fn vis_stay(&self) -> i32 {
        let key = match self.vis_engine() {
            crate::VisEngine::Milkdrop => "milk.stay",
            crate::VisEngine::Avs => "avs.stay",
        };
        let kept = self.settings.get(key).and_then(|v| v.parse().ok());
        kept.unwrap_or(vis::STAY_SECONDS as i32).clamp(5, 600)
    }

    /// Frames a second the active visualization plug-in draws (stored per plug-in).
    pub fn vis_fps(&self) -> i32 {
        let key = match self.vis_engine() {
            crate::VisEngine::Milkdrop => "milk.fps",
            crate::VisEngine::Avs => "avs.fps",
        };
        match self.settings.get(key) {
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

    /// The folder of presets the listener picked for the active visualization plug-in.
    fn presets_folder(&self) -> Option<PathBuf> {
        self.options.presets.clone().or_else(|| {
            self.settings
                .get(self.custom_presets_key())
                .map(PathBuf::from)
        })
    }

    // unified Settings model

    /// Captures live application state into a portable [`PrefsSnapshot`].
    pub(super) fn prefs_snapshot_for(&self, route: &Route) -> PrefsSnapshot {
        let detail_for = match route {
            Route::SourceDetail(id) => Some(id.as_str()),
            _ => None,
        };
        let toast = self
            .prefs_toast
            .as_ref()
            .and_then(|(t, at)| (at.elapsed() < TOAST_SHOWS).then(|| t.clone()));

        PrefsSnapshot {
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            local_folders: self.local_folders_snapshot(),
            local_tracks_count: self.local_tracks_count(),
            local_scan_status: self.local_scan_status(),
            write_ratings_to_files: self.write_ratings_to_files(),
            local_advanced_expanded: self.local_advanced_expanded,
            added_sources: self.added_source_summaries(detail_for),
            addable_sources: self.addable_source_descriptors(),
            external_source_note: self.accounts.install_note().map(str::to_string),
            rack: self.rack_model(),
            user_plugins: self.user_plugin_vms(),
            playback: self.playback_snapshot(),
            skins: self.skins_snapshot(),
            visualizer: self.visualizer_snapshot(),
            locale_pref: self.locale_preference().to_string(),
            system_locale_tag: self.system_locale.clone(),
            update: self.update_snapshot(),
            toast,
        }
    }

    /// Builds the unified Settings model for the current route and locale.
    pub fn settings_model(&self) -> SettingsModel {
        self.settings_model_for(&self.last_prefs_route)
    }

    /// Builds the unified Settings model for an explicit `route` and the current locale.
    pub fn settings_model_for(&self, route: &Route) -> SettingsModel {
        let snap = self.prefs_snapshot_for(route);
        build_settings_model(&snap, route, self.locale(), Capabilities::DESKTOP)
    }

    fn playback_snapshot(&self) -> PlaybackSnapshot {
        let player = self.player.borrow();
        PlaybackSnapshot {
            shuffle: player.shuffle(),
            repeat: player.repeat(),
            crossfade: false,
            time_remaining: self.time_remaining(),
        }
    }

    fn skins_snapshot(&self) -> SkinsSnapshot {
        let worn = self.skin_name();
        let files = self.skins();
        let mut skins: Vec<SkinOption> = files.iter().map(|file| skin_option(file)).collect();
        if !worn.is_empty() && !files.contains(&worn) {
            skins.push(skin_option(&worn));
        }
        let current_label = Path::new(&worn)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| worn.clone());
        let color_themes = self
            .skin
            .as_ref()
            .map(|skin| skin.runtime.color_themes())
            .unwrap_or_default();
        let active_color_theme = self
            .skin
            .as_ref()
            .and_then(|skin| skin.runtime.color_theme().map(str::to_string));

        SkinsSnapshot {
            current_value: worn,
            current_label,
            skins,
            color_themes,
            active_color_theme,
            double_size: self.zoom > 1,
            always_on_top: self.on_top,
            opacity: self.opacity,
            ..SkinsSnapshot::default()
        }
    }

    fn visualizer_snapshot(&self) -> VisualizerSnapshot {
        let style = self.vis_style();
        let classic_vis_mode = match self.vis_mode() {
            VisMode::Analyzer => "analyzer",
            VisMode::Scope => "scope",
            VisMode::Off => "off",
        };
        let classic_analyzer = match style.analyzer {
            AnalyzerStyle::Normal => "normal",
            AnalyzerStyle::Fire => "fire",
            AnalyzerStyle::Line => "line",
        };
        let classic_scope = match style.scope {
            ScopeStyle::Dots => "dots",
            ScopeStyle::Lines => "lines",
            ScopeStyle::Solid => "solid",
        };
        let custom_folder = self.presets_folder();
        let custom_folder_label = custom_folder.map(|p| p.to_string_lossy().into_owned());
        let current_preset = self.presets.current();

        VisualizerSnapshot {
            engine: self.vis_engine().as_str().to_string(),
            show_window: self.milkdrop_shown(),
            preset_source: self.milkdrop_source_id(),
            packs: self
                .milkdrop_packs()
                .into_iter()
                .map(|p| PresetPackOption {
                    value: format!("pack:{}", p.name),
                    name: p.name,
                    count: p.count,
                    built_in: p.built_in,
                })
                .collect(),
            favorites_count: self.milkdrop_favorites().len(),
            has_custom_folder: custom_folder_label.is_some(),
            custom_folder_label,
            can_favorite_current: current_preset.is_some(),
            current_is_favorite: current_preset.is_some_and(|p| self.is_favorite_preset(p)),
            random_presets: self.vis_random(),
            stay_seconds: self.vis_stay(),
            fps: self.vis_fps(),
            warp_mesh: if self.vis_mesh() == (24, 16) {
                "coarse".into()
            } else {
                "fine".into()
            },
            classic_vis_mode: classic_vis_mode.into(),
            classic_analyzer: classic_analyzer.into(),
            classic_thin: style.thin_bars,
            classic_peaks: style.peaks,
            classic_scope: classic_scope.into(),
            advanced_expanded: self.vis_advanced_expanded,
        }
    }

    fn update_snapshot(&self) -> UpdateSnapshot {
        use super::update::Status;
        match self.accounts.app_update() {
            Status::Idle => UpdateSnapshot::Idle,
            Status::Checking => UpdateSnapshot::Checking,
            Status::UpToDate => UpdateSnapshot::UpToDate,
            Status::Available(latest) => UpdateSnapshot::Available {
                version: latest.version.clone(),
            },
            Status::Failed(reason) => UpdateSnapshot::Failed {
                reason: reason.clone(),
            },
        }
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

    /// Sets the preference `id` to `value`, or performs the named action `id`.
    /// Unknown identifiers are ignored.
    pub fn set_preference(&mut self, id: &str, value: &str) {
        if self.set_library_row(id) || self.set_source_row(id, value) {
            self.panels_stale = true;
            return;
        }
        if let Some(source_id) = id.strip_prefix("sources.add.") {
            if self.add_builtin_source(source_id) {
                self.last_prefs_route = Route::SourceDetail(source_id.to_string());
            }
            self.panels_stale = true;
            return;
        }
        if let Some(index) = id.strip_prefix("plugins.remove.") {
            if let Ok(index) = index.parse::<usize>() {
                self.remove_plugin(index);
            }
            self.panels_stale = true;
            return;
        }
        self.apply_known_preference(id, value);
        self.panels_stale = true;
    }

    fn apply_known_preference(&mut self, id: &str, value: &str) {
        let on = value == "1";
        match id {
            "disclosure.library.advanced" => {
                self.local_advanced_expanded = !self.local_advanced_expanded;
            }
            "disclosure.vis.advanced" => {
                self.vis_advanced_expanded = !self.vis_advanced_expanded;
            }
            "skin" => {
                if let Some(file) = self.skin_file(value) {
                    self.wear(&file);
                }
            }
            "skin.theme" => self.select_color_theme(value),
            "skin.museum" => self.command(command::SKIN_MUSEUM),
            "skin.open" => self.command(command::OPEN_SKIN),
            "double" => self.set_zoom(if on { 2 } else { 1 }),
            "ontop" => self.set_on_top(on),
            "opacity" => {
                if let Ok(percent) = value.parse::<f64>() {
                    self.set_opacity(percent.round() as i32);
                }
            }
            "locale" => self.set_locale_preference(value),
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
            "vis.engine" => self.set_vis_engine(crate::VisEngine::from_setting(value)),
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
                    let key = match self.vis_engine() {
                        crate::VisEngine::Milkdrop => "milk.stay",
                        crate::VisEngine::Avs => "avs.stay",
                    };
                    self.settings.set(key, Some(&seconds.to_string()));
                }
            }
            "milk.fps" => {
                let key = match self.vis_engine() {
                    crate::VisEngine::Milkdrop => "milk.fps",
                    crate::VisEngine::Avs => "avs.fps",
                };
                self.settings
                    .set(key, Some(if value == "60" { "60" } else { "30" }));
            }
            "library.write_ratings" => self.settings.set(id, Some(if on { "1" } else { "0" })),
            "milk.mesh" => self
                .settings
                .set(id, Some(if value == "coarse" { "coarse" } else { "fine" })),
            "effects.limiter" => {
                self.load_effects();
                self.player.borrow_mut().rack.set_limiter_on(on);
                self.keep_effects();
            }
            "effects.open" => self.show_effects(),
            "plugins.add" => self.request(Request::Ask(Ask::Plugin)),
            "plugins.reveal" => {
                if let Some(folder) = self.plugins_folder() {
                    let _ = std::fs::create_dir_all(&folder);
                    self.request(Request::Reveal(folder));
                }
            }
            "skins.reveal" => {
                if let Some(folder) = self.skins_folder() {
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

fn skin_option(file: &str) -> SkinOption {
    let path = Path::new(file);
    let label = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| file.to_string());
    let summary = match path.extension().and_then(|e| e.to_str()) {
        Some(ext) if ext.eq_ignore_ascii_case("wal") => "Modern".to_string(),
        Some(ext) if ext.eq_ignore_ascii_case("wsz") => "Classic".to_string(),
        _ => String::new(),
    };
    SkinOption {
        label,
        value: file.to_string(),
        summary,
    }
}
