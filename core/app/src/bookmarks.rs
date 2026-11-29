// SPDX-License-Identifier: GPL-3.0-or-later

//! Bookmarks, as Winamp has them: songs and streams the listener keeps to play again. They
//! are kept as a playlist file beside the settings, `Bookmarks.m3u8`, which any player
//! reads.

use std::path::{Path, PathBuf};

use super::{App, Request};

/// The file the bookmarks are kept in, in the app's folder.
const FILE: &str = "Bookmarks.m3u8";

/// A song or a stream kept to play again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bookmark {
    /// The file, or the stream's address.
    pub location: String,
    /// What the menu shows for it.
    pub title: String,
}

/// The bookmarks a playlist file's `text` holds: each location, with the title on the
/// `#EXTINF` line before it, or the location's last part where there is none.
pub(super) fn read(text: &str) -> Vec<Bookmark> {
    let mut bookmarks = Vec::new();
    let mut title = None;
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if let Some(named) = line.strip_prefix("#EXTINF:") {
            title = named.split_once(',').map(|(_, title)| title.to_string());
        } else if !line.starts_with('#') {
            let last = line.rsplit(['/', '\\']).next().unwrap_or(line);
            bookmarks.push(Bookmark {
                location: line.to_string(),
                title: title.take().unwrap_or_else(|| last.to_string()),
            });
        }
    }
    bookmarks
}

/// `bookmarks` as the text of a playlist file.
pub(super) fn written(bookmarks: &[Bookmark]) -> String {
    let mut text = String::from("#EXTM3U\n");
    for bookmark in bookmarks {
        let title = bookmark.title.replace('\n', " ");
        text.push_str(&format!("#EXTINF:-1,{title}\n{}\n", bookmark.location));
    }
    text
}

/// The bookmarks kept in the app's folder `config`; none where there is no such file.
pub(super) fn kept(config: Option<&Path>) -> Vec<Bookmark> {
    config
        .and_then(|config| std::fs::read_to_string(config.join(FILE)).ok())
        .map_or(Vec::new(), |text| read(&text))
}

impl App {
    /// The bookmarks, in the order they were made.
    pub fn bookmarks(&self) -> &[Bookmark] {
        &self.bookmarks
    }

    /// Where the bookmarks are kept; `None` for a run that keeps nothing.
    fn bookmarks_file(&self) -> Option<PathBuf> {
        self.config.as_ref().map(|config| config.join(FILE))
    }

    /// Writes the bookmarks down, and has the menus made again: they list them.
    fn keep_bookmarks(&mut self) {
        if let Some(file) = self.bookmarks_file() {
            if let Err(error) = std::fs::write(&file, written(&self.bookmarks)) {
                self.request(Request::Error(format!("{}: {error}", file.display())));
            }
        }
        self.request(Request::Menu);
    }

    /// Bookmarks the first selected entry of the playlist, or the song that plays. One
    /// that is bookmarked already stays as it is.
    pub(super) fn bookmark_current(&mut self) {
        let Some(row) = self.row_in_question() else {
            return;
        };
        let made = {
            let player = self.player.borrow();
            player.entries().get(row).map(|entry| Bookmark {
                location: entry.path.to_string_lossy().into_owned(),
                title: entry.title.clone(),
            })
        };
        let Some(made) = made else {
            return;
        };
        if !self
            .bookmarks
            .iter()
            .any(|kept| kept.location == made.location)
        {
            self.bookmarks.push(made);
            self.keep_bookmarks();
        }
    }

    /// Plays bookmark `index` in place of the playlist, as opening its file does.
    pub(super) fn play_bookmark(&mut self, index: usize) {
        if let Some(bookmark) = self.bookmarks.get(index) {
            let location = bookmark.location.clone();
            self.play(&[location]);
        }
    }

    /// Takes bookmark `index` out.
    pub(super) fn remove_bookmark(&mut self, index: usize) {
        if index < self.bookmarks.len() {
            self.bookmarks.remove(index);
            self.keep_bookmarks();
        }
    }
}
