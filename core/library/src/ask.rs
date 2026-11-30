// SPDX-License-Identifier: GPL-3.0-or-later

//! What a window asks the index: how many rows a view has, and a page of them.

use std::path::Path;

use rusqlite::types::Value;
use rusqlite::{params_from_iter, Row};

use crate::{said, Index};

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
}

impl View {
    /// The tracks of `scope` in the library's order, not searched.
    pub fn of(scope: Scope) -> View {
        View {
            scope,
            search: String::new(),
            sort: Sort::Library,
            turned: false,
        }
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
    /// The file, to play it.
    pub location: String,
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

/// An artist, an album or a genre as a list shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Group {
    /// Its id, for a [`Scope`]. It is good until the index's
    /// [generation](Index::generation) changes.
    pub id: i64,
    /// Its name; empty for the tracks that name none.
    pub name: String,
    /// Who an album is by; empty for an artist and a genre.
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
    t.track, t.length_ms, t.plays FROM track t LEFT JOIN folder f ON f.id = t.folder";

fn track(row: &Row) -> rusqlite::Result<Track> {
    let folder: Option<String> = row.get(1)?;
    let name: String = row.get(2)?;
    let location = match folder {
        Some(folder) => Path::new(&folder)
            .join(&name)
            .to_string_lossy()
            .into_owned(),
        None => name,
    };
    Ok(Track {
        id: row.get(0)?,
        location,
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
    typed
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| format!("\"{word}\"*"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// A view as conditions on `track t` with what they are asked with: the scope, and the
/// search as the places it finds.
fn conditions(view: &View) -> (Vec<String>, Vec<Value>) {
    let (mut conditions, mut values) = (Vec::new(), Vec::new());
    let scope = match view.scope {
        Scope::All => None,
        Scope::Artist(id) => Some(("t.artist_id = ?", Some(id))),
        Scope::Album(id) => Some(("t.album_id = ?", Some(id))),
        Scope::Genre(id) => Some(("t.genre_id = ?", Some(id))),
        Scope::Folder(id) => Some(("t.source = 0 AND t.folder = ?", Some(id))),
        Scope::Played => Some(("t.plays > 0", None)),
        Scope::Unplayed => Some(("t.plays = 0", None)),
    };
    if let Some((condition, id)) = scope {
        conditions.push(condition.to_string());
        values.extend(id.map(Value::Integer));
    }
    let words = words(&view.search);
    if !words.is_empty() {
        conditions.push("t.pos IN (SELECT rowid FROM search WHERE search MATCH ?)".to_string());
        values.push(Value::Text(words));
    }
    (conditions, values)
}

fn order(view: &View) -> String {
    let by = match view.sort {
        Sort::Library => "t.pos",
        Sort::Title => "t.title",
        Sort::Year => "t.year",
        Sort::Length => "t.length_ms",
        Sort::Added => "t.added",
        Sort::Plays => "t.plays",
        Sort::LastPlayed => "t.last_played",
    };
    let way = if view.turned { "DESC" } else { "ASC" };
    // tracks that are the same in what is sorted by keep the library's order
    match view.sort {
        Sort::Library => format!("ORDER BY t.pos {way}"),
        _ => format!("ORDER BY {by} {way}, t.pos"),
    }
}

impl Index {
    /// How many tracks `view` has.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn count(&self, view: &View) -> Result<usize, String> {
        let words = words(&view.search);
        let (sql, values) = match (view.scope, words.is_empty()) {
            // the tracks that have a place: the highest place there is
            (Scope::All, true) => ("SELECT ifnull(max(pos), 0) FROM track".to_string(), vec![]),
            (Scope::All, false) => (
                "SELECT count(*) FROM search WHERE search MATCH ?".to_string(),
                vec![Value::Text(words)],
            ),
            _ => {
                let (conditions, values) = conditions(view);
                let sql = format!(
                    "SELECT count(*) FROM track t WHERE t.pos NOT NULL AND {}",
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
        let words = words(&view.search);
        let plain = view.sort == Sort::Library && !view.turned && view.scope == Scope::All;
        let (sql, values) = if plain && words.is_empty() {
            // the rows are the places themselves
            let sql = format!("{TRACK} WHERE t.pos > ? AND t.pos <= ? ORDER BY t.pos");
            (sql, vec![Value::Integer(from), Value::Integer(from + most)])
        } else if plain {
            // what a search finds comes in the order of the places it is filed under
            let sql = format!(
                "{TRACK} WHERE t.pos IN (SELECT rowid FROM search WHERE search MATCH ?
                 ORDER BY rowid LIMIT ? OFFSET ?) ORDER BY t.pos"
            );
            let values = vec![
                Value::Text(words),
                Value::Integer(most),
                Value::Integer(from),
            ];
            (sql, values)
        } else {
            let (mut conditions, mut values) = conditions(view);
            conditions.push("t.pos NOT NULL".to_string());
            let sql = format!(
                "{TRACK} WHERE {} {} LIMIT ? OFFSET ?",
                conditions.join(" AND "),
                order(view)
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

    /// Narrows the lists of artists and albums to those with a track that `typed` finds,
    /// as [`View::searched`] finds tracks, until it is called again. With nothing typed
    /// the lists are whole again; and they stay whole when more than `most` tracks are
    /// found, where narrowing would take long and leave most of the lists anyway. True
    /// when the lists are narrowed now.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn narrow(&self, typed: &str, most: usize) -> Result<bool, String> {
        self.narrowed.set(false);
        self.run("DELETE FROM found_artist; DELETE FROM found_album; DELETE FROM found_place;")?;
        let words = words(typed);
        if words.is_empty() {
            return Ok(false);
        }
        // the search is asked once: the places it finds, one more than are worth it at most
        let found = self
            .db
            .execute(
                "INSERT INTO found_place SELECT rowid FROM search WHERE search MATCH ? LIMIT ?",
                rusqlite::params![words, most as i64 + 1],
            )
            .map_err(said)?;
        if found > most {
            return Ok(false);
        }
        self.run(
            "INSERT OR IGNORE INTO found_artist
                 SELECT DISTINCT t.artist_id FROM found_place f CROSS JOIN track t ON t.pos = f.pos;
             INSERT OR IGNORE INTO found_album
                 SELECT DISTINCT t.album_id FROM found_place f CROSS JOIN track t ON t.pos = f.pos;",
        )?;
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

    /// How many artists there are whose name has `named` in it; all of them for an empty
    /// `named`.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn artist_count(&self, named: &str) -> Result<usize, String> {
        self.group_count("artist", "name", None, named)
    }

    /// The artists that albums are by, in the alphabet, from row `from`: those whose name
    /// has `named` in it, all of them for an empty `named`.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn artists(&self, named: &str, from: usize, most: usize) -> Result<Vec<Group>, String> {
        let sql = format!(
            "SELECT id, name, '', 0, albums, tracks FROM artist
             WHERE name LIKE ? ESCAPE '\\' {} ORDER BY id LIMIT ? OFFSET ?",
            self.found("found_artist", "id")
        );
        self.groups(&sql, None, named, from, most)
    }

    /// How many albums there are, by `artist` or by anyone, whose title has `named` in
    /// it.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn album_count(&self, artist: Option<i64>, named: &str) -> Result<usize, String> {
        self.group_count("album", "title", artist, named)
    }

    /// The albums by `artist`, or by anyone, whose title has `named` in it, from row
    /// `from`: an artist's by year, artists in the alphabet.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn albums(
        &self,
        artist: Option<i64>,
        named: &str,
        from: usize,
        most: usize,
    ) -> Result<Vec<Group>, String> {
        let of = if artist.is_some() {
            "b.artist = ? AND"
        } else {
            ""
        };
        let sql = format!(
            "SELECT b.id, b.title, a.name, b.year, 0, b.tracks
             FROM album b JOIN artist a ON a.id = b.artist
             WHERE {of} b.title LIKE ? ESCAPE '\\' {} ORDER BY b.id LIMIT ? OFFSET ?",
            self.found("found_album", "b.id")
        );
        self.groups(&sql, artist, named, from, most)
    }

    /// How many folders hold tracks whose path has `named` in it.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn folder_count(&self, named: &str) -> Result<usize, String> {
        let sql = "SELECT count(*) FROM folder f WHERE f.path LIKE ? ESCAPE '\\'
                   AND EXISTS (SELECT 1 FROM track t WHERE t.source = 0 AND t.folder = f.id)";
        let mut asked = self.db.prepare_cached(sql).map_err(said)?;
        let count: i64 = asked
            .query_row([having(named)], |row| row.get(0))
            .map_err(said)?;
        Ok(count.max(0) as usize)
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
        self.groups(sql, None, named, from, most)
    }

    /// The genres, in the alphabet, from row `from`.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn genres(&self, from: usize, most: usize) -> Result<Vec<Group>, String> {
        let sql = "SELECT id, name, '', 0, 0, tracks FROM genre
                   WHERE name LIKE ? ESCAPE '\\' ORDER BY id LIMIT ? OFFSET ?";
        self.groups(sql, None, "", from, most)
    }

    /// How many genres there are.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn genre_count(&self) -> Result<usize, String> {
        self.group_count("genre", "name", None, "")
    }

    fn group_count(
        &self,
        table: &str,
        name: &str,
        artist: Option<i64>,
        named: &str,
    ) -> Result<usize, String> {
        let mut values = Vec::new();
        let of = artist.map_or("", |id| {
            values.push(Value::Integer(id));
            "artist = ? AND"
        });
        values.push(Value::Text(having(named)));
        let found = match table {
            "artist" => self.found("found_artist", "id"),
            "album" => self.found("found_album", "id"),
            _ => String::new(),
        };
        let sql =
            format!("SELECT count(*) FROM {table} WHERE {of} {name} LIKE ? ESCAPE '\\' {found}");
        let mut asked = self.db.prepare_cached(&sql).map_err(said)?;
        let count: i64 = asked
            .query_row(params_from_iter(values), |row| row.get(0))
            .map_err(said)?;
        Ok(count.max(0) as usize)
    }

    fn groups(
        &self,
        sql: &str,
        of: Option<i64>,
        named: &str,
        from: usize,
        most: usize,
    ) -> Result<Vec<Group>, String> {
        let mut values: Vec<Value> = of.into_iter().map(Value::Integer).collect();
        values.push(Value::Text(having(named)));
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
