// SPDX-License-Identifier: GPL-3.0-or-later

//! The index's file: its tables, and what a scan writes into them.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension};

use crate::{said, Read};

/// The tables' version, kept in the file. A file of a version there is no way on from
/// is emptied and filled again by the next scan.
const VERSION: i32 = 8;

/// What makes a file of the version before this one's: its tracks and what was played
/// stay.
const FROM_3: &str = "ALTER TABLE source ADD COLUMN stamp TEXT NOT NULL DEFAULT '';";

/// The artists a catalog lists, whether or not a track of theirs is among its tracks:
/// each with the catalog's row and its id there.
const LENT: &str = "
CREATE TABLE lent (
    source INTEGER NOT NULL,
    there TEXT NOT NULL,
    name TEXT NOT NULL COLLATE NOCASE,
    PRIMARY KEY (source, there)
) WITHOUT ROWID;
CREATE INDEX lent_name ON lent (name);
";

/// What makes a file of version 4 this one's: a source's stamp of when its artists were
/// last listed, and the list of them. A list an older build left behind when it emptied
/// a newer file goes first: its rows are of sources that are no more.
const FROM_4: &str = "
DROP TABLE IF EXISTS lent;
ALTER TABLE source ADD COLUMN lent_stamp TEXT NOT NULL DEFAULT '';
";

/// What makes a file of version 5 this one's. Names are compared without their accents
/// from here on (`names.rs`), so what is sorted and found by a name is filed anew: the
/// artists, albums and genres, which are worked out from the tracks, are emptied for the
/// next scan to make again, and every index of the file is built again. The two indexes
/// of the tracks' places say the genre and the folder too, so that what a search finds
/// is told apart by them with no track read.
const FROM_5: &str = "
DELETE FROM artist; DELETE FROM album; DELETE FROM genre;
DELETE FROM source_artist; DELETE FROM source_album;
DROP INDEX track_pos; DROP INDEX track_spot;
CREATE INDEX track_pos ON track (pos, artist_id, album_id, genre_id, folder, source);
CREATE INDEX track_spot ON track (spot, artist_id, album_id, genre_id, folder, source);
REINDEX;
INSERT INTO said (name, value) VALUES ('unsettled', 1)
    ON CONFLICT (name) DO UPDATE SET value = 1;
";

/// What makes a file of version 6 this one's: individual track artists are listed
/// alongside album artists (e.g. both `Various Artists` and each performer on a
/// compilation). `track_artist_id` holds a track's own artist row when it differs from
/// `artist_id`, and `artist_album` maps each artist to every album they appear on.
const FROM_6: &str = "
ALTER TABLE track ADD COLUMN track_artist_id INTEGER NOT NULL DEFAULT 0;
DROP INDEX track_pos; DROP INDEX track_spot;
CREATE INDEX track_pos ON track (pos, artist_id, track_artist_id, album_id, genre_id, folder, source);
CREATE INDEX track_spot ON track (spot, artist_id, track_artist_id, album_id, genre_id, folder, source);
CREATE INDEX track_track_artist ON track (track_artist_id, pos) WHERE track_artist_id > 0;
CREATE TABLE artist_album (
    artist INTEGER NOT NULL,
    album INTEGER NOT NULL,
    tracks INTEGER NOT NULL,
    PRIMARY KEY (artist, album)
) WITHOUT ROWID;
INSERT INTO said (name, value) VALUES ('unsettled', 1)
    ON CONFLICT (name) DO UPDATE SET value = 1;
";

/// What makes a file of version 7 this one's: each track gains a listener rating (`0..=100`).
const FROM_7: &str = "
ALTER TABLE track ADD COLUMN rating INTEGER NOT NULL DEFAULT 0;
CREATE INDEX track_rating ON track (rating);
";

