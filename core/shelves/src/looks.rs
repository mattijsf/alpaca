// SPDX-License-Identifier: GPL-3.0-or-later

//! What a library shows that the index does not hold, asked of the music sources while it
//! shows ([`Asks`]): a playlist's tracks, and under what a search finds in the index what
//! it finds among all a source could play: tracks, and artists and albums whose tracks
//! are asked for when one is picked.
//!
//! An artist picked that a source has, one a search found there or one the source lists
//! ([`Index::lent`]), shows more than the index holds of it: after the index's albums
//! those the source says the artist has, and after the index's tracks what the source
//! says the artist plays.
//!
//! Nothing here keeps what is picked or when: a window says so each time ([`Picked`]),
//! and takes what comes of it ([`Picked::look`]).

use std::sync::Arc;

use alpaca_library::{Index, Track, FILES};
use alpaca_sources::{Group, Kind, MusicSource, Question};

use crate::lent::{has, same, track};
use crate::lists::Listed;
use crate::{Asks, Place, Shelf};

/// The fewest letters a source is asked to find.
const SHORTEST: usize = 2;
/// The most tracks a source's search is taken to find.
const FOUND: usize = 100;
/// The most artists, and the most albums, one source's search adds to the lists.
const GROUPS: usize = 50;
/// The most albums of an artist a source is taken to have.
const ALBUMS: usize = 500;
/// The most tracks of a playlist, an album or an artist a source is asked for: a window
/// that plays what it shows plays no more than these in one go.
pub const TRACKS: usize = 5000;

/// A group a source has: the place of the source among the library's, and the group.
pub type Lent = (usize, Group);

/// The questions asked so far, and the music sources there are to ask.
pub type Sources<'a> = (&'a mut Asks, &'a [Arc<dyn MusicSource>]);

/// The music source a library has as `shelf`.
pub(crate) fn source<'a>(
    sources: &'a [Arc<dyn MusicSource>],
    shelf: &Shelf,
) -> Option<&'a Arc<dyn MusicSource>> {
    sources.iter().find(|source| source.id() == shelf.key)
}

/// What a library has picked, as far as the sources are asked by it.
#[derive(Clone, Copy)]
pub struct Picked<'a> {
    /// The place the library is looked at from.
    pub place: Place,
    /// The sources the library has down its side.
    pub shelves: &'a [Shelf],
    /// The playlist picked.
    pub list: Option<&'a Listed>,
    /// The artist of the index that is picked: its id there and its name.
    pub artist: Option<(i64, &'a str)>,
    /// Whether the library holds no track of that artist: one a source lists.
    pub bare: bool,
    /// The album of the index that is picked, by its id there.
    pub album: Option<i64>,
    /// The artist picked among those a search found at the sources, and the album.
    pub found: (Option<&'a Lent>, Option<&'a Lent>),
}

/// What a look at the sources gave: the tracks to show beyond the index's, the artists
/// and the albums that end their lists, and whether a source is still asked.
#[derive(Default)]
pub struct Look {
    /// The tracks that come after the index's, or for a playlist are all there are.
    pub beyond: Vec<Track>,
    /// The artists a search found at the sources that the index does not hold.
    pub artists: Vec<Lent>,
    /// The albums found likewise, or with an artist picked those a source has of it.
    pub albums: Vec<Lent>,
    /// Whether a source is being asked for some of it.
    pub asking: bool,
    /// Whether the source of the playlist picked could not say its tracks.
    pub failed: bool,
}

