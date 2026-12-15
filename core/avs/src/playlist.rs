// SPDX-License-Identifier: GPL-3.0-or-later

//! Preset playlist traversal and deterministic Fisher-Yates shuffle.
//!
//! Ported from `apps/android/visualizer/avs/.../AvsPlaylist.kt`.

use std::path::{Path, PathBuf};

use crate::rng::AvsRng;

/// Ordered or shuffled playlist of `.avs` preset file paths.
#[derive(Debug, Clone)]
pub struct AvsPlaylist {
    entries: Vec<PathBuf>,
    order: Vec<usize>,
    cursor: usize,
    shuffled: bool,
}

impl AvsPlaylist {
    /// Builds a playlist from an explicit list of preset paths.
    pub fn from_paths(entries: Vec<PathBuf>) -> Self {
        let order = (0..entries.len()).collect();
        Self {
            entries,
            order,
            cursor: 0,
            shuffled: false,
        }
    }

    /// Recursively collects `.avs` files under `dir`, sorted lexicographically by path.
    pub fn from_directory(dir: &Path) -> Self {
        let mut entries = Vec::new();
        collect_avs_files(dir, &mut entries);
        entries.sort();
        Self::from_paths(entries)
    }

    /// Number of presets in the playlist.
    #[inline]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the playlist contains no presets.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// All preset paths in original order.
    #[inline]
    pub fn entries(&self) -> &[PathBuf] {
        &self.entries
    }

    /// Whether shuffle mode is currently active.
    #[inline]
    pub fn is_shuffled(&self) -> bool {
        self.shuffled
    }

    /// Current preset path, or `None` when empty.
    pub fn current(&self) -> Option<&Path> {
        let idx = *self.order.get(self.cursor)?;
        self.entries.get(idx).map(PathBuf::as_path)
    }

    /// Current preset's index in [`Self::entries`].
    pub fn current_index(&self) -> Option<usize> {
        self.order.get(self.cursor).copied()
    }

    /// Advances to the next preset (wrapping around), skipping entries where `skip(path)` is true.
    pub fn next_matching<F>(&mut self, mut skip: F) -> Option<&Path>
    where
        F: FnMut(&Path) -> bool,
    {
        if self.order.is_empty() {
            return None;
        }
        let len = self.order.len();
        for _ in 0..len {
            self.cursor = (self.cursor + 1) % len;
            let idx = self.order[self.cursor];
            if !skip(&self.entries[idx]) {
                return Some(&self.entries[idx]);
            }
        }
        None
    }

    /// Advances to the next preset without skipping.
    pub fn advance(&mut self) -> Option<&Path> {
        self.next_matching(|_| false)
    }

    /// Moves to the previous preset (wrapping around), skipping entries where `skip(path)` is true.
    pub fn previous_matching<F>(&mut self, mut skip: F) -> Option<&Path>
    where
        F: FnMut(&Path) -> bool,
    {
        if self.order.is_empty() {
            return None;
        }
        let len = self.order.len();
        for _ in 0..len {
            self.cursor = (self.cursor + len - 1) % len;
            let idx = self.order[self.cursor];
            if !skip(&self.entries[idx]) {
                return Some(&self.entries[idx]);
            }
        }
        None
    }

    /// Moves to the previous preset without skipping.
    pub fn previous(&mut self) -> Option<&Path> {
        self.previous_matching(|_| false)
    }

    /// Jumps to a specific index in [`Self::entries`].
    pub fn go_to_index(&mut self, index: usize) -> Option<&Path> {
        let pos = self.order.iter().position(|&idx| idx == index)?;
        self.cursor = pos;
        self.current()
    }

    /// Jumps to a specific preset path if present.
    pub fn go_to_path(&mut self, path: &Path) -> Option<&Path> {
        let idx = self.entries.iter().position(|p| p == path)?;
        self.go_to_index(idx)
    }

    /// Enables or disables Fisher-Yates shuffle using `seed`, preserving the current preset.
    pub fn set_shuffled(&mut self, shuffled: bool, seed: u64) {
        if self.shuffled == shuffled {
            return;
        }
        let current_idx = self.current_index();
        self.shuffled = shuffled;
        self.order = (0..self.entries.len()).collect();
        if shuffled && self.order.len() > 1 {
            let mut rng = AvsRng::new(seed);
            for i in (1..self.order.len()).rev() {
                let j = rng.next_usize(i + 1);
                self.order.swap(i, j);
            }
        }
        self.cursor = current_idx
            .and_then(|cur| self.order.iter().position(|&idx| idx == cur))
            .unwrap_or(0);
    }
}

fn collect_avs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read_dir.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_avs_files(&path, out);
        } else if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("avs"))
        {
            out.push(path);
        }
    }
}
