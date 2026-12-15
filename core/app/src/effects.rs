// SPDX-License-Identifier: GPL-3.0-or-later

//! The effect plug-ins: those that come with the app and the listener's own, and the rack as
//! the pages of the Effects window.

use std::path::{Path, PathBuf};

use super::{App, Ask, Request};
use alpaca_i18n::{fmt1, tr, Key, Locale};
use alpaca_player::rack::Rack;
use alpaca_ui::panel::{Fader, Kind, Page, Row};
use rackkit::lua::{Param, Taper, Widget};

impl App {
    /// Where the listener's own plug-ins are kept: in the app's folder, beside its settings.
    pub(super) fn plugins_folder(&self) -> Option<PathBuf> {
        self.config.as_ref().map(|config| config.join("Plugins"))
    }

    /// Loads every plug-in once, those that come with the app and the listener's own, and
    /// puts each back as the listener left it. A file that is not a plug-in is named on the
    /// standard error, with the reason.
    pub fn load_effects(&mut self) {
        if self.effects_loaded {
            return;
        }
        self.effects_loaded = true;
        let mut player = self.player.borrow_mut();
        player.rack.ensure_builtin_eq();
        for (folder, mine) in [
            (Some(self.resources.join("plugins")), false),
            (self.plugins_folder(), true),
        ] {
            let Some(folder) = folder else {
                continue;
            };
            for (name, added) in add_folder(&mut player.rack, &folder) {
                match added {
                    Ok(index) if mine => {
                        self.own
                            .insert(player.rack.effects()[index].plugin.info.id.clone());
                    }
                    Ok(_) => {}
                    Err(reason) => eprintln!("alpaca: {name}: {reason}"),
                }
            }
        }
        if let Some(left) = self.settings.get("effects") {
            player.rack.restore(left);
        }
    }

    /// Switches on the effect with the id or the name `id`, for the command line.
    pub(super) fn switch_on(&mut self, id: &str) {
        self.load_effects();
        let mut player = self.player.borrow_mut();
        let found = player.rack.effects().iter().position(|e| {
            // the whole id, its last word, or the name as the rack shows it
            let info = &e.plugin.info;
            info.id == id
                || info.id.rsplit('.').next() == Some(id)
                || info.name.eq_ignore_ascii_case(id)
        });
        match found {
            Some(index) => player.rack.set_on(index, true),
            None => eprintln!("alpaca: no effect {id}"),
        }
    }

    /// Takes the plug-in file at `file` into the rack and keeps a copy in the app's folder
    /// under its id, so a newer version takes the older one's place. Gives its place in the
    /// rack, or why it is not a plug-in the app can run.
    ///
    /// # Errors
    /// Says why the file is not a plug-in or could not be kept.
    pub fn add_plugin(&mut self, file: &Path) -> Result<usize, String> {
        self.load_effects();
        let source = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
        let (index, id) = {
            let mut player = self.player.borrow_mut();
            let index = player.rack.add(&source)?;
            (index, player.rack.effects()[index].plugin.info.id.clone())
        };
        if let Some(folder) = self.plugins_folder() {
            let _ = std::fs::create_dir_all(&folder);
            let _ = std::fs::write(folder.join(format!("{id}.lua")), source);
        }
        self.own.insert(id);
        self.keep_effects();
        Ok(index)
    }

    /// Whether effect `index` of the rack is a plug-in the listener added.
    pub fn is_own(&self, index: usize) -> bool {
        let player = self.player.borrow();
        player
            .rack
            .effects()
            .get(index)
            .is_some_and(|e| self.own.contains(&e.plugin.info.id))
    }

    /// Takes a plug-in the listener added out of the rack and out of the app's folder.
    pub fn remove_plugin(&mut self, index: usize) {
        if !self.is_own(index) {
            return;
        }
        let id = {
            let mut player = self.player.borrow_mut();
            let id = player.rack.effects()[index].plugin.info.id.clone();
            player.rack.remove(index);
            id
        };
        self.own.remove(&id);
        if let Some(folder) = self.plugins_folder() {
            let _ = std::fs::remove_file(folder.join(format!("{id}.lua")));
        }
    }

    /// Writes down which effects are on and where their controls stand.
    pub(super) fn keep_effects(&mut self) {
        if self.effects_loaded {
            let state = self.player.borrow().rack.state();
            self.settings.set("effects", Some(&state));
        }
    }
}

