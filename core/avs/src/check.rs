// SPDX-License-Identifier: GPL-3.0-or-later

//! Preset inspection, component outline, and compatibility checks.
//!
//! Ported from `apps/android/visualizer/avs/.../AvsPresetCheck.kt`.

use std::collections::BTreeSet;
use std::path::Path;

use crate::engine::AvsEngine;
use crate::parser::AvsParser;
use crate::preset::{AvsComponent, AvsFormatError, AvsPreset};

/// Maximum preset file size accepted by [`AvsPresetCheck::load`] (8 MiB).
pub const MAX_PRESET_BYTES: usize = 8 * 1024 * 1024;

/// Summary of unsupported components found in a preset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresetGaps {
    /// Component names not implemented by [`AvsEngine`], in sorted order.
    pub unsupported: Vec<String>,
}

impl PresetGaps {
    /// Whether every component in the preset is supported.
    #[inline]
    pub fn is_supported(&self) -> bool {
        self.unsupported.is_empty()
    }
}

/// One node in a preset's structural outline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvsOutlinePart {
    /// Component name.
    pub name: String,
    /// Whether [`AvsEngine`] implements this component.
    pub supported: bool,
    /// Child components for an `Effect List`.
    pub children: Vec<AvsOutlinePart>,
}

/// Structural outline of a parsed `.avs` preset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvsOutline {
    /// Whether the preset clears the framebuffer on every frame.
    pub clear_every_frame: bool,
    /// Top-level components.
    pub parts: Vec<AvsOutlinePart>,
}

/// Preset loader and compatibility checker.
pub struct AvsPresetCheck;

impl AvsPresetCheck {
    /// Reads and parses a `.avs` file from disk, enforcing [`MAX_PRESET_BYTES`].
    ///
    /// # Errors
    /// Returns an error if the file cannot be read, exceeds [`MAX_PRESET_BYTES`], or fails to parse.
    pub fn load(path: &Path) -> Result<AvsPreset, String> {
        let meta = std::fs::metadata(path).map_err(|e| format!("cannot stat preset: {e}"))?;
        if meta.len() as usize > MAX_PRESET_BYTES {
            return Err(format!(
                "preset exceeds {MAX_PRESET_BYTES} bytes ({} bytes)",
                meta.len()
            ));
        }
        let bytes = std::fs::read(path).map_err(|e| format!("cannot read preset: {e}"))?;
        AvsParser::parse(&bytes).map_err(|e: AvsFormatError| e.to_string())
    }

    /// Produces a tree outline of `preset`, marking each component's support status.
    pub fn outline(preset: &AvsPreset) -> AvsOutline {
        AvsOutline {
            clear_every_frame: preset.clear_every_frame,
            parts: preset.components.iter().map(outline_component).collect(),
        }
    }

    /// Checks `preset` for any unsupported components.
    pub fn check(preset: &AvsPreset) -> PresetGaps {
        let mut unsupported = BTreeSet::new();
        collect_unsupported(&preset.components, &mut unsupported);
        PresetGaps {
            unsupported: unsupported.into_iter().collect(),
        }
    }
}

fn outline_component(component: &AvsComponent) -> AvsOutlinePart {
    let name = component.name();
    let supported = name == "Effect List" || AvsEngine::is_supported(&name);
    let children = match component {
        AvsComponent::EffectList { components, .. } => {
            components.iter().map(outline_component).collect()
        }
        _ => Vec::new(),
    };
    AvsOutlinePart {
        name,
        supported,
        children,
    }
}

fn collect_unsupported(components: &[AvsComponent], out: &mut BTreeSet<String>) {
    for c in components {
        let name = c.name();
        if name != "Effect List" && !AvsEngine::is_supported(&name) {
            out.insert(name);
        }
        if let AvsComponent::EffectList {
            components: children,
            ..
        } = c
        {
            collect_unsupported(children, out);
        }
    }
}
