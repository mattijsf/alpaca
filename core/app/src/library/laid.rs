// SPDX-License-Identifier: GPL-3.0-or-later

//! How the library's window is laid out for what it shows: the rows down its side under
//! their headings, the columns its tracks have, and the card over them.

use std::path::{Path, PathBuf};

use alpaca_library::{Index, Scope, View, FILES};
use alpaca_sources::Group;
use alpaca_ui::browser::{Head, Pane};
use alpaca_ui::icon::Icon;
use alpaca_ui::list::Column;

use super::window::{named, some, Place, Shelf, Window, PLAYLISTS_NAME, SOURCE_COLUMN};

/// A row of the list down the side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum SideRow {
    /// A heading over the places after it.
    Head(&'static str),
    /// A place, what it is called and its icon.
    At(Place, String, Icon),
}

/// The rows of the list down the side: the places every library has under their
/// headings, and when there is a music source the playlists and each of `sources`, with
/// those of `lists` that are a source's under it: each is a playlist with what its
/// source is known by.
pub(super) fn side_rows(sources: &[Shelf], lists: &[(String, Group)]) -> Vec<SideRow> {
    let at = |place, name: &str, icon| SideRow::At(place, name.to_string(), icon);
    let mut rows = vec![
        SideRow::Head("Library"),
        at(Place::Audio, "Music", Icon::Music),
        at(Place::Albums, "Albums", Icon::Album),
        at(Place::Folders, "Folders", Icon::Folder),
        at(Place::Genres, "Genres", Icon::Genre),
        SideRow::Head("Lists"),
        at(Place::Added, "Recently Added", Icon::Added),
        at(Place::MostPlayed, "Most Played", Icon::Most),
        at(Place::LastPlayed, "Recently Played", Icon::Recent),
        at(Place::Unplayed, "Never Played", Icon::Never),
    ];
    if sources.is_empty() {
        return rows;
    }
    rows.push(at(Place::Playlists, PLAYLISTS_NAME, Icon::Playlist));
    rows.push(SideRow::Head("Sources"));
    for shelf in sources {
        let icon = if shelf.row == FILES {
            Icon::Files
        } else {
            Icon::Source
        };
        rows.push(at(Place::Source(shelf.row), &shelf.name, icon));
        // the files have no key, and no playlists
        let own = lists.iter().enumerate();
        let own = own.filter(|(_, (of, _))| !of.is_empty() && *of == shelf.key);
        rows.extend(own.map(|(n, (_, list))| at(Place::List(n), &list.name, Icon::Playlist)));
    }
    rows
}

/// A column of the tracks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Col {
    /// The track's number on its album, or its place in a playlist.
    Number,
    Title,
    Artist,
    Album,
    Length,
    Year,
    Plays,
    /// The source the track is of.
    Source,
}

impl Col {
    /// The column as the list has it: the title takes most of the room, and what says
    /// least goes first when the window is narrow.
    fn column(self) -> Column {
        match self {
            Col::Number => Column::new("#", 36).right(),
            Col::Title => Column::new("Title", 0).wide(3),
            // a name that leads to what it names
            Col::Artist => Column::new("Artist", 0).wide(2).link(),
            Col::Album => Column::new("Album", 0).wide(2).link(),
            Col::Length => Column::new("Length", 54).right(),
            Col::Year => Column::new("Year", 46).right().spare(2),
            Col::Plays => Column::new("Plays", 46).right().spare(1),
            Col::Source => Column::new(SOURCE_COLUMN, 86).spare(3).link(),
        }
    }
}