/// How many places a slider of the Effects window has between a control's least and most.
const SLIDER_STEPS: i32 = 200;
/// How many places a vertical fader of the Effects window has between its least and most.
const FADER_STEPS: i32 = 1000;

/// Formats the live peak limiter status line shared by Effects and Preferences.
pub(super) fn peak_status_text(
    locale: Locale,
    limiter_on: bool,
    holding_db: f32,
    clipped_recently: bool,
) -> String {
    if limiter_on {
        if holding_db < -0.1 {
            fmt1(locale, Key::EffectsLimitingDb, &format!("{holding_db:.1}"))
        } else {
            tr(locale, Key::EffectsActiveCeiling).into()
        }
    } else if clipped_recently {
        tr(locale, Key::EffectsClipping).into()
    } else {
        tr(locale, Key::CommonOff).into()
    }
}

impl App {
    /// Output page with the peak limiter toggle and live status readout.
    fn output_effect_page(
        &self,
        limiter_on: bool,
        holding_db: f32,
        clipped_recently: bool,
    ) -> Page {
        let locale = self.locale();
        let mut limiter_row = row(
            "limiter",
            tr(locale, Key::PrefsEffectsPeakLimiter),
            Kind::Toggle(limiter_on),
        );
        limiter_row.help = tr(locale, Key::EffectsPeakLimiterHelp).into();
        Page {
            title: tr(locale, Key::PrefsSectionOutput).into(),
            lit: limiter_on,
            rows: vec![
                row(
                    "",
                    tr(locale, Key::EffectsPeakLimiterHeading),
                    Kind::Heading,
                ),
                limiter_row,
                row(
                    "",
                    tr(locale, Key::CommonStatus),
                    Kind::Text(peak_status_text(
                        locale,
                        limiter_on,
                        holding_db,
                        clipped_recently,
                    )),
                ),
            ],
        }
    }

    /// The rack as pages of rows, a page for each effect: whether it is on, its presets, its
    /// controls, chain order, who made it, and the plug-ins added or taken out, followed by an
    /// Output page for the peak limiter. With no effect there is one page to add the first from
    /// and the Output page.
    pub fn effect_pages(&self) -> Vec<Page> {
        let locale = self.locale();
        let add = || row("add", tr(locale, Key::EffectsAddPlugin), Kind::Action);
        let player = self.player.borrow();
        let effects = player.rack.effects();
        let (limiter_on, holding_db, clipped_recently) = player.rack.peak_reading();
        let output_page = self.output_effect_page(limiter_on, holding_db, clipped_recently);
        if effects.is_empty() {
            return vec![
                Page {
                    title: tr(locale, Key::PrefsPageEffects).into(),
                    lit: false,
                    rows: vec![
                        row(
                            "",
                            tr(locale, Key::EffectsPlugins),
                            Kind::Text(tr(locale, Key::CommonNoneYet).into()),
                        ),
                        add(),
                    ],
                },
                output_page,
            ];
        }
        let count = effects.len();
        let mut pages: Vec<Page> = effects
            .iter()
            .enumerate()
            .map(|(index, effect)| {
                let info = &effect.plugin.info;
                let mut rows = vec![row(
                    "on",
                    tr(locale, Key::CommonOn),
                    Kind::Toggle(effect.on),
                )];
                let presets = &effect.plugin.presets;
                if !presets.is_empty() {
                    // the preset whose every value is where the controls stand
                    let now = presets.iter().position(|preset| {
                        preset.values.iter().all(|(index, v)| {
                            effect
                                .values
                                .get(*index)
                                .is_some_and(|at| (at - v).abs() < 1e-4)
                        })
                    });
                    let options = presets
                        .iter()
                        .enumerate()
                        .map(|(i, preset)| (preset.name.clone(), i.to_string()))
                        .collect();
                    let value =
                        now.map_or(tr(locale, Key::CommonCustom).to_string(), |i| i.to_string());
                    rows.push(row(
                        "preset",
                        tr(locale, Key::EffectsPreset),
                        Kind::Choice { value, options },
                    ));
                }
                let (params, values) = (&effect.plugin.params, &effect.values);
                if effect.plugin.ui.is_empty() {
                    let controls = params.iter().zip(values).enumerate();
                    rows.extend(controls.map(|(i, (param, value))| control(i, param, *value)));
                } else {
                    self.lay_out(
                        &info.id,
                        "",
                        &effect.plugin.ui,
                        params,
                        values,
                        false,
                        &mut rows,
                    );
                    // what follows is no part of the last group
                    rows.push(row("", "", Kind::Heading));
                }
                if !effect.error.is_empty() {
                    rows.push(row(
                        "",
                        tr(locale, Key::CommonFailed),
                        Kind::Text(effect.error.clone()),
                    ));
                }
                let by = [info.author.as_str(), info.version.as_str()]
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(", ");
                if !by.is_empty() {
                    rows.push(row("", tr(locale, Key::CommonBy), Kind::Text(by)));
                }
                if count > 1 {
                    let mut up = row("move.up", tr(locale, Key::EffectsMoveUp), Kind::Action);
                    up.off = index == 0;
                    up.help = tr(locale, Key::EffectsMoveUpHelp).into();
                    let mut down = row("move.down", tr(locale, Key::EffectsMoveDown), Kind::Action);
                    down.off = index + 1 >= count;
                    down.help = tr(locale, Key::EffectsMoveDownHelp).into();
                    rows.push(up);
                    rows.push(down);
                }
                if self.own.contains(&info.id) {
                    rows.push(row(
                        "remove",
                        tr(locale, Key::EffectsRemovePlugin),
                        Kind::Action,
                    ));
                }
                rows.push(add());
                Page {
                    title: info.name.clone(),
                    lit: effect.on,
                    rows,
                }
            })
            .collect();
        pages.push(output_page);
        pages
    }

