// SPDX-License-Identifier: GPL-3.0-or-later

//! Portable Effects Rack view models, parameter taper math, and live digest formatting.

use serde::{Deserialize, Serialize};

/// Built-in Preamp plugin id pinned to the fixed Input stage before the effect chain.
pub const PINNED_INPUT_ID: &str = "nl.mattix.andamp.preamp";

/// One named choice inside a [`RackParamVm`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RackChoiceVm {
    /// Display label.
    pub label: String,
    /// Numeric value associated with this choice.
    pub value: f32,
}

/// Parameter control kind and bounds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RackParamKind {
    /// Continuous numeric parameter.
    Number {
        /// Minimum value.
        min: f32,
        /// Maximum value.
        max: f32,
        /// Default value.
        default: f32,
        /// Whether the slider uses a logarithmic taper.
        taper_log: bool,
        /// Display unit (e.g. `"dB"`, `"Hz"`, `"ms"`, `"%"`).
        unit: String,
    },
    /// Boolean on/off parameter.
    Toggle,
    /// Discrete list of named numeric choices.
    Choice(Vec<RackChoiceVm>),
}

/// One parameter inside a [`RackEffectVm`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RackParamVm {
    /// Zero-based index inside the plugin's parameter list.
    pub index: usize,
    /// Stable parameter id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Control kind and range.
    pub kind: RackParamKind,
    /// Current parameter value.
    pub value: f32,
    /// Formatted value readout (e.g. `"+3.0 dB"`).
    pub readout: String,
    /// Compact fader readout (e.g. `"+3.0"`).
    pub fader_readout: String,
    /// Optional tooltip help text.
    pub help: String,
}

/// One parameter value inside a [`RackPresetVm`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RackPresetValueVm {
    /// Target parameter index.
    pub param_index: usize,
    /// Target parameter value.
    pub value: f32,
}

/// One named preset declared by a Lua DSP plugin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RackPresetVm {
    /// Preset index.
    pub index: usize,
    /// Preset display name.
    pub name: String,
    /// Target parameter values.
    pub values: Vec<RackPresetValueVm>,
}

/// Declarative UI layout tree node mirroring a plugin's `ui { }` block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RackUiNode {
    /// Standard horizontal parameter control.
    Control {
        /// Target parameter index.
        param: usize,
        /// Optional override label.
        label: Option<String>,
        /// Optional override help text.
        help: Option<String>,
    },
    /// Vertical console fader.
    Fader {
        /// Target parameter index.
        param: usize,
        /// Optional override label.
        label: Option<String>,
        /// Optional override help text.
        help: Option<String>,
    },
    /// Read-only static text label.
    Label {
        /// Text to show.
        text: String,
    },
    /// Horizontal row of faders (rendered as a fader bank) or side-by-side groups.
    Row {
        /// Child UI nodes.
        items: Vec<RackUiNode>,
        /// Optional tooltip help text.
        help: Option<String>,
    },
    /// Collapsible card group, optionally gated by a toggle parameter.
    Group {
        /// Optional group header title.
        name: Option<String>,
        /// Child UI nodes.
        items: Vec<RackUiNode>,
        /// Optional toggle parameter index that enables/dims this group.
        enabled_by: Option<usize>,
        /// Optional tooltip help text.
        help: Option<String>,
        /// Whether this group starts collapsed.
        collapsed: bool,
    },
}

/// One DSP effect in the signal-chain rack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RackEffectVm {
    /// Position index in the underlying audio rack.
    pub index: usize,
    /// Stable plugin id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Short description.
    pub about: String,
    /// Plugin author.
    pub author: String,
    /// Plugin version.
    pub version: String,
    /// Whether the effect is currently active in the audio path.
    pub on: bool,
    /// Whether the effect is pinned to the Input stage (not reorderable).
    pub pinned: bool,
    /// Whether the listener added this custom `.lua` plugin (removable).
    pub is_own: bool,
    /// Whether the listener saved a remembered parameter snapshot for this effect.
    pub has_remembered: bool,
    /// Live parameter digest shown on the collapsed header.
    pub digest: String,
    /// Runtime error text, if the plugin failed.
    pub error: String,
    /// Effect parameters.
    pub params: Vec<RackParamVm>,
    /// Built-in presets.
    pub presets: Vec<RackPresetVm>,
    /// Active preset index if all parameters match it, else `None`.
    pub active_preset: Option<usize>,
    /// Declarative UI tree (empty falls back to flat parameter list).
    pub ui: Vec<RackUiNode>,
}

/// Live output peak limiter state and gain-reduction readout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PeakLimiterVm {
    /// Whether the peak limiter is enabled.
    pub on: bool,
    /// Current gain reduction in dB (0.0 or negative).
    pub holding_db: f32,
    /// Whether output recently exceeded 0 dBFS while the limiter was off.
    pub clipped_recently: bool,
    /// Localized status text.
    pub status_text: String,
}

