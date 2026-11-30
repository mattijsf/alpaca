// SPDX-License-Identifier: GPL-3.0-or-later

//! What a window asks the index: how many rows a view has, and a page of them.

use std::path::Path;

use rusqlite::types::Value;
use rusqlite::{params_from_iter, Row};

use crate::order::APART;
use crate::{said, Index};

/// The listener's files as a source, for [`View::within`]: a catalog has its row
/// there, from [`Index::catalogs`].
pub const FILES: i64 = 0;

/// Which tracks a view is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// Every track.
    All,
    /// The tracks on the albums by an artist, by the artist's id.
    Artist(i64),
    /// The tracks of an album, by its id.
    Album(i64),
    /// The tracks of a genre, by its id.
    Genre(i64),
    /// The tracks in a folder, by the folder's id.
    Folder(i64),
    /// The tracks that were played at least once.
    Played,
    /// The tracks that were never played.
    Unplayed,
}

/// The order a view's tracks come in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    /// The library's own: by album artist, album, disc and number.
    Library,
    /// By title.
    Title,
    /// By the year they came out.
    Year,
    /// By length.
    Length,
    /// By when they joined the library.
    Added,
    /// By how often they were played.
    Plays,
    /// By when they were last played.
    LastPlayed,
}

/// The tracks a window shows: which, searched for what, in what order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    /// Which tracks.
    pub scope: Scope,
    /// What is typed to search: every word of it has to start a word of the track's
    /// title, artist or album. Empty for no search.
    pub search: String,
    /// The order.
    pub sort: Sort,
    /// Whether the order is turned round: the last first.
    pub turned: bool,
    /// The one source the tracks are of: [`FILES`] or a catalog's row, and then every
    /// track it has. `None` for all the music as one, where an album that several
    /// sources have shows once.
    pub source: Option<i64>,
}

impl View {
    /// The tracks of `scope` in the library's order, not searched.
    pub fn of(scope: Scope) -> View {
        View {
            scope,
            search: String::new(),
            sort: Sort::Library,
            turned: false,
            source: None,
        }
    }

    /// The same view of one source alone, or with `None` of all the music as one.
    #[must_use]
    pub fn within(mut self, source: Option<i64>) -> View {
        self.source = source;
        self
    }

    /// The same view, searched for `typed`.
    #[must_use]
    pub fn searched(mut self, typed: &str) -> View {
        self.search = typed.to_string();
        self
    }

    /// The same view in the order `sort`, turned round or not.
    #[must_use]
    pub fn sorted(mut self, sort: Sort, turned: bool) -> View {
        (self.sort, self.turned) = (sort, turned);
        self
    }
}

/// A track as a list shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Track {
    /// Its row in the index.
    pub id: i64,
    /// The file, or a catalog's track as its place and its id there, to play it.
    pub location: String,
    /// The source it is of: [`FILES`] or a catalog's row.
    pub source: i64,
    /// Its title.
    pub title: String,
    /// Who plays it.
    pub artist: String,
    /// The album it is on.
    pub album: String,
    /// Its genre.
    pub genre: String,
    /// The year it came out; 0 for not known.
    pub year: i32,
    /// Its number on the album; 0 for not known.
    pub track: i32,
    /// Its length in milliseconds.
    pub length_ms: i32,
    /// How often it was played.
    pub plays: i32,
}

/// An artist, an album, a genre, a folder or a catalog as a list shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Group {
    /// Its id, for a [`Scope`]. It is good until the index's
    /// [generation](Index::generation) changes.
    pub id: i64,
    /// Its name; empty for the tracks that name none.
    pub name: String,
    /// Who an album is by, and a catalog's key; empty for the others.
    pub by: String,
    /// The year an album came out; 0 for not known, and for an artist and a genre.
    pub year: i32,
    /// How many albums an artist has; 0 for an album and a genre.
    pub albums: i64,
    /// How many tracks it has.
    pub tracks: i64,
}

