// SPDX-License-Identifier: GPL-3.0-or-later

//! The index's file: its tables, and what a scan writes into them.

use std::cell::Cell;
use std::path::Path;
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension};

use crate::{said, Read};

/// The tables' version, kept in the file. A file of another version is emptied and filled
/// again by the next scan.
const VERSION: i32 = 2;

/// The tables. A track of a file is known by its folder and its name there. `album_by`, the three ids and `pos` are worked out after a scan
/// (`order.rs`): who the album is by, the track's artist, album and genre as rows of
/// their tables, and its place in the library's order. `search` files a track's words
/// under that place.
const TABLES: &str = "
CREATE TABLE folder (
    id INTEGER PRIMARY KEY,
    path TEXT NOT NULL UNIQUE,
    root INTEGER NOT NULL
);
CREATE TABLE track (
    id INTEGER PRIMARY KEY,
    source INTEGER NOT NULL DEFAULT 0,
    folder INTEGER NOT NULL DEFAULT 0,
    name TEXT NOT NULL,
    file_time INTEGER NOT NULL DEFAULT 0,
    file_size INTEGER NOT NULL DEFAULT 0,
    title TEXT NOT NULL DEFAULT '' COLLATE NOCASE,
    artist TEXT NOT NULL DEFAULT '' COLLATE NOCASE,
    album TEXT NOT NULL DEFAULT '' COLLATE NOCASE,
    album_artist TEXT NOT NULL DEFAULT '' COLLATE NOCASE,
    genre TEXT NOT NULL DEFAULT '' COLLATE NOCASE,
    year INTEGER NOT NULL DEFAULT 0,
    track INTEGER NOT NULL DEFAULT 0,
    disc INTEGER NOT NULL DEFAULT 0,
    length_ms INTEGER NOT NULL DEFAULT 0,
    added INTEGER NOT NULL DEFAULT 0,
    plays INTEGER NOT NULL DEFAULT 0,
    last_played INTEGER NOT NULL DEFAULT 0,
    album_by TEXT NOT NULL DEFAULT '' COLLATE NOCASE,
    artist_id INTEGER NOT NULL DEFAULT 0,
    album_id INTEGER NOT NULL DEFAULT 0,
    genre_id INTEGER NOT NULL DEFAULT 0,
    pos INTEGER,
    UNIQUE (source, folder, name)
);
CREATE INDEX track_pos ON track (pos, artist_id, album_id);
CREATE INDEX track_artist ON track (artist_id, pos);
CREATE INDEX track_album ON track (album_id, pos);
CREATE INDEX track_genre ON track (genre_id, pos);
CREATE INDEX track_title ON track (title);
CREATE INDEX track_added ON track (added);
CREATE INDEX track_plays ON track (plays);
CREATE INDEX track_last ON track (last_played);
CREATE TABLE artist (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
    albums INTEGER NOT NULL,
    tracks INTEGER NOT NULL
);
CREATE TABLE album (
    id INTEGER PRIMARY KEY,
    artist INTEGER NOT NULL,
    title TEXT NOT NULL COLLATE NOCASE,
    year INTEGER NOT NULL,
    tracks INTEGER NOT NULL,
    length_ms INTEGER NOT NULL,
    UNIQUE (artist, title)
);
CREATE TABLE genre (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
    tracks INTEGER NOT NULL
);
CREATE VIRTUAL TABLE search USING fts5 (
    title, artist, album,
    content = '',
    tokenize = 'unicode61 remove_diacritics 2',
    prefix = '1 2 3'
);
CREATE TABLE said (
    name TEXT PRIMARY KEY,
    value INTEGER NOT NULL
);
INSERT INTO said VALUES ('generation', 0);
";

/// What goes when a file of another version is emptied.
const GONE: &str = "
DROP TABLE IF EXISTS search;
DROP TABLE IF EXISTS track;
DROP TABLE IF EXISTS folder;
DROP TABLE IF EXISTS artist;
DROP TABLE IF EXISTS album;
DROP TABLE IF EXISTS genre;
DROP TABLE IF EXISTS said;
";

/// The Media Library's index: one file, or for a test none.
pub struct Index {
    pub(crate) db: Connection,
    /// Whether the lists of artists and albums are narrowed to what a search found
    /// ([`Index::narrow`]).
    pub(crate) narrowed: Cell<bool>,
}

