// SPDX-License-Identifier: GPL-3.0-or-later

//! Types, hit-test spots, and outcomes for [`super::SettingsView`].

use alpaca_prefs::{RackParamKind, Route};

use crate::field::Field;
use crate::Rect;

/// Width threshold (in panel units) below which [`super::SettingsView`] switches to compact 1-pane mode.
pub(crate) const COMPACT_THRESHOLD: i32 = 740;
/// Sidebar width in wide 2-pane mode.
pub(crate) const SIDEBAR_W: i32 = 248;
/// Default wide outer size `(width, height)` in panel units.
pub(crate) const DEFAULT_WIDE_SIZE: (i32, i32) = (840, 620);
/// Default outer padding inside content cards.
pub(crate) const PAD: i32 = 24;
/// Top header strip height in wide mode.
pub(crate) const HEADER_H: i32 = 52;
/// Top navigation bar height in compact mode (`design/tokens.json` `navBarHeight`).
pub(crate) const COMPACT_NAV_H: i32 = 54;
/// Duration of toggle/hover transitions in milliseconds.
pub(crate) const ANIM_MS: u64 = 150;

/// Interactive spot inside a [`super::SettingsView`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HitSpot {
    Title,
    Close,
    Back,
    SidebarItem(usize, usize),
    SideScroll,
    ContentScroll,
    Disclosure(String),
    Item(String),
    ItemAction(String),
    ItemChoice(String),
    ItemSlider(String),
    ItemSegmented(String, usize),
    EffectHeader(String),
    EffectSwitch(usize),
    EffectMenu(usize),
    EffectDrag(usize),
    EffectPreset(usize, usize),
    EffectSave(usize),
    EffectRestore(usize),
    EffectReset(usize),
    EffectParam(usize, usize),
    EffectParamChoice(usize, usize),
    EffectFader(usize, usize, usize),
    EffectFaderScroll(usize, usize),
    EffectGroup(String, String),
    EffectGroupToggle(usize, usize),
    ManagePlugins,
    LimiterSwitch,
    SourceField(String, String),
    SourceSignIn(String),
    SourceSignInCancel(String),
    SourceSignOut(String),
    SourceCheckUpdate(String),
    SourceRemove(String),
    ToastUndo,
    ToastClose,
}

/// Positioned hit rectangle recorded during layout/draw.
#[derive(Debug, Clone)]
pub(crate) struct HitBox {
    pub(crate) rect: Rect,
    /// Optional viewport clip rectangle for hitboxes inside a scrollable pane.
    pub(crate) clip: Option<Rect>,
    pub(crate) spot: HitSpot,
    pub(crate) help: String,
    /// Optional metadata: e.g. slider range `(min, max, step)` or fader bank index.
    pub(crate) meta: HitMeta,
}

