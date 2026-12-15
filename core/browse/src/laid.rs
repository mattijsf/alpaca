// SPDX-License-Identifier: GPL-3.0-or-later

//! How the library's window is laid out for what it shows: the rows down its side under
//! their headings, the columns its tracks have, and the card over them.

use std::path::{Path, PathBuf};

use alpaca_library::{Index, View, FILES};
use alpaca_shelves::{side_rows, Asked};
use alpaca_ui::browser::{Chip, Head, Pane};
use alpaca_ui::icon::Icon;
use alpaca_ui::list::Column;

use crate::window::{
    named, some, Place, Shelf, SideRow, Window, ADD_FOLDER, REFRESH, SOURCE_COLUMN,
};

/// The icon of a place down the side.
fn icon(place: Place) -> Icon {
    match place {
        Place::Audio => Icon::Music,
        Place::Artists => Icon::Artist,
        Place::Albums => Icon::Album,
        Place::Folders => Icon::Folder,
        Place::Genres => Icon::Genre,
        Place::Added => Icon::Added,
        Place::MostPlayed => Icon::Most,
        Place::TopRated => Icon::Most,
        Place::LastPlayed => Icon::Recent,
        Place::Unplayed => Icon::Never,
        Place::Source(FILES) => Icon::Files,
        Place::Source(_) => Icon::Source,
        Place::Playlists | Place::List(_) => Icon::Playlist,
    }
}

