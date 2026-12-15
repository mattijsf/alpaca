// SPDX-License-Identifier: GPL-3.0-or-later

//! What a window asks the index: how many rows a view has, and a page of them.

use std::path::Path;

use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Row};

use crate::kept::by_place;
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
    /// The tracks on the albums by an artist or performed by them, by the artist's id.
    Artist(i64),
    /// The tracks of an album, by its id.
    Album(i64),
    /// The tracks of an album that belong to an artist (as album artist or track artist).
    ArtistAlbum(i64, i64),
    /// The tracks of a genre, by its id.
    Genre(i64),
    /// The tracks of an album that belong to a genre.
    GenreAlbum(i64, i64),
    /// The tracks in a folder, by the folder's id.
    Folder(i64),
    /// The tracks that were played at least once.
    Played,
    /// The tracks that were never played.
    Unplayed,
    /// The tracks that have a listener rating above 0.
    Rated,
}

/// The order a view's tracks come in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    /// The library's own: by album artist, album, disc and number.
    Library,
    /// By title.
    Title,
    /// By who plays them.
    Artist,
    /// By the title of the album they are on.
    Album,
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
    /// By listener rating.
    Rating,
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
    /// Listener rating on a `0..=100` scale (`0` = unrated).
    pub rating: u8,
    /// The album it is on, by the album's id; 0 for a track the index does not hold.
    pub album_id: i64,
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
    t.track, t.length_ms, t.plays, t.source, s.place, t.album_id, t.rating FROM track t
    LEFT JOIN folder f ON f.id = t.folder LEFT JOIN source s ON s.id = t.source";

pub(crate) fn track(row: &Row) -> rusqlite::Result<Track> {
    let folder: Option<String> = row.get(1)?;
    let name: String = row.get(2)?;
    let place: Option<String> = row.get(12)?;
    let location = match (place, folder) {
        (Some(place), _) => place + &name,
        (None, Some(folder)) => Path::new(&folder)
            .join(&name)
            .to_string_lossy()
            .into_owned(),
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
        rating: row.get::<_, i64>(14)?.clamp(0, 100) as u8,
        album_id: row.get(13)?,
    })
}

