// SPDX-License-Identifier: GPL-3.0-or-later

//! Binary `.avs` preset parser (`Nullsoft AVS Preset 0.1` / `0.2`).
//!
//! Framing transcribed from `grandchild/AVS-File-Decoder` (MIT) and Effect List decoding from
//! `vis_avs` `r_list.cpp` `load_config` (BSD 3-clause; see `NOTICE.md`).

use crate::blend::AvsBlendMode;
use crate::components::AvsComponents;
use crate::preset::{AvsComponent, AvsEffectListConfig, AvsFormatError, AvsPreset};
use crate::reader::{latin1_to_string, le_i32};

const HEADER_LENGTH: usize = 25;
const INT_SIZE: usize = 4;
const APE_NAME_SIZE: usize = 32;
const MODE_BIT: i32 = 0x80;
const MAX_DEPTH: usize = 32;

const HEADER_02: &[u8; 24] = b"Nullsoft AVS Preset 0.2\x1a";
const HEADER_01: &[u8; 24] = b"Nullsoft AVS Preset 0.1\x1a";

const EFFECT_LIST_28: &[u8; 36] =
    b"\x00\x40\x00\x00AVS 2.8+ Effect List Config\x00\x00\x00\x00\x00";

const EXTENDED_SHIFT: u32 = 24;
const EXTENDED_FROM: usize = 5;
const EXTENDED_FIELDS: usize = 8;
const IN_BLEND_SHIFT: u32 = 8;
const OUT_BLEND_SHIFT: u32 = 16;
const BLEND_MASK: i32 = 31;

/// Parses `.avs` preset byte streams into an [`AvsPreset`] component tree.
pub struct AvsParser;

impl AvsParser {
    /// Frames `bytes` into an [`AvsPreset`], decoding Effect List headers recursively while
    /// preserving each component's raw body bytes.
    ///
    /// # Errors
    /// Returns [`AvsFormatError`] if `bytes` does not carry a valid AVS 0.1/0.2 header, a
    /// component size or Effect List code block runs past its parent bounds, or Effect Lists
    /// nest deeper than 32 levels.
    pub fn parse(bytes: &[u8]) -> Result<AvsPreset, AvsFormatError> {
        let valid_header = bytes.len() >= HEADER_LENGTH
            && (bytes.starts_with(HEADER_02) || bytes.starts_with(HEADER_01));
        if !valid_header {
            return Err(AvsFormatError::new(
                "not an AVS preset: no Nullsoft AVS Preset header",
            ));
        }
        let clear_every_frame = bytes[HEADER_LENGTH - 1] == 1;
        let components = parse_stream(bytes, HEADER_LENGTH, bytes.len(), 0)?;
        Ok(AvsPreset::new(clear_every_frame, components))
    }
}

fn parse_stream(
    bytes: &[u8],
    from: usize,
    until: usize,
    depth: usize,
) -> Result<Vec<AvsComponent>, AvsFormatError> {
    let mut found = Vec::new();
    let mut at = from;
    while at + INT_SIZE * 2 <= until {
        let code = le_i32(bytes, at);
        let is_ape = code != AvsComponents::EFFECT_LIST && code >= AvsComponents::APE_MIN;
        let name_size = if is_ape { APE_NAME_SIZE } else { 0 };
        let Some(header_end) = at.checked_add(INT_SIZE * 2 + name_size) else {
            return Err(AvsFormatError::new("component header offset overflow"));
        };
        if header_end > until {
            return Err(AvsFormatError::new(format!(
                "component at {at} is cut off in the middle of its header"
            )));
        }
        let size_i32 = le_i32(bytes, at + INT_SIZE + name_size);
        let body_at = header_end;
        let room = until - body_at;
        let Ok(size) = usize::try_from(size_i32) else {
            return Err(AvsFormatError::new(format!(
                "component at {at} declares {size_i32} bytes, past the {room} it has"
            )));
        };
        if size > room {
            return Err(AvsFormatError::new(format!(
                "component at {at} declares {size} bytes, past the {room} it has"
            )));
        }
        found.push(parse_component(
            bytes, code, is_ape, at, body_at, size, depth,
        )?);
        at = body_at + size;
    }
    Ok(found)
}

