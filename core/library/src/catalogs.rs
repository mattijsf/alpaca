// SPDX-License-Identifier: GPL-3.0-or-later

//! What a scan writes of the catalogs: their rows, the stamps they were listed at, their
//! tracks and the artists they list.

use rusqlite::{params, OptionalExtension};

use crate::{said, Catalog, Index, Read};

impl Index {
    /// The catalogs the index has, each row with its key.
    pub(crate) fn catalog_rows(&self) -> Result<Vec<(i64, String)>, String> {
        let mut asked = self
            .db
            .prepare_cached("SELECT id, key FROM source")
            .map_err(said)?;
        let rows = asked
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(said)?;
        rows.collect::<Result<_, _>>().map_err(said)
    }

    /// The row of `catalog` when the index has it just so, as the `rank`th of them;
    /// `None` when it is new, or has another name, place or rank.
    pub(crate) fn catalog_as(&self, catalog: &Catalog, rank: i64) -> Result<Option<i64>, String> {
        let sql = "SELECT id FROM source WHERE key = ?1 AND name = ?2 AND place = ?3
                   AND rank = ?4";
        self.db
            .prepare_cached(sql)
            .and_then(|mut asked| {
                let with = params![catalog.key, catalog.name, catalog.place, rank];
                asked.query_row(with, |row| row.get(0)).optional()
            })
            .map_err(said)
    }

    /// The row of the catalog known by `key`, for [`View::within`]; `None` when the index
    /// has no such catalog.
    ///
    /// # Errors
    /// Says why the file could not be read.
    ///
    /// [`View::within`]: crate::View::within
    pub fn catalog_row(&self, key: &str) -> Result<Option<i64>, String> {
        self.db
            .prepare_cached("SELECT id FROM source WHERE key = ?1")
            .and_then(|mut asked| asked.query_row([key], |row| row.get(0)).optional())
            .map_err(said)
    }

    /// The row of `catalog`, made when there is none, as the `rank`th of them: 1 for the
    /// first.
    pub(crate) fn catalog(&self, catalog: &Catalog, rank: i64) -> Result<i64, String> {
        self.db
            .execute(
                "INSERT INTO source (key, name, place, rank) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (key) DO UPDATE SET name = ?2, place = ?3, rank = ?4",
                params![catalog.key, catalog.name, catalog.place, rank],
            )
            .map_err(said)?;
        self.db
            .query_row(
                "SELECT id FROM source WHERE key = ?1",
                [&catalog.key],
                |row| row.get(0),
            )
            .map_err(said)
    }

    /// The stamp the catalog with the row `catalog` had when it was last listed whole;
    /// empty when it had none, or was never listed whole.
    pub(crate) fn stamp(&self, catalog: i64) -> Result<String, String> {
        self.db
            .query_row("SELECT stamp FROM source WHERE id = ?1", [catalog], |row| {
                row.get(0)
            })
            .map_err(said)
    }

    /// The catalog with the row `catalog` was listed whole while it had the stamp
    /// `stamp`; with an empty one, it is listed again the next time.
    pub(crate) fn set_stamp(&self, catalog: i64, stamp: &str) -> Result<(), String> {
        self.db
            .execute(
                "UPDATE source SET stamp = ?2 WHERE id = ?1",
                params![catalog, stamp],
            )
            .map(|_| ())
            .map_err(said)
    }

    /// The stamp the catalog with the row `catalog` had when its artists were last
    /// listed; empty when it had none, or they never were.
    pub(crate) fn lent_stamp(&self, catalog: i64) -> Result<String, String> {
        let sql = "SELECT lent_stamp FROM source WHERE id = ?1";
        self.db
            .query_row(sql, [catalog], |row| row.get(0))
            .map_err(said)
    }

    /// The artists of the catalog with the row `catalog` were listed while it had the
    /// stamp `stamp`.
    pub(crate) fn set_lent_stamp(&self, catalog: i64, stamp: &str) -> Result<(), String> {
        self.db
            .execute(
                "UPDATE source SET lent_stamp = ?2 WHERE id = ?1",
                params![catalog, stamp],
            )
            .map(|_| ())
            .map_err(said)
    }