    /// Sets the row `id` of the Effects' page `effect`, an effect by its place in the rack,
    /// to `value` as [`App::effect_pages`] spells values out, or does the action `id`.
    pub fn set_effect_row(&mut self, effect: usize, id: &str, value: &str) {
        match id {
            "add" => self.request(Request::Ask(Ask::Plugin)),
            "remove" => self.remove_plugin(effect),
            "limiter" => {
                self.load_effects();
                self.player.borrow_mut().rack.set_limiter_on(value == "1");
                self.keep_effects();
            }
            "move.up" => {
                if let Some(target) = effect.checked_sub(1) {
                    self.move_effect_to(effect, target);
                }
            }
            "move.down" => self.move_effect_to(effect, effect + 1),
            "on" => self.player.borrow_mut().rack.set_on(effect, value == "1"),
            "preset" => {
                if let Ok(preset) = value.parse() {
                    self.player.borrow_mut().rack.apply_preset(effect, preset);
                }
            }
            "reset" => self.reset_effect_params(effect),
            _ => self.set_effect_widget_row(effect, id, value),
        }
    }

    fn move_effect_to(&mut self, from: usize, target: usize) {
        let moved = {
            let mut player = self.player.borrow_mut();
            let len = player.rack.effects().len();
            if from < len && target < len {
                player.rack.move_effect(from, target);
                true
            } else {
                false
            }
        };
        if moved {
            self.keep_effects();
            self.show_effect_page(target);
        }
    }

    fn reset_effect_params(&mut self, effect: usize) {
        let mut player = self.player.borrow_mut();
        if let Some(eff) = player.rack.effects().get(effect) {
            let defaults: Vec<(usize, f32)> = eff
                .plugin
                .params
                .iter()
                .enumerate()
                .map(|(i, p)| (i, p.default))
                .collect();
            for (i, default) in defaults {
                player.rack.set_value(effect, i, default);
            }
        }
    }

    fn set_effect_widget_row(&mut self, effect: usize, id: &str, value: &str) {
        if let Some(group_key) = id.strip_prefix("g.") {
            let plugin_id = self
                .player
                .borrow()
                .rack
                .effects()
                .get(effect)
                .map(|e| e.plugin.info.id.clone());
            if let Some(plugin_id) = plugin_id {
                self.collapsed_groups
                    .insert((plugin_id, group_key.to_string()), value == "1");
            }
            return;
        }
        if let Some(target_id) = id.strip_prefix("reset.") {
            let param = target_id
                .strip_prefix("p.")
                .or_else(|| target_id.strip_prefix("f."))
                .and_then(|n| n.parse::<usize>().ok());
            if let Some(param) = param {
                let mut player = self.player.borrow_mut();
                if let Some(default) = player
                    .rack
                    .effects()
                    .get(effect)
                    .and_then(|e| e.plugin.params.get(param))
                    .map(|p| p.default)
                {
                    player.rack.set_value(effect, param, default);
                }
            }
            return;
        }
        let (param, steps) =
            if let Some(n) = id.strip_prefix("p.").and_then(|n| n.parse::<usize>().ok()) {
                (n, SLIDER_STEPS)
            } else if let Some(n) = id.strip_prefix("f.").and_then(|n| n.parse::<usize>().ok()) {
                (n, FADER_STEPS)
            } else {
                return;
            };
        let (plugin_id, expanded_keys) = {
            let mut player = self.player.borrow_mut();
            let Some(eff) = player.rack.effects().get(effect) else {
                return;
            };
            let Some(spec) = eff.plugin.params.get(param) else {
                return;
            };
            let Ok(number) = value.parse::<f32>() else {
                return;
            };
            let to = match &spec.kind {
                // a slider or fader's place between the least and the most
                rackkit::lua::Kind::Number => from_slider(spec, number / steps as f32),
                rackkit::lua::Kind::Toggle | rackkit::lua::Kind::Choice(_) => number,
            };
            let expand = if spec.kind == rackkit::lua::Kind::Toggle && to >= 0.5 {
                let mut keys = Vec::new();
                collect_gated_groups(&eff.plugin.ui, "", param, &mut keys);
                (eff.plugin.info.id.clone(), keys)
            } else {
                (String::new(), Vec::new())
            };
            player.rack.set_value(effect, param, to);
            expand
        };
        // Turning a group's enabledBy toggle ON automatically expands the group.
        for key in expanded_keys {
            self.collapsed_groups
                .insert((plugin_id.clone(), key), false);
        }
    }
}

