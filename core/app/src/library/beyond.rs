// SPDX-License-Identifier: GPL-3.0-or-later

//! What the library's window shows that the index does not hold: the sources'
//! playlists and a playlist's tracks, and what a search or the artist picked has at the
//! sources ([`Found`]). What is asked of a source and what comes of its answer is
//! `alpaca-shelves`' to say ([`alpaca_shelves::looks`], [`alpaca_shelves::lists`]); here
//! the window says what is picked and whether the typing and the picking rest, and puts
//! what came into its lists: the tracks, the found artists and albums, and the playlists,
//! with the one picked found again or its source picked when it is gone.

use std::sync::Arc;
use std::time::Duration;

use alpaca_library::Index;
use alpaca_shelves::lists::{forgotten, found_again, gathered};
use alpaca_shelves::looks::{Lent, Picked};
use alpaca_shelves::Asks;
use alpaca_sources::{Group, MusicSource};
use alpaca_ui::browser::Pane;

use super::window::{Place, Shelf, Window, BROADLY};

/// How long the typing has to rest before a source is asked what it finds.
const RESTED: Duration = Duration::from_millis(300);
/// What stands between a found album's name and who it is by.
const BY: &str = " · ";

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

/// What the tracks beyond the index were worked out for: the place, the playlist picked,
/// what is searched, whether the typing and the picking rested, how many answers the
/// sources gave and the index's ordering.
pub(super) type Stamp = (Place, Option<usize>, String, (bool, bool), u64, i64);

impl Window {
    /// Whether the typing has not rested long enough yet for the sources to be asked.
    pub(super) fn resting(&self) -> bool {
        self.typed.is_some_and(|at| at.elapsed() < RESTED)
    }

    /// Brings what the window shows beyond the index up to date with what the sources
    /// said so far, and asks them what it lacks. `sources` are the music sources there
    /// are, and `out` those of them, by their ids, that nobody is signed in to.
    pub(super) fn follow(
        &mut self,
        index: &Index,
        asks: &mut Asks,
        (sources, out): (&[Arc<dyn MusicSource>], &[String]),
    ) {
        asks.take();
        let rested = !self.resting();
        // a search that found too much to narrow the lists by with every key does so
        // now that the typing rests
        if self.broad && rested {
            self.again(index, super::again::Keep::Named, BROADLY);
        }
        let place = self.place();
        let typed = self.browser.field.text().trim().to_string();
        let settled = self.stepped.is_none_or(|at| at.elapsed() >= RESTED);
        let stamp = (
            place,
            self.list,
            typed.clone(),
            (rested, settled),
            asks.came(),
            self.seen,
        );
        if self.followed.as_ref() == Some(&stamp) {
            return;
        }
        // the playlists are rows down the side wherever the window is; only the place
        // that lists them all waits for them
        let listing = self.listed(index, asks, (sources, out));
        let picked = Picked {
            place: self.place(),
            shelves: &self.sources,
            list: self.list.and_then(|at| self.lists.get(at)),
            artist: self.artist.as_ref().map(|(id, name)| (*id, name.as_str())),
            bare: self.artist_bare,
            album: self.album,
            found: (self.found.artist.as_ref(), self.found.album.as_ref()),
        };
        let mut asked = (asks, sources);
        let look = picked.look(index, &mut asked, &typed, (rested, settled), listing);
        (self.asking, self.unanswered) = (look.asking, look.failed);
        self.followed = Some(stamp);
        self.lend(look.artists, look.albums);
        if look.beyond != self.beyond {
            self.beyond = look.beyond;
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

    /// Lets go of what the sources said of the playlists that show, so that they are
    /// asked again: the tracks of the playlist picked, and the playlists of its source;
    /// in the place of all the playlists, those of every source.
    pub(super) fn ask_again(&mut self, asks: &mut Asks, sources: &[Arc<dyn MusicSource>]) {
        let picked = self.list.and_then(|at| self.lists.get(at));
        let all = self.place() == Place::Playlists;
        forgotten(&self.sources, &mut (asks, sources), picked, all);
        (self.followed, self.relist) = (None, true);
    }

    /// The playlists of every source as they answered so far: rows down the side under
    /// the sources that show theirs, and in the place of all of them the first list. A source that has
    /// not said them, or could not just now, keeps those it had. The playlist picked stays
    /// picked while it is there; down the side its source is picked when it is gone.
    ///
    /// Where a playlist shows, the sources are asked whenever their answer is not
    /// there; elsewhere once, when the window opens and when the library was put in
    /// order anew. True while a source is being asked.
    fn listed(
        &mut self,
        index: &Index,
        asks: &mut Asks,
        (sources, out): (&[Arc<dyn MusicSource>], &[String]),
    ) -> bool {
        let ask = std::mem::take(&mut self.relist) || self.in_list();
        let mut asked = (asks, sources);
        let (lists, asking) = gathered(&self.sources, &mut asked, out, ask, &self.lists);
        let Some(lists) = lists else {
            return asking;
        };
        // the one picked, by its source and its id there: its name may be another
        let picked = self.list.and_then(|at| self.lists.get(at));
        let picked = picked.map(|(key, list)| (key.clone(), list.id.clone()));
        let place = self.place();
        self.lists = lists;
        let again = |(key, id): &(String, String)| found_again(&self.lists, (key, id));
        self.list = picked.as_ref().and_then(again);
        match (place, self.list) {
            (Place::Playlists, list) => {
                self.lay_side_at(place);
                let first = self.browser.list_mut(Pane::Artists);
                first.set_count(self.lists.len());
                // the one picked, at the row it has now
                if list != first.chosen() {
                    self.browser.choose(Pane::Artists, list);
                }
            }
            // the same playlist, at the row it has now, called what it is called now
            (Place::List(_), Some(at)) => {
                self.lay_side_at(Place::List(at));
                self.lay_tracks(index);
            }
            // the playlist is no more: its source, or all the music
            (Place::List(_), None) => {
                let of = |shelf: &&Shelf| picked.as_ref().is_some_and(|(key, _)| shelf.key == *key);
                let shelf = self.sources.iter().find(of);
                let source = shelf.map_or(Place::Audio, |shelf| Place::Source(shelf.row));
                self.lay_side_at(source);
                self.picked(index, Pane::Side);
            }
            _ => {
                self.lay_side_at(place);
            }
        }
        asking
    }
}
