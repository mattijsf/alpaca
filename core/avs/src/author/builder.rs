// SPDX-License-Identifier: GPL-3.0-or-later

//! Structural builders for [`AvsPreset`] and [`AvsComponent`] trees.

use crate::author::body::BodyWriter;
use crate::author::writer::{AvsWriter, APE_NAME_SIZE};
use crate::components::AvsComponents;
use crate::preset::{AvsComponent, AvsEffectListConfig, AvsPreset};
use crate::reader::string_to_latin1;

const MODE_BIT: u8 = 0x80;
const CLEAR_FRAME_BIT: u8 = 0x01;
const DISABLED_BIT: u8 = 0x02;
const CONFIG_SIZE: u8 = 37;

/// Assembles [`AvsComponent`] trees whose serialized bytes round-trip identically through
/// [`AvsWriter`] and [`crate::AvsParser`].
pub struct AvsAuthor;

impl AvsAuthor {
    /// Creates an [`AvsPreset`] with `clear_every_frame` and `components`.
    pub fn preset(clear_every_frame: bool, components: Vec<AvsComponent>) -> AvsPreset {
        AvsPreset::new(clear_every_frame, components)
    }

    /// Creates a built-in component by numeric AVS ID.
    ///
    /// # Panics
    /// Panics if `id` is not a known built-in in [`AvsComponents`].
    pub fn builtin(id: i32, body: Vec<u8>) -> AvsComponent {
        let Some(kind) = AvsComponents::get(id) else {
            panic!("no built-in component with id {id}");
        };
        AvsComponent::Builtin { id, kind, body }
    }

    /// Creates a named third-party APE component.
    ///
    /// # Panics
    /// Panics if `name` exceeds 32 ISO-8859-1 bytes or contains an embedded NUL byte.
    pub fn ape(name: &str, body: Vec<u8>) -> AvsComponent {
        let encoded = string_to_latin1(name);
        assert!(
            encoded.len() <= APE_NAME_SIZE,
            "an APE name block is {APE_NAME_SIZE} bytes; '{name}' is {}",
            encoded.len()
        );
        assert!(
            !encoded.contains(&0),
            "an APE name stops at its first null; '{name}' would not read back whole"
        );
        AvsComponent::Ape {
            name: name.to_string(),
            body,
        }
    }

    /// Creates a nested `Effect List` with its 37-byte extended header block followed by its
    /// serialized `children`.
    pub fn effect_list(config: AvsEffectListConfig, children: Vec<AvsComponent>) -> AvsComponent {
        let mut body = config_block(&config);
        body.extend_from_slice(&AvsWriter::component_stream(&children));
        AvsComponent::EffectList {
            config,
            components: children,
            body,
        }
    }
}

fn config_block(config: &AvsEffectListConfig) -> Vec<u8> {
    let flags = MODE_BIT
        | if config.clear_frame {
            CLEAR_FRAME_BIT
        } else {
            0
        }
        | if config.enabled { 0 } else { DISABLED_BIT };
    let in_code = config.input.incoming_code();
    let out_code = config.output.incoming_code() ^ 1;
    BodyWriter::new()
        .byte(flags)
        .byte(0)
        .byte(in_code)
        .byte(out_code)
        .byte(CONFIG_SIZE - 1)
        .int32(config.in_adjust)
        .int32(config.out_adjust)
        .int32(config.in_buffer)
        .int32(config.out_buffer)
        .int32(i32::from(config.in_buffer_invert))
        .int32(i32::from(config.out_buffer_invert))
        .int32(i32::from(config.only_on_beat))
        .int32(config.on_beat_frames)
        .into_bytes()
}
