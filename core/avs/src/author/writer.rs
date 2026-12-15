// SPDX-License-Identifier: GPL-3.0-or-later

//! Binary `.avs` preset serializer (`Nullsoft AVS Preset 0.2\x1a`), round-trip compatible with
//! [`crate::AvsParser`].

use crate::author::body::BodyWriter;
use crate::components::AvsComponents;
use crate::preset::{AvsComponent, AvsPreset};

/// Fixed 32-byte name block carried after an APE plug-in's ID.
pub(crate) const APE_NAME_SIZE: usize = 32;

const HEADER: &[u8; 24] = b"Nullsoft AVS Preset 0.2\x1a";

/// Serializes [`AvsPreset`] trees into `.avs` binary files.
pub struct AvsWriter;

impl AvsWriter {
    /// Encodes `preset` into `.avs` bytes, preserving every component's `body` verbatim.
    ///
    /// # Panics
    /// Panics if a `Builtin` or `Unknown` component carries an ID reserved for `Effect List`
    /// (`-2`) or APEs (`>= 16384`).
    pub fn write(preset: &AvsPreset) -> Vec<u8> {
        BodyWriter::new()
            .bytes(HEADER)
            .byte(u8::from(preset.clear_every_frame))
            .bytes(&Self::component_stream(&preset.components))
            .into_bytes()
    }

    pub(crate) fn component_stream(components: &[AvsComponent]) -> Vec<u8> {
        let mut writer = BodyWriter::new();
        for component in components {
            writer = record(writer, component);
        }
        writer.into_bytes()
    }
}

fn record(writer: BodyWriter, component: &AvsComponent) -> BodyWriter {
    match component {
        AvsComponent::Builtin { id, body, .. } | AvsComponent::Unknown { id, body } => {
            plain(writer, *id, body)
        }
        AvsComponent::EffectList { body, .. } => writer
            .int32(AvsComponents::EFFECT_LIST)
            .int32(body.len() as i32)
            .bytes(body),
        AvsComponent::Ape { name, body } => writer
            .int32(AvsComponents::APE_MIN)
            .fixed_string(name, APE_NAME_SIZE)
            .int32(body.len() as i32)
            .bytes(body),
    }
}

fn plain(writer: BodyWriter, id: i32, body: &[u8]) -> BodyWriter {
    assert!(
        id != AvsComponents::EFFECT_LIST && id < AvsComponents::APE_MIN,
        "id {id} would frame back as an Effect List or an APE, not as itself"
    );
    writer.int32(id).int32(body.len() as i32).bytes(body)
}
