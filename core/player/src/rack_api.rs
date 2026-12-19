// SPDX-License-Identifier: GPL-3.0-or-later

//! Renderer-independent controls over `RackKit`. Read the descriptions when the
//! catalogue changes. Send edits by ID so an in-flight drag survives a reorder.
//! This is a control-thread API. The audio callback only sees the existing voice.

use crate::rack::Rack;
use rackkit::lua::{Kind as ParamKind, Taper as ParamTaper, Widget as UiWidget};
use serde::{Deserialize, Serialize};

/// The input trim stays before all reorderable stages.
pub const PINNED_INPUT_ID: &str = "nl.mattix.andamp.preamp";

/// One choice option inside a [`RackParamVm`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RackChoiceVm {
    /// Display label.
    pub label: String,
    /// Numeric value.
    pub value: f32,
}

/// One parameter control inside an effect in the DSP rack.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RackParamVm {
    /// Parameter index within the effect.
    pub index: usize,
    /// Parameter identifier.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Control kind (`"number"`, `"toggle"`, `"choice"`).
    pub kind: String,
    /// Minimum value.
    pub min: f32,
    /// Maximum value.
    pub max: f32,
    /// Default value.
    pub default: f32,
    /// Current value.
    pub value: f32,
    /// Formatted value readout (e.g. `"+3.0 dB"`, `"45%"`).
    pub readout: String,
    /// LV2 unit symbol (e.g. `"db"`, `"hz"`, `"pc"`, or `""`).
    #[serde(default)]
    pub unit: String,
    /// Slider travel taper (`"linear"` or `"log"`).
    #[serde(default)]
    pub taper: String,
    /// Optional tooltip / help text.
    pub help: String,
    /// Named options when `kind == "choice"`.
    pub choices: Vec<RackChoiceVm>,
}

/// One parameter override inside a [`RackPresetVm`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RackPresetValueVm {
    /// Parameter index within the effect.
    pub param_index: usize,
    /// Target value.
    pub value: f32,
}

/// One built-in preset declared by a Lua DSP plugin.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RackPresetVm {
    /// Preset index within the plugin.
    pub index: usize,
    /// Preset display name.
    pub name: String,
    /// Parameter values set by this preset.
    pub values: Vec<RackPresetValueVm>,
}

/// Declarative UI layout tree node from a Lua DSP plugin's `ui { }` block.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RackUiNodeVm {
    /// One control widget bound to `param`.
    Control {
        /// Parameter index.
        param: usize,
        /// Optional label override.
        label: Option<String>,
        /// Optional help override.
        help: Option<String>,
    },
    /// One vertical fader widget bound to numeric `param` (e.g. graphic EQ band).
    Fader {
        /// Parameter index.
        param: usize,
        /// Optional label override.
        label: Option<String>,
        /// Optional help override.
        help: Option<String>,
    },
    /// Informational text line.
    Label {
        /// Text content.
        text: String,
    },
    /// Horizontal row of controls, faders, or groups.
    Row {
        /// Child widgets laid out left-to-right.
        items: Vec<RackUiNodeVm>,
        /// Optional help text for the row.
        help: Option<String>,
    },
    /// Grouped sub-card with optional gating toggle parameter and initial collapse state.
    Group {
        /// Optional group title.
        name: Option<String>,
        /// Child widgets inside the group.
        items: Vec<RackUiNodeVm>,
        /// Optional toggle parameter index that enables/dims the group.
        enabled_by: Option<usize>,
        /// Optional help text for the group.
        help: Option<String>,
        /// Whether the group starts collapsed.
        #[serde(default)]
        collapsed: bool,
    },
}

/// One Lua DSP effect in the shared Effects Rack.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RackEffectVm {
    /// Effect index in `player.rack`.
    pub index: usize,
    /// Unique plugin identifier.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Short description.
    pub about: String,
    /// Whether the effect is enabled.
    pub on: bool,
    /// Whether the effect is pinned to the fixed Input stage before the chain.
    pub pinned: bool,
    /// Whether saved ("remembered") settings exist for this effect.
    pub has_remembered: bool,
    /// Parameter controls.
    pub params: Vec<RackParamVm>,
    /// Named presets declared by the plugin.
    pub presets: Vec<RackPresetVm>,
    /// Declarative UI layout tree (empty means flat `params` order).
    pub ui: Vec<RackUiNodeVm>,
}