/// What every question about tracks reads of one.
const TRACK: &str = "SELECT t.id, f.path, t.name, t.title, t.artist, t.album, t.genre, t.year,
    t.track, t.length_ms, t.plays, t.source, s.place FROM track t
    LEFT JOIN folder f ON f.id = t.folder LEFT JOIN source s ON s.id = t.source";

/// The same of the tracks of the list kept ([`Index::keep`]), from its rows.
const KEPT_TRACK: &str = "SELECT t.id, f.path, t.name, t.title, t.artist, t.album, t.genre,
    t.year, t.track, t.length_ms, t.plays, t.source, s.place
    FROM listed k CROSS JOIN track t ON t.id = k.id
    LEFT JOIN folder f ON f.id = t.folder LEFT JOIN source s ON s.id = t.source";

/// The view whose tracks are kept as a list, row for row, and what it was made at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Kept {
    view: View,
    generation: i64,
    count: usize,
}

/// Whether the tracks of `view` are found by their places as they are: all the music in
/// the library's order, searched or not, and what an artist, an album, a genre or a
/// folder has in that order. Any other view costs a look at every track it has, and is
/// kept as a list once ([`Index::keep`]).
fn by_place(view: &View) -> bool {
    let plain = view.sort == Sort::Library && !view.turned;
    plain
        && match view.scope {
            Scope::All => true,
            Scope::Artist(_) | Scope::Album(_) | Scope::Genre(_) | Scope::Folder(_) => {
                words(&view.search).is_empty()
            }
            Scope::Played | Scope::Unplayed => false,
        }
}

fn track(row: &Row) -> rusqlite::Result<Track> {
    let folder: Option<String> = row.get(1)?;
    let name: String = row.get(2)?;
    let place: Option<String> = row.get(12)?;
    let location = match (folder, place) {
        (Some(folder), _) => Path::new(&folder)
            .join(&name)
            .to_string_lossy()
            .into_owned(),
        (None, Some(place)) => place + &name,
        (None, None) => name,
    };
    Ok(Track {
        id: row.get(0)?,
        location,
        source: row.get(11)?,
        title: row.get(3)?,
        artist: row.get(4)?,
        album: row.get(5)?,
        genre: row.get(6)?,
        year: row.get(7)?,
        track: row.get(8)?,
        length_ms: row.get(9)?,
        plays: row.get(10)?,
    })
}

