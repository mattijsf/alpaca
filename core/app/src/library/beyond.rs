// SPDX-License-Identifier: GPL-3.0-or-later

//! What the library's window shows that the index does not hold, asked of the music
//! sources while the window shows ([`Asks`]): their playlists and a playlist's tracks,
//! and under what a search finds in the index what it finds among all a source could
//! play.

use std::sync::Arc;
use std::time::Duration;

use alpaca_library::{Index, Track, FILES};
use alpaca_sources::{MusicSource, Question};
use alpaca_ui::browser::Pane;

use super::asks::Asks;
use super::window::{Place, Shelf, Window, MOST};

/// How long the typing has to rest before a source is asked what it finds.
const RESTED: Duration = Duration::from_millis(300);
/// The fewest letters a source is asked to find.
const SHORTEST: usize = 2;
/// The most tracks a source's search is taken to find, and the most playlists of a
/// source.
const FOUND: usize = 100;
const LISTS: usize = 1000;

/// What the tracks beyond the index were worked out for: the place, the playlist picked,
/// what is searched, whether the typing rested, how many answers the sources gave and
/// the index's ordering.
pub(super) type Stamp = (Place, Option<usize>, String, bool, u64, i64);

/// A source's track as the window's list has it, played from its place at the source.
fn track(shelf: &Shelf, track: &alpaca_sources::Track) -> Track {
    let location = alpaca_sources::address(&shelf.key, &track.id);
    Track {
        id: 0,
        location: location.to_string_lossy().into_owned(),
        source: shelf.row,
        title: track.title.clone(),
        artist: track.artist.clone(),
        album: track.album.clone(),
        genre: track.genre.clone(),
        year: track.year,
        track: track.number,
        length_ms: track.length_ms,
        plays: 0,
    }
}

/// Whether every word of `typed` is in the track's title, artist or album.
fn has(track: &alpaca_sources::Track, typed: &str) -> bool {
    let all = format!("{} {} {}", track.title, track.artist, track.album).to_lowercase();
    let typed = typed.to_lowercase();
    typed.split_whitespace().all(|word| all.contains(word))
}

impl Window {
    /// Whether the typing has not rested long enough yet for the sources to be asked.
    pub(super) fn resting(&self) -> bool {
        self.typed.is_some_and(|at| at.elapsed() < RESTED)
    }

    /// Brings what the window shows beyond the index up to date with what the sources
    /// said so far, and asks them what it lacks. `sources` are the music sources there
    /// are.
    pub(super) fn follow(
        &mut self,
        index: &Index,
        asks: &mut Asks,
        sources: &[Arc<dyn MusicSource>],
    ) {
        asks.take();
        let place = self.place();
        let typed = self.browser.field.text().trim().to_string();
        let rested = !self.resting();
        let stamp = (
            place,
            self.list,
            typed.clone(),
            rested,
            asks.came(),
            self.seen,
        );
        if self.followed.as_ref() == Some(&stamp) {
            return;
        }
        let source = |shelf: &Shelf| sources.iter().find(|s| s.id() == shelf.key);
        let (mut beyond, mut asking) = (Vec::new(), false);
        match place {
            Place::Playlists => {
                asking = self.listed(asks, sources);
                let picked = self.list.and_then(|at| self.lists.get(at));
                let shelf = picked.and_then(|(at, _)| self.sources.get(*at));
                if let (Some((_, list)), Some(shelf)) = (picked, shelf) {
                    let question = Question::Tracks(list.id.clone());
                    match source(shelf).map(|source| asks.get(source, &question, MOST)) {
                        Some(Some(answer)) => {
                            let tracks = answer.tracks.iter().filter(|t| has(t, &typed));
                            // numbered as the playlist has them
                            beyond.extend(tracks.zip(1..).map(|(found, number)| Track {
                                track: number,
                                ..track(shelf, found)
                            }));
                        }
                        Some(None) => asking = true,
                        None => {}
                    }
                }
            }
            Place::Audio | Place::Source(_) if typed.chars().count() >= SHORTEST => {
                let question = Question::Search(typed.clone());
                for shelf in self.sources.iter().filter(|shelf| shelf.row != FILES) {
                    if matches!(place, Place::Source(row) if row != shelf.row) {
                        continue;
                    }
                    let Some(source) = source(shelf).filter(|_| rested) else {
                        asking |= !rested;
                        continue;
                    };
                    let Some(answer) = asks.get(source, &question, FOUND) else {
                        asking = true;
                        continue;
                    };
                    // what the index holds shows above already
                    let found = answer.tracks.iter().map(|found| track(shelf, found));
                    beyond.extend(found.filter(|t| !index.holds(&t.location).unwrap_or(false)));
                }
            }
            _ => {}
        }
        self.asking = asking;
        self.followed = Some(stamp);
        if beyond != self.beyond {
            self.beyond = beyond;
            let tracks = self.indexed + self.beyond.len();
            self.browser.list_mut(Pane::Tracks).set_count(tracks);
        }
    }

    /// The playlists of every source as they answered so far, in the first list. The one
    /// picked stays picked while it is there. True while a source is still being asked.
    fn listed(&mut self, asks: &mut Asks, sources: &[Arc<dyn MusicSource>]) -> bool {
        let (mut lists, mut asking) = (Vec::new(), false);
        for (at, shelf) in self.sources.iter().enumerate() {
            let Some(source) = sources.iter().find(|s| s.id() == shelf.key) else {
                continue;
            };
            match asks.get(source, &Question::Playlists, LISTS) {
                // a playlist with no id has no tracks to ask for
                Some(answer) => {
                    let named = answer.groups.iter().filter(|list| !list.id.is_empty());
                    lists.extend(named.map(|list| (at, list.clone())));
                }
                None => asking = true,
            }
        }
        if lists != self.lists {
            let picked = self.list.and_then(|at| self.lists.get(at)).cloned();
            self.lists = lists;
            self.list = picked.and_then(|picked| self.lists.iter().position(|l| *l == picked));
            let first = self.browser.list_mut(Pane::Artists);
            first.set_count(self.lists.len());
            if self.list.is_none() {
                self.browser.choose(Pane::Artists, None);
            }
        }
        asking
    }
}