/// Adds every `.lua` file of the folder `dir` to `rack`, by name. Gives each file's name with
/// its place in the rack, or why it was refused.
fn add_folder(rack: &mut Rack, dir: &Path) -> Vec<(String, Result<usize, String>)> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|entries| entries.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    files.retain(|path| {
        path.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("lua"))
    });
    files.sort();
    let has_eq = rack.eq_index().is_some();
    files
        .iter()
        .filter(|file| {
            // The built-in 10-band EQ is preloaded in Player::silent(); keep its live state.
            !(has_eq
                && file
                    .file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case("eq_10.lua")))
        })
        .map(|file| {
            let name = file
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let added = std::fs::read_to_string(file)
                .map_err(|e| e.to_string())
                .and_then(|source| rack.add(&source));
            (name, added)
        })
        .collect()
}

fn row(id: &str, label: &str, kind: Kind) -> Row {
    Row {
        id: id.to_string(),
        label: label.to_string(),
        kind,
        off: false,
        help: String::new(),
    }
}

/// The row of the control `param`, the plug-in's `index`th, where it stands at `value`.
fn control(index: usize, param: &Param, value: f32) -> Row {
    let kind = match &param.kind {
        rackkit::lua::Kind::Toggle => Kind::Toggle(value >= 0.5),
        rackkit::lua::Kind::Choice(options) => {
            // the option nearest to where the control stands
            let nearest = options
                .iter()
                .min_by(|a, b| (a.1 - value).abs().total_cmp(&(b.1 - value).abs()));
            Kind::Choice {
                value: nearest.map_or(String::new(), |(_, v)| v.to_string()),
                options: options
                    .iter()
                    .map(|(name, v)| (name.clone(), v.to_string()))
                    .collect(),
            }
        }
        rackkit::lua::Kind::Number => {
            let part = to_slider(param, value);
            Kind::Slider {
                value: (part * SLIDER_STEPS as f32).round() as i32,
                min: 0,
                max: SLIDER_STEPS,
                step: 1,
                unit: String::new(),
                text: param.readout(value),
            }
        }
    };
    let mut made = row(&format!("p.{index}"), &param.name, kind);
    made.help.clone_from(&param.help);
    made
}

/// Maps a normalized `[0, 1]` slider position into `param`'s `[min, max]` range.
fn from_slider(param: &Param, part: f32) -> f32 {
    let part = part.clamp(0.0, 1.0);
    match param.taper {
        Taper::Log if param.min > 0.0 && param.max > param.min => {
            param.min * (param.max / param.min).powf(part)
        }
        Taper::Linear | Taper::Log => param.min + (param.max - param.min) * part,
    }
}

/// Maps `value` in `param`'s `[min, max]` range into a normalized `[0, 1]` slider position.
fn to_slider(param: &Param, value: f32) -> f32 {
    let span = param.max - param.min;
    if span <= 0.0 {
        return 0.0;
    }
    match param.taper {
        Taper::Log if param.min > 0.0 && param.max > param.min => {
            let clamped = value.clamp(param.min, param.max);
            (clamped / param.min).ln() / (param.max / param.min).ln()
        }
        Taper::Linear | Taper::Log => (value - param.min) / span,
    }
}