    /// The tracks the index has of the catalog with the row `catalog`: each id there with
    /// its row and folder row.
    pub(crate) fn listed(&self, catalog: i64) -> Result<Vec<(String, i64, i64)>, String> {
        let mut asked = self
            .db
            .prepare_cached("SELECT name, id, folder FROM track WHERE source = ?1")
            .map_err(said)?;
        let rows = asked
            .query_map([catalog], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .map_err(said)?;
        rows.collect::<Result<_, _>>().map_err(said)
    }

    /// Files the track `name` of the catalog with the row `catalog` as `read` has it: one
    /// that is new joined the library when `read` says, or else `now`. A track the index
    /// had keeps when it was added and how often it was played. False when the index
    /// had it just so.
    pub(crate) fn list(
        &self,
        (catalog, name): (i64, &str),
        existing: Option<(i64, i64)>,
        read: &Read,
        now: i64,
    ) -> Result<bool, String> {
        let folder = if read.folder.is_empty() {
            0
        } else {
            self.catalog_folder(&read.folder)?
        };
        let moved = match existing {
            Some((id, prev)) if prev != folder => self
                .db
                .prepare_cached("UPDATE track SET folder = ?1 WHERE id = ?2")
                .and_then(|mut put| put.execute(params![folder, id]))
                .map_err(said)?,
            _ => 0,
        };
        let mut put = self
            .db
            .prepare_cached(
                "INSERT INTO track (source, folder, name, title, artist, album, album_artist, genre,
                    year, track, disc, length_ms, added, rating)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
                 ON CONFLICT (source, folder, name) DO UPDATE SET
                    title = ?4, artist = ?5, album = ?6, album_artist = ?7, genre = ?8,
                    year = ?9, track = ?10, disc = ?11, length_ms = ?12, rating = ?14
                 WHERE track.title IS NOT ?4 COLLATE BINARY
                    OR track.artist IS NOT ?5 COLLATE BINARY
                    OR track.album IS NOT ?6 COLLATE BINARY
                    OR track.album_artist IS NOT ?7 COLLATE BINARY
                    OR track.genre IS NOT ?8 COLLATE BINARY
                    OR track.year <> ?9 OR track.track <> ?10 OR track.disc <> ?11
                    OR track.length_ms <> ?12 OR track.rating <> ?14",
            )
            .map_err(said)?;
        let changed = put
            .execute(params![
                catalog,
                folder,
                name,
                read.title,
                read.artist,
                read.album,
                read.album_artist,
                read.genre,
                read.year,
                read.track,
                read.disc,
                read.length_ms,
                if read.added > 0 { read.added } else { now },
                i64::from(read.rating.min(100))
            ])
            .map_err(said)?;
        Ok(moved > 0 || changed > 0)
    }

    /// The artists the catalog with the row `catalog` lists are `artists` now, each as
    /// its id there and its name; one with no id or no name is left out. False when
    /// they are the ones the index had.
    pub(crate) fn lend(&self, catalog: i64, artists: &[(String, String)]) -> Result<bool, String> {
        let mut now: Vec<(&str, &str)> = artists
            .iter()
            .filter(|(there, name)| !there.is_empty() && !name.is_empty())
            .map(|(there, name)| (there.as_str(), name.as_str()))
            .collect();
        now.sort_unstable();
        now.dedup_by_key(|(there, _)| *there);
        let had: Vec<(String, String)> = {
            let mut asked = self
                .db
                .prepare_cached("SELECT there, name FROM lent WHERE source = ?1 ORDER BY there")
                .map_err(said)?;
            let rows = asked
                .query_map([catalog], |row| Ok((row.get(0)?, row.get(1)?)))
                .map_err(said)?;
            rows.collect::<Result<_, _>>().map_err(said)?
        };
        let same = had.len() == now.len()
            && had
                .iter()
                .zip(&now)
                .all(|(had, now)| (had.0.as_str(), had.1.as_str()) == *now);
        if same {
            return Ok(false);
        }
        self.db
            .execute("DELETE FROM lent WHERE source = ?1", [catalog])
            .map_err(said)?;
        let mut put = self
            .db
            .prepare_cached("INSERT INTO lent (source, there, name) VALUES (?1, ?2, ?3)")
            .map_err(said)?;
        for (there, name) in now {
            put.execute(params![catalog, there, name]).map_err(said)?;
        }
        Ok(true)
    }

    /// Takes the catalog with the row `catalog` out with its tracks; how many tracks went.
    pub(crate) fn forget_catalog(&self, catalog: i64) -> Result<usize, String> {
        let gone = self
            .db
            .execute("DELETE FROM track WHERE source = ?1", [catalog])
            .map_err(said)?;
        self.db
            .execute("DELETE FROM lent WHERE source = ?1", [catalog])
            .map_err(said)?;
        self.db
            .execute("DELETE FROM source WHERE id = ?1", [catalog])
            .map_err(said)?;
        Ok(gone)
    }
}
