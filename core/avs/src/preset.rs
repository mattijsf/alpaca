// SPDX-License-Identifier: GPL-3.0-or-later

//! Parsed `.avs` preset tree types.

use crate::blend::AvsBlendMode;
use crate::components::AvsComponentType;

/// Error returned when a byte stream cannot be framed as a `.avs` preset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvsFormatError {
    message: String,
}

impl AvsFormatError {
    /// Creates a format error with a descriptive message.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    /// Human-readable description of what stopped the parser.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl std::fmt::Display for AvsFormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for AvsFormatError {}

/// A parsed `.avs` preset: its top-level frame-clear flag and ordered component tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvsPreset {
    /// Whether each frame starts from opaque black rather than the previous frame.
    pub clear_every_frame: bool,
    /// Top-level components in execution order.
    pub components: Vec<AvsComponent>,
}

impl AvsPreset {
    /// Creates a preset from `clear_every_frame` and `components`.
    pub fn new(clear_every_frame: bool, components: Vec<AvsComponent>) -> Self {
        Self {
            clear_every_frame,
            components,
        }
    }

    /// Returns every component in pre-order (each Effect List followed by its descendants).
    pub fn flatten(&self) -> Vec<&AvsComponent> {
        fn walk<'a>(component: &'a AvsComponent, out: &mut Vec<&'a AvsComponent>) {
            out.push(component);
            for child in component.children() {
                walk(child, out);
            }
        }
        let mut all = Vec::new();
        for component in &self.components {
            walk(component, &mut all);
        }
        all
    }
}

/// Settings decoded from an Effect List's header before its nested children.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvsEffectListConfig {
    /// Whether this list renders on normal (non-beat) frames.
    pub enabled: bool,
    /// Whether this list clears its own canvas before blending in and running children.
    pub clear_frame: bool,
    /// Blend mode used to fold the parent frame into this list's canvas.
    pub input: AvsBlendMode,
    /// Blend mode used to fold this list's canvas back into the parent frame.
    pub output: AvsBlendMode,
    /// Adjustable input blend weight (`0..=255`).
    pub in_adjust: i32,
    /// Adjustable output blend weight (`0..=255`).
    pub out_adjust: i32,
    /// Zero-based global buffer index for `input == AvsBlendMode::Buffer`.
    pub in_buffer: i32,
    /// Zero-based global buffer index for `output == AvsBlendMode::Buffer`.
    pub out_buffer: i32,
    /// Inverts the input buffer mask weights.
    pub in_buffer_invert: bool,
    /// Inverts the output buffer mask weights.
    pub out_buffer_invert: bool,
    /// Enables on-beat gating/triggering for `on_beat_frames`.
    pub only_on_beat: bool,
    /// Number of frames the list stays active when triggered by a beat.
    pub on_beat_frames: i32,
}

impl Default for AvsEffectListConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            clear_frame: false,
            input: AvsBlendMode::Ignore,
            output: AvsBlendMode::Replace,
            in_adjust: 0,
            out_adjust: 0,
            in_buffer: 0,
            out_buffer: 0,
            in_buffer_invert: false,
            out_buffer_invert: false,
            only_on_beat: false,
            on_beat_frames: 0,
        }
    }
}

/// One framed component in an [`AvsPreset`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AvsComponent {
    /// Built-in AVS component (`0..=45`).
    Builtin {
        /// Built-in numeric ID.
        id: i32,
        /// Name and group metadata.
        kind: AvsComponentType,
        /// Raw undecoded body bytes.
        body: Vec<u8>,
    },
    /// Nested Effect List (`0xFFFF_FFFE`).
    EffectList {
        /// Decoded Effect List blend/enable configuration.
        config: AvsEffectListConfig,
        /// Child components in execution order.
        components: Vec<AvsComponent>,
        /// Raw undecoded Effect List body (preserved verbatim for lossless re-serialization).
        body: Vec<u8>,
    },
    /// Third-party APE plug-in (`id >= 16384`), identified by its 32-byte name block.
    Ape {
        /// Null-stripped ISO-8859-1 plug-in name.
        name: String,
        /// Raw undecoded body bytes.
        body: Vec<u8>,
    },
    /// Unrecognized built-in ID.
    Unknown {
        /// Raw built-in ID from the file.
        id: i32,
        /// Raw undecoded body bytes.
        body: Vec<u8>,
    },
}

impl AvsComponent {
    /// Display name used by AVS's editor and [`crate::AvsEngine`]'s component lookup table.
    pub fn name(&self) -> String {
        match self {
            Self::Builtin { kind, .. } => kind.name.to_string(),
            Self::EffectList { .. } => "Effect List".to_string(),
            Self::Ape { name, .. } => name.clone(),
            Self::Unknown { id, .. } => format!("Unknown({id})"),
        }
    }

    /// Raw body bytes carried by this component in the file.
    pub fn body(&self) -> &[u8] {
        match self {
            Self::Builtin { body, .. }
            | Self::EffectList { body, .. }
            | Self::Ape { body, .. }
            | Self::Unknown { body, .. } => body,
        }
    }

    /// Direct children of this component (non-empty only for [`Self::EffectList`]).
    pub fn children(&self) -> &[Self] {
        match self {
            Self::EffectList { components, .. } => components,
            _ => &[],
        }
    }
}