/// How long something lasts, in words: `43 min`, `1 h 12 min`; empty for nothing.
fn lasting(ms: i64) -> String {
    let minutes = (ms + 30_000) / 60_000;
    match (minutes / 60, minutes % 60) {
        (0, 0) => String::new(),
        (0, m) => format!("{m} min"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// What the row for all of a list says: how many `of` them there are, `count`. As a tile
/// it says so in its two lines.
pub(super) fn all_of(count: usize, of: &str, tile: bool) -> Vec<String> {
    // one of them is "1 artist", not "1 artists"
    let of = if count == 1 {
        of.strip_suffix('s').unwrap_or(of)
    } else {
        of
    };
    if tile {
        return vec!["All Albums".to_string(), format!("{count} {of}")];
    }
    vec![format!("All ({count} {of})"), String::new(), String::new()]
}

/// What an album's row says: its title, year and tracks; as a tile its title, and under
/// it who it is by and the year.
pub(super) fn album_cells(group: &alpaca_library::Group, tile: bool) -> Vec<String> {
    let name = named(&group.name, "(no album)");
    if tile {
        let parts = [group.by.clone(), some(i64::from(group.year))];
        let parts: Vec<String> = parts.into_iter().filter(|p| !p.is_empty()).collect();
        return vec![name, parts.join(" · ")];
    }
    vec![name, some(i64::from(group.year)), some(group.tracks)]
}

/// The folder `path` as the list of folders shows it: from the folder the listener picked
/// that it lies in, that folder's own name first.
pub(super) fn inside(path: &str, roots: &[PathBuf]) -> String {
    let path = Path::new(path);
    let within = roots.iter().find_map(|root| {
        let rest = path.strip_prefix(root.parent()?).ok()?;
        Some(rest.to_string_lossy().into_owned())
    });
    within.unwrap_or_else(|| path.to_string_lossy().into_owned())
}

impl Window {
    /// What the place picked is kept by for the next time the window opens: its name,
    /// and for a playlist its source's, which is there when the window opens.
    pub(super) fn kept_place(&self) -> &str {
        let Place::List(at) = self.place() else {
            return self.place_name();
        };
        let key = self.lists.get(at).map(|(key, _)| key);
        let shelf = self.sources.iter().find(|shelf| Some(&shelf.key) == key);
        shelf.map_or("", |shelf| shelf.name.as_str())
    }

    /// What the place picked is called.
    pub(super) fn place_name(&self) -> &str {
        let row = self.browser.list(Pane::Side).chosen();
        match row.and_then(|row| self.side.get(row)) {
            Some(SideRow::At(_, name, _)) => name,
            _ => "",
        }
    }

    /// Whether the tracks are a playlist's: of the one picked among all of them, or of
    /// one picked down the side.
    pub(super) fn in_list(&self) -> bool {
        matches!(self.place(), Place::Playlists | Place::List(_))
    }

    /// Lays out the list down the side for the sources there are. The place picked
    /// stays picked where it is still there; else all the music is.
    pub(super) fn lay_side(&mut self) -> bool {
        self.lay_side_at(self.place())
    }

    /// Lays out the list down the side for the sources and the playlists there are, and
    /// picks `picked` in it: true when it is there, and the list was laid out before.
    pub(super) fn lay_side_at(&mut self, picked: Place) -> bool {
        let first = self.side.is_empty();
        self.side = side_rows(&self.sources, &self.lists);
        let heads = self.side.iter().enumerate();
        let heads = heads.filter(|(_, row)| matches!(row, SideRow::Head(_)));
        let icons = self.side.iter().map(|row| match row {
            SideRow::At(_, _, icon) => Some(*icon),
            SideRow::Head(_) => None,
        });
        let (heads, icons) = (heads.map(|(at, _)| at).collect(), icons.collect());
        // a playlist stands under its source
        let under = |row: &SideRow| matches!(row, SideRow::At(Place::List(_), ..));
        let nested = self.side.iter().enumerate().filter(|(_, row)| under(row));
        let nested = nested.map(|(at, _)| at).collect();
        self.browser.list_mut(Pane::Side).set_count(self.side.len());
        self.browser.set_places(heads, icons);
        self.browser.set_nested(nested);
        let at = |place| {
            let is = |row: &SideRow| matches!(row, SideRow::At(at, ..) if *at == place);
            self.side.iter().position(is)
        };
        let (row, kept) = match at(picked) {
            Some(row) => (row, !first),
            None => (at(Place::Audio).unwrap_or(1), false),
        };
        if self.browser.list(Pane::Side).chosen() != Some(row) {
            self.browser.choose(Pane::Side, Some(row));
        }
        kept
    }

    /// The columns the tracks have for what shows, the small pictures at their start and
    /// the card over them. An album's tracks have their numbers and need no picture
    /// each: the card has the cover. A playlist's have their places in it. Any other
    /// list is of many albums: each track starts with its album's cover.
    pub(super) fn lay_tracks(&mut self, index: &Index) {
        let cols = self.columns();
        let album = self.album.is_some() || self.found.album.is_some();
        let thumbs = !album;
        let tracks = self.browser.list_mut(Pane::Tracks);
        if cols != self.cols {
            tracks.columns = cols.iter().map(|col| col.column()).collect();
            self.cols = cols;
        }
        tracks.set_thumbs(thumbs);
        // the mark of the order follows its column
        let sorted = self.sort.and_then(|(by, turned)| {
            let at = self.cols.iter().position(|col| *col == by)?;
            Some((at, turned))
        });
        tracks.sorted = sorted;
        // albums as tiles say all that the card would
        let tiles = self.browser.list(Pane::Albums).tiles();
        self.browser.head = self.head(index).filter(|_| !tiles);
        self.browser.placeholder = match self.place_name() {
            "" => "Search".to_string(),
            name => format!("Search {name}"),
        };
    }

    /// An order asked for by a column that what shows now does not have is let go: the
    /// tracks would come in an order nothing on the window says.
    pub(super) fn sort_by_what_shows(&mut self) {
        let cols = self.columns();
        self.sort = self.sort.filter(|(by, _)| cols.contains(by));
    }

    /// The columns the tracks have for what shows now.
    fn columns(&self) -> Vec<Col> {
        let album = self.album.is_some() || self.found.album.is_some();
        if album {
            vec![
                Col::Number,
                Col::Title,
                Col::Artist,
                Col::Length,
                Col::Plays,
            ]
        } else if self.in_list() {
            // in the playlist's order, each track with its album's cover
            vec![Col::Title, Col::Artist, Col::Album, Col::Length]
        } else {
            let mut cols = vec![
                Col::Title,
                Col::Artist,
                Col::Album,
                Col::Length,
                Col::Year,
                Col::Plays,
            ];
            // which source a track is of, where the tracks are of more than one
            if !self.sources.is_empty() && self.source().is_none() {
                cols.push(Col::Source);
            }
            cols
        }
    }

    /// The card over the tracks: the album picked, with who it is by, its year, how many
    /// tracks it has and how long they are; or the playlist picked down the side.
    fn head(&self, index: &Index) -> Option<Head> {
        // a playlist picked down the side: its name, and what its source says of it
        if let Place::List(at) = self.place() {
            let (_, list) = self.lists.get(at)?;
            return Some(Head {
                title: list.name.clone(),
                detail: list.detail.clone(),
                pictured: false,
            });
        }
        if let Some((_, found)) = &self.found.album {
            return Some(Head {
                title: found.name.clone(),
                detail: found.detail.clone(),
                pictured: true,
            });
        }
        let (id, album) = (self.album?, self.album_of.as_ref()?);
        let view = View::of(Scope::Album(id)).within(self.source());
        let long = index.length_ms(&view).unwrap_or(0);
        let tracks = match album.tracks {
            1 => "1 track".to_string(),
            tracks => format!("{tracks} tracks"),
        };
        let parts = [
            album.by.clone(),
            some(i64::from(album.year)),
            tracks,
            lasting(long),
        ];
        let said: Vec<String> = parts.into_iter().filter(|part| !part.is_empty()).collect();
        Some(Head {
            title: named(&album.name, "(no album)"),
            detail: said.join("  ·  "),
            pictured: true,
        })
    }

    /// The order a press on a column's title asked for: the list says which column and
    /// whether turned round, or that the place's own order is back.
    pub(super) fn sorted(&mut self, index: &Index) {
        let asked = self.browser.list(Pane::Tracks).sorted;
        self.sort = asked.and_then(|(at, turned)| Some((*self.cols.get(at)?, turned)));
        // a playlist keeps the order its source gave it, and its tracks stay as they are
        if self.in_list() {
            self.sort = None;
            self.browser.list_mut(Pane::Tracks).sorted = None;
            return;
        }
        self.count(index, Pane::Tracks);
    }
}