/// What is typed as a question of the search index: every word has to start a word of the
/// track. Empty for nothing to search for.
fn words(typed: &str) -> String {
    // a letter's accent typed apart from it belongs to the word
    let apart = |c: char| !c.is_alphanumeric() && !('\u{300}'..='\u{36f}').contains(&c);
    // what is typed with no room in it, as "r.e.m." or "don't", is words that follow each
    // other, the last of them a start
    let chunk = |chunk: &str| {
        let parts: Vec<&str> = chunk.split(apart).filter(|w| !w.is_empty()).collect();
        (!parts.is_empty()).then(|| format!("\"{}\"*", parts.join(" ")))
    };
    typed
        .split_whitespace()
        .filter_map(chunk)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Which of a track's two places a view goes by, and where its tracks' words are filed:
/// all the music as one, or one source alone.
#[derive(Clone, Copy)]
struct Part {
    /// The column with the place.
    place: &'static str,
    /// The source, for one alone.
    source: Option<i64>,
    /// The places are above this, by no more than [`APART`].
    low: i64,
}

impl Part {
    fn of(source: Option<i64>) -> Part {
        match source {
            None => Part {
                place: "t.pos",
                source,
                low: 0,
            },
            Some(row) => Part {
                place: "t.spot",
                source,
                low: (row + 1) * APART,
            },
        }
    }

    /// The places a search for `words` finds, or with `count(*)` as `what` how many, as
    /// a question with what it is asked with.
    fn found(self, what: &str, words: String) -> (String, Vec<Value>) {
        if self.source.is_none() {
            let sql = format!("SELECT {what} FROM search WHERE search MATCH ?");
            return (sql, vec![Value::Text(words)]);
        }
        // every source's words are in the one index, each source's in its stretch of it
        let sql = format!(
            "SELECT {what} FROM search_source
             WHERE search_source MATCH ? AND rowid > ? AND rowid < ?"
        );
        let values = vec![
            Value::Text(words),
            Value::Integer(self.low),
            Value::Integer(self.low + APART),
        ];
        (sql, values)
    }
}

/// A view as conditions on `track t` with what they are asked with: the source, the
/// scope, and the search as the places it finds.
fn conditions(view: &View, part: Part) -> (Vec<String>, Vec<Value>) {
    let (mut conditions, mut values) = (Vec::new(), Vec::new());
    let scope = match view.scope {
        Scope::All => None,
        Scope::Artist(id) => Some(("t.artist_id = ?", Some(id))),
        Scope::Album(id) => Some(("t.album_id = ?", Some(id))),
        Scope::Genre(id) => Some(("t.genre_id = ?", Some(id))),
        Scope::Folder(id) => Some(("t.source = 0 AND t.folder = ?", Some(id))),
        // every track is looked at for these: the index of the plays would be the
        // longer way round
        Scope::Played => Some(("+t.plays > 0", None)),
        Scope::Unplayed => Some(("+t.plays = 0", None)),
    };
    if let Some((condition, id)) = scope {
        conditions.push(condition.to_string());
        values.extend(id.map(Value::Integer));
    }
    if let Some(source) = part.source {
        // not a way to find the tracks by: the scope's index is the shorter one
        conditions.push("+t.source = ?".to_string());
        values.push(Value::Integer(source));
    }
    let words = words(&view.search);
    if !words.is_empty() {
        let (found, with) = part.found("rowid", words);
        conditions.push(format!("{} IN ({found})", part.place));
        values.extend(with);
    }
    conditions.push(format!("{} NOT NULL", part.place));
    (conditions, values)
}

fn order(view: &View, place: &str) -> String {
    // sorted from the tracks themselves, not by way of an index of the column: that
    // reads the tracks one here, one there, and takes twice as long
    let by = match view.sort {
        Sort::Library => place,
        Sort::Title => "+t.title",
        Sort::Year => "+t.year",
        Sort::Length => "+t.length_ms",
        Sort::Added => "+t.added",
        Sort::Plays => "+t.plays",
        Sort::LastPlayed => "+t.last_played",
    };
    let way = if view.turned { "DESC" } else { "ASC" };
    // tracks that are the same in what is sorted by keep the library's order
    match view.sort {
        Sort::Library => format!("ORDER BY {place} {way}"),
        _ => format!("ORDER BY {by} {way}, {place}"),
    }
}

impl Index {
    /// The places `source` goes by. With no catalog in the index the files are all the
    /// music, and are asked as that.
    fn part(&self, source: Option<i64>) -> Result<Part, String> {
        let whole = source == Some(FILES) && !self.has_catalogs()?;
        Ok(Part::of(source.filter(|_| !whole)))
    }

    /// How many tracks `view` has.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn count(&self, view: &View) -> Result<usize, String> {
        if !by_place(view) {
            return self.keep(view);
        }
        let part = self.part(view.source)?;
        let words = words(&view.search);
        let (sql, values) = match (view.scope, words.is_empty(), part.source) {
            // the tracks that have a place: the highest place there is
            (Scope::All, true, None) => {
                ("SELECT ifnull(max(pos), 0) FROM track".to_string(), vec![])
            }
            (Scope::All, true, Some(_)) => (
                "SELECT ifnull(max(spot) - ?1, 0) FROM track WHERE spot > ?1 AND spot < ?2"
                    .to_string(),
                vec![Value::Integer(part.low), Value::Integer(part.low + APART)],
            ),
            (Scope::All, false, _) => part.found("count(*)", words),
            _ => {
                let (conditions, values) = conditions(view, part);
                let sql = format!(
                    "SELECT count(*) FROM track t WHERE {}",
                    conditions.join(" AND ")
                );
                (sql, values)
            }
        };
        let mut asked = self.db.prepare_cached(&sql).map_err(said)?;
        let count: i64 = asked
            .query_row(params_from_iter(values), |row| row.get(0))
            .map_err(said)?;
        Ok(count.max(0) as usize)
    }

    /// The tracks of `view` from its row `from`, 0 for the first, `most` of them at most.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn tracks(&self, view: &View, from: usize, most: usize) -> Result<Vec<Track>, String> {
        let (from, most) = (from as i64, most as i64);
        if !by_place(view) {
            let (rows, due) = self.kept_page(view, from, most)?;
            if rows.len() as i64 == due {
                return Ok(rows);
            }
            // a track of the list is gone from the index, taken out by a scan that has
            // yet to put the library in order: the list is made again without it
            self.unkeep();
            return Ok(self.kept_page(view, from, most)?.0);
        }
        let part = self.part(view.source)?;
        let place = part.place;
        let words = words(&view.search);
        let plain = view.scope == Scope::All;
        let (sql, values) = if plain && words.is_empty() {
            // the rows are the places themselves
            let sql = format!("{TRACK} WHERE {place} > ? AND {place} <= ? ORDER BY {place}");
            let first = part.low + from;
            (
                sql,
                vec![Value::Integer(first), Value::Integer(first + most)],
            )
        } else if plain {
            // what a search finds comes in the order of the places it is filed under
            let (found, mut values) = part.found("rowid", words);
            let sql = format!(
                "{TRACK} WHERE {place} IN ({found} ORDER BY rowid LIMIT ? OFFSET ?)
                 ORDER BY {place}"
            );
            values.extend([Value::Integer(most), Value::Integer(from)]);
            (sql, values)
        } else {
            let (conditions, mut values) = conditions(view, part);
            let sql = format!(
                "{TRACK} WHERE {} {} LIMIT ? OFFSET ?",
                conditions.join(" AND "),
                order(view, place)
            );
            values.extend([Value::Integer(most), Value::Integer(from)]);
            (sql, values)
        };
        let mut asked = self.db.prepare_cached(&sql).map_err(said)?;
        let rows = asked
            .query_map(params_from_iter(values), track)
            .map_err(said)?;
        rows.collect::<Result<_, _>>().map_err(said)
    }

    /// Keeps the tracks of `view` as a list, each under its row, and says how many there
    /// are: a view in another order than the library's, or of tracks no index finds, is
    /// worked out once, and a page of it then costs what a page of all the music does.
    /// The list is made again when the view is another, when the library was put in
    /// order again and when a play was counted.
    fn keep(&self, view: &View) -> Result<usize, String> {
        let generation = self.generation()?;
        if let Some(kept) = self.kept.borrow().as_ref() {
            if kept.view == *view && kept.generation == generation {
                return Ok(kept.count);
            }
        }
        *self.kept.borrow_mut() = None;
        let part = self.part(view.source)?;
        let (conditions, values) = conditions(view, part);
        // an emptied table numbers its rows from 1 again, in the order they come
        let sql = format!(
            "INSERT INTO listed (id) SELECT t.id FROM track t WHERE {} {}",
            conditions.join(" AND "),
            order(view, part.place)
        );
        self.run("DELETE FROM listed")?;
        let mut asked = self.db.prepare_cached(&sql).map_err(said)?;
        let count = asked.execute(params_from_iter(values)).map_err(said)?;
        *self.kept.borrow_mut() = Some(Kept {
            view: view.clone(),
            generation,
            count,
        });
        Ok(count)
    }

    /// Lets the list kept go: what it was made from has changed.
    fn unkeep(&self) {
        *self.kept.borrow_mut() = None;
    }

    /// A play was counted: a list kept that goes by what was played is another one now.
    pub(crate) fn unkeep_plays(&self) {
        let by_plays = |kept: &Kept| {
            matches!(kept.view.scope, Scope::Played | Scope::Unplayed)
                || matches!(kept.view.sort, Sort::Plays | Sort::LastPlayed)
        };
        if self.kept.borrow().as_ref().is_some_and(by_plays) {
            self.unkeep();
        }
    }

    /// A page of the list kept of `view`, which is made when it is not there.
    fn kept_page(&self, view: &View, from: i64, most: i64) -> Result<(Vec<Track>, i64), String> {
        let count = self.keep(view)? as i64;
        let sql = format!("{KEPT_TRACK} WHERE k.row > ?1 AND k.row <= ?2 ORDER BY k.row");
        let mut asked = self.db.prepare_cached(&sql).map_err(said)?;
        let rows = asked
            .query_map([from, from.saturating_add(most)], track)
            .map_err(said)?;
        let rows: Vec<Track> = rows.collect::<Result<_, _>>().map_err(said)?;
        Ok((rows, (count - from).clamp(0, most)))
    }

    /// Narrows the lists of artists and albums to those with a track that `typed` finds
    /// in `source`, as [`View::searched`] finds tracks, until it is called again. With
    /// nothing typed the lists are whole again; and they stay whole when more than `most`
    /// tracks are found, where narrowing would take long and leave most of the lists
    /// anyway. True when the lists are narrowed now.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn narrow(&self, source: Option<i64>, typed: &str, most: usize) -> Result<bool, String> {
        self.narrowed.set(false);
        self.run("DELETE FROM found_artist; DELETE FROM found_album; DELETE FROM found_place;")?;
        let words = words(typed);
        if words.is_empty() {
            return Ok(false);
        }
        let part = self.part(source)?;
        // the search is asked once: the places it finds, one more than are worth it at most
        let (found, mut values) = part.found("rowid", words);
        values.push(Value::Integer(most as i64 + 1));
        let found = self
            .db
            .execute(
                &format!("INSERT INTO found_place {found} LIMIT ?"),
                params_from_iter(values),
            )
            .map_err(said)?;
        if found > most {
            return Ok(false);
        }
        let place = part.place;
        self.run(&format!(
            "INSERT OR IGNORE INTO found_artist
                 SELECT DISTINCT t.artist_id FROM found_place f CROSS JOIN track t ON {place} = f.pos;
             INSERT OR IGNORE INTO found_album
                 SELECT DISTINCT t.album_id FROM found_place f CROSS JOIN track t ON {place} = f.pos;",
        ))?;
        self.narrowed.set(true);
        Ok(true)
    }

    /// A condition that keeps the rows of `table`, artists or albums by their `id`, to
    /// what a search found; nothing while the lists are whole.
    fn found(&self, table: &str, id: &str) -> String {
        if self.narrowed.get() {
            format!("AND {id} IN (SELECT id FROM {table})")
        } else {
            String::new()
        }
    }

    /// The artists of `source` whose name has `named` in it, as what follows `SELECT …
    /// FROM` with what it is asked with: all the music's, or those one source has a track
    /// of.
    pub(crate) fn artists_of(
        &self,
        source: Option<i64>,
        named: &str,
    ) -> Result<(String, Vec<Value>), String> {
        let found = self.found("found_artist", "a.id");
        let like = "a.name LIKE ? ESCAPE '\\'";
        Ok(match self.part(source)?.source {
            None => (
                format!("a.albums, a.tracks FROM artist a WHERE {like} {found}"),
                vec![Value::Text(having(named))],
            ),
            Some(source) => (
                format!(
                    "i.albums, i.tracks FROM source_artist i JOIN artist a ON a.id = i.artist
                     WHERE i.source = ? AND {like} {found}"
                ),
                vec![Value::Integer(source), Value::Text(having(named))],
            ),
        })
    }

    /// How many artists `source` has whose name has `named` in it; all of them for an
    /// empty `named`.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn artist_count(&self, source: Option<i64>, named: &str) -> Result<usize, String> {
        let (of, values) = self.artists_of(source, named)?;
        self.counted(&format!("SELECT count(*) FROM (SELECT {of})"), values)
    }

    /// The artists that the albums of `source` are by, in the alphabet, from row `from`:
    /// those whose name has `named` in it, all of them for an empty `named`. They count
    /// the albums and the tracks `source` has of them.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn artists(
        &self,
        source: Option<i64>,
        named: &str,
        from: usize,
        most: usize,
    ) -> Result<Vec<Group>, String> {
        let (of, values) = self.artists_of(source, named)?;
        // a source's artists come in the order of the list kept of them
        let order = if of.starts_with("i.") {
            "i.artist"
        } else {
            "a.id"
        };
        let sql = format!("SELECT a.id, a.name, '', 0, {of} ORDER BY {order} LIMIT ? OFFSET ?");
        self.groups(&sql, values, from, most)
    }

    /// The albums of `source`, by `artist` or by anyone, whose title has `named` in it,
    /// as [`Index::artists_of`] says the artists.
    pub(crate) fn albums_of(
        &self,
        (source, artist): (Option<i64>, Option<i64>),
        named: &str,
    ) -> Result<(String, Vec<Value>), String> {
        let found = self.found("found_album", "b.id");
        let like = "b.title LIKE ? ESCAPE '\\'";
        let (sql, mut values) = match self.part(source)?.source {
            None => {
                let by = if artist.is_some() {
                    "b.artist = ? AND"
                } else {
                    ""
                };
                let sql = format!(
                    "b.tracks FROM album b JOIN artist a ON a.id = b.artist
                     WHERE {by} {like} {found}"
                );
                (sql, vec![])
            }
            Some(source) => {
                let by = if artist.is_some() {
                    "i.artist = ? AND"
                } else {
                    ""
                };
                let sql = format!(
                    "i.tracks FROM source_album i JOIN album b ON b.id = i.album
                     JOIN artist a ON a.id = b.artist
                     WHERE i.source = ? AND {by} {like} {found}"
                );
                (sql, vec![Value::Integer(source)])
            }
        };
        values.extend(artist.map(Value::Integer));
        values.push(Value::Text(having(named)));
        Ok((sql, values))
    }

    /// How many albums `source` has, by `artist` or by anyone, whose title has `named`
    /// in it.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn album_count(
        &self,
        source: Option<i64>,
        artist: Option<i64>,
        named: &str,
    ) -> Result<usize, String> {
        let (of, values) = self.albums_of((source, artist), named)?;
        self.counted(&format!("SELECT count(*) FROM (SELECT {of})"), values)
    }

    /// The albums of `source`, by `artist` or by anyone, whose title has `named` in it,
    /// from row `from`: an artist's by year, artists in the alphabet. They count the
    /// tracks `source` has of them.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn albums(
        &self,
        source: Option<i64>,
        artist: Option<i64>,
        named: &str,
        from: usize,
        most: usize,
    ) -> Result<Vec<Group>, String> {
        let (of, values) = self.albums_of((source, artist), named)?;
        // albums are numbered artist after artist, which is how a source's list has them
        let order = if of.starts_with("i.") {
            "i.artist, i.album"
        } else {
            "b.id"
        };
        let sql = format!(
            "SELECT b.id, b.title, a.name, b.year, 0, {of} ORDER BY {order} LIMIT ? OFFSET ?"
        );
        self.groups(&sql, values, from, most)
    }

    /// Where the artist called `name` is listed by a catalog ([`scan::Job::artists`]):
    /// the catalog's row and the artist's id there, the catalogs in their order. Those
    /// of `source` alone, or with `None` of every catalog.
    ///
    /// # Errors
    /// Says why the file could not be read.
    ///
    /// [`scan::Job::artists`]: crate::scan::Job::artists
    pub fn lent(&self, source: Option<i64>, name: &str) -> Result<Vec<(i64, String)>, String> {
        let sql = "SELECT l.source, l.there FROM lent l JOIN source s ON s.id = l.source
                   WHERE l.name = ?1 AND (?2 IS NULL OR l.source = ?2) ORDER BY s.rank";
        let mut asked = self.db.prepare_cached(sql).map_err(said)?;
        let rows = asked
            .query_map(rusqlite::params![name, source], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .map_err(said)?;
        rows.collect::<Result<_, _>>().map_err(said)
    }

    /// How many folders hold tracks whose path has `named` in it.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn folder_count(&self, named: &str) -> Result<usize, String> {
        let sql = "SELECT count(*) FROM folder f WHERE f.path LIKE ? ESCAPE '\\'
                   AND EXISTS (SELECT 1 FROM track t WHERE t.source = 0 AND t.folder = f.id)";
        self.counted(sql, vec![Value::Text(having(named))])
    }

    /// The folders that hold tracks, by their paths in the alphabet, from row `from`: each
    /// with its path as its name and how many tracks are in it.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn folders(&self, named: &str, from: usize, most: usize) -> Result<Vec<Group>, String> {
        let sql = "SELECT f.id, f.path, '', 0, 0,
                          (SELECT count(*) FROM track t WHERE t.source = 0 AND t.folder = f.id)
                   FROM folder f WHERE f.path LIKE ? ESCAPE '\\'
                   AND EXISTS (SELECT 1 FROM track t WHERE t.source = 0 AND t.folder = f.id)
                   ORDER BY f.path LIMIT ? OFFSET ?";
        self.groups(sql, vec![Value::Text(having(named))], from, most)
    }

    /// The genres of all the music, in the alphabet, from row `from`.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn genres(&self, from: usize, most: usize) -> Result<Vec<Group>, String> {
        let sql = "SELECT id, name, '', 0, 0, tracks FROM genre WHERE tracks > 0
                   ORDER BY id LIMIT ? OFFSET ?";
        self.groups(sql, vec![], from, most)
    }

    /// How many genres all the music has.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn genre_count(&self) -> Result<usize, String> {
        self.counted("SELECT count(*) FROM genre WHERE tracks > 0", vec![])
    }

    /// The catalogs the index has, in their order: each with its row as its id, for
    /// [`View::within`], its key and how many tracks it has. The listener's files are not
    /// among them.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn catalogs(&self) -> Result<Vec<Group>, String> {
        let sql = "SELECT s.id, s.name, s.key, 0, 0,
                          (SELECT count(*) FROM track t WHERE t.source = s.id)
                   FROM source s ORDER BY s.rank LIMIT ? OFFSET ?";
        self.groups(sql, vec![], 0, usize::MAX >> 1)
    }

    pub(crate) fn counted(&self, sql: &str, values: Vec<Value>) -> Result<usize, String> {
        let mut asked = self.db.prepare_cached(sql).map_err(said)?;
        let count: i64 = asked
            .query_row(params_from_iter(values), |row| row.get(0))
            .map_err(said)?;
        Ok(count.max(0) as usize)
    }

    /// The groups `sql` finds, asked with `values` and then how many and from where.
    pub(crate) fn groups(
        &self,
        sql: &str,
        mut values: Vec<Value>,
        from: usize,
        most: usize,
    ) -> Result<Vec<Group>, String> {
        values.extend([Value::Integer(most as i64), Value::Integer(from as i64)]);
        let mut asked = self.db.prepare_cached(sql).map_err(said)?;
        let rows = asked
            .query_map(params_from_iter(values), |row| {
                Ok(Group {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    by: row.get(2)?,
                    year: row.get(3)?,
                    albums: row.get(4)?,
                    tracks: row.get(5)?,
                })
            })
            .map_err(said)?;
        rows.collect::<Result<_, _>>().map_err(said)
    }
}

/// What a name has to be like to have `named` in it, whatever `named` holds.
fn having(named: &str) -> String {
    let mut like = String::from("%");
    for c in named.chars() {
        if matches!(c, '%' | '_' | '\\') {
            like.push('\\');
        }
        like.push(c);
    }
    like.push('%');
    like
}