impl HitBox {
    /// True when `(x, y)` lies inside this hitbox and its scroll clip (if any).
    pub(crate) fn contains(&self, x: i32, y: i32) -> bool {
        let in_rect = x >= self.rect.left
            && x < self.rect.right()
            && y >= self.rect.top
            && y < self.rect.bottom();
        if !in_rect {
            return false;
        }
        match self.clip {
            Some(c) => x >= c.left && x < c.right() && y >= c.top && y < c.bottom(),
            None => true,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) enum HitMeta {
    #[default]
    None,
    Slider {
        min: i32,
        max: i32,
        step: i32,
    },
    RackParam {
        kind: RackParamKind,
        value: f32,
    },
    FaderBank {
        effect_index: usize,
        effect_id: String,
        bank_idx: usize,
        param_indices: Vec<usize>,
        has_scale: bool,
    },
    SidebarRoute(Route),
    Choice {
        value: String,
        options: Vec<(String, String)>,
    },
}

/// Active pointer drag operation.
#[derive(Debug, Clone)]
pub(crate) enum ActiveDrag {
    ContentScroll,
    SideScroll,
    Slider {
        id: String,
        rect: Rect,
        min: i32,
        max: i32,
        step: i32,
        value: i32,
    },
    RackSlider {
        effect_index: usize,
        param_index: usize,
        rect: Rect,
        kind: RackParamKind,
        value: f32,
    },
    RackFader {
        effect_index: usize,
        param_index: usize,
        bank_rect: Rect,
        fader_min: i32,
        fader_max: i32,
        fader_zero: Option<i32>,
        value_i: i32,
        kind: RackParamKind,
    },
    RackFaderScroll {
        effect_id: String,
        bank_idx: usize,
        bank_rect: Rect,
        count: usize,
        has_scale: bool,
    },
    EffectOrder {
        effect_index: usize,
        effect_id: String,
        start_y: i32,
        current_y: i32,
    },
}

/// State of one inline text input field in Source Detail.
#[derive(Debug, Clone)]
pub(crate) struct FieldState {
    pub(crate) field: Field,
    pub(crate) scroll: i32,
    pub(crate) secret: bool,
}

/// One active switch animation `(from, to, start_ms)`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SwitchAnim {
    pub(crate) from: f32,
    pub(crate) to: f32,
    pub(crate) start_ms: u64,
}

/// Events emitted for the unified Effects Rack.
#[derive(Debug, Clone, PartialEq)]
pub enum RackEvent {
    /// Switch an effect on or off.
    ToggleEffect {
        /// Index in the underlying rack.
        index: usize,
        /// New enabled state.
        on: bool,
    },
    /// Change an effect parameter value.
    SetParam {
        /// Effect index in the underlying rack.
        effect_index: usize,
        /// Parameter index.
        param_index: usize,
        /// New native parameter value.
        value: f32,
    },
    /// Reset one effect parameter to its default.
    ResetParam {
        /// Effect index in the underlying rack.
        effect_index: usize,
        /// Parameter index.
        param_index: usize,
    },
    /// Apply a built-in plugin preset.
    ApplyPreset {
        /// Effect index in the underlying rack.
        effect_index: usize,
        /// Preset index.
        preset_index: usize,
    },
    /// Reorder an effect in the signal chain.
    MoveEffect {
        /// Current rack index.
        from_index: usize,
        /// Destination rack index.
        to_index: usize,
    },
    /// Save the current parameter values as a remembered snapshot.
    SaveEffect {
        /// Effect index in the underlying rack.
        effect_index: usize,
    },
    /// Restore the remembered snapshot for an effect.
    RestoreEffect {
        /// Effect index in the underlying rack.
        effect_index: usize,
    },
    /// Reset all parameters of an effect to defaults (with Undo toast).
    ResetEffect {
        /// Effect index in the underlying rack.
        effect_index: usize,
    },
    /// Remove a user-installed Lua plugin.
    RemovePlugin {
        /// Effect index in the underlying rack.
        effect_index: usize,
    },
    /// Toggle the output peak limiter.
    ToggleLimiter {
        /// New enabled state.
        on: bool,
    },
    /// Navigate to the Manage Plug-ins page.
    OpenPlugins,
    /// Open the overflow action menu (`⋯`) for an effect card.
    ShowEffectMenu {
        /// Effect index in the underlying rack.
        effect_index: usize,
        /// Whether this effect can be moved earlier.
        can_move_up: bool,
        /// Whether this effect can be moved later.
        can_move_down: bool,
        /// Whether this effect is a removable user plug-in.
        is_own: bool,
        /// Whether a saved snapshot exists.
        has_remembered: bool,
    },
}

/// Outcome of an interaction with [`super::SettingsView`].
#[derive(Debug, Clone, PartialEq)]
pub enum SettingsOutcome {
    /// No app action needed.
    Nothing,
    /// Close the Settings window.
    Close,
    /// Navigate to another [`Route`].
    Navigate(Route),
    /// A setting or action row changed or was clicked.
    Changed {
        /// Setting or action identifier.
        id: String,
        /// New value as string (`"1"`/`"0"` for toggles, option value, slider number, etc.).
        value: String,
    },
    /// A dropdown choice button was pressed; host should show a popup menu.
    Choose {
        /// Setting or rack-parameter id.
        id: String,
        /// Current selected option value.
        value: String,
        /// Available `(label, value)` pairs.
        options: Vec<(String, String)>,
    },
    /// An Effects Rack interaction occurred.
    Rack(RackEvent),
    /// Listener submitted an inline source sign-in form.
    SubmitSignIn {
        /// Source identifier.
        source_id: String,
        /// `(field_id, value)` pairs in display order.
        values: Vec<(String, String)>,
    },
    /// Listener started browser/code sign-in for a source without form fields.
    StartSignIn {
        /// Source identifier.
        source_id: String,
    },
    /// Listener cancelled an active sign-in flow.
    CancelSignIn {
        /// Source identifier.
        source_id: String,
    },
    /// Listener signed out of a source.
    SignOut {
        /// Source identifier.
        source_id: String,
    },
    /// Listener changed a source-specific setting.
    SetSourceSetting {
        /// Source identifier.
        source_id: String,
        /// Setting identifier.
        setting_id: String,
        /// New value.
        value: String,
    },
    /// Listener requested a plugin update check for an external source.
    CheckSourceUpdate {
        /// Source identifier.
        source_id: String,
    },
    /// Listener requested removing a music source.
    RemoveSource {
        /// Source identifier.
        source_id: String,
    },
    /// Listener clicked Undo on the active toast banner.
    UndoToast,
    /// Listener dismissed the active toast banner.
    DismissToast,
}