/// Localized labels for the Effects Rack view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RackLabels {
    /// Label above the pinned input section.
    pub input_section: String,
    /// Label above the reorderable effects section.
    pub effects_section: String,
    /// Explanatory note under the Effects section header.
    pub order_note: String,
    /// Label above the output peak limiter section.
    pub output_section: String,
    /// Peak limiter card title.
    pub limiter_title: String,
    /// Peak limiter tooltip help text.
    pub limiter_help: String,
    /// Save snapshot button label.
    pub save: String,
    /// Restore snapshot button label.
    pub restore: String,
    /// Reset parameters button label.
    pub reset: String,
    /// Manage plug-ins card title.
    pub manage_plugins: String,
    /// Manage plug-ins summary when zero custom plugins are installed.
    pub manage_plugins_summary: String,
}

impl Default for RackLabels {
    fn default() -> Self {
        Self {
            input_section: "Input · before all effects".into(),
            effects_section: "Effects".into(),
            order_note: "Audio flows top to bottom — the order changes the sound.".into(),
            output_section: "Output · after all effects".into(),
            limiter_title: "Peak limiter (−1 dBFS)".into(),
            limiter_help: "Holds output peaks below −1 dBFS so boosts and effects never clip."
                .into(),
            save: "Save".into(),
            restore: "Restore".into(),
            reset: "Reset".into(),
            manage_plugins: "Manage plug-ins".into(),
            manage_plugins_summary: "Import custom Lua DSP effects (.lua)".into(),
        }
    }
}

/// Complete portable Effects Rack model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RackModel {
    /// Page title.
    pub title: String,
    /// Pinned input-stage effects (e.g. Preamp).
    pub input_effects: Vec<RackEffectVm>,
    /// Reorderable effects in top-to-bottom signal order.
    pub chain_effects: Vec<RackEffectVm>,
    /// Output peak limiter card state.
    pub limiter: PeakLimiterVm,
    /// Number of user-added `.lua` plugins.
    pub user_plugins_count: usize,
    /// Whether managing/importing `.lua` plugins is supported on this host.
    pub can_manage_plugins: bool,
    /// Localized UI labels for rack chrome and controls.
    #[serde(default)]
    pub labels: RackLabels,
}

/// Tolerance when comparing parameter values against presets or defaults.
const EPSILON: f32 = 1e-4;

/// Returns `true` if `effect`'s current parameters match `preset`.
pub fn matches_preset(effect: &RackEffectVm, preset: &RackPresetVm) -> bool {
    !preset.values.is_empty()
        && preset.values.iter().all(|target| {
            effect
                .params
                .iter()
                .find(|p| p.index == target.param_index)
                .is_some_and(|p| (p.value - target.value).abs() < EPSILON)
        })
}

/// Maps `value` from `param`'s range into normalized `[0.0, 1.0]`.
pub fn to_normalized(param: &RackParamKind, value: f32) -> f32 {
    let RackParamKind::Number {
        min,
        max,
        taper_log,
        ..
    } = *param
    else {
        return 0.0;
    };
    let span = max - min;
    if span <= 0.0 {
        return 0.0;
    }
    if taper_log && min > 0.0 && max > min {
        let clamped = value.clamp(min, max);
        (clamped / min).ln() / (max / min).ln()
    } else {
        ((value - min) / span).clamp(0.0, 1.0)
    }
}

/// Maps a normalized `[0.0, 1.0]` position into `param`'s native range.
pub fn from_normalized(param: &RackParamKind, part: f32) -> f32 {
    let RackParamKind::Number {
        min,
        max,
        taper_log,
        ..
    } = *param
    else {
        return 0.0;
    };
    let part = part.clamp(0.0, 1.0);
    if taper_log && min > 0.0 && max > min {
        min * (max / min).powf(part)
    } else {
        min + (max - min) * part
    }
}

/// Builds a concise 1-line parameter digest shown on a collapsed effect card.
pub fn format_digest(effect: &RackEffectVm, off_label: &str) -> String {
    if !effect.error.is_empty() {
        return effect.error.clone();
    }
    if !effect.on {
        return off_label.to_string();
    }
    if let Some(idx) = effect.active_preset {
        if let Some(preset) = effect.presets.get(idx) {
            return preset.name.clone();
        }
    }
    let mut parts = Vec::new();
    for param in &effect.params {
        if parts.len() >= 3 {
            break;
        }
        match &param.kind {
            RackParamKind::Toggle => {
                if param.value >= 0.5 {
                    parts.push(param.name.clone());
                }
            }
            RackParamKind::Choice(opts) => {
                if let Some(picked) = opts.iter().min_by(|a, b| {
                    (a.value - param.value)
                        .abs()
                        .total_cmp(&(b.value - param.value).abs())
                }) {
                    parts.push(picked.label.clone());
                }
            }
            RackParamKind::Number { default, .. } => {
                if (param.value - default).abs() > EPSILON {
                    parts.push(format!("{}: {}", param.name, param.readout));
                }
            }
        }
    }
    if parts.is_empty() {
        if effect.about.is_empty() {
            "On".to_string()
        } else {
            effect.about.clone()
        }
    } else {
        parts.join(" · ")
    }
}
