// SPDX-License-Identifier: GPL-3.0-or-later

//! What the library's window shows that the index does not hold, asked of the music
//! sources while the window shows ([`Asks`]): their playlists and a playlist's tracks,
//! and under what a search finds in the index what it finds among all a source could
//! play: tracks, and artists and albums ([`Found`]) whose tracks are asked for when one
//! is picked.

use std::sync::Arc;
use std::time::Duration;

use alpaca_library::{Index, Track, FILES};
use alpaca_sources::{Group, Kind, MusicSource, Question};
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
/// The most artists, and the most albums, one source's search adds to the lists.
const GROUPS: usize = 50;
/// What stands between a found album's name and who it is by.
const BY: &str = " · ";

/// A group a source has: the place of the source among the window's, and the group.
pub(super) type Lent = (usize, Group);

/// The artists and the albums a search found at the sources that the index does not
/// hold. They are rows of the lists of artists and of albums, after the index's.
#[derive(Default)]
pub(super) struct Found {
    pub(super) artists: Vec<Lent>,
    pub(super) albums: Vec<Lent>,
    /// How many rows of the two lists are the index's, the row for all of them counted.
    pub(super) held: (usize, usize),
    /// The one of the artists that is picked, and the one of the albums.
    pub(super) artist: Option<Lent>,
    pub(super) album: Option<Lent>,
}

impl Found {
    /// The group whose tracks show: the album picked, else the artist.
    pub(super) fn picked(&self) -> Option<&Lent> {
        self.album.as_ref().or(self.artist.as_ref())
    }

    /// The found groups of `pane`, and how many of its rows are the index's.
    pub(super) fn of(&self, pane: Pane) -> (&[Lent], usize) {
        match pane {
            Pane::Artists => (&self.artists, self.held.0),
            Pane::Albums => (&self.albums, self.held.1),
            _ => (&[], 0),
        }
    }

    /// The found group at `row` of `pane`; `None` for a row of the index's.
    pub(super) fn at(&self, pane: Pane, row: usize) -> Option<Lent> {
        let (lent, held) = self.of(pane);
        lent.get(row.checked_sub(held)?).cloned()
    }

    /// What the row of a found group says in `pane`: its name, an album's with who it
    /// is by.
    pub(super) fn cells(pane: Pane, group: &Group) -> Vec<String> {
        let name = match pane {
            Pane::Albums if !group.detail.is_empty() => {
                format!("{}{BY}{}", group.name, group.detail)
            }
            _ => group.name.clone(),
        };
        vec![name, String::new(), String::new()]
    }
}

/// Whether the two names are one, however they are capitalized.
fn same(one: &str, other: &str) -> bool {
    one.to_lowercase() == other.to_lowercase()
}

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
        let (mut artists, mut albums) = (Vec::new(), Vec::new());
        let lent = self.found.picked().cloned();
        let within = self.source();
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
                for (at, shelf) in self.sources.iter().enumerate() {
                    let other = matches!(place, Place::Source(row) if row != shelf.row);
                    if shelf.row == FILES || other {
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
                    let of = |kind: Kind| {
                        let groups = answer.groups.iter().filter(move |g| g.kind == kind);
                        groups.filter(|g| !g.id.is_empty()).take(GROUPS)
                    };
                    let new = of(Kind::Artist).filter(|group| {
                        let held = index.artists(within, &group.name, 0, GROUPS);
                        let mut held = held.unwrap_or_default().into_iter();
                        !held.any(|artist| same(&artist.name, &group.name))
                    });
                    artists.extend(new.map(|group| (at, group.clone())));
                    let new = of(Kind::Album).filter(|group| {
                        let held = index.albums(within, None, &group.name, 0, GROUPS);
                        let mut held = held.unwrap_or_default().into_iter();
                        !held.any(|album| {
                            let by = group.detail.is_empty() || same(&album.by, &group.detail);
                            by && same(&album.name, &group.name)
                        })
                    });
                    albums.extend(new.map(|group| (at, group.clone())));
                }
                // a found artist's or album's tracks, in place of what the search finds
                let shelf = lent.as_ref().and_then(|(at, _)| self.sources.get(*at));
                if let (Some((_, group)), Some(shelf)) = (&lent, shelf) {
                    beyond.clear();
                    let question = Question::Tracks(group.id.clone());
                    match source(shelf).map(|source| asks.get(source, &question, MOST)) {
                        Some(Some(answer)) => {
                            beyond.extend(answer.tracks.iter().map(|found| track(shelf, found)));
                        }
                        Some(None) => asking = true,
                        None => {}
                    }
                }
            }
            _ => {}
        }
        self.asking = asking;
        self.followed = Some(stamp);
        // an artist picked has the albums to itself: the index's, or none for a found one
        if self.artist.is_some() || self.found.artist.is_some() {
            albums.clear();
        }
        self.lend(artists, albums);
        if beyond != self.beyond {
            self.beyond = beyond;
            let tracks = self.indexed + self.beyond.len();
            self.browser.list_mut(Pane::Tracks).set_count(tracks);
        }
    }

    /// Has the lists of artists and albums end in the found ones, `artists` and `albums`.
    /// One of them that is picked stays picked where it is found again.
    fn lend(&mut self, artists: Vec<Lent>, albums: Vec<Lent>) {
        for (pane, lent) in [(Pane::Artists, artists), (Pane::Albums, albums)] {
            let (had, held) = self.found.of(pane);
            if had == lent.as_slice() {
                continue;
            }
            let picked = match pane {
                Pane::Artists => &self.found.artist,
                _ => &self.found.album,
            };
            let row = picked
                .as_ref()
                .and_then(|picked| lent.iter().position(|l| l == picked));
            self.browser.list_mut(pane).set_count(held + lent.len());
            if let Some(row) = row {
                self.browser.choose(pane, Some(held + row));
            }
            match pane {
                Pane::Artists => self.found.artists = lent,
                _ => self.found.albums = lent,
            }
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
