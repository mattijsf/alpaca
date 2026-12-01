// SPDX-License-Identifier: GPL-3.0-or-later

//! What the library's window shows that the index does not hold, asked of the music
//! sources while the window shows ([`Asks`]): their playlists and a playlist's tracks,
//! and under what a search finds in the index what it finds among all a source could
//! play: tracks, and artists and albums ([`Found`]) whose tracks are asked for when one
//! is picked.
//!
//! An artist picked that a source has, one a search found there or one the source lists
//! ([`Index::lent`]), shows more than the index holds of it: after the index's albums
//! those the source says the artist has, and after the index's tracks what the source
//! says the artist plays.

use std::sync::Arc;
use std::time::Duration;

use alpaca_library::{Index, Track, FILES};
use alpaca_sources::{Group, Kind, MusicSource, Question};
use alpaca_ui::browser::Pane;

use super::asks::Asks;
use super::window::{Place, Shelf, Window, BROADLY, MOST};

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
/// The most albums of an artist a source is taken to have.
const ALBUMS: usize = 500;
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

/// What a look at the sources gave: the tracks the window shows beyond the index's, the
/// artists and the albums that end their lists, and whether a source is still asked.
#[derive(Default)]
struct Look {
    beyond: Vec<Track>,
    artists: Vec<Lent>,
    albums: Vec<Lent>,
    asking: bool,
    /// Whether the source of the playlist picked could not say its tracks.
    failed: bool,
}

/// The questions asked so far, and the music sources there are to ask.
type Asked<'a> = (&'a mut Asks, &'a [Arc<dyn MusicSource>]);

/// The music source the window has as `shelf`.
fn of<'a>(sources: &'a [Arc<dyn MusicSource>], shelf: &Shelf) -> Option<&'a Arc<dyn MusicSource>> {
    sources.iter().find(|source| source.id() == shelf.key)
}

/// Whether the two names are one, however they are capitalized.
fn same(one: &str, other: &str) -> bool {
    one.to_lowercase() == other.to_lowercase()
}