/// Compact top readout for a vertical fader (omits `"dB"` so dense EQ banks stay crisp).
fn fader_readout(param: &Param, value: f32) -> String {
    if param.unit == "db" {
        if value.abs() < 0.05 {
            "0.0".to_string()
        } else {
            format!("{value:+.1}")
        }
    } else {
        param.readout(value)
    }
}

/// Builds one [`Fader`] for parameter `index` at `value`.
fn build_fader(
    index: usize,
    param: &Param,
    value: f32,
    label: Option<&str>,
    help: Option<&str>,
) -> Fader {
    let pos = |v: f32| (to_slider(param, v) * FADER_STEPS as f32).round() as i32;
    let zero = (param.min < 0.0 && param.max > 0.0).then(|| pos(0.0));
    Fader {
        id: format!("f.{index}"),
        label: label.unwrap_or(&param.name).to_string(),
        value: pos(value),
        default: pos(param.default),
        min: 0,
        max: FADER_STEPS,
        zero,
        text: fader_readout(param, value),
        help: help.unwrap_or(&param.help).to_string(),
    }
}

/// Builds the left scale gutter ticks for a bank of faders sharing `spec`'s range.
fn fader_scale(spec: &Param) -> Vec<(i32, String)> {
    if spec.min < 0.0 && spec.max > 0.0 {
        vec![
            (FADER_STEPS, format!("{:+.0}", spec.max)),
            (FADER_STEPS * 3 / 4, format!("{:+.0}", spec.max * 0.5)),
            (FADER_STEPS / 2, "0".to_string()),
            (FADER_STEPS / 4, format!("{:+.0}", spec.min * 0.5)),
            (0, format!("{:+.0}", spec.min)),
        ]
    } else {
        vec![
            (FADER_STEPS, format!("{:.0}", spec.max)),
            (
                FADER_STEPS / 2,
                format!("{:.0}", f32::midpoint(spec.min, spec.max)),
            ),
            (0, format!("{:.0}", spec.min)),
        ]
    }
}

/// Collects group keys whose `enabled_by` matches `param` (recursing through rows and groups).
fn collect_gated_groups(widgets: &[Widget], prefix: &str, param: usize, out: &mut Vec<String>) {
    for (place, widget) in widgets.iter().enumerate() {
        let key = if prefix.is_empty() {
            place.to_string()
        } else {
            format!("{prefix}.{place}")
        };
        match widget {
            Widget::Group {
                items, enabled_by, ..
            } => {
                if *enabled_by == Some(param) {
                    out.push(key.clone());
                }
                collect_gated_groups(items, &key, param, out);
            }
            Widget::Row { items, .. } => {
                collect_gated_groups(items, &key, param, out);
            }
            _ => {}
        }
    }
}