/// A file a folder of the index holds, as the last scan left it.
pub(crate) struct Known {
    pub(crate) id: i64,
    pub(crate) time: i64,
    pub(crate) size: i64,
}

impl Index {
    /// The index in `file`, made when there is none. Another [`Index`] of the same file
    /// may be open, also on another thread: one that scans and one that is asked.
    ///
    /// # Errors
    /// Says why the file could not be opened or made.
    pub fn open(file: &Path) -> Result<Index, String> {
        let db = Connection::open(file).map_err(said)?;
        // readers do not wait for the one that writes, and what is written is safe from a
        // crash of the app, if not from one of the whole machine in the same second
        db.pragma_update(None, "journal_mode", "WAL")
            .map_err(said)?;
        db.pragma_update(None, "synchronous", "NORMAL")
            .map_err(said)?;
        Index::made(db)
    }

    /// An index kept nowhere, for a test or a look around.
    ///
    /// # Errors
    /// Says why SQLite could not make it.
    pub fn in_memory() -> Result<Index, String> {
        Index::made(Connection::open_in_memory().map_err(said)?)
    }

    fn made(db: Connection) -> Result<Index, String> {
        // four megabytes of the file kept in memory, however large the file
        db.pragma_update(None, "cache_size", -4000).map_err(said)?;
        db.busy_timeout(Duration::from_millis(100)).map_err(said)?;
        let version: i32 = db
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(said)?;
        if version != VERSION {
            let fresh = format!(
                "BEGIN IMMEDIATE; {GONE} {TABLES} PRAGMA user_version = {VERSION}; COMMIT;"
            );
            db.execute_batch(&fresh).map_err(said)?;
        }
        // what a search found, for this index alone and gone with it
        db.execute_batch(
            "CREATE TEMP TABLE found_artist (id INTEGER PRIMARY KEY);
             CREATE TEMP TABLE found_album (id INTEGER PRIMARY KEY);
             CREATE TEMP TABLE found_place (pos INTEGER PRIMARY KEY);",
        )
        .map_err(said)?;
        Ok(Index {
            db,
            narrowed: Cell::new(false),
        })
    }

    /// How long a change waits for another [`Index`] of the file that is writing, before
    /// it gives up: a tenth of a second unless told otherwise. A scan is patient, a
    /// window is not.
    ///
    /// # Errors
    /// Says why SQLite did not take it.
    pub fn set_patience(&self, patience: Duration) -> Result<(), String> {
        self.db.busy_timeout(patience).map_err(said)
    }