/// A column of the tracks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Col {
    /// The track's number on its album, or its place in a playlist.
    Number,
    /// The track's title.
    Title,
    /// Who plays it.
    Artist,
    /// The album it is on.
    Album,
    /// How long it is.
    Length,
    /// The year it came out.
    Year,
    /// How often it was played.
    Plays,
    /// Listener star rating.
    Rating,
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
            Col::Rating => Column::new("Rating", 64).spare(2),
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
pub(crate) fn all_of(count: usize, of: &str, tile: bool) -> Vec<String> {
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
pub(crate) fn album_cells(group: &alpaca_library::Group, tile: bool) -> Vec<String> {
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
pub(crate) fn inside(path: &str, roots: &[PathBuf]) -> String {
    let path = Path::new(path);
    let within = roots.iter().find_map(|root| {
        let rest = path.strip_prefix(root.parent()?).ok()?;
        Some(rest.to_string_lossy().into_owned())
    });
    within.unwrap_or_else(|| path.to_string_lossy().into_owned())
}

impl Window {
    /// The playlists of the source at `row` down the side show under it, or no more:
    /// the mark at the end of its row was pressed, or the arrow key that does the same.
    /// The list stays where it was scrolled to. A playlist of the source that was
    /// picked goes out of sight, and the source is picked in its place; nothing waits
    /// to play then.
    pub fn fold(&mut self, index: &Index, row: usize) {
        let Some(SideRow::At(Place::Source(source), ..)) = self.side.get(row) else {
            return;
        };
        let source = *source;
        let shelf = self.sources.iter().find(|shelf| shelf.row == source);
        let Some(key) = shelf.map(|shelf| shelf.key.clone()) else {
            return;
        };
        let place = self.place();
        // the first row that shows, not the one the list was left at when it was longer
        let first = self.browser.shown(Pane::Side).0;
        let Some(at) = self.open.iter().position(|open| *open == key) else {
            self.open.push(key);
            self.lay_side_at(place);
            self.browser.list_mut(Pane::Side).set_first(first);
            return;
        };
        self.open.remove(at);
        let of = |at: usize| self.lists.get(at).is_some_and(|(of, _)| *of == key);
        if matches!(place, Place::List(at) if of(at)) {
            (self.start, self.add) = (false, false);
            self.lay_side_at(Place::Source(source));
            self.picked(index, Pane::Side);
        } else {
            self.lay_side_at(place);
            self.browser.list_mut(Pane::Side).set_first(first);
        }
    }

    /// What the button before Play says for what shows, if anything: folders are added
    /// where the files are looked at, and while the library has no `music`; where a
    /// source's playlists show, they are asked for again.
    pub fn offer(&self, music: bool) -> Option<String> {
        let files = matches!(self.place(), Place::Folders | Place::Source(FILES));
        let says = match (files || !music, self.in_list()) {
            (true, _) => ADD_FOLDER,
            (false, true) => REFRESH,
            (false, false) => return None,
        };
        Some(says.to_string())
    }

    /// What the place of the tracks says while there are none: that a source is being
    /// asked for them, that it did not answer, that a search found nothing, or that
    /// the source gave no tracks for the playlist, the artist or the album picked.
    /// Empty where nothing is to be said.
    pub fn note(&self) -> String {
        if self.browser.list(Pane::Tracks).count() > 0 {
            return String::new();
        }
        // the source of the playlist whose tracks would show, or of what a search found
        // there and is picked
        let list = self.list.and_then(|at| self.lists.get(at));
        let of = |shelf: &&Shelf| list.is_some_and(|(key, _)| shelf.key == *key);
        let listed = self.sources.iter().find(of);
        let found = self
            .found
            .picked()
            .and_then(|(at, _)| self.sources.get(*at));
        // the place of all the playlists searches the one picked, and what a search
        // found at a source is not searched again
        let searches = found.is_none() && (self.place() != Place::Playlists || list.is_some());
        let typed = searches && !self.browser.field.text().trim().is_empty();
        let listed = listed.map(|shelf| shelf.name.as_str());
        let found = found.map(|shelf| shelf.name.as_str());
        let asked = match (self.asking, self.unanswered) {
            (true, _) => Asked::Asking,
            (false, true) => Asked::Unanswered,
            (false, false) => Asked::Answered,
        };
        alpaca_shelves::note(asked, listed, found, typed)
    }

    /// What the place picked is kept by for the next time the window opens: its name,
    /// and for a playlist its source's, which is there when the window opens.
    pub fn kept_place(&self) -> &str {
        let Place::List(at) = self.place() else {
            return self.place_name();
        };
        let key = self.lists.get(at).map(|(key, _)| key);
        let shelf = self.sources.iter().find(|shelf| Some(&shelf.key) == key);
        shelf.map_or("", |shelf| shelf.name.as_str())
    }

    /// What the place picked is called.
    pub fn place_name(&self) -> &str {
        let row = self.browser.list(Pane::Side).chosen();
        match row.and_then(|row| self.side.get(row)) {
            Some(SideRow::At(_, name)) => name,
            _ => "",
        }
    }

    /// Whether the tracks are a playlist's: of the one picked among all of them, or of
    /// one picked down the side.
    pub fn in_list(&self) -> bool {
        self.place().in_list()
    }

    /// Lays out the list down the side for the sources there are. The place picked
    /// stays picked where it is still there; else all the music is.
    pub fn lay_side(&mut self) -> bool {
        self.lay_side_at(self.place())
    }

    /// Lays out the list down the side for the sources and the playlists there are, and
    /// picks `picked` in it: true when it is there, and the list was laid out before.
    pub fn lay_side_at(&mut self, picked: Place) -> bool {
        let first = self.side.is_empty();
        self.side = side_rows(&self.sources, &self.lists, &self.open);
        let heads = self.side.iter().enumerate();
        let heads = heads.filter(|(_, row)| matches!(row, SideRow::Head(_)));
        let icons = self.side.iter().map(|row| match row {
            SideRow::At(place, _) => Some(icon(*place)),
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
        // a source that has playlists ends with the mark that shows or hides them
        let folds = self.side.iter().enumerate().filter_map(|(at, row)| {
            let SideRow::At(Place::Source(source), ..) = row else {
                return None;
            };
            let shelf = self.sources.iter().find(|shelf| shelf.row == *source)?;
            let has = shelf.lists(&self.lists).next().is_some();
            has.then(|| (at, self.open.contains(&shelf.key)))
        });
        let folds = folds.collect();
        self.browser.set_folds(folds);
        // Populate compact filter chips (direct browsing) and source switcher
        let chip_label = |place: Place| match place {
            Place::Albums => Some("Albums"),
            Place::Audio => Some("Music"),
            Place::Folders => Some("Folders"),
            Place::Genres => Some("Genres"),
            Place::Playlists => Some("Playlists"),
            Place::Added => Some("Recent"),
            Place::MostPlayed => Some("Most Played"),
            Place::TopRated => Some("Top Rated"),
            Place::LastPlayed => Some("History"),
            Place::Unplayed => Some("Unplayed"),
            _ => None,
        };
        let mut chips: Vec<Chip> = self
            .side
            .iter()
            .enumerate()
            .filter_map(|(idx, row)| {
                let SideRow::At(place, _) = row else {
                    return None;
                };
                Some(Chip {
                    row: idx,
                    label: chip_label(*place)?.to_string(),
                })
            })
            .collect();
        // Put Albums first so opening the mobile library lands directly on album artwork
        if let Some(pos) = chips.iter().position(|c| c.label == "Albums") {
            let albums = chips.remove(pos);
            chips.insert(0, albums);
        }
        let local_row = chips.first().map_or(1, |c| c.row);
        let named_sources: Vec<Chip> = self
            .side
            .iter()
            .enumerate()
            .filter_map(|(idx, row)| {
                let SideRow::At(Place::Source(id), name) = row else {
                    return None;
                };
                let is_phone = name.eq_ignore_ascii_case("phone")
                    || self
                        .sources
                        .iter()
                        .any(|s| s.row == *id && s.key.eq_ignore_ascii_case("phone"));
                let label = if is_phone {
                    "This Phone".to_string()
                } else {
                    name.clone()
                };
                Some(Chip { row: idx, label })
            })
            .collect();
        // Only show the source switcher when more than one source is present;
        // with just local music, the nav bar shows the plain Library title instead.
        let sources = if named_sources.len() > 1 {
            let mut all = Vec::with_capacity(named_sources.len() + 1);
            all.push(Chip {
                row: local_row,
                label: "All Sources".to_string(),
            });
            all.extend(named_sources);
            all
        } else {
            Vec::new()
        };
        self.browser.set_chips(chips, sources);
        let at = |place| {
            let is = |row: &SideRow| matches!(row, SideRow::At(at, ..) if *at == place);
            self.side.iter().position(is)
        };
        let initial = if first && self.browser.compact() && picked == Place::Audio {
            Place::Albums
        } else {
            picked
        };
        let (row, kept) = match at(initial) {
            Some(row) => (row, !first),
            None => (at(Place::Audio).unwrap_or(1), false),
        };
        if self.browser.list(Pane::Side).chosen() != Some(row) {
            self.browser.choose(Pane::Side, Some(row));
        }
        if first && initial == Place::Albums {
            self.browser.set_panes(alpaca_ui::browser::Narrow::Tiles);
        }
        kept
    }

    /// The columns the tracks have for what shows, the small pictures at their start and
    /// the card over them. An album's tracks have their numbers and need no picture
    /// each: the card has the cover. A playlist's have their places in it. Any other
    /// list is of many albums: each track starts with its album's cover.
    pub fn lay_tracks(&mut self, index: &Index) {
        let cols = self.columns();
        let album = self.album.is_some() || self.found.album.is_some();
        let thumbs = !album;
        let tracks = self.browser.list_mut(Pane::Tracks);
        if cols != self.cols {
            tracks.columns = cols.iter().map(|col| col.column()).collect();
            self.cols = cols;
        }
        tracks.set_thumbs(thumbs);
        // a track with no picture shows the colors its album's name picks, as its tile
        let album_at = self.cols.iter().position(|col| *col == Col::Album);
        tracks.set_tint_by(album_at);
        // the mark of the order follows its column
        let sorted = self.sort.and_then(|(by, turned)| {
            let at = self.cols.iter().position(|col| *col == by)?;
            Some((at, turned))
        });
        tracks.sorted = sorted;
        // albums as tiles say all that the card would on desktop; on mobile the tiles leave
        // the screen when opening an album, so keep the album info card on top
        let tiles = self.browser.list(Pane::Albums).tiles();
        self.browser.head = self
            .head(index)
            .filter(|_| !tiles || self.browser.compact());
        self.browser.placeholder = match self.place() {
            Place::Source(_) => match self.place_name() {
                "" => "Search".to_string(),
                name => format!("Search {name}"),
            },
            _ => "Search library".to_string(),
        };
    }

    /// An order asked for by a column that what shows now does not have is let go: the
    /// tracks would come in an order nothing on the window says.
    pub fn sort_by_what_shows(&mut self) {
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
                Col::Rating,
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
                Col::Rating,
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
        let artist = self.artist.as_ref().map(|(id, _)| *id);
        let scope = self.place().narrowed(Some(id), artist);
        let view = View::of(scope)
            .within(self.source())
            .searched(self.browser.field.text());
        let long = index.length_ms(&view).unwrap_or(0);
        let tracks = match self.indexed {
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
    pub fn sorted(&mut self, index: &Index) {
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
