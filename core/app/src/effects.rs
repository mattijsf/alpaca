// SPDX-License-Identifier: GPL-3.0-or-later

//! The effect plug-ins: those that come with the app and the listener's own, converted into
//! the unified portable [`RackModel`] and driven by [`RackEvent`] actions.

use std::path::{Path, PathBuf};
use std::time::Instant;

use alpaca_i18n::{fmt1, tr, Key, Locale};
use alpaca_player::rack::Rack;
use alpaca_prefs::rack::RackChoiceVm;
use alpaca_prefs::{
    format_digest, localized_rack_labels, matches_preset, PeakLimiterVm, RackEffectVm, RackModel,
    RackParamKind, RackParamVm, RackPresetValueVm, RackPresetVm, RackUiNode, Route, ToastVm,
    UserPluginVm, PINNED_INPUT_ID,
};
use alpaca_ui::settings::RackEvent;
use rackkit::lua::{Param, Taper, Widget};
use rackkit::rack::Effect;

use super::App;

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
        // Keep the built-in Input preamp ahead of all reorderable effects in both audio and UI.
        if let Some(pinned) = player
            .rack
            .effects()
            .iter()
            .position(|e| e.plugin.info.id == PINNED_INPUT_ID)
        {
            if pinned > 0 {
                player.rack.move_effect(pinned, 0);
            }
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
        self.panels_stale = true;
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
        self.keep_effects();
        self.panels_stale = true;
    }

    /// Writes down which effects are on and where their controls stand.
    pub(super) fn keep_effects(&mut self) {
        if self.effects_loaded {
            let state = self.player.borrow().rack.state();
            self.settings.set("effects", Some(&state));
        }
    }

    /// Builds the unified Effects Rack model from the live audio rack.
    pub(super) fn rack_model(&self) -> RackModel {
        let locale = self.locale();
        let player = self.player.borrow();
        let effects = player.rack.effects();
        let (limiter_on, holding_db, clipped_recently) = player.rack.peak_reading();

        let mut input_effects = Vec::new();
        let mut chain_effects = Vec::new();
        let mut user_plugins_count = 0usize;

        for (index, effect) in effects.iter().enumerate() {
            let vm = self.effect_vm(index, effect, locale);
            if vm.is_own {
                user_plugins_count += 1;
            }
            if vm.pinned {
                input_effects.push(vm);
            } else {
                chain_effects.push(vm);
            }
        }

        RackModel {
            title: tr(locale, Key::PrefsPageEffects).into(),
            input_effects,
            chain_effects,
            limiter: PeakLimiterVm {
                on: limiter_on,
                holding_db,
                clipped_recently,
                status_text: peak_status_text(locale, limiter_on, holding_db, clipped_recently),
            },
            user_plugins_count,
            can_manage_plugins: true,
            labels: localized_rack_labels(locale),
        }
    }

    /// Returns metadata for all custom user-added Lua DSP plug-ins currently loaded.
    pub(super) fn user_plugin_vms(&self) -> Vec<UserPluginVm> {
        let player = self.player.borrow();
        player
            .rack
            .effects()
            .iter()
            .enumerate()
            .filter(|(_, e)| self.own.contains(&e.plugin.info.id))
            .map(|(index, e)| UserPluginVm {
                index,
                id: e.plugin.info.id.clone(),
                name: e.plugin.info.name.clone(),
                version: e.plugin.info.version.clone(),
                author: e.plugin.info.author.clone(),
                about: e.plugin.info.about.clone(),
            })
            .collect()
    }

    /// Applies an Effects Rack UI interaction to the live audio rack.
    pub fn apply_rack_event(&mut self, event: &RackEvent) {
        self.load_effects();
        match *event {
            RackEvent::ToggleEffect { index, on } => {
                self.player.borrow_mut().rack.set_on(index, on);
                self.keep_effects();
            }
            RackEvent::SetParam {
                effect_index,
                param_index,
                value,
            } => {
                self.player
                    .borrow_mut()
                    .rack
                    .set_value(effect_index, param_index, value);
                self.keep_effects();
            }
            RackEvent::ResetParam {
                effect_index,
                param_index,
            } => {
                let mut player = self.player.borrow_mut();
                if let Some(default) = player
                    .rack
                    .effects()
                    .get(effect_index)
                    .and_then(|e| e.plugin.params.get(param_index))
                    .map(|p| p.default)
                {
                    player.rack.set_value(effect_index, param_index, default);
                }
                drop(player);
                self.keep_effects();
            }
            RackEvent::ApplyPreset {
                effect_index,
                preset_index,
            } => {
                self.player
                    .borrow_mut()
                    .rack
                    .apply_preset(effect_index, preset_index);
                self.keep_effects();
            }
            RackEvent::MoveEffect {
                from_index,
                to_index,
            } => {
                self.move_effect_to(from_index, to_index);
            }
            RackEvent::SaveEffect { effect_index } => self.save_effect_snapshot(effect_index),
            RackEvent::RestoreEffect { effect_index } => {
                self.restore_effect_snapshot(effect_index);
            }
            RackEvent::ResetEffect { effect_index } => self.reset_effect_params(effect_index),
            RackEvent::RemovePlugin { effect_index } => self.remove_plugin(effect_index),
            RackEvent::ToggleLimiter { on } => {
                self.player.borrow_mut().rack.set_limiter_on(on);
                self.keep_effects();
            }
            RackEvent::OpenPlugins => {
                self.last_prefs_route = Route::Plugins;
            }
            RackEvent::ShowEffectMenu { .. } => self.show_effect_overflow_menu(event),
        }
        self.panels_stale = true;
    }

    /// Restores parameters from the last reset effect and dismisses the Undo toast.
    pub(super) fn undo_effect_reset(&mut self) {
        let Some((effect_index, values)) = self.last_effect_reset.take() else {
            return;
        };
        {
            let mut player = self.player.borrow_mut();
            for (param_index, value) in values.into_iter().enumerate() {
                player.rack.set_value(effect_index, param_index, value);
            }
        }
        self.keep_effects();
        self.prefs_toast = None;
        self.panels_stale = true;
    }

    fn effect_vm(&self, index: usize, effect: &Effect, locale: Locale) -> RackEffectVm {
        let info = &effect.plugin.info;
        let off_label = tr(locale, Key::CommonOff);
        let params: Vec<RackParamVm> = effect
            .plugin
            .params
            .iter()
            .zip(&effect.values)
            .enumerate()
            .map(|(i, (param, value))| param_vm(i, param, *value))
            .collect();
        let presets: Vec<RackPresetVm> = effect
            .plugin
            .presets
            .iter()
            .enumerate()
            .map(|(i, preset)| RackPresetVm {
                index: i,
                name: preset.name.clone(),
                values: preset
                    .values
                    .iter()
                    .map(|(param_index, value)| RackPresetValueVm {
                        param_index: *param_index,
                        value: *value,
                    })
                    .collect(),
            })
            .collect();
        let mut vm = RackEffectVm {
            index,
            id: info.id.clone(),
            name: info.name.clone(),
            about: info.about.clone(),
            author: info.author.clone(),
            version: info.version.clone(),
            on: effect.on,
            pinned: info.id == PINNED_INPUT_ID,
            is_own: self.own.contains(&info.id),
            has_remembered: self.remembered_effects.contains_key(&info.id),
            digest: String::new(),
            error: effect.error.clone(),
            params,
            presets,
            active_preset: None,
            ui: convert_ui(&effect.plugin.ui),
        };
        vm.active_preset = vm.presets.iter().position(|p| matches_preset(&vm, p));
        vm.digest = format_digest(&vm, off_label);
        vm
    }

    fn move_effect_to(&mut self, from: usize, target: usize) {
        let moved = {
            let mut player = self.player.borrow_mut();
            let effects = player.rack.effects();
            let len = effects.len();
            let pinned = |i: usize| {
                effects
                    .get(i)
                    .is_some_and(|e| e.plugin.info.id == PINNED_INPUT_ID)
            };
            if from < len && target < len && from != target && !pinned(from) && !pinned(target) {
                player.rack.move_effect(from, target);
                true
            } else {
                false
            }
        };
        if moved {
            self.keep_effects();
            self.panels_stale = true;
        }
    }

    fn save_effect_snapshot(&mut self, effect_index: usize) {
        let entry = {
            let player = self.player.borrow();
            player
                .rack
                .effects()
                .get(effect_index)
                .map(|e| (e.plugin.info.id.clone(), e.values.clone()))
        };
        if let Some((id, values)) = entry {
            self.remembered_effects.insert(id, values);
        }
    }

    fn restore_effect_snapshot(&mut self, effect_index: usize) {
        let values = {
            let player = self.player.borrow();
            player
                .rack
                .effects()
                .get(effect_index)
                .and_then(|e| self.remembered_effects.get(&e.plugin.info.id).cloned())
        };
        if let Some(values) = values {
            let mut player = self.player.borrow_mut();
            for (param_index, value) in values.into_iter().enumerate() {
                player.rack.set_value(effect_index, param_index, value);
            }
            drop(player);
            self.keep_effects();
        }
    }

    fn reset_effect_params(&mut self, effect_index: usize) {
        let locale = self.locale();
        let captured = {
            let mut player = self.player.borrow_mut();
            let Some(eff) = player.rack.effects().get(effect_index) else {
                return;
            };
            let name = eff.plugin.info.name.clone();
            let prev = eff.values.clone();
            let defaults: Vec<(usize, f32)> = eff
                .plugin
                .params
                .iter()
                .enumerate()
                .map(|(i, p)| (i, p.default))
                .collect();
            for (i, default) in defaults {
                player.rack.set_value(effect_index, i, default);
            }
            (name, prev)
        };
        self.last_effect_reset = Some((effect_index, captured.1));
        self.keep_effects();
        let toast = ToastVm {
            message: fmt1(locale, Key::PrefsEffectsResetToast, &captured.0),
            action_label: Some(tr(locale, Key::PrefsEffectsUndo).into()),
        };
        self.prefs_toast = Some((toast, Instant::now()));
    }

    fn show_effect_overflow_menu(&mut self, event: &RackEvent) {
        let RackEvent::ShowEffectMenu {
            effect_index,
            can_move_up,
            can_move_down,
            is_own,
            has_remembered,
        } = *event
        else {
            return;
        };
        let Some(show) = self.menu_handler.clone() else {
            return;
        };
        let labels = localized_rack_labels(self.locale());
        let move_up_label = tr(self.locale(), Key::EffectsMoveUp);
        let move_down_label = tr(self.locale(), Key::EffectsMoveDown);
        let remove_label = tr(self.locale(), Key::EffectsRemovePlugin);

        let lines = format!(
            "C\t1\t0\t0\t{}\nC\t2\t0\t{}\t{}\nC\t3\t0\t0\t{}\nC\t4\t0\t{}\t{}\nC\t5\t0\t{}\t{}\nC\t6\t0\t{}\t{}\n",
            labels.save,
            u8::from(!has_remembered),
            labels.restore,
            labels.reset,
            u8::from(!can_move_up),
            move_up_label,
            u8::from(!can_move_down),
            move_down_label,
            u8::from(!is_own),
            remove_label,
        );
        match show(&lines) {
            1 => self.save_effect_snapshot(effect_index),
            2 => self.restore_effect_snapshot(effect_index),
            3 => self.reset_effect_params(effect_index),
            4 if can_move_up => {
                if let Some(target) = self.adjacent_chain_slot(effect_index, false) {
                    self.move_effect_to(effect_index, target);
                }
            }
            5 if can_move_down => {
                if let Some(target) = self.adjacent_chain_slot(effect_index, true) {
                    self.move_effect_to(effect_index, target);
                }
            }
            6 if is_own => self.remove_plugin(effect_index),
            _ => {}
        }
    }

    fn adjacent_chain_slot(&self, index: usize, forward: bool) -> Option<usize> {
        let player = self.player.borrow();
        let effects = player.rack.effects();
        if forward {
            ((index + 1)..effects.len()).find(|&i| effects[i].plugin.info.id != PINNED_INPUT_ID)
        } else {
            (0..index)
                .rev()
                .find(|&i| effects[i].plugin.info.id != PINNED_INPUT_ID)
        }
    }
}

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