/// What is typed as a question of the search index: every word has to start a word of the
/// track. Empty for nothing to search for.
pub(crate) fn words(typed: &str) -> String {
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
pub(crate) struct Part {
    /// The column with the place.
    pub(crate) place: &'static str,
    /// The source, for one alone.
    pub(crate) source: Option<i64>,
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
pub(crate) fn conditions(view: &View, part: Part) -> (Vec<String>, Vec<Value>) {
    let (mut conditions, mut values) = (Vec::new(), Vec::new());
    match view.scope {
        Scope::All => {}
        Scope::Artist(id) => {
            conditions.push("(t.artist_id = ? OR t.track_artist_id = ?)".to_string());
            values.push(Value::Integer(id));
            values.push(Value::Integer(id));
        }
        Scope::Album(id) => {
            conditions.push("t.album_id = ?".to_string());
            values.push(Value::Integer(id));
        }
        Scope::ArtistAlbum(artist, album) => {
            conditions
                .push("t.album_id = ? AND (t.artist_id = ? OR t.track_artist_id = ?)".to_string());
            values.push(Value::Integer(album));
            values.push(Value::Integer(artist));
            values.push(Value::Integer(artist));
        }
        Scope::Genre(id) => {
            conditions.push("t.genre_id = ?".to_string());
            values.push(Value::Integer(id));
        }
        Scope::GenreAlbum(genre, album) => {
            conditions.push("t.album_id = ? AND t.genre_id = ?".to_string());
            values.push(Value::Integer(album));
            values.push(Value::Integer(genre));
        }
        Scope::Folder(id) => {
            conditions.push("t.folder = ?".to_string());
            values.push(Value::Integer(id));
        }
        // every track is looked at for these: the index of the plays would be the
        // longer way round
        Scope::Played => conditions.push("+t.plays > 0".to_string()),
        Scope::Unplayed => conditions.push("+t.plays = 0".to_string()),
        Scope::Rated => conditions.push("+t.rating > 0".to_string()),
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

pub(crate) fn order(view: &View, place: &str) -> String {
    // sorted from the tracks themselves, not by way of an index of the column: that
    // reads the tracks one here, one there, and takes twice as long
    let by = match view.sort {
        Sort::Library => place,
        Sort::Title => "+t.title",
        Sort::Artist => "+t.artist",
        Sort::Album => "+t.album",
        Sort::Year => "+t.year",
        Sort::Length => "+t.length_ms",
        Sort::Added => "+t.added",
        Sort::Plays => "+t.plays",
        Sort::LastPlayed => "+t.last_played",
        Sort::Rating => "+t.rating",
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
    pub(crate) fn part(&self, source: Option<i64>) -> Result<Part, String> {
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

    /// How long the tracks of `view` are together, in milliseconds: for a view of few
    /// tracks, as an album's, since every one of them is looked at.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn length_ms(&self, view: &View) -> Result<i64, String> {
        let (conditions, values) = conditions(view, self.part(view.source)?);
        let sql = format!(
            "SELECT ifnull(sum(t.length_ms), 0) FROM track t WHERE {}",
            conditions.join(" AND ")
        );
        let mut asked = self.db.prepare_cached(&sql).map_err(said)?;
        asked
            .query_row(params_from_iter(values), |row| row.get(0))
            .map_err(said)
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

    /// The tracks at `locations` that the index holds, files and catalogs' tracks alike,
    /// each once: a source's in its order, the sources one after the other.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn at(&self, locations: &[String]) -> Result<Vec<Track>, String> {
        self.run("DELETE FROM sought")?;
        // a file by its folder and its name there, a catalog's track by what follows
        // the catalog's place
        let mut seek = self
            .db
            .prepare_cached(
                "INSERT OR IGNORE INTO sought
                 SELECT t.id FROM track t
                 WHERE t.source = 0 AND t.name = ?2
                   AND t.folder = (SELECT id FROM folder WHERE path = ?1)
                 UNION ALL
                 SELECT t.id FROM track t
                 WHERE t.source <> 0 AND (t.source, t.name) IN (
                    SELECT s.id, substr(?3, length(s.place) + 1) FROM source s
                    WHERE substr(?3, 1, length(s.place)) = s.place)",
            )
            .map_err(said)?;
        for location in locations {
            let path = Path::new(location);
            let part = |part: Option<&std::ffi::OsStr>| {
                part.map(|part| part.to_string_lossy().into_owned())
                    .unwrap_or_default()
            };
            let folder = part(path.parent().map(Path::as_os_str));
            seek.execute(params![folder, part(path.file_name()), location])
                .map_err(said)?;
        }
        let sql =
            format!("{TRACK} JOIN sought o ON o.id = t.id ORDER BY ifnull(t.spot, t.pos), t.id");
        let mut asked = self.db.prepare_cached(&sql).map_err(said)?;
        let rows = asked.query_map([], track).map_err(said)?;
        rows.collect::<Result<_, _>>().map_err(said)
    }

    /// An artist a catalog lists is among the artists found when every word typed starts
    /// a word of its name, whether or not a track of it is found.
    ///
    /// The lists of genres and of folders are narrowed likewise.
    ///
    /// Narrows the lists of artists and albums to those with a track that `typed` finds
    /// in `source`, as [`View::searched`] finds tracks, until it is called again. With
    /// nothing typed the lists are whole again; and they stay whole when more than `most`
    /// tracks are found, where narrowing would take long and leave most of the lists
    /// anyway. True when the lists are narrowed now.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn narrow(&self, source: Option<i64>, typed: &str, most: usize) -> Result<bool, String> {
        // the lists are others than they were when they were narrowed, or are now
        if self.narrowed.replace(false) {
            self.narrows.set(self.narrows.get() + 1);
        }
        self.run(
            "DELETE FROM found_artist; DELETE FROM found_album; DELETE FROM found_artist_album;
             DELETE FROM found_place; DELETE FROM found_genre; DELETE FROM found_folder;
             DELETE FROM found_of;",
        )?;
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
        // each track found is looked at once: what it is of, then each list from that
        self.run(&format!(
            "INSERT INTO found_of
                 SELECT t.artist_id, t.track_artist_id, t.album_id, t.genre_id,
                        CASE WHEN t.folder > 0 THEN t.folder END
                 FROM found_place f CROSS JOIN track t ON {place} = f.pos;
             INSERT INTO found_artist_album (artist, album, tracks)
                 SELECT artist, album, count(*)
                 FROM (SELECT artist, album FROM found_of
                       UNION ALL
                       SELECT track_artist AS artist, album FROM found_of
                       WHERE track_artist > 0)
                 GROUP BY artist, album;
             INSERT INTO found_artist (id, albums, tracks)
                 SELECT artist, count(*), sum(tracks)
                 FROM found_artist_album
                 GROUP BY artist;
             INSERT INTO found_album (id, tracks)
                 SELECT album, count(*) FROM found_of GROUP BY album;
             INSERT INTO found_genre (id, tracks)
                 SELECT genre, count(*) FROM found_of GROUP BY genre;
             INSERT INTO found_folder (id, tracks)
                 SELECT folder, count(*) FROM found_of
                 WHERE folder NOT NULL GROUP BY folder;",
        ))?;
        // an artist a catalog lists is found by its name, also with no track to find
        // it by: every word typed starts a word of the name, as it would of a track
        let named = typed.split(|c: char| !c.is_alphanumeric());
        let named: Vec<String> = named
            .filter(|word| !word.is_empty())
            .map(|word| having(word)[1..].to_string())
            .collect();
        if !named.is_empty() {
            let starts = "(l.name LIKE ? ESCAPE '\\' OR l.name LIKE ? ESCAPE '\\')";
            let likes = vec![starts; named.len()].join(" AND ");
            let listed = format!(
                "INSERT OR IGNORE INTO found_artist (id, albums, tracks)
                     SELECT a.id, 0, 0 FROM lent l JOIN artist a ON a.name = l.name
                     WHERE (?1 IS NULL OR l.source = ?1) AND {likes}"
            );
            // the name's first word, or one after a space
            let pairs = named.iter().flat_map(|start| {
                [
                    Value::Text(start.clone()),
                    Value::Text(format!("% {start}")),
                ]
            });
            let of = part.source.map_or(Value::Null, Value::Integer);
            self.db
                .execute(&listed, params_from_iter(std::iter::once(of).chain(pairs)))
                .map_err(said)?;
        }
        self.narrowed.set(true);
        self.narrows.set(self.narrows.get() + 1);
        Ok(true)
    }
}

/// What a name has to be like to have `named` in it, whatever `named` holds.
pub(crate) fn having(named: &str) -> String {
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
