// SPDX-License-Identifier: GPL-3.0-or-later

//! The places a library is looked at from, as the rows a window has down its side, and
//! which tracks each of them has.

use alpaca_library::{Scope, Sort, FILES};
use alpaca_sources::Group;

/// A place: a way to look at the library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// All the music, with artists and albums to narrow it by.
    Audio,
    /// All the artists down the side, with the picked artist's albums by cover and tracks.
    Artists,
    /// All the albums by their covers, and the tracks of the one picked.
    Albums,
    /// The music by the folders it lies in.
    Folders,
    /// The music by genre.
    Genres,
    /// The tracks by when they joined the library, the newest first.
    Added,
    /// The tracks that were played, the most played first.
    MostPlayed,
    /// The tracks that were rated, the highest rated first.
    TopRated,
    /// The tracks that were played, the last played first.
    LastPlayed,
    /// The tracks that never were.
    Unplayed,
    /// One source alone, the files or a music source by its row in the index: all it
    /// has, with its artists and albums to narrow it by.
    Source(i64),
    /// The playlists the music sources have, asked of them while the library shows.
    Playlists,
    /// One of those playlists, by its place among them: a row under its source.
    List(usize),
}

impl Place {
    /// The one source the place is of; `None` for all the music as one.
    pub fn source(self) -> Option<i64> {
        match self {
            Place::Source(source) => Some(source),
            _ => None,
        }
    }

    /// Whether the place has artists and albums to narrow its tracks by.
    pub fn by_artist(self) -> bool {
        matches!(self, Place::Audio | Place::Artists | Place::Source(_))
    }

    /// Whether the place has a list of albums.
    pub fn has_albums(self) -> bool {
        self.by_artist() || matches!(self, Place::Albums | Place::Genres)
    }

    /// Whether the tracks are a playlist's: of the one picked among all of them, or of
    /// one picked under its source.
    pub fn in_list(self) -> bool {
        matches!(self, Place::Playlists | Place::List(_))
    }

    /// What is picked in the place to narrow its tracks by: an album by its id in the
    /// index, or what the first list holds there, an artist, a folder or a genre.
    pub fn narrowed(self, album: Option<i64>, first: Option<i64>) -> Scope {
        match (album, first, self) {
            (Some(album), Some(artist), _) if self.by_artist() => Scope::ArtistAlbum(artist, album),
            (Some(album), Some(genre), Place::Genres) => Scope::GenreAlbum(genre, album),
            (Some(album), ..) => Scope::Album(album),
            (None, Some(folder), Place::Folders) => Scope::Folder(folder),
            (None, Some(genre), Place::Genres) => Scope::Genre(genre),
            (None, Some(artist), _) => Scope::Artist(artist),
            (None, None, _) => Scope::All,
        }
    }

    /// The tracks of the index the place shows with `narrowed` picked in it, and the
    /// order they come in until the listener asks for another, with whether that is
    /// turned round. A playlist's tracks are not the index's.
    pub fn tracks(self, narrowed: Scope) -> (Scope, (Sort, bool)) {
        match self {
            Place::Audio
            | Place::Artists
            | Place::Albums
            | Place::Folders
            | Place::Genres
            | Place::Source(_) => (narrowed, (Sort::Library, false)),
            Place::Playlists | Place::List(_) => (Scope::All, (Sort::Library, false)),
            Place::Added => (Scope::All, (Sort::Added, true)),
            Place::MostPlayed => (Scope::Played, (Sort::Plays, true)),
            Place::TopRated => (Scope::Rated, (Sort::Rating, true)),
            Place::LastPlayed => (Scope::Played, (Sort::LastPlayed, true)),
            Place::Unplayed => (Scope::Unplayed, (Sort::Library, false)),
        }
    }
}

/// A source as a library has it down its side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shelf {
    /// Its row in the index: [`FILES`], or a catalog's.
    pub row: i64,
    /// What the music source is known by; empty for the files.
    pub key: String,
    /// What it is called.
    pub name: String,
}

/// What the place of the sources' playlists is called.
const PLAYLISTS_NAME: &str = "Playlists";
/// What the listener's files are called among the sources.
const FILES_NAME: &str = "Files";

impl Shelf {
    /// Those of `lists` that are the source's playlists, each with its place among all of
    /// them: a list is a playlist with what its source is known by. The files have no
    /// key, and no playlists.
    pub fn lists<'a>(
        &'a self,
        lists: &'a [(String, Group)],
    ) -> impl Iterator<Item = (usize, &'a Group)> {
        let own = lists.iter().enumerate();
        let own = own.filter(|(_, (of, _))| !self.key.is_empty() && *of == self.key);
        own.map(|(at, (_, list))| (at, list))
    }
}

/// A row of the places.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SideRow {
    /// A heading over the places after it.
    Head(&'static str),
    /// A place, and what it is called.
    At(Place, String),
}

/// The places of a library, in rows under their headings: those every library has, and
/// when there is a music source the playlists and each of `sources`. A source among
/// `open` has those of `lists` that are its playlists under it: each is a playlist with
/// what its source is known by.
pub fn side_rows(sources: &[Shelf], lists: &[(String, Group)], open: &[String]) -> Vec<SideRow> {
    let at = |place, name: &str| SideRow::At(place, name.to_string());
    let mut rows = vec![
        SideRow::Head("Library"),
        at(Place::Audio, "Music"),
        at(Place::Artists, "Artists"),
        at(Place::Albums, "Albums"),
        at(Place::Folders, "Folders"),
        at(Place::Genres, "Genres"),
        SideRow::Head("Lists"),
        at(Place::Added, "Recently Added"),
        at(Place::MostPlayed, "Most Played"),
        at(Place::TopRated, "Top Rated"),
        at(Place::LastPlayed, "Recently Played"),
        at(Place::Unplayed, "Never Played"),
    ];
    if sources.is_empty() {
        return rows;
    }
    rows.push(at(Place::Playlists, PLAYLISTS_NAME));
    rows.push(SideRow::Head("Sources"));
    for shelf in sources {
        rows.push(at(Place::Source(shelf.row), &shelf.name));
        // out of sight until the listener has them shown
        if open.contains(&shelf.key) {
            let own = shelf.lists(lists);
            rows.extend(own.map(|(n, list)| at(Place::List(n), &list.name)));
        }
    }
    rows
}

/// The sources a library has when the index holds `catalogs` ([`Index::catalogs`]): the
/// files first, then the catalogs in their order. None while the files are all there is.
///
/// [`Index::catalogs`]: alpaca_library::Index::catalogs
pub fn shelves(catalogs: Vec<alpaca_library::Group>) -> Vec<Shelf> {
    if catalogs.is_empty() {
        return Vec::new();
    }
    let files = Shelf {
        row: FILES,
        key: String::new(),
        name: FILES_NAME.to_string(),
    };
    let catalogs = catalogs.into_iter().map(|catalog| Shelf {
        row: catalog.id,
        key: catalog.by,
        name: catalog.name,
    });
    std::iter::once(files).chain(catalogs).collect()
}
