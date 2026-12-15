// SPDX-License-Identifier: GPL-3.0-or-later

//! Little-endian binary component body writer, mirroring [`crate::BodyReader`].

use crate::reader::string_to_latin1;

const CHANNEL_MASK: u32 = 0x00FF_FFFF;
const MAX_COLOURS: usize = 16;

/// Chainable binary buffer builder for `.avs` component bodies.
#[derive(Debug, Clone, Default)]
#[must_use]
pub struct BodyWriter {
    out: Vec<u8>,
}

impl BodyWriter {
    /// Creates an empty writer.
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a 4-byte little-endian `i32`.
    pub fn int32(mut self, value: i32) -> Self {
        self.out.extend_from_slice(&value.to_le_bytes());
        self
    }

    /// Appends a single byte.
    pub fn byte(mut self, value: u8) -> Self {
        self.out.push(value);
        self
    }

    /// Appends a 4-byte IEEE-754 `f32` in little-endian bit order.
    pub fn float(self, value: f32) -> Self {
        self.int32(value.to_bits() as i32)
    }

    /// Appends a `0x00RRGGBB` color `i32`, clearing the high byte.
    pub fn colour(self, rgb: u32) -> Self {
        self.int32((rgb & CHANNEL_MASK) as i32)
    }

    /// Appends a count-prefixed color list (`0..=16` entries).
    ///
    /// # Panics
    /// Panics if `colours.len() > 16`, which would desynchronize AVS readers.
    pub fn colour_list(mut self, colours: &[u32]) -> Self {
        assert!(
            colours.len() <= MAX_COLOURS,
            "{} colours would desync every reader; the format caps at {MAX_COLOURS}",
            colours.len()
        );
        self = self.int32(colours.len() as i32);
        for &c in colours {
            self = self.colour(c);
        }
        self
    }

    /// Appends a length-prefixed NUL-terminated ISO-8859-1 string (`strlen + 1` followed by bytes
    /// and trailing `0`).
    pub fn sized_string(self, text: &str) -> Self {
        let encoded = string_to_latin1(text);
        self.int32((encoded.len() + 1) as i32)
            .bytes(&encoded)
            .byte(0)
    }

    /// Appends `text` encoded as ISO-8859-1 and NUL-padded into an exact `size`-byte block.
    ///
    /// # Panics
    /// Panics if the encoded length exceeds `size`.
    pub fn fixed_string(mut self, text: &str, size: usize) -> Self {
        let encoded = string_to_latin1(text);
        assert!(
            encoded.len() <= size,
            "'{text}' is {} bytes and cannot fit a {size}-byte block",
            encoded.len()
        );
        self.out.extend_from_slice(&encoded);
        self.out.resize(self.out.len() + (size - encoded.len()), 0);
        self
    }

    /// Appends raw bytes verbatim.
    pub fn bytes(mut self, raw: &[u8]) -> Self {
        self.out.extend_from_slice(raw);
        self
    }

    /// Consumes the writer and returns the assembled byte vector.
    pub fn into_bytes(self) -> Vec<u8> {
        self.out
    }
}
