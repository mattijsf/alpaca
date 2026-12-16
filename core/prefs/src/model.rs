// SPDX-License-Identifier: GPL-3.0-or-later

//! Portable UI tree models emitted by [`crate::build_settings_model`].

use serde::{Deserialize, Serialize};

use crate::rack::RackModel;
use crate::sources::SourceDetailModel;
use crate::{NavIcon, Route};

/// Complete view model for the unified Settings window or screen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingsModel {
    /// Window or root screen title (e.g. `"Preferences"`).
    pub title: String,
    /// Grouped navigation sidebar (or root list on compact screens).
    pub sidebar: Vec<SidebarSection>,
    /// Currently displayed route.
    pub active_route: Route,
    /// Content rendered for [`SettingsModel::active_route`].
    pub page: PageContent,
    /// Optional ephemeral confirmation toast with an undo action.
    pub toast: Option<ToastVm>,
}

/// One titled section inside the Settings sidebar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidebarSection {
    /// Optional uppercase/accent section header (e.g. `"Music sources"`, `"Sound"`).
    pub title: Option<String>,
    /// Navigation entries in display order.
    pub items: Vec<SidebarItem>,
}

/// One selectable navigation entry in the Settings sidebar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidebarItem {
    /// Destination route when clicked.
    pub route: Route,
    /// Leading semantic icon.
    pub icon: NavIcon,
    /// Primary title.
    pub title: String,
    /// Concise 1-line status or summary.
    pub summary: String,
    /// Optional trailing pill badge.
    pub badge: Option<String>,
    /// Whether this area has an active/lit status dot (e.g. active effects).
    pub lit: bool,
}

/// Page content rendered in the detail pane (or pushed screen on compact viewports).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PageContent {
    /// Standard list of grouped card sections.
    Items {
        /// Page header title.
        title: String,
        /// Optional concise subtitle below the title.
        subtitle: String,
        /// Optional parent route for a back breadcrumb (e.g. `Plug-ins` -> `Effects`).
        back: Option<Route>,
        /// Card sections top to bottom.
        sections: Vec<CardSection>,
    },
    /// Unified signal-chain Effects & EQ rack.
    Effects(RackModel),
    /// Dedicated account and settings view for one music source.
    SourceDetail(SourceDetailModel),
}

/// One rounded card group (or collapsible disclosure group) inside a settings page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardSection {
    /// Optional section header above the card.
    pub title: Option<String>,
    /// Optional helper note under the header.
    pub note: Option<String>,
    /// Whether the card can be collapsed/expanded via its header.
    pub collapsible: bool,
    /// Action id dispatched when toggling collapse state.
    pub collapsed_id: Option<String>,
    /// Whether the body is currently collapsed.
    pub collapsed: bool,
    /// Rows inside the card.
    pub items: Vec<SettingItem>,
}

/// One row inside a [`CardSection`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingItem {
    /// Preference or action identifier; empty for read-only rows.
    pub id: String,
    /// Primary label.
    pub title: String,
    /// Optional listener-friendly subtitle explaining what the setting does.
    pub summary: String,
    /// Control variant and current value.
    pub kind: ItemKind,
    /// Whether the row is currently non-interactive.
    pub disabled: bool,
    /// Optional tooltip help text.
    pub help: String,
}

/// Visual emphasis for an action button row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ButtonStyle {
    /// Filled accent pill button.
    Primary,
    /// Subtle surface button with border.
    Secondary,
    /// Red-tinted destructive action.
    Destructive,
    /// Subtle accent text link (used for secondary folder shortcuts).
    Link,
}

/// Every control variant supported in a standard settings card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ItemKind {
    /// Pill toggle switch.
    Toggle {
        /// Current switch state.
        on: bool,
    },
    /// Inline segmented control for 2-4 options.
    Segmented {
        /// Active option value.
        value: String,
        /// `(label, value)` pairs.
        options: Vec<(String, String)>,
    },
    /// Dropdown picker for longer option lists.
    Choice {
        /// Active option value.
        value: String,
        /// `(label, value)` pairs.
        options: Vec<(String, String)>,
    },
    /// Exclusive radio selection row, optionally paired with a trailing action button.
    Radio {
        /// Whether this option is currently active.
        selected: bool,
        /// Optional trailing `(button_id, button_label)` (e.g. Remove pack).
        action_button: Option<(String, String)>,
    },
    /// Horizontal slider with live readout.
    Slider {
        /// Current integer value.
        value: i32,
        /// Minimum integer value.
        min: i32,
        /// Maximum integer value.
        max: i32,
        /// Step increment.
        step: i32,
        /// Unit suffix (e.g. `"%"`, `"s"`).
        unit: String,
        /// Optional pre-formatted readout overriding `"{value}{unit}"`.
        readout: String,
    },
    /// Navigation row drilling into another [`Route`].
    Nav {
        /// Destination route.
        target: Route,
        /// Optional trailing badge.
        badge: Option<String>,
    },
    /// Clickable button or link row.
    Action {
        /// Visual style.
        style: ButtonStyle,
    },
    /// Read-only label/value pair.
    Stat {
        /// Value shown on the trailing side.
        value: String,
    },
    /// Local music folder card row with friendly folder name and remove action.
    FolderRow {
        /// Short folder display name.
        name: String,
        /// Shortened path hint (e.g. `~/Music`).
        path_hint: String,
        /// Action id to remove this folder.
        remove_id: String,
    },
    /// Custom Lua DSP plugin card row with metadata and remove action.
    PluginRow {
        /// Plugin name.
        name: String,
        /// Author and version summary.
        meta: String,
        /// Description.
        about: String,
        /// Action id to remove this plugin.
        remove_id: String,
    },
    /// Inline informational or error banner row.
    Note {
        /// Message text.
        text: String,
        /// Whether to render in error/danger styling.
        error: bool,
    },
}

/// Ephemeral toast notification shown at the bottom of Settings (e.g. after resetting an effect).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToastVm {
    /// Message shown in the toast.
    pub message: String,
    /// Optional undo action label (e.g. `"Undo"`).
    pub action_label: Option<String>,
}