fn convert_ui_node(w: &UiWidget) -> RackUiNodeVm {
    match w {
        UiWidget::Control { param, label, help } => RackUiNodeVm::Control {
            param: *param,
            label: label.clone(),
            help: help.clone(),
        },
        UiWidget::Fader { param, label, help } => RackUiNodeVm::Fader {
            param: *param,
            label: label.clone(),
            help: help.clone(),
        },
        UiWidget::Label(text) => RackUiNodeVm::Label { text: text.clone() },
        UiWidget::Row { items, help } => RackUiNodeVm::Row {
            items: items.iter().map(convert_ui_node).collect(),
            help: help.clone(),
        },
        UiWidget::Group {
            name,
            items,
            enabled_by,
            help,
            collapsed,
        } => RackUiNodeVm::Group {
            name: name.clone(),
            items: items.iter().map(convert_ui_node).collect(),
            enabled_by: *enabled_by,
            help: help.clone(),
            collapsed: *collapsed,
        },
    }
}

fn convert_ui_list(widgets: &[UiWidget]) -> Vec<RackUiNodeVm> {
    widgets.iter().map(convert_ui_node).collect()
}

fn snapshot(rack: &Rack) -> Vec<RackEffectVm> {
    rack.effects()
        .iter()
        .enumerate()
        .map(|(index, eff)| {
            let params = eff
                .plugin
                .params
                .iter()
                .enumerate()
                .map(|(p_idx, p)| {
                    let val = eff.values.get(p_idx).copied().unwrap_or(p.default);
                    let (kind, choices) = match &p.kind {
                        ParamKind::Number => ("number".to_string(), Vec::new()),
                        ParamKind::Toggle => ("toggle".to_string(), Vec::new()),
                        ParamKind::Choice(opts) => (
                            "choice".to_string(),
                            opts.iter()
                                .map(|(label, value)| RackChoiceVm {
                                    label: label.clone(),
                                    value: *value,
                                })
                                .collect(),
                        ),
                    };
                    RackParamVm {
                        index: p_idx,
                        id: p.id.clone(),
                        name: p.name.clone(),
                        kind,
                        min: p.min,
                        max: p.max,
                        default: p.default,
                        value: val,
                        readout: p.readout(val),
                        unit: p.unit.clone(),
                        taper: match p.taper {
                            ParamTaper::Linear => "linear".to_string(),
                            ParamTaper::Log => "log".to_string(),
                        },
                        help: p.help.clone(),
                        choices,
                    }
                })
                .collect();
            let presets = eff
                .plugin
                .presets
                .iter()
                .enumerate()
                .map(|(preset_idx, preset)| RackPresetVm {
                    index: preset_idx,
                    name: preset.name.clone(),
                    values: preset
                        .values
                        .iter()
                        .map(|&(param_index, value)| RackPresetValueVm { param_index, value })
                        .collect(),
                })
                .collect();
            let ui = convert_ui_list(&eff.plugin.ui);
            RackEffectVm {
                index,
                id: eff.plugin.info.id.clone(),
                name: eff.plugin.info.name.clone(),
                about: eff.plugin.info.about.clone(),
                on: eff.on,
                pinned: eff.plugin.info.id == PINNED_INPUT_ID,
                has_remembered: false,
                params,
                presets,
                ui,
            }
        })
        .collect()
}

/// A single edit from a renderer. Names and values refer to the current
/// catalogue. A stale ID is rejected and never addresses a different slot.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum RackCommand {
    /// Switch one effect in or out.
    Enable {
        /// Stable plug-in ID.
        id: String,
        /// Desired state.
        on: bool,
    },
    /// Set a control in its declared units.
    Set {
        /// Stable plug-in ID.
        id: String,
        /// Stable parameter ID.
        param: String,
        /// Finite value in the declared range.
        value: f32,
    },
    /// Apply a named preset as one operation.
    Preset {
        /// Stable plug-in ID.
        id: String,
        /// Name declared in the plug-in.
        name: String,
    },
    /// Move to another slot's current position.
    Move {
        /// Plug-in being moved.
        id: String,
        /// Plug-in at the destination.
        target: String,
    },
    /// Restore the effect's declared defaults.
    Reset {
        /// Stable plug-in ID.
        id: String,
    },
    /// Switch the output limiter.
    Limiter {
        /// Desired state.
        on: bool,
    },
}

