// SPDX-License-Identifier: GPL-3.0-or-later

//! A line of text being typed: the text, where the caret stands and what is selected.
//!
//! Places in the text are counted in bytes and always lie between two letters. What a key
//! does is here; where the letters are on the screen is the drawing's ([`crate::dialog`]).

/// A line of text with a caret.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Field {
    text: String,
    /// Where the caret stands.
    caret: usize,
    /// Where the selection started: it reaches from here to the caret, and is empty when
    /// both are the same place.
    anchor: usize,
}

impl Field {
    /// A field holding `text`, all of it selected, so typing replaces it.
    pub fn new(text: &str) -> Field {
        Field {
            text: text.to_string(),
            caret: text.len(),
            anchor: 0,
        }
    }

    /// The text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Where the caret stands, in bytes from the start.
    pub fn caret(&self) -> usize {
        self.caret
    }

    /// The selected part, by its first byte and the one after its last.
    pub fn selection(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }

    /// The selected text.
    pub fn selected(&self) -> &str {
        let (from, to) = self.selection();
        &self.text[from..to]
    }

    /// Puts `typed` where the caret is, in place of what is selected. What a line cannot
    /// hold is left out: a line's end becomes a space, other control codes go.
    pub fn insert(&mut self, typed: &str) {
        let clean: String = typed
            .chars()
            .map(|c| if c == '\n' || c == '\t' { ' ' } else { c })
            .filter(|c| !c.is_control())
            .collect();
        let (from, to) = self.selection();
        self.text.replace_range(from..to, &clean);
        self.caret = from + clean.len();
        self.anchor = self.caret;
    }

    /// Puts the caret at `at`, the nearest place between two letters at or before it; with
    /// `extend` the selection reaches from where it started to there.
    pub fn place(&mut self, at: usize, extend: bool) {
        let mut at = at.min(self.text.len());
        while !self.text.is_char_boundary(at) {
            at -= 1;
        }
        self.caret = at;
        if !extend {
            self.anchor = at;
        }
    }

    /// The place one letter before `at`, or after it.
    fn step(&self, at: usize, back: bool) -> usize {
        if back {
            self.text[..at]
                .char_indices()
                .next_back()
                .map_or(0, |(i, _)| i)
        } else {
            self.text[at..]
                .chars()
                .next()
                .map_or(at, |c| at + c.len_utf8())
        }
    }

    /// Answers a key by its name: `left`, `right`, `home` and `end` move the caret, with
    /// `shift+` before them they select; `delete` takes out the selection or the letter
    /// before the caret, `forwarddelete` the one after it; `ctrl+a` selects everything.
    /// False for a key that is none of these.
    pub fn key(&mut self, key: &str) -> bool {
        let (extend, plain) = match key.strip_prefix("shift+") {
            Some(plain) => (true, plain),
            None => (false, key),
        };
        let (from, to) = self.selection();
        let selected = from != to;
        match plain {
            // without Shift a selection collapses to the end the arrow points at
            "left" if selected && !extend => self.place(from, false),
            "right" if selected && !extend => self.place(to, false),
            "left" => self.place(self.step(self.caret, true), extend),
            "right" => self.place(self.step(self.caret, false), extend),
            "home" => self.place(0, extend),
            "end" => self.place(self.text.len(), extend),
            "delete" | "forwarddelete" if selected => self.insert(""),
            "delete" => {
                let before = self.step(self.caret, true);
                self.text.replace_range(before..self.caret, "");
                self.place(before, false);
            }
            "forwarddelete" => {
                let after = self.step(self.caret, false);
                self.text.replace_range(self.caret..after, "");
            }
            "ctrl+a" if !extend => {
                self.anchor = 0;
                self.caret = self.text.len();
            }
            _ => return false,
        }
        true
    }
}
