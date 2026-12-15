// SPDX-License-Identifier: GPL-3.0-or-later

//! Safe cursor over a component's binary body bytes, reading little-endian integers, IEEE
//! floats, and ISO-8859-1 strings with AVS's backwards-compatible optional-tail semantics.

const INT_SIZE: usize = 4;

/// Reads a little-endian `i32` starting at `at`.
#[inline]
pub(crate) fn le_i32(bytes: &[u8], at: usize) -> i32 {
    i32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

/// Decodes raw ISO-8859-1 (Latin-1) bytes losslessly into a Rust [`String`].
pub(crate) fn latin1_to_string(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

/// Encodes a Rust `&str` as ISO-8859-1 bytes (replacing codepoints above `U+00FF` with `'?'`).
pub(crate) fn string_to_latin1(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
        .collect()
}

/// Sequential field reader over a component's body slice.
///
/// Reading past the end answers `0` / `""` and sets [`BodyReader::ok`] to `false`.
pub struct BodyReader<'a> {
    bytes: &'a [u8],
    at: usize,
    ok: bool,
}

impl<'a> BodyReader<'a> {
    /// Wraps `bytes` at offset 0.
    pub fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            at: 0,
            ok: true,
        }
    }

    /// Whether every mandatory read so far stayed within bounds.
    #[inline]
    pub fn ok(&self) -> bool {
        self.ok
    }

    /// Remaining unread bytes.
    #[inline]
    pub fn remaining(&self) -> &'a [u8] {
        &self.bytes[self.at..]
    }

    /// Whether at least `count` unread bytes remain.
    #[inline]
    pub fn has(&self, count: usize) -> bool {
        self.bytes.len() - self.at >= count
    }

    /// Peeks the next byte without advancing, or marks `!ok` and returns `0` at EOF.
    pub fn peek_byte(&mut self) -> u8 {
        if self.at < self.bytes.len() {
            self.bytes[self.at]
        } else {
            self.ok = false;
            0
        }
    }

    /// Reads one unsigned byte, or marks `!ok` and returns `0` at EOF.
    pub fn byte(&mut self) -> u8 {
        if self.at >= self.bytes.len() {
            self.ok = false;
            return 0;
        }
        let b = self.bytes[self.at];
        self.at += 1;
        b
    }

    /// Advances by `count` bytes (clamped to the end of the body).
    pub fn skip(&mut self, count: usize) {
        self.at = self.at.saturating_add(count).min(self.bytes.len());
    }

    /// Reads a mandatory little-endian `i32`, or marks `!ok` and returns `0`.
    pub fn int32(&mut self) -> i32 {
        if !self.has(INT_SIZE) {
            self.ok = false;
            return 0;
        }
        let v = le_i32(self.bytes, self.at);
        self.at += INT_SIZE;
        v
    }

    /// Reads an optional little-endian `i32`, returning `default` when fewer than 4 bytes remain.
    pub fn int32_or(&mut self, default: i32) -> i32 {
        if self.has(INT_SIZE) {
            self.int32()
        } else {
            default
        }
    }

    /// Reads a mandatory 4-byte IEEE-754 `f32`.
    pub fn float(&mut self) -> f32 {
        f32::from_bits(self.int32() as u32)
    }

    /// Reads an optional 4-byte IEEE-754 `f32`, returning `default` when fewer than 4 bytes remain.
    pub fn float_or(&mut self, default: f32) -> f32 {
        if self.has(INT_SIZE) {
            self.float()
        } else {
            default
        }
    }

    /// Reads a length-prefixed string as `vis_avs` `load_string` does (permissive: non-positive
    /// or out-of-range length yields `""` without clearing `ok`).
    pub fn string(&mut self) -> String {
        if !self.has(INT_SIZE) {
            return String::new();
        }
        let len_i32 = self.int32();
        let Ok(len) = usize::try_from(len_i32) else {
            return String::new();
        };
        if len == 0 || !self.has(len) {
            return String::new();
        }
        let slice = &self.bytes[self.at..self.at + len];
        let end = slice.iter().position(|&b| b == 0).unwrap_or(len);
        self.at += len;
        latin1_to_string(&slice[..end])
    }

    /// Reads a mandatory length-prefixed code section (marks `!ok` if the length is negative or
    /// runs past the end of the body).
    pub fn sized_text(&mut self) -> String {
        let len_i32 = self.int32();
        let Ok(len) = usize::try_from(len_i32) else {
            self.ok = false;
            return String::new();
        };
        self.fixed_text(len)
    }

    /// Reads a mandatory fixed-length text slot of `len` bytes, stopping at the first NUL and
    /// consuming all `len` bytes (marks `!ok` if fewer than `len` bytes remain).
    pub fn fixed_text(&mut self, len: usize) -> String {
        if !self.has(len) {
            self.ok = false;
            return String::new();
        }
        let slice = &self.bytes[self.at..self.at + len];
        let end = slice.iter().position(|&b| b == 0).unwrap_or(len);
        self.at += len;
        latin1_to_string(&slice[..end])
    }

    /// Reads a NUL-terminated string up to the next `0` byte or EOF, consuming the NUL.
    pub fn c_string(&mut self) -> String {
        let rest = &self.bytes[self.at..];
        if let Some(pos) = rest.iter().position(|&b| b == 0) {
            let out = latin1_to_string(&rest[..pos]);
            self.at += pos + 1;
            out
        } else {
            let out = latin1_to_string(rest);
            self.at = self.bytes.len();
            out
        }
    }

    /// Reads a NUL-terminated string inside a fixed `len`-byte field, consuming up to `len` bytes.
    pub fn c_string_within(&mut self, len: usize) -> String {
        let take = len.min(self.bytes.len() - self.at);
        let slice = &self.bytes[self.at..self.at + take];
        let end = slice.iter().position(|&b| b == 0).unwrap_or(take);
        self.at += take;
        latin1_to_string(&slice[..end])
    }
}

/// Sequential reader for AVS's 3- or 4-section ns-eel code blocks (`sized` when version byte `1`,
/// or fixed 256-byte legacy slots).
pub(crate) struct CodeSectionReader<'a> {
    bytes: &'a [u8],
    at: usize,
    sized: bool,
    ok: bool,
}

impl<'a> CodeSectionReader<'a> {
    const LEGACY_CODE: usize = 256;

    pub(crate) fn new(bytes: &'a [u8], start: usize, sized: bool) -> Self {
        Self {
            bytes,
            at: start.min(bytes.len()),
            sized,
            ok: true,
        }
    }

    pub(crate) fn ok(&self) -> bool {
        self.ok
    }

    pub(crate) fn next_section(&mut self) -> String {
        let mut reader = BodyReader::new(&self.bytes[self.at..]);
        let text = if self.sized {
            reader.sized_text()
        } else {
            reader.fixed_text(Self::LEGACY_CODE)
        };
        if !reader.ok() {
            self.ok = false;
            return String::new();
        }
        self.at = self.bytes.len() - reader.remaining().len();
        text
    }

    pub(crate) fn rest(&self) -> BodyReader<'a> {
        BodyReader::new(&self.bytes[self.at.min(self.bytes.len())..])
    }
}