/// A renderer can use this interface directly without linking a windowing system.
pub trait RackPort {
    /// Ordered descriptions, layout hints and current control values.
    fn rack_effects(&self) -> Vec<RackEffectVm>;
    /// Current output limiter switch, independent of the effect catalogue.
    fn limiter_on(&self) -> bool;
    /// Apply one edit. False indicates an invalid or unavailable control.
    fn dispatch(&mut self, command: &RackCommand) -> bool;
}

impl RackPort for Rack {
    fn rack_effects(&self) -> Vec<RackEffectVm> {
        snapshot(self)
    }

    fn limiter_on(&self) -> bool {
        Rack::limiter_on(self)
    }

    fn dispatch(&mut self, command: &RackCommand) -> bool {
        self.edit_by_id(command).is_some()
    }
}

impl Rack {
    fn edit_by_id(&mut self, command: &RackCommand) -> Option<()> {
        match command {
            RackCommand::Enable { id, on } => self.set_on(self.index_of(id)?, *on),
            RackCommand::Reset { id } => self.reset(self.index_of(id)?),
            RackCommand::Limiter { on } => self.set_limiter_on(*on),
            RackCommand::Move { id, target } => {
                if id == PINNED_INPUT_ID || target == PINNED_INPUT_ID {
                    return None;
                }
                self.move_effect(self.index_of(id)?, self.index_of(target)?);
            }
            RackCommand::Set { id, param, value } => {
                let idx = self.index_of(id)?;
                let params = &self.effects()[idx].plugin.params;
                let at = params.iter().position(|p| p.id == *param)?;
                let p = &params[at];
                let valid = match &p.kind {
                    ParamKind::Number => (p.min..=p.max).contains(value),
                    ParamKind::Choice(choices) => choices.iter().any(|(_, v)| v == value),
                    ParamKind::Toggle => *value == 0.0 || *value == 1.0,
                };
                if !value.is_finite() || !valid {
                    return None;
                }
                self.set_value(idx, at, *value);
            }
            RackCommand::Preset { id, name } => {
                let idx = self.index_of(id)?;
                let preset = self.effects()[idx]
                    .plugin
                    .presets
                    .iter()
                    .position(|p| p.name == *name)?;
                self.apply_preset(idx, preset);
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rack::BUILTIN_EQ_ID;

    #[test]
    fn stable_control_survives_reorder_and_rejects_stale_input() {
        let mut rack = Rack::default();
        rack.add(include_str!("../../resources/plugins/preamp.lua"))
            .unwrap();
        rack.ensure_builtin_eq();
        let other = rack
            .add(include_str!("../../resources/plugins/tone.lua"))
            .unwrap();
        let on = !RackPort::limiter_on(&rack);
        assert!(rack.dispatch(&RackCommand::Limiter { on }));
        assert_eq!(RackPort::limiter_on(&rack), on);
        let id = BUILTIN_EQ_ID.to_owned();
        let set = |value| RackCommand::Set {
            id: id.clone(),
            param: "b01".into(),
            value,
        };
        let target = rack.rack_effects()[other].id.clone();
        assert!(rack.dispatch(&RackCommand::Move {
            id: id.clone(),
            target
        }));
        assert_eq!(rack.eq_index(), Some(other));
        assert!(rack.dispatch(&set(-3.0)));
        assert!(!rack.dispatch(&set(f32::NAN)));
        assert!(!rack.dispatch(&set(99.0)));
        assert!(!rack.dispatch(&RackCommand::Move {
            id: id.clone(),
            target: PINNED_INPUT_ID.into()
        }));
        let eq = &rack.rack_effects()[other];
        assert!((eq.params[1].value + 3.0).abs() < f32::EPSILON);
        rack.remove(other);
        assert!(!rack.dispatch(&set(1.0)));
    }
}