impl App {
    /// The rows of a plug-in's own layout: fader banks for rows of faders, side-by-side
    /// columns for rows of groups or controls, and collapsible group cards with their switch in
    /// the header. What is in a group whose switch is off, or in one inside it, is `off`.
    #[allow(clippy::too_many_arguments)]
    fn lay_out(
        &self,
        plugin_id: &str,
        prefix: &str,
        widgets: &[Widget],
        params: &[Param],
        values: &[f32],
        off: bool,
        rows: &mut Vec<Row>,
    ) {
        let at = |index: usize| Some((params.get(index)?, *values.get(index)?));
        for (place, widget) in widgets.iter().enumerate() {
            let key = if prefix.is_empty() {
                place.to_string()
            } else {
                format!("{prefix}.{place}")
            };
            match widget {
                Widget::Control { param, label, help } => {
                    if let Some((spec, value)) = at(*param) {
                        let mut made = control(*param, spec, value);
                        if let Some(label) = label {
                            made.label.clone_from(label);
                        }
                        if let Some(help) = help {
                            made.help.clone_from(help);
                        }
                        made.off = off;
                        rows.push(made);
                    }
                }
                Widget::Fader { param, label, help } => {
                    if let Some((spec, value)) = at(*param) {
                        let fader =
                            build_fader(*param, spec, value, label.as_deref(), help.as_deref());
                        let mut made = row(
                            "",
                            "",
                            Kind::FaderBank {
                                faders: vec![fader],
                                scale: Vec::new(),
                            },
                        );
                        made.off = off;
                        rows.push(made);
                    }
                }
                Widget::Label(said) => {
                    let mut made = row("", said, Kind::Text(String::new()));
                    made.off = off;
                    rows.push(made);
                }
                Widget::Row { items, help } => {
                    self.lay_out_row(
                        plugin_id,
                        &key,
                        items,
                        help.as_deref(),
                        params,
                        values,
                        off,
                        rows,
                    );
                }
                Widget::Group {
                    name,
                    items,
                    enabled_by,
                    help,
                    collapsed,
                } => {
                    self.lay_out_group(
                        plugin_id,
                        &key,
                        name.as_deref(),
                        items,
                        *enabled_by,
                        help.as_deref(),
                        *collapsed,
                        params,
                        values,
                        off,
                        widgets.get(place + 1),
                        rows,
                    );
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn lay_out_row(
        &self,
        plugin_id: &str,
        key: &str,
        items: &[Widget],
        help: Option<&str>,
        params: &[Param],
        values: &[f32],
        off: bool,
        rows: &mut Vec<Row>,
    ) {
        if items.is_empty() {
            return;
        }
        if items.iter().all(|w| matches!(w, Widget::Fader { .. })) {
            let mut faders = Vec::with_capacity(items.len());
            let mut first_spec: Option<&Param> = None;
            for item in items {
                if let Widget::Fader { param, label, help } = item {
                    if let (Some(spec), Some(&value)) = (params.get(*param), values.get(*param)) {
                        first_spec.get_or_insert(spec);
                        faders.push(build_fader(
                            *param,
                            spec,
                            value,
                            label.as_deref(),
                            help.as_deref(),
                        ));
                    }
                }
            }
            if !faders.is_empty() {
                let scale = if faders.len() >= 4 {
                    first_spec.map(fader_scale).unwrap_or_default()
                } else {
                    Vec::new()
                };
                let mut made = row("", "", Kind::FaderBank { faders, scale });
                made.off = off;
                made.help = help.unwrap_or_default().to_string();
                rows.push(made);
            }
        } else if items.len() >= 2 {
            let mut cols = Vec::with_capacity(items.len());
            for (c_idx, item) in items.iter().enumerate() {
                let child_key = format!("{key}.{c_idx}");
                let mut col_rows = Vec::new();
                self.lay_out(
                    plugin_id,
                    &child_key,
                    std::slice::from_ref(item),
                    params,
                    values,
                    off,
                    &mut col_rows,
                );
                if !col_rows.is_empty() {
                    cols.push(col_rows);
                }
            }
            if !cols.is_empty() {
                let mut made = row("", "", Kind::Columns(cols));
                made.off = off;
                made.help = help.unwrap_or_default().to_string();
                rows.push(made);
            }
        } else {
            self.lay_out(plugin_id, key, items, params, values, off, rows);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn lay_out_group(
        &self,
        plugin_id: &str,
        key: &str,
        name: Option<&str>,
        items: &[Widget],
        enabled_by: Option<usize>,
        help: Option<&str>,
        collapsed: bool,
        params: &[Param],
        values: &[f32],
        off: bool,
        next: Option<&Widget>,
        rows: &mut Vec<Row>,
    ) {
        let switch = enabled_by.and_then(|by| Some((by, (params.get(by)?, *values.get(by)?))));
        let group_on = switch.is_none_or(|(_, (_, v))| v >= 0.5);
        let inner_off = off || !group_on;
        let is_collapsed = self
            .collapsed_groups
            .get(&(plugin_id.to_string(), key.to_string()))
            .copied()
            .unwrap_or(collapsed);
        let has_header = name.is_some() || switch.is_some();
        if has_header {
            let title = name
                .or_else(|| switch.map(|(_, (spec, _))| spec.name.as_str()))
                .unwrap_or("");
            let header_help = help
                .or_else(|| {
                    switch
                        .map(|(_, (spec, _))| spec.help.as_str())
                        .filter(|h| !h.is_empty())
                })
                .unwrap_or("");
            let toggle = switch.map(|(by, (_, v))| (format!("p.{by}"), v >= 0.5));
            let mut header = row(
                &format!("g.{key}"),
                title,
                Kind::GroupHeader {
                    collapsed: is_collapsed,
                    toggle,
                },
            );
            header.off = off;
            header.help = header_help.to_string();
            rows.push(header);
        }
        if !has_header || !is_collapsed {
            self.lay_out(plugin_id, key, items, params, values, inner_off, rows);
        }
        // a plain control after the group is not part of the group's card
        if matches!(
            next,
            Some(Widget::Control { .. } | Widget::Fader { .. } | Widget::Label(_))
        ) {
            rows.push(row("", "", Kind::Heading));
        }
    }
}
