// SPDX-License-Identifier: GPL-3.0-or-later

//! Portable view models for Music Sources and Source Detail pages.

use serde::{Deserialize, Serialize};

/// Account authentication status for a music source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SourceAccountState {
    /// Source needs no sign-in (e.g. local synth or unauthenticated directory).
    NoAccount,
    /// Listener is currently signed out.
    SignedOut,
    /// Listener is signed in under `name` (may be empty if anonymous/unnamed).
    SignedIn {
        /// Display name or username.
        name: String,
    },
}

/// One field inside an inline source sign-in form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignInFieldVm {
    /// Field key (e.g. `"server"`, `"username"`, `"password"`).
    pub id: String,
    /// Human-readable label.
    pub label: String,
    /// Placeholder hint.
    pub placeholder: String,
    /// Whether typed characters should be masked.
    pub secret: bool,
    /// Initial/pre-filled value.
    pub value: String,
}

/// Value variant for a source-provided setting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SourceSettingValue {
    /// On/off toggle switch.
    Toggle {
        /// Current switch state.
        on: bool,
    },
    /// Selection among named options.
    Choice {
        /// Selected option value.
        picked: String,
        /// `(value, label)` pairs.
        options: Vec<(String, String)>,
    },
    /// Read-only informational text.
    Text {
        /// Display text.
        text: String,
    },
}

/// One configurable setting offered by a music source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceSettingVm {
    /// Setting identifier.
    pub id: String,
    /// Display label.
    pub label: String,
    /// Current value and control type.
    pub value: SourceSettingValue,
}

/// Localized labels for a [`SourceDetailModel`] page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceLabels {
    /// Account section heading.
    pub account_section: String,
    /// Settings section heading.
    pub settings_section: String,
    /// Generic signed-in label.
    pub signed_in: String,
    /// Sign in button label.
    pub sign_in: String,
    /// Signing in progress button label.
    pub signing_in: String,
    /// Sign out button label.
    pub sign_out: String,
    /// Cancel sign-in button label.
    pub cancel: String,
    /// Check for update button label.
    pub check_update: String,
    /// Remove source button label.
    pub remove_source: String,
    /// In the library stat label.
    pub in_library: String,
}

impl Default for SourceLabels {
    fn default() -> Self {
        Self {
            account_section: "Account".into(),
            settings_section: "Settings".into(),
            signed_in: "Signed in".into(),
            sign_in: "Sign in".into(),
            signing_in: "Signing in…".into(),
            sign_out: "Sign out".into(),
            cancel: "Cancel".into(),
            check_update: "Check for update".into(),
            remove_source: "Remove source".into(),
            in_library: "In the library".into(),
        }
    }
}

/// Full detail model for a single added music source page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceDetailModel {
    /// Source identifier (e.g. `"jellyfin"`, `"plex"`, `"subsonic"`).
    pub id: String,
    /// Source display name.
    pub name: String,
    /// Number of tracks currently indexed from this source.
    pub tracks_count: usize,
    /// Account sign-in state.
    pub account: SourceAccountState,
    /// Non-empty when sign-in uses an inline credential form; empty for browser/code flows.
    pub sign_in_fields: Vec<SignInFieldVm>,
    /// True while a sign-in flow or submission is in progress.
    pub signing_in: bool,
    /// Live status line from an active or recent sign-in flow.
    pub status_note: Option<String>,
    /// Error message from a failed sign-in attempt.
    pub error: Option<String>,
    /// Source-owned settings rows.
    pub settings: Vec<SourceSettingVm>,
    /// Error note if the source refused the last setting update.
    pub refused_note: Option<String>,
    /// Whether an external plugin update check is supported for this source.
    pub can_check_update: bool,
    /// Whether the source can be removed by the listener.
    pub can_remove: bool,
    /// Localized labels for this source detail view.
    #[serde(default)]
    pub labels: SourceLabels,
}