/// What the tracks beyond the index were worked out for: the place, the playlist picked,
/// what is searched, whether the typing and the picking rested, how many answers the
/// sources gave and the index's ordering.
pub(super) type Stamp = (Place, Option<usize>, String, (bool, bool), u64, i64);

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
        album_id: 0,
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
        let mut look = Look::default();
        // the playlists are rows down the side wherever the window is; only the place
        // that lists them all waits for them
        let listing = self.listed(index, asks, (sources, out));
        let place = self.place();
        let mut asked = (asks, sources);
        match place {
            Place::Playlists | Place::List(_) => {
                look.asking = listing && place == Place::Playlists;
                self.look_at_list(&mut asked, (&typed, settled), &mut look);
            }
            Place::Audio | Place::Source(_) => {
                if typed.chars().count() >= SHORTEST {
                    self.look_for(index, &mut asked, (&typed, rested), &mut look);
                }
                self.look_at_artist(index, &mut asked, (&typed, settled), &mut look);
            }
            _ => {}
        }
        (self.asking, self.unanswered) = (look.asking, look.failed);
        self.followed = Some(stamp);
        // the tracks of an artist or an album of the library are those and no others
        if !self.in_list() && (self.artist.is_some() || self.album.is_some()) {
            let lent = self.found.picked().is_some();
            let bare = self.artist.is_some() && self.album.is_none() && self.artist_bare;
            let keeps = typed.is_empty() || lent || bare;
            if !keeps {
                look.beyond.clear();
            }
        }
        self.lend(look.artists, look.albums);
        if look.beyond != self.beyond {
            self.beyond = look.beyond;
            let tracks = self.indexed + self.beyond.len();
            self.browser.list_mut(Pane::Tracks).set_count(tracks);
        }
    }

    /// The tracks of the playlist picked, searched for `typed`, numbered as the playlist
    /// has them.
    fn look_at_list(
        &mut self,
        (asks, sources): &mut Asked,
        (typed, settled): (&str, bool),
        look: &mut Look,
    ) {
        let picked = self.list.and_then(|at| self.lists.get(at));
        let its = |shelf: &&Shelf| picked.is_some_and(|(key, _)| shelf.key == *key);
        let shelf = self.sources.iter().find(its);
        let (Some((_, list)), Some(shelf)) = (picked, shelf) else {
            return;
        };
        let question = Question::Tracks(list.id.clone());
        // a playlist stepped over on the way to another is not asked for
        let ask = |source: &Arc<dyn MusicSource>| {
            if settled {
                asks.get(source, &question, MOST)
            } else {
                asks.known(source, &question)
            }
        };
        let source = of(sources, shelf);
        match source.map(ask) {
            Some(Some(answer)) => {
                // an answer that is not kept stands for a source that could not say
                let kept = |source| asks.known(source, &question).is_some();
                look.failed = settled && !source.is_some_and(kept);
                let tracks = answer.tracks.iter().filter(|t| has(t, typed));
                look.beyond
                    .extend(tracks.zip(1..).map(|(found, number)| Track {
                        track: number,
                        ..track(shelf, found)
                    }));
            }
            Some(None) => look.asking = true,
            None => {}
        }
    }

    /// What a search for `typed` finds at the sources the place picked is of, once the
    /// typing `rested`: the tracks, artists and albums the index does not hold.
    fn look_for(
        &self,
        index: &Index,
        (asks, sources): &mut Asked,
        (typed, rested): (&str, bool),
        look: &mut Look,
    ) {
        let (place, within) = (self.place(), self.source());
        let question = Question::Search(typed.to_string());
        for (at, shelf) in self.sources.iter().enumerate() {
            let other = matches!(place, Place::Source(row) if row != shelf.row);
            if shelf.row == FILES || other {
                continue;
            }
            let Some(source) = of(sources, shelf).filter(|_| rested) else {
                look.asking |= !rested;
                continue;
            };
            let Some(answer) = asks.get(source, &question, FOUND) else {
                look.asking = true;
                continue;
            };
            // what the index holds shows above already
            let found = answer.tracks.iter().map(|found| track(shelf, found));
            let new = found.filter(|t| !index.holds(&t.location).unwrap_or(false));
            look.beyond.extend(new);
            let groups = |kind: Kind| {
                let groups = answer.groups.iter().filter(move |g| g.kind == kind);
                groups.filter(|g| !g.id.is_empty()).take(GROUPS)
            };
            let new = groups(Kind::Artist).filter(|group| {
                let held = index.artists(within, &group.name, 0, GROUPS);
                let mut held = held.unwrap_or_default().into_iter();
                !held.any(|artist| same(&artist.name, &group.name))
            });
            look.artists.extend(new.map(|group| (at, group.clone())));
            let new = groups(Kind::Album).filter(|group| {
                let held = index.albums(within, None, &group.name, 0, GROUPS);
                let mut held = held.unwrap_or_default().into_iter();
                !held.any(|album| {
                    let by = group.detail.is_empty() || same(&album.by, &group.detail);
                    by && same(&album.name, &group.name)
                })
            });
            look.albums.extend(new.map(|group| (at, group.clone())));
        }
    }

    /// What the sources have of the artist picked: one a search found there, or with
    /// nothing typed one the sources list. Its albums that the index does not hold end
    /// the list of albums, which an artist picked has to itself. The tracks of an album
    /// picked among those show in place of everything else; with no album picked, what
    /// the source says the artist plays comes after the index's tracks. A source is
    /// asked once the picking `settled`; until then what it said before shows.
    fn look_at_artist(
        &self,
        index: &Index,
        (asks, sources): &mut Asked,
        (typed, settled): (&str, bool),
        look: &mut Look,
    ) {
        let mut ask = |source: &Arc<dyn MusicSource>, question: &Question, most: usize| {
            if settled {
                asks.get(source, question, most)
            } else {
                asks.known(source, question)
            }
        };
        let by = match (&self.found.artist, &self.artist) {
            (Some(found), _) => vec![found.clone()],
            (None, Some((_, name))) if typed.is_empty() || self.artist_bare => {
                self.kept(index, name)
            }
            _ => Vec::new(),
        };
        let held = self.artist.as_ref().map(|(id, _)| *id);
        if held.is_some() || self.found.artist.is_some() {
            look.albums.clear();
        }
        for (at, artist) in &by {
            let Some(shelf) = self.sources.get(*at) else {
                continue;
            };
            let question = Question::Albums(artist.id.clone());
            let Some(source) = of(sources, shelf) else {
                continue;
            };
            let Some(answer) = ask(source, &question, ALBUMS) else {
                look.asking = true;
                continue;
            };
            let named = answer.groups.iter().filter(|g| !g.id.is_empty());
            let new = named.filter(|group| {
                let Some(artist) = held else {
                    return true;
                };
                let has = index.albums(self.source(), Some(artist), &group.name, 0, GROUPS);
                let mut has = has.unwrap_or_default().into_iter();
                !has.any(|album| same(&album.name, &group.name))
            });
            // whose they are shows in the list of artists
            let plain = |group: &Group| Group {
                detail: String::new(),
                ..group.clone()
            };
            look.albums.extend(new.map(|group| (*at, plain(group))));
        }
        let lent = self.found.picked().is_some();
        let of_these = match &self.found.album {
            Some(album) => vec![album.clone()],
            None if self.album.is_none() => by,
            None => Vec::new(),
        };
        // the tracks of such a group, or of an artist the library has no track of, are
        // those and no others: not what a search found besides
        let bare = self.artist.is_some() && self.album.is_none() && self.artist_bare;
        if lent || bare {
            look.beyond.clear();
        }
        for (at, group) in &of_these {
            let Some(shelf) = self.sources.get(*at) else {
                continue;
            };
            let question = Question::Tracks(group.id.clone());
            let Some(source) = of(sources, shelf) else {
                continue;
            };
            let Some(answer) = ask(source, &question, MOST) else {
                look.asking = true;
                continue;
            };
            let found = answer.tracks.iter().map(|found| track(shelf, found));
            // what the index holds of the artist shows above already
            let new = |t: &Track| lent || !index.holds(&t.location).unwrap_or(false);
            look.beyond.extend(found.filter(new));
        }
    }

    /// Where the sources list the artist called `name`, among the sources the place
    /// picked is of: each as the place of its source among the window's and the artist
    /// as that source knows it.
    fn kept(&self, index: &Index, name: &str) -> Vec<Lent> {
        let lent = index.lent(self.source(), name).unwrap_or_default();
        let known = lent.into_iter().filter_map(|(row, there)| {
            let at = self.sources.iter().position(|shelf| shelf.row == row)?;
            let group = Group {
                id: there,
                name: name.to_string(),
                kind: Kind::Artist,
                ..Group::default()
            };
            Some((at, group))
        });
        known.collect()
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
        for shelf in &self.sources {
            let Some(source) = of(sources, shelf) else {
                continue;
            };
            let its = picked.filter(|(key, _)| *key == shelf.key);
            if let Some((_, list)) = its {
                asks.forget_one(source, &Question::Tracks(list.id.clone()));
            }
            if all || its.is_some() {
                asks.forget_one(source, &Question::Playlists);
            }
        }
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
        let mut asking = false;
        // what each source somebody is signed in to said, by what the source is known by
        let mut said = Vec::new();
        for shelf in &self.sources {
            let source = sources.iter().find(|s| s.id() == shelf.key);
            let Some(source) = source.filter(|_| !out.contains(&shelf.key)) else {
                continue;
            };
            asking |= ask && asks.get(source, &Question::Playlists, LISTS).is_none();
            said.push((&shelf.key, asks.known(source, &Question::Playlists)));
        }
        // a playlist with no id has no tracks to ask for
        let now = said.iter().flat_map(|(key, answer)| {
            let answered = answer.iter().flat_map(|answer| answer.groups.iter());
            let before = self.lists.iter().filter(|(of, _)| of == *key);
            let before = before.filter(|_| answer.is_none()).map(|(_, list)| list);
            let lists = answered.chain(before).filter(|list| !list.id.is_empty());
            lists.map(move |list| (*key, list))
        });
        let same = now
            .clone()
            .eq(self.lists.iter().map(|(key, list)| (key, list)));
        if same {
            return asking;
        }
        let lists: Vec<(String, Group)> =
            now.map(|(key, list)| (key.clone(), list.clone())).collect();
        // the one picked, by its source and its id there: its name may be another
        let picked = self.list.and_then(|at| self.lists.get(at));
        let picked = picked.map(|(key, list)| (key.clone(), list.id.clone()));
        let place = self.place();
        self.lists = lists;
        let is = |(key, list): &(String, Group), (of, id): &(String, String)| {
            key == of && list.id == *id
        };
        self.list = picked
            .as_ref()
            .and_then(|picked| self.lists.iter().position(|list| is(list, picked)));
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