/// The tables. A track of a file is known by its folder and its name there, a track of a
/// catalog by the catalog's row as its `source` and its id there as its name; a file's
/// `source` is 0. `album_by`, the three ids, `shown`, `pos` and `spot` are worked out
/// after a scan (`order.rs`): who the album is by, the track's artist, album and genre as
/// rows of their tables, whether it shows among all the music or an earlier source has
/// its album, its place in the library's order and its place among the tracks of its
/// source. `search` files the words of a track that shows under its place in the
/// library's order, `search_source` those of every track under its place in its source.
/// An artist a catalog lists ([`LENT`]) has a row among the artists also with no track.
const TABLES: &str = "
CREATE TABLE folder (
    id INTEGER PRIMARY KEY,
    path TEXT NOT NULL UNIQUE,
    root INTEGER NOT NULL
);
CREATE TABLE source (
    id INTEGER PRIMARY KEY,
    key TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    place TEXT NOT NULL,
    rank INTEGER NOT NULL,
    stamp TEXT NOT NULL DEFAULT '',
    lent_stamp TEXT NOT NULL DEFAULT ''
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
    rating INTEGER NOT NULL DEFAULT 0,
    album_by TEXT NOT NULL DEFAULT '' COLLATE NOCASE,
    artist_id INTEGER NOT NULL DEFAULT 0,
    track_artist_id INTEGER NOT NULL DEFAULT 0,
    album_id INTEGER NOT NULL DEFAULT 0,
    genre_id INTEGER NOT NULL DEFAULT 0,
    shown INTEGER NOT NULL DEFAULT 1,
    pos INTEGER,
    spot INTEGER,
    UNIQUE (source, folder, name)
);
CREATE INDEX track_pos ON track (pos, artist_id, track_artist_id, album_id, genre_id, folder, source);
CREATE INDEX track_spot ON track (spot, artist_id, track_artist_id, album_id, genre_id, folder, source);
CREATE INDEX track_artist ON track (artist_id, pos);
CREATE INDEX track_track_artist ON track (track_artist_id, pos) WHERE track_artist_id > 0;
CREATE INDEX track_album ON track (album_id, pos);
CREATE INDEX track_genre ON track (genre_id, pos);
CREATE INDEX track_title ON track (title);
CREATE INDEX track_added ON track (added);
CREATE INDEX track_plays ON track (plays);
CREATE INDEX track_last ON track (last_played);
CREATE INDEX track_rating ON track (rating);
CREATE TABLE artist (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
    albums INTEGER NOT NULL,
    tracks INTEGER NOT NULL
);
CREATE TABLE artist_album (
    artist INTEGER NOT NULL,
    album INTEGER NOT NULL,
    tracks INTEGER NOT NULL,
    PRIMARY KEY (artist, album)
) WITHOUT ROWID;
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
CREATE TABLE source_artist (
    source INTEGER NOT NULL,
    artist INTEGER NOT NULL,
    albums INTEGER NOT NULL,
    tracks INTEGER NOT NULL,
    PRIMARY KEY (source, artist)
) WITHOUT ROWID;
CREATE TABLE source_album (
    source INTEGER NOT NULL,
    artist INTEGER NOT NULL,
    album INTEGER NOT NULL,
    tracks INTEGER NOT NULL,
    PRIMARY KEY (source, artist, album)
) WITHOUT ROWID;
CREATE VIRTUAL TABLE search USING fts5 (
    title, artist, album,
    content = '',
    tokenize = 'unicode61 remove_diacritics 2',
    prefix = '1 2 3'
);
CREATE VIRTUAL TABLE search_source USING fts5 (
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
DROP TABLE IF EXISTS search_source;
DROP TABLE IF EXISTS track;
DROP TABLE IF EXISTS folder;
DROP TABLE IF EXISTS artist;
DROP TABLE IF EXISTS artist_album;
DROP TABLE IF EXISTS album;
DROP TABLE IF EXISTS genre;
DROP TABLE IF EXISTS source;
DROP TABLE IF EXISTS source_artist;
DROP TABLE IF EXISTS source_album;
DROP TABLE IF EXISTS lent;
DROP TABLE IF EXISTS said;
";

/// The Media Library's index: one file, or for a test none.
pub struct Index {
    pub(crate) db: Connection,
    /// Whether the lists of artists and albums are narrowed to what a search found
    /// ([`Index::narrow`]).
    pub(crate) narrowed: Cell<bool>,
    /// The order each of the lists of artists, albums, folders and genres comes in
    /// ([`Index::arrange`]).
    pub(crate) orders: Cell<[(crate::By, bool); 4]>,
    /// What each of those lists was last put in its order for, in the table `ranked`
    /// (`groups.rs`); empty for never.
    pub(crate) ranks: RefCell<[String; 4]>,
    /// How often the lists were narrowed or made whole: a list put in order before is
    /// another one after.
    pub(crate) narrows: Cell<u64>,
    /// The view whose tracks the table `listed` holds row for row (`ask.rs`).
    pub(crate) kept: RefCell<Option<crate::kept::Kept>>,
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
        // names are compared the library's way, before anything is asked or changed
        crate::names::give(&db)?;
        // four megabytes of the file kept in memory, however large the file
        db.pragma_update(None, "cache_size", -4000).map_err(said)?;
        db.busy_timeout(Duration::from_millis(100)).map_err(said)?;
        let version: i32 = db
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(said)?;
        if version > VERSION {
            // emptying it would cost what was played, and the newer app its library
            return Err("it was made by a newer Alpaca than this one".into());
        }
        if version != VERSION {
            let change = match version {
                3 => format!("{FROM_3} {FROM_4} {LENT} {FROM_5} {FROM_6} {FROM_7}"),
                4 => format!("{FROM_4} {LENT} {FROM_5} {FROM_6} {FROM_7}"),
                5 => format!("{FROM_5} {FROM_6} {FROM_7}"),
                6 => format!("{FROM_6} {FROM_7}"),
                7 => FROM_7.to_string(),
                _ => format!("{GONE} {TABLES} {LENT}"),
            };
            let fresh =
                format!("BEGIN IMMEDIATE; {change} PRAGMA user_version = {VERSION}; COMMIT;");
            db.execute_batch(&fresh).map_err(said)?;
        }
        // what a search found, for this index alone and gone with it
        db.execute_batch(
            "CREATE TEMP TABLE found_artist (id INTEGER PRIMARY KEY, albums INTEGER NOT NULL,
                                             tracks INTEGER NOT NULL);
             CREATE TEMP TABLE found_album (id INTEGER PRIMARY KEY, tracks INTEGER NOT NULL);
             CREATE TEMP TABLE found_artist_album (artist INTEGER NOT NULL, album INTEGER NOT NULL,
                                                   tracks INTEGER NOT NULL,
                                                   PRIMARY KEY (artist, album)) WITHOUT ROWID;
             CREATE TEMP TABLE found_place (pos INTEGER PRIMARY KEY);
             CREATE TEMP TABLE found_genre (id INTEGER PRIMARY KEY, tracks INTEGER NOT NULL);
             CREATE TEMP TABLE found_folder (id INTEGER PRIMARY KEY, tracks INTEGER NOT NULL);
             CREATE TEMP TABLE found_of (artist INTEGER, track_artist INTEGER, album INTEGER,
                                         genre INTEGER, folder INTEGER);
             CREATE TEMP TABLE ranked (kind INTEGER, row INTEGER, id INTEGER,
                                       PRIMARY KEY (kind, row)) WITHOUT ROWID;
             CREATE INDEX temp.ranked_id ON ranked (kind, id);
             CREATE TEMP TABLE listed (row INTEGER PRIMARY KEY, id INTEGER NOT NULL);
             CREATE TEMP TABLE sought (id INTEGER PRIMARY KEY);
             CREATE TEMP TABLE gone (id INTEGER PRIMARY KEY);
             CREATE TEMP TABLE gone_folder (id INTEGER PRIMARY KEY);",
        )
        .map_err(said)?;
        Ok(Index {
            db,
            narrowed: Cell::new(false),
            orders: Cell::new([(crate::By::Own, false); 4]),
            ranks: RefCell::default(),
            narrows: Cell::new(0),
            kept: RefCell::new(None),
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

    /// The song at `location`, a file or a catalog's track, was played at `at`, in
    /// seconds since 1970: it counts one more play. False when the library has no such
    /// track.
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
        if changed > 0 {
            self.unkeep_plays();
            return Ok(true);
        }
        // a catalog's track: what follows the catalog's place is its id there
        let changed = self
            .db
            .execute(
                "UPDATE track SET plays = plays + 1, last_played = ?2
                 WHERE source <> 0 AND (source, name) IN (
                    SELECT s.id, substr(?1, length(s.place) + 1) FROM source s
                    WHERE substr(?1, 1, length(s.place)) = s.place)",
                params![location.to_string_lossy(), at],
            )
            .map_err(said)?;
        if changed > 0 {
            self.unkeep_plays();
        }
        Ok(changed > 0)
    }

    /// The stored listener rating (`0..=100`, `0` when unrated or absent) for `location`,
    /// a file or a catalog's track.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn rating(&self, location: &Path) -> Result<u8, String> {
        if let (Some(folder), Some(name)) = (location.parent(), location.file_name()) {
            let found: Option<i64> = self
                .db
                .query_row(
                    "SELECT rating FROM track
                     WHERE source = 0 AND name = ?2
                       AND folder = (SELECT id FROM folder WHERE path = ?1)",
                    params![folder.to_string_lossy(), name.to_string_lossy()],
                    |row| row.get(0),
                )
                .optional()
                .map_err(said)?;
            if let Some(r) = found {
                return Ok(r.clamp(0, 100) as u8);
            }
        }
        let found: Option<i64> = self
            .db
            .query_row(
                "SELECT rating FROM track
                 WHERE source <> 0 AND (source, name) IN (
                    SELECT s.id, substr(?1, length(s.place) + 1) FROM source s
                    WHERE substr(?1, 1, length(s.place)) = s.place)",
                params![location.to_string_lossy()],
                |row| row.get(0),
            )
            .optional()
            .map_err(said)?;
        Ok(found.map_or(0, |r| r.clamp(0, 100) as u8))
    }

    /// Sets the listener rating (`0..=100`, `0` clears) for `location`, a file or a
    /// catalog's track. False when the library has no such track.
    ///
    /// # Errors
    /// Says why it was not written.
    pub fn set_rating(&self, location: &Path, rating: u8) -> Result<bool, String> {
        let clamped = i64::from(rating.min(100));
        if let (Some(folder), Some(name)) = (location.parent(), location.file_name()) {
            let changed = self
                .db
                .execute(
                    "UPDATE track SET rating = ?3
                     WHERE source = 0 AND name = ?2
                       AND folder = (SELECT id FROM folder WHERE path = ?1)",
                    params![folder.to_string_lossy(), name.to_string_lossy(), clamped],
                )
                .map_err(said)?;
            if changed > 0 {
                self.unkeep_ratings();
                return Ok(true);
            }
        }
        let changed = self
            .db
            .execute(
                "UPDATE track SET rating = ?2
                 WHERE source <> 0 AND (source, name) IN (
                    SELECT s.id, substr(?1, length(s.place) + 1) FROM source s
                    WHERE substr(?1, 1, length(s.place)) = s.place)",
                params![location.to_string_lossy(), clamped],
            )
            .map_err(said)?;
        if changed > 0 {
            self.unkeep_ratings();
        }
        Ok(changed > 0)
    }

    /// Whether the index holds the catalog's track at `location`.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn holds(&self, location: &str) -> Result<bool, String> {
        let sql = "SELECT EXISTS (SELECT 1 FROM track
                   WHERE source <> 0 AND (source, name) IN (
                      SELECT s.id, substr(?1, length(s.place) + 1) FROM source s
                      WHERE substr(?1, 1, length(s.place)) = s.place))";
        self.db
            .prepare_cached(sql)
            .and_then(|mut asked| asked.query_row([location], |row| row.get(0)))
            .map_err(said)
    }

    pub(crate) fn number(&self, name: &str) -> Result<i64, String> {
        // a number never said is 0
        self.db
            .prepare_cached("SELECT ifnull(max(value), 0) FROM said WHERE name = ?1")
            .and_then(|mut asked| asked.query_row([name], |row| row.get(0)))
            .map_err(said)
    }

    pub(crate) fn set_number(&self, name: &str, value: i64) -> Result<(), String> {
        self.db
            .execute(
                "INSERT INTO said (name, value) VALUES (?1, ?2)
                 ON CONFLICT (name) DO UPDATE SET value = ?2",
                params![name, value],
            )
            .map(|_| ())
            .map_err(said)
    }

    /// Asks `asked` of the index as it stands at one moment: what another [`Index`] of the
    /// file writes meanwhile, a scan that puts the library in order anew and gives every
    /// artist and album another id, shows only to what is asked after. For a question
    /// made of several: an album found by its name, then its tracks by the id that gave.
    ///
    /// # Errors
    /// What `asked` says, or why the file could not be read.
    pub fn steady<T>(&self, asked: impl FnOnce(&Index) -> Result<T, String>) -> Result<T, String> {
        self.run("BEGIN")?;
        let answer = asked(self);
        // nothing was written: either way lets go of the moment
        let ended = self.run(if answer.is_ok() { "COMMIT" } else { "ROLLBACK" });
        let answer = answer?;
        ended?;
        Ok(answer)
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

    /// The row of a catalog track's folder `path`, made when there is none (`root = -1`,
    /// distinct from picked desktop folders whose `root > 0`).
    pub(crate) fn catalog_folder(&self, path: &str) -> Result<i64, String> {
        let found = self
            .db
            .prepare_cached("SELECT id FROM folder WHERE path = ?1")
            .and_then(|mut asked| asked.query_row([path], |row| row.get(0)).optional())
            .map_err(said)?;
        if let Some(id) = found {
            return Ok(id);
        }
        self.db
            .execute(
                "INSERT INTO folder (path, root) VALUES (?1, -1)",
                params![path],
            )
            .map_err(said)?;
        Ok(self.db.last_insert_rowid())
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
                    album_artist, genre, year, track, disc, length_ms, added, rating)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
                 ON CONFLICT (source, folder, name) DO UPDATE SET
                    file_time = ?3, file_size = ?4, title = ?5, artist = ?6, album = ?7,
                    album_artist = ?8, genre = ?9, year = ?10, track = ?11, disc = ?12,
                    length_ms = ?13,
                    rating = CASE WHEN ?15 > 0 THEN ?15 ELSE track.rating END",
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
            now,
            i64::from(read.rating.min(100))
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

    /// Whether the index has a catalog: only then are tracks filed by their source too.
    pub(crate) fn has_catalogs(&self) -> Result<bool, String> {
        self.db
            .prepare_cached("SELECT EXISTS (SELECT 1 FROM source)")
            .and_then(|mut asked| asked.query_row([], |row| row.get(0)))
            .map_err(said)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_of_the_version_before_keeps_what_it_has() {
        let dir = alpaca_scratch::folder("v3");
        let file = dir.join("Library.db");
        {
            // as version 3 left it: a source has no stamp yet, and lists no artists
            let index = Index::open(&file).unwrap();
            index
                .run(
                    "INSERT INTO source (key, name, place, rank) VALUES ('shop', 'Shop', 's:', 1);
                     INSERT INTO track (source, name, title, plays) VALUES (1, 't1', 'Kept', 7);
                     ALTER TABLE source DROP COLUMN stamp;
                     ALTER TABLE source DROP COLUMN lent_stamp;
                     DROP INDEX track_pos;
                     DROP INDEX track_spot;
                     DROP INDEX track_track_artist;
                     DROP INDEX track_rating;
                     ALTER TABLE track DROP COLUMN track_artist_id;
                     ALTER TABLE track DROP COLUMN rating;
                     CREATE INDEX track_pos ON track (pos, artist_id, album_id, genre_id, folder, source);
                     CREATE INDEX track_spot ON track (spot, artist_id, album_id, genre_id, folder, source);
                     DROP TABLE artist_album;
                     DROP TABLE lent;
                     PRAGMA user_version = 3;",
                )
                .unwrap();
        }
        let index = Index::open(&file).unwrap();
        assert_eq!(index.stamp(1).unwrap(), "");
        assert!(index.lend(1, &[("x".into(), "Somebody".into())]).unwrap());
        let plays: i64 = index
            .db
            .query_row("SELECT plays FROM track WHERE name = 't1'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(plays, 7);
        assert_eq!(index.lent_stamp(1).unwrap(), "");
        // version 4 as a build of that version leaves a newer file it emptied: the list
        // of artists is still there, with rows of sources that are no more
        index
            .run(
                "ALTER TABLE source DROP COLUMN lent_stamp;
                 DROP INDEX track_pos;
                 DROP INDEX track_spot;
                 DROP INDEX track_track_artist;
                 DROP INDEX track_rating;
                 ALTER TABLE track DROP COLUMN track_artist_id;
                 ALTER TABLE track DROP COLUMN rating;
                 CREATE INDEX track_pos ON track (pos, artist_id, album_id, genre_id, folder, source);
                 CREATE INDEX track_spot ON track (spot, artist_id, album_id, genre_id, folder, source);
                 DROP TABLE artist_album;
                 PRAGMA user_version = 4;",
            )
            .unwrap();
        drop(index);
        let index = Index::open(&file).unwrap();
        assert_eq!(index.lent_stamp(1).unwrap(), "");
        assert!(index.lend(1, &[("x".into(), "Somebody".into())]).unwrap());
        // a version nobody knows a way on from is emptied
        index.run("PRAGMA user_version = 1;").unwrap();
        drop(index);
        let index = Index::open(&file).unwrap();
        assert!(index.catalog_rows().unwrap().is_empty());
    }

    #[test]
    fn a_file_of_version_5_has_its_names_filed_anew_without_their_accents() {
        let dir = alpaca_scratch::folder("v5");
        let file = dir.join("Library.db");
        drop(Index::open(&file).unwrap());
        {
            // as version 5 left it, which compared names letter for letter beyond a to
            // z: the same artist spelled two ways was two
            let db = Connection::open(&file).unwrap();
            db.execute_batch(
                "INSERT INTO source (key, name, place, rank) VALUES ('shop', 'Shop', 's:', 1);
                 INSERT INTO track (source, name, title, artist, album, plays) VALUES
                    (1, 't1', 'One', 'BJÖRK', 'Debut', 3), (1, 't2', 'Two', 'Björk', 'Debut', 0),
                    (1, 't3', 'Three', 'Zebra', 'Stripes', 0);
                 INSERT INTO artist (id, name, albums, tracks) VALUES
                    (1, 'BJÖRK', 1, 1), (2, 'Björk', 1, 1), (3, 'Zebra', 1, 1);
                 DROP INDEX track_pos;
                 DROP INDEX track_spot;
                 DROP INDEX track_track_artist;
                 DROP INDEX track_rating;
                 ALTER TABLE track DROP COLUMN track_artist_id;
                 ALTER TABLE track DROP COLUMN rating;
                 CREATE INDEX track_pos ON track (pos, artist_id, album_id, genre_id, folder, source);
                 CREATE INDEX track_spot ON track (spot, artist_id, album_id, genre_id, folder, source);
                 DROP TABLE artist_album;
                 PRAGMA user_version = 5;",
            )
            .unwrap();
        }
        let index = Index::open(&file).unwrap();
        // the next scan puts the library in order: here, by hand
        assert_eq!(index.number(crate::scan::UNSETTLED).unwrap(), 1);
        index.settle().unwrap();
        let artists = index.artists(None, "", 0, 10).unwrap();
        assert_eq!(artists.len(), 2, "{artists:?}");
        assert_eq!((artists[0].albums, artists[0].tracks), (1, 2));
        assert_eq!(artists[1].name, "Zebra");
        let plays: i64 = index
            .db
            .query_row("SELECT plays FROM track WHERE name = 't1'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(plays, 3);
    }

    #[test]
    fn ratings_survive_v6_migration_and_update_local_and_catalog_tracks() {
        let dir = alpaca_scratch::folder("v6_rating");
        let file = dir.join("Library.db");
        {
            let index = Index::open(&file).unwrap();
            index
                .run(
                    "INSERT INTO folder (path, root) VALUES ('/music', 1);
                     INSERT INTO source (key, name, place, rank) VALUES ('sub', 'Subsonic', 'source:sub/', 1);
                     INSERT INTO track (source, folder, name, title) VALUES (0, 1, 'a.mp3', 'Local');
                     INSERT INTO track (source, folder, name, title) VALUES (1, 0, 't:1', 'Remote');
                     DROP INDEX track_rating;
                     ALTER TABLE track DROP COLUMN rating;
                     PRAGMA user_version = 7;",
                )
                .unwrap();
        }
        let index = Index::open(&file).unwrap();
        let local = Path::new("/music/a.mp3");
        let remote = Path::new("source:sub/t:1");
        assert_eq!(index.rating(local).unwrap(), 0);
        assert_eq!(index.rating(remote).unwrap(), 0);

        assert!(index.set_rating(local, 80).unwrap());
        assert!(index.set_rating(remote, 100).unwrap());
        assert_eq!(index.rating(local).unwrap(), 80);
        assert_eq!(index.rating(remote).unwrap(), 100);

        // Rescanning an untagged local file preserves its DB rating.
        let folder_id: i64 = index
            .db
            .query_row("SELECT id FROM folder WHERE path = '/music'", [], |r| {
                r.get(0)
            })
            .unwrap();
        index
            .put(
                (folder_id, "a.mp3"),
                (100, 200),
                &Read {
                    title: "Local Updated".into(),
                    rating: 0,
                    ..Read::default()
                },
                500,
            )
            .unwrap();
        assert_eq!(index.rating(local).unwrap(), 80);

        // Clearing local rating works.
        assert!(index.set_rating(local, 0).unwrap());
        assert_eq!(index.rating(local).unwrap(), 0);
    }
}