impl Picked<'_> {
    /// What the sources have for what is picked, as far as they said so far, with what
    /// is `typed` to search for; what they did not say yet is asked for. A source is
    /// asked what a search finds once the typing `rested`, and about what is picked once
    /// the picking `settled`: the keys and the rows on the way cost it nothing.
    /// `listing` says that the playlists themselves are still asked for, which the
    /// place of all of them waits for.
    pub fn look(
        &self,
        index: &Index,
        asked: &mut Sources,
        typed: &str,
        (rested, settled): (bool, bool),
        listing: bool,
    ) -> Look {
        let mut look = Look::default();
        match self.place {
            Place::Playlists | Place::List(_) => {
                look.asking = listing && self.place == Place::Playlists;
                self.list_tracks(asked, (typed, settled), &mut look);
            }
            Place::Audio | Place::Artists | Place::Source(_) => {
                if typed.chars().count() >= SHORTEST {
                    self.found_by(index, asked, (typed, rested), &mut look);
                }
                // after the search: an artist picked has the albums to itself
                self.of_artist(index, asked, (typed, settled), &mut look);
            }
            _ => {}
        }
        // the tracks of an artist or an album of the library are those and no others
        if !self.place.in_list() && (self.artist.is_some() || self.album.is_some()) {
            let (found_artist, found_album) = self.found;
            let lent = found_album.or(found_artist).is_some();
            let bare = self.artist.is_some() && self.album.is_none() && self.bare;
            if !(typed.is_empty() || lent || bare) {
                look.beyond.clear();
            }
        }
        look
    }

    /// The tracks of the playlist picked, searched for `typed`, numbered as the playlist
    /// has them. Its source is asked once the picking `settled`: a playlist stepped over
    /// on the way to another is not asked for, and shows what was known of it.
    fn list_tracks(
        &self,
        (asks, sources): &mut Sources,
        (typed, settled): (&str, bool),
        look: &mut Look,
    ) {
        let its = |shelf: &&Shelf| self.list.is_some_and(|(key, _)| shelf.key == *key);
        let shelf = self.shelves.iter().find(its);
        let (Some((_, list)), Some(shelf)) = (self.list, shelf) else {
            return;
        };
        let question = Question::Tracks(list.id.clone());
        let ask = |source: &Arc<dyn MusicSource>| {
            if settled {
                asks.get(source, &question, TRACKS)
            } else {
                asks.known(source, &question)
            }
        };
        let source = source(sources, shelf);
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

    /// What a search for `typed` finds at the sources the place is of, once the typing
    /// `rested`: the tracks, artists and albums the index does not hold.
    fn found_by(
        &self,
        index: &Index,
        (asks, sources): &mut Sources,
        (typed, rested): (&str, bool),
        look: &mut Look,
    ) {
        let within = self.place.source();
        let question = Question::Search(typed.to_string());
        for (at, shelf) in self.shelves.iter().enumerate() {
            let other = matches!(self.place, Place::Source(row) if row != shelf.row);
            if shelf.row == FILES || other {
                continue;
            }
            // a shelf with no source to ask, as a catalog of the phone's, has only the index
            let Some(source) = source(sources, shelf) else {
                continue;
            };
            if !rested {
                look.asking = true;
                continue;
            }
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
    /// nothing `typed` one the sources list. Its albums that the index does not hold end
    /// the list of albums, which an artist picked has to itself. The tracks of an album
    /// picked among those show in place of everything else; with no album picked, what
    /// the source says the artist plays comes after the index's tracks. A source is
    /// asked once the picking `settled`; until then what it said before shows.
    fn of_artist(
        &self,
        index: &Index,
        (asks, sources): &mut Sources,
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
        let (found_artist, found_album) = self.found;
        let by = match (found_artist, self.artist) {
            (Some(found), _) => vec![found.clone()],
            (None, Some((_, name))) if typed.is_empty() || self.bare => self.kept(index, name),
            _ => Vec::new(),
        };
        let held = self.artist.map(|(id, _)| id);
        if held.is_some() || found_artist.is_some() {
            look.albums.clear();
        }
        for (at, artist) in &by {
            let Some(shelf) = self.shelves.get(*at) else {
                continue;
            };
            let question = Question::Albums(artist.id.clone());
            let Some(source) = source(sources, shelf) else {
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
                let has = index.albums(self.place.source(), Some(artist), &group.name, 0, GROUPS);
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
        let lent = found_album.or(found_artist).is_some();
        let of_these = match found_album {
            Some(album) => vec![album.clone()],
            None if self.album.is_none() => by,
            None => Vec::new(),
        };
        // the tracks of such a group, or of an artist the library has no track of, are
        // those and no others: not what a search found besides
        let bare = self.artist.is_some() && self.album.is_none() && self.bare;
        if lent || bare {
            look.beyond.clear();
        }
        for (at, group) in &of_these {
            let Some(shelf) = self.shelves.get(*at) else {
                continue;
            };
            let question = Question::Tracks(group.id.clone());
            let Some(source) = source(sources, shelf) else {
                continue;
            };
            let Some(answer) = ask(source, &question, TRACKS) else {
                look.asking = true;
                continue;
            };
            let found = answer.tracks.iter().map(|found| track(shelf, found));
            // what the index holds of the artist shows above already
            let new = |t: &Track| lent || !index.holds(&t.location).unwrap_or(false);
            look.beyond.extend(found.filter(new));
        }
    }

    /// Where the sources list the artist called `name`, among the sources the place is
    /// of: each as the place of its source among the library's and the artist as that
    /// source knows it.
    fn kept(&self, index: &Index, name: &str) -> Vec<Lent> {
        let lent = index.lent(self.place.source(), name).unwrap_or_default();
        let known = lent.into_iter().filter_map(|(row, there)| {
            let at = self.shelves.iter().position(|shelf| shelf.row == row)?;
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
}
