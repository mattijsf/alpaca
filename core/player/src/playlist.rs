// SPDX-License-Identifier: GPL-3.0-or-later

//! The playlist: adding, removing, sorting, the list files, and which entry is the current one.

use std::path::{Path, PathBuf};

use crate::decode;
use alpaca_sources as sources;

use crate::entry::{location_kind, Entry, LocationKind, AUDIO_TYPES};
use crate::Player;

impl Player {
    /// Adds the file at `path` to the end of the playlist; its place, or what is wrong with it.
    ///
    /// # Errors
    /// Says why the file could not be read as audio.
    pub fn add(&mut self, path: &Path) -> Result<usize, String> {
        self.playlist.push(Entry::read(path)?);
        Ok(self.playlist.len() - 1)
    }

    /// Adds whatever `location` is to the end of the playlist: a song, a radio stream by its
    /// address, the songs a playlist file names, or the songs of a folder and the folders
    /// under it, by name. Gives how many entries joined.
    pub fn add_location(&mut self, location: &Path) -> usize {
        if decode::is_url(location) {
            return usize::from(self.add(location).is_ok());
        }
        if location.is_dir() {
            let mut inside: Vec<PathBuf> = std::fs::read_dir(location)
                .map(|entries| entries.flatten().map(|e| e.path()).collect())
                .unwrap_or_default();
            inside.sort_by_key(|path| path.to_string_lossy().to_lowercase());
            return inside
                .iter()
                .filter(|path| {
                    let hidden = path
                        .file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with('.'));
                    let ending = path.extension().map(|e| e.to_string_lossy().to_lowercase());
                    !hidden
                        && (path.is_dir()
                            || ending.is_some_and(|e| AUDIO_TYPES.contains(&e.as_str())))
                })
                .map(|path| self.add_location(path))
                .sum();
        }
        match location_kind(location) {
            LocationKind::List => self.add_list(location).unwrap_or(0),
            _ => usize::from(self.add(location).is_ok()),
        }
    }

    /// Answers one of Winamp's keys, by its name: `z` previous, `x` play, `c` or `space`
    /// pause, `v` stop, `b` next, `up` and `down` for the volume, `left` and `right` for five
    /// seconds back and on. False for any other key.
    pub fn key(&mut self, key: &str) -> bool {
        match key {
            "z" => self.previous(),
            "x" => self.play(),
            "c" | "space" => self.pause(),
            "v" => self.stop(),
            "b" => self.next(),
            "up" => self.set_volume(self.volume + 5),
            "down" => self.set_volume(self.volume - 5),
            "left" => self.seek_to(self.position_ms().saturating_sub(5000)),
            "right" => self.seek_to(self.position_ms().saturating_add(5000)),
            _ => return false,
        }
        true
    }

    /// Empties the playlist and stops.
    pub fn clear(&mut self) {
        self.stop();
        self.playlist.clear();
        self.index = 0;
        // the songs shuffle went through were this list's
        self.shuffled.clear();
    }

    /// The playlist, in order.
    pub fn entries(&self) -> &[Entry] {
        &self.playlist
    }

    /// Takes the entries at `rows` out of the playlist. The song playing goes on when it stays;
    /// when it goes, the player stops.
    pub fn remove(&mut self, rows: &[usize]) {
        self.keep(|row| !rows.contains(&row));
    }

    /// Keeps only the entries at `rows`.
    pub fn crop(&mut self, rows: &[usize]) {
        self.keep(|row| rows.contains(&row));
    }

    /// Keeps the entries `keep` says to, by their place in the list.
    pub(crate) fn keep(&mut self, keep: impl Fn(usize) -> bool) {
        self.forget_next();
        let current_stays = keep(self.index);
        if !current_stays {
            self.stop();
        }
        // the current entry's new place: as many kept entries as lie before it
        let before = (0..self.index.min(self.playlist.len()))
            .filter(|row| keep(*row))
            .count();
        let mut row = 0;
        self.playlist.retain(|_| {
            row += 1;
            keep(row - 1)
        });
        self.index = if current_stays {
            before
        } else {
            before.min(self.playlist.len().saturating_sub(1))
        };
        self.shuffled.clear();
    }

    /// Puts the playlist in the order `arrange` gives it; the current entry stays current, and
    /// the song playing goes on. `arrange` gets each entry with the place it had.
    pub(crate) fn rearrange(&mut self, arrange: impl FnOnce(&mut Vec<(usize, Entry)>)) {
        self.forget_next();
        let mut list: Vec<(usize, Entry)> = std::mem::take(&mut self.playlist)
            .into_iter()
            .enumerate()
            .collect();
        arrange(&mut list);
        if let Some(at) = list.iter().position(|(row, _)| *row == self.index) {
            self.index = at;
        }
        self.playlist = list.into_iter().map(|(_, entry)| entry).collect();
        self.shuffled.clear();
    }

    /// Sorts the playlist by title; the song playing goes on.
    pub fn sort_by_title(&mut self) {
        self.rearrange(|list| {
            list.sort_by_cached_key(|(_, e)| (e.title.to_lowercase(), e.path.clone()));
        });
    }

    /// Sorts the playlist by the files' names, without their folders.
    pub fn sort_by_filename(&mut self) {
        self.rearrange(|list| {
            list.sort_by_cached_key(|(_, e)| {
                let name = e
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_lowercase());
                (name.unwrap_or_default(), e.path.clone())
            });
        });
    }

    /// Sorts the playlist by the files' whole paths.
    pub fn sort_by_path(&mut self) {
        self.rearrange(|list| {
            list.sort_by_cached_key(|(_, e)| e.path.to_string_lossy().to_lowercase());
        });
    }

    /// Turns the playlist round: the last entry first.
    pub fn reverse(&mut self) {
        self.rearrange(|list| list.reverse());
    }

    /// Puts the playlist in an order `seed` picks: the same seed, the same order.
    pub fn randomize(&mut self, seed: u64) {
        // an xorshift generator
        let mut state = seed | 1;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        self.rearrange(|list| {
            // each place from the end takes one of those up to it
            for at in (1..list.len()).rev() {
                list.swap(at, (next() % (at as u64 + 1)) as usize);
            }
        });
    }

    /// Takes out the entries whose file is no longer there; a radio stream stays. Gives how
    /// many went.
    pub fn remove_dead(&mut self) -> usize {
        let dead: Vec<usize> = self
            .playlist
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                !decode::is_url(&e.path) && sources::parts(&e.path).is_none() && !e.path.exists()
            })
            .map(|(row, _)| row)
            .collect();
        self.remove(&dead);
        dead.len()
    }

    /// Takes out every entry that names a file an earlier entry names. Gives how many went.
    pub fn remove_duplicates(&mut self) -> usize {
        let mut seen = std::collections::HashSet::new();
        let again: Vec<usize> = self
            .playlist
            .iter()
            .enumerate()
            .filter(|(_, e)| !seen.insert(e.path.clone()))
            .map(|(row, _)| row)
            .collect();
        self.remove(&again);
        again.len()
    }

    /// Reads the files at `rows` again: their tags, length and title as they are now.
    pub fn reread(&mut self, rows: &[usize]) {
        self.forget_next();
        for &row in rows {
            let Some(path) = self.playlist.get(row).map(|e| e.path.clone()) else {
                continue;
            };
            if let Ok(entry) = Entry::read(&path) {
                self.playlist[row] = entry;
            }
        }
    }

    /// Reads `files` on a thread of their own: the entries for them that were not read, as
    /// those put back from a kept list that kept nothing of them, show what each file is
    /// once [`Player::take_filled`] took it over. A file that cannot be read stays as it is.
    pub fn read_later(&mut self, mut files: Vec<PathBuf>) {
        files.sort();
        files.dedup();
        if files.is_empty() {
            return;
        }
        let (send, read) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("alpaca-read".into())
            .spawn(move || {
                for path in files {
                    let Ok(entry) = Entry::read(&path) else {
                        continue;
                    };
                    if send.send(entry).is_err() {
                        return;
                    }
                }
            });
        if spawned.is_ok() {
            self.reading = Some(read);
        }
    }

    /// Whether files of the playlist are being read on a thread.
    pub fn reading(&self) -> bool {
        self.reading.is_some()
    }

    /// Takes over the files read since this was last asked, and says whether an entry
    /// shows something else now: a file read on the thread, or one that was opened to play.
    pub fn take_filled(&mut self) -> bool {
        if let Some(reading) = &self.reading {
            loop {
                match reading.try_recv() {
                    Ok(read) => {
                        for entry in &mut self.playlist {
                            if !entry.read && entry.path == read.path {
                                *entry = read.clone();
                                self.filled = true;
                            }
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        self.reading = None;
                        break;
                    }
                }
            }
        }
        std::mem::take(&mut self.filled)
    }

    /// Whether the next song is picked at random.
    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    /// Picks the next song at random, or in the list's order.
    pub fn set_shuffle(&mut self, on: bool) {
        self.forget_next();
        self.shuffle = on;
        self.shuffled.clear();
    }

    /// Whether the list starts over after its last song.
    pub fn repeat(&self) -> bool {
        self.repeat
    }

    /// Starts the list over after its last song, or stops there.
    pub fn set_repeat(&mut self, on: bool) {
        self.forget_next();
        self.repeat = on;
    }

    /// Whether a song fades into the next.
    pub fn crossfade(&self) -> bool {
        self.crossfade
    }

    /// Fades a song into the next, or not.
    pub fn set_crossfade(&mut self, on: bool) {
        self.crossfade = on;
    }

    /// Whether the equalizer is on.
    pub fn eq_enabled(&self) -> bool {
        self.eq_on
    }

    /// Where the equalizer's ten bands stand.
    pub fn eq_bands(&self) -> [i32; 10] {
        self.eq_bands
    }

    /// Where the equalizer's preamp stands.
    pub fn eq_preamp(&self) -> i32 {
        self.eq_preamp
    }

    /// Asks the app for something, by its `REQUEST_` bits: it reads them with
    /// [`Player::take_requests`].
    pub fn request(&mut self, bits: u32) {
        self.requests |= bits;
    }

    /// Adds the songs a playlist file names (`.m3u`, `.m3u8` or `.pls`); how many joined.
    ///
    /// # Errors
    /// Says why the list file could not be read.
    pub fn add_list(&mut self, list: &Path) -> Result<usize, String> {
        let text = std::fs::read(list).map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&text);
        let folder = list.parent().unwrap_or(Path::new("."));
        let mut added = 0;
        for line in text.lines() {
            let line = line.trim().trim_start_matches('\u{feff}');
            // a .pls names its files as File1=..., an .m3u one to a line, with # for comments
            let name = match line.split_once('=') {
                Some((key, value)) if key.to_ascii_lowercase().starts_with("file") => value.trim(),
                _ if line.is_empty() || line.starts_with('#') || line.starts_with('[') => continue,
                _ if line.contains('=') && !Path::new(line).exists() => continue,
                _ => line,
            };
            // a radio stream by its address, a file beside the list or by its whole path
            let path = if decode::is_url(Path::new(name)) {
                PathBuf::from(name)
            } else if name.contains("://") {
                continue;
            } else {
                folder.join(name)
            };
            if self.add(&path).is_ok() {
                added += 1;
            }
        }
        Ok(added)
    }

    /// Writes the playlist as an `.m3u8` file, with each song's length and title.
    ///
    /// # Errors
    /// Says why the file could not be written.
    pub fn save_list(&self, list: &Path) -> Result<(), String> {
        let mut text = String::from("#EXTM3U\n");
        for entry in &self.playlist {
            text.push_str(&format!(
                "#EXTINF:{},{}\n{}\n",
                entry.info.length_ms / 1000,
                entry.title.replace('\n', " "),
                entry.path.display()
            ));
        }
        std::fs::write(list, text).map_err(|e| e.to_string())
    }

    /// Which entry of the playlist is current.
    pub fn index(&self) -> usize {
        self.index
    }

    /// The entry that plays, or would: the one at [`Player::index`].
    pub fn entry(&self) -> Option<&Entry> {
        self.playlist.get(self.index)
    }
}