    /// A number that goes up whenever the places of the tracks were worked out again: what
    /// a window was told before then, an artist's or an album's id among it, may be
    /// another's now.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn generation(&self) -> Result<i64, String> {
        self.number("generation")
    }

    /// The song of the file `location` was played at `at`, in seconds since 1970: it
    /// counts one more play. False when the library has no such file.
    ///
    /// # Errors
    /// Says why it was not written: another [`Index`] of the file is writing, as a rule,
    /// and it can be said again later.
    pub fn played(&self, location: &Path, at: i64) -> Result<bool, String> {
        let (Some(folder), Some(name)) = (location.parent(), location.file_name()) else {
            return Ok(false);
        };
        let changed = self
            .db
            .execute(
                "UPDATE track SET plays = plays + 1, last_played = ?3
                 WHERE source = 0 AND name = ?2
                   AND folder = (SELECT id FROM folder WHERE path = ?1)",
                params![folder.to_string_lossy(), name.to_string_lossy(), at],
            )
            .map_err(said)?;
        Ok(changed > 0)
    }

    pub(crate) fn number(&self, name: &str) -> Result<i64, String> {
        self.db
            .query_row("SELECT value FROM said WHERE name = ?1", [name], |row| {
                row.get(0)
            })
            .map_err(said)
    }

    pub(crate) fn set_number(&self, name: &str, value: i64) -> Result<(), String> {
        self.db
            .execute(
                "UPDATE said SET value = ?2 WHERE name = ?1",
                params![name, value],
            )
            .map(|_| ())
            .map_err(said)
    }

    /// Runs `sql`, statements that take nothing and give nothing.
    pub(crate) fn run(&self, sql: &str) -> Result<(), String> {
        self.db.execute_batch(sql).map_err(said)
    }

    /// The row of the folder `path`, made when there is none; `root` is the row of the
    /// folder the listener picked that it lies in, 0 for such a folder itself.
    pub(crate) fn folder(&self, path: &str, root: i64) -> Result<i64, String> {
        let found = self
            .db
            .query_row("SELECT id FROM folder WHERE path = ?1", [path], |row| {
                row.get(0)
            })
            .optional()
            .map_err(said)?;
        if let Some(id) = found {
            return Ok(id);
        }
        self.db
            .execute(
                "INSERT INTO folder (path, root) VALUES (?1, ?2)",
                params![path, root],
            )
            .map_err(said)?;
        let id = self.db.last_insert_rowid();
        if root == 0 {
            // a folder the listener picked is its own root
            self.db
                .execute("UPDATE folder SET root = id WHERE id = ?1", [id])
                .map_err(said)?;
        }
        Ok(id)
    }

    /// The files of `folder` the index has, by their names.
    pub(crate) fn known(&self, folder: i64) -> Result<Vec<(String, Known)>, String> {
        let mut asked = self
            .db
            .prepare_cached(
                "SELECT name, id, file_time, file_size FROM track WHERE source = 0 AND folder = ?1",
            )
            .map_err(said)?;
        let rows = asked
            .query_map([folder], |row| {
                let known = Known {
                    id: row.get(1)?,
                    time: row.get(2)?,
                    size: row.get(3)?,
                };
                Ok((row.get(0)?, known))
            })
            .map_err(said)?;
        rows.collect::<Result<_, _>>().map_err(said)
    }

    /// Files the file `name` of `folder` as `read` has it, new or again: a file the index
    /// had keeps when it was added and how often it was played.
    pub(crate) fn put(
        &self,
        (folder, name): (i64, &str),
        (time, size): (i64, i64),
        read: &Read,
        now: i64,
    ) -> Result<(), String> {
        let mut put = self
            .db
            .prepare_cached(
                "INSERT INTO track (folder, name, file_time, file_size, title, artist, album,
                    album_artist, genre, year, track, disc, length_ms, added)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
                 ON CONFLICT (source, folder, name) DO UPDATE SET
                    file_time = ?3, file_size = ?4, title = ?5, artist = ?6, album = ?7,
                    album_artist = ?8, genre = ?9, year = ?10, track = ?11, disc = ?12,
                    length_ms = ?13",
            )
            .map_err(said)?;
        put.execute(params![
            folder,
            name,
            time,
            size,
            read.title,
            read.artist,
            read.album,
            read.album_artist,
            read.genre,
            read.year,
            read.track,
            read.disc,
            read.length_ms,
            now
        ])
        .map(|_| ())
        .map_err(said)
    }

    /// Takes the tracks `ids` out: their files are gone.
    pub(crate) fn forget(&self, ids: &[i64]) -> Result<(), String> {
        let mut gone = self
            .db
            .prepare_cached("DELETE FROM track WHERE id = ?1")
            .map_err(said)?;
        for id in ids {
            gone.execute([id]).map_err(said)?;
        }
        Ok(())
    }

    /// The folders the index has under the root `root`, that root among them: each row
    /// with its path.
    pub(crate) fn folders_of(&self, root: i64) -> Result<Vec<(i64, String)>, String> {
        let mut asked = self
            .db
            .prepare_cached("SELECT id, path FROM folder WHERE root = ?1")
            .map_err(said)?;
        let rows = asked
            .query_map([root], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(said)?;
        rows.collect::<Result<_, _>>().map_err(said)
    }

    /// Takes the folder `folder` out with the tracks in it; how many tracks went.
    pub(crate) fn forget_folder(&self, folder: i64) -> Result<usize, String> {
        let gone = self
            .db
            .execute(
                "DELETE FROM track WHERE source = 0 AND folder = ?1",
                [folder],
            )
            .map_err(said)?;
        self.db
            .execute("DELETE FROM folder WHERE id = ?1", [folder])
            .map_err(said)?;
        Ok(gone)
    }

    /// The folders the listener picked that the index has, by their paths.
    pub(crate) fn roots(&self) -> Result<Vec<(i64, String)>, String> {
        let mut asked = self
            .db
            .prepare_cached("SELECT id, path FROM folder WHERE root = id")
            .map_err(said)?;
        let rows = asked
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(said)?;
        rows.collect::<Result<_, _>>().map_err(said)
    }
}
