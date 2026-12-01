// SPDX-License-Identifier: GPL-3.0-or-later

//! What crosses the boundary in one piece: numbers with their low byte first, and a text
//! as its length in bytes and its UTF-8. The Kotlin side writes and reads the same
//! (`Packed.kt`).

/// An answer being written.
#[derive(Default)]
pub(crate) struct Out(Vec<u8>);

impl Out {
    pub(crate) fn int(&mut self, number: i32) {
        self.0.extend_from_slice(&number.to_le_bytes());
    }

    pub(crate) fn long(&mut self, number: i64) {
        self.0.extend_from_slice(&number.to_le_bytes());
    }

    /// How many of something follow.
    pub(crate) fn count(&mut self, count: usize) {
        self.int(i32::try_from(count).unwrap_or(i32::MAX));
    }

    pub(crate) fn text(&mut self, text: &str) {
        self.count(text.len());
        self.0.extend_from_slice(text.as_bytes());
    }

    pub(crate) fn bytes(self) -> Vec<u8> {
        self.0
    }
}

/// A question being read. Each read gives `None` past the end, and for a text that is
/// not UTF-8.
pub(crate) struct In<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> In<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> In<'a> {
        In { bytes, at: 0 }
    }

    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(count)?;
        let taken = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(taken)
    }

    pub(crate) fn int(&mut self) -> Option<i32> {
        Some(i32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    pub(crate) fn long(&mut self) -> Option<i64> {
        Some(i64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }

    /// How many of something follow: none for a number below 0.
    pub(crate) fn count(&mut self) -> Option<usize> {
        usize::try_from(self.int()?).ok()
    }

    pub(crate) fn text(&mut self) -> Option<String> {
        let count = self.count()?;
        String::from_utf8(self.take(count)?.to_vec()).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::{In, Out};

    #[test]
    fn what_is_written_is_read_back() {
        let mut out = Out::default();
        out.int(-7);
        out.long(1 << 40);
        out.text("Björk");
        out.text("");
        out.count(3);
        let bytes = out.bytes();
        let mut read = In::new(&bytes);
        assert_eq!(read.int(), Some(-7));
        assert_eq!(read.long(), Some(1 << 40));
        assert_eq!(read.text().as_deref(), Some("Björk"));
        assert_eq!(read.text().as_deref(), Some(""));
        assert_eq!(read.count(), Some(3));
        // nothing is left
        assert_eq!(read.int(), None);
    }

    #[test]
    fn what_is_cut_short_or_not_text_reads_as_nothing() {
        // a text said to be longer than what follows
        let mut out = Out::default();
        out.int(9);
        let mut bytes = out.bytes();
        bytes.extend_from_slice(b"abc");
        assert_eq!(In::new(&bytes).text(), None);
        // bytes that are no UTF-8
        let mut out = Out::default();
        out.int(2);
        let mut bytes = out.bytes();
        bytes.extend_from_slice(&[0xff, 0xfe]);
        assert_eq!(In::new(&bytes).text(), None);
        // a length below 0
        let mut out = Out::default();
        out.int(-1);
        assert_eq!(In::new(&out.bytes()).text(), None);
        assert_eq!(In::new(&[1, 2]).long(), None);
    }
}