fn parse_component(
    bytes: &[u8],
    code: i32,
    is_ape: bool,
    at: usize,
    body_at: usize,
    size: usize,
    depth: usize,
) -> Result<AvsComponent, AvsFormatError> {
    if code == AvsComponents::EFFECT_LIST && depth >= MAX_DEPTH {
        return Err(AvsFormatError::new(format!(
            "effect lists nested more than {MAX_DEPTH} deep"
        )));
    }
    let blob = bytes[body_at..body_at + size].to_vec();
    if is_ape {
        let name = null_terminated(bytes, at + INT_SIZE, APE_NAME_SIZE);
        Ok(parse_ape(name, blob))
    } else if code == AvsComponents::EFFECT_LIST {
        parse_effect_list(bytes, body_at, size, blob, depth)
    } else if let Some(kind) = AvsComponents::get(code) {
        Ok(AvsComponent::Builtin {
            id: code,
            kind,
            body: blob,
        })
    } else {
        Ok(AvsComponent::Unknown {
            id: code,
            body: blob,
        })
    }
}

fn parse_ape(name: String, body: Vec<u8>) -> AvsComponent {
    if let Some(id) = AvsComponents::replacing(&name) {
        if let Some(kind) = AvsComponents::get(id) {
            return AvsComponent::Builtin { id, kind, body };
        }
    }
    AvsComponent::Ape { name, body }
}

fn parse_effect_list(
    bytes: &[u8],
    body_at: usize,
    size: usize,
    blob: Vec<u8>,
    depth: usize,
) -> Result<AvsComponent, AvsFormatError> {
    let end = body_at + size;
    let mut mode = if size > 0 {
        i32::from(bytes[body_at])
    } else {
        0
    };
    let mut at = body_at + size.min(1);
    if (mode & MODE_BIT) != 0 {
        if size < 1 + INT_SIZE {
            return Err(AvsFormatError::new(format!(
                "effect list with a {size}-byte body cannot hold its mode"
            )));
        }
        mode = (mode & !MODE_BIT) | le_i32(bytes, at);
        at += INT_SIZE;
    }

    let extended = (((mode as u32) >> EXTENDED_SHIFT) as usize) + EXTENDED_FROM;
    let mut settings = [0_i32; EXTENDED_FIELDS];
    if extended > EXTENDED_FROM {
        for (field, slot) in settings.iter_mut().enumerate() {
            let limit = if field < EXTENDED_FIELDS - 2 {
                extended
            } else {
                extended.saturating_sub(INT_SIZE)
            };
            if at - body_at >= limit || at + INT_SIZE > end {
                continue;
            }
            *slot = le_i32(bytes, at);
            at += INT_SIZE;
        }
    }

    let mut content = at;
    if end >= content + EFFECT_LIST_28.len()
        && &bytes[content..content + EFFECT_LIST_28.len()] == EFFECT_LIST_28
    {
        content = after_code_block(bytes, content + EFFECT_LIST_28.len(), end)?;
    }
    if content > end {
        return Err(AvsFormatError::new(format!(
            "effect list config runs {} bytes past its own body",
            content - end
        )));
    }
    let children = parse_stream(bytes, content, end, depth + 1)?;
    Ok(AvsComponent::EffectList {
        config: effect_list_config(mode, &settings),
        components: children,
        body: blob,
    })
}

fn after_code_block(bytes: &[u8], code_at: usize, until: usize) -> Result<usize, AvsFormatError> {
    if code_at + INT_SIZE > until {
        return Err(AvsFormatError::new(
            "effect list code block header runs past its body",
        ));
    }
    let length_i32 = le_i32(bytes, code_at);
    let room = until - (code_at + INT_SIZE);
    let Ok(length) = usize::try_from(length_i32) else {
        return Err(AvsFormatError::new(format!(
            "effect list code block declares {length_i32} bytes, past the {room} it has"
        )));
    };
    if length > room {
        return Err(AvsFormatError::new(format!(
            "effect list code block declares {length} bytes, past the {room} it has"
        )));
    }
    Ok(code_at + INT_SIZE + length)
}

fn effect_list_config(mode: i32, extended: &[i32; EXTENDED_FIELDS]) -> AvsEffectListConfig {
    let in_code = ((mode as u32 >> IN_BLEND_SHIFT) as i32) & BLEND_MASK;
    let out_code = ((mode as u32 >> OUT_BLEND_SHIFT) as i32) & BLEND_MASK;
    AvsEffectListConfig {
        enabled: (mode & 0x02) == 0,
        clear_frame: (mode & 0x01) != 0,
        input: AvsBlendMode::incoming(in_code),
        output: AvsBlendMode::outgoing(out_code),
        in_adjust: extended[0],
        out_adjust: extended[1],
        in_buffer: extended[2],
        out_buffer: extended[3],
        in_buffer_invert: extended[4] == 1,
        out_buffer_invert: extended[5] == 1,
        only_on_beat: extended[6] == 1,
        on_beat_frames: extended[7],
    }
}

fn null_terminated(bytes: &[u8], at: usize, max_len: usize) -> String {
    let slice = &bytes[at..at + max_len];
    let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    latin1_to_string(&slice[..end])
}