fn param_vm(index: usize, param: &Param, value: f32) -> RackParamVm {
    let kind = match &param.kind {
        rackkit::lua::Kind::Number => RackParamKind::Number {
            min: param.min,
            max: param.max,
            default: param.default,
            taper_log: matches!(param.taper, Taper::Log),
            unit: param.unit.clone(),
        },
        rackkit::lua::Kind::Toggle => RackParamKind::Toggle,
        rackkit::lua::Kind::Choice(options) => RackParamKind::Choice(
            options
                .iter()
                .map(|(label, val)| RackChoiceVm {
                    label: label.clone(),
                    value: *val,
                })
                .collect(),
        ),
    };
    RackParamVm {
        index,
        id: param.id.clone(),
        name: param.name.clone(),
        kind,
        value,
        readout: param.readout(value),
        fader_readout: fader_readout(param, value),
        help: param.help.clone(),
    }
}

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

fn convert_ui(widgets: &[Widget]) -> Vec<RackUiNode> {
    widgets
        .iter()
        .map(|widget| match widget {
            Widget::Control { param, label, help } => RackUiNode::Control {
                param: *param,
                label: label.clone(),
                help: help.clone(),
            },
            Widget::Fader { param, label, help } => RackUiNode::Fader {
                param: *param,
                label: label.clone(),
                help: help.clone(),
            },
            Widget::Label(text) => RackUiNode::Label { text: text.clone() },
            Widget::Row { items, help } => RackUiNode::Row {
                items: convert_ui(items),
                help: help.clone(),
            },
            Widget::Group {
                name,
                items,
                enabled_by,
                help,
                collapsed,
            } => RackUiNode::Group {
                name: name.clone(),
                items: convert_ui(items),
                enabled_by: *enabled_by,
                help: help.clone(),
                collapsed: *collapsed,
            },
        })
        .collect()
}
