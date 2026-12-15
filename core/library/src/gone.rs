// SPDX-License-Identifier: GPL-3.0-or-later

//! What a scan finds gone: the tracks and folders are noted while it goes through the
//! folders and taken out at its end, so that a file found again at another place keeps
//! what was played of it. Also the folders' rows a scan asks for and moves.

use rusqlite::{params, OptionalExtension};

use crate::{said, Index};

impl Index {
    /// The row of the folder `path`; `None` when the index has no such folder.
    pub(crate) fn folder_id(&self, path: &str) -> Result<Option<i64>, String> {
        self.db
            .prepare_cached("SELECT id FROM folder WHERE path = ?1")
            .and_then(|mut asked| asked.query_row([path], |row| row.get(0)).optional())
            .map_err(said)
    }

    /// The folder with the row `folder` lies in the picked folder with the row `root`
    /// from now on; with its own row, it is a picked folder itself.
    pub(crate) fn set_root(&self, folder: i64, root: i64) -> Result<(), String> {
        self.db
            .execute(
                "UPDATE folder SET root = ?2 WHERE id = ?1",
                params![folder, root],
            )
            .map(|_| ())
            .map_err(said)
    }

    /// Whether the index has a track in the picked folder with the row `root`, or in a
    /// folder in it.
    pub(crate) fn has_music(&self, root: i64) -> Result<bool, String> {
        let sql = "SELECT EXISTS (SELECT 1 FROM folder f JOIN track t ON t.folder = f.id
                   WHERE f.root = ?1 AND t.source = 0)";
        self.db
            .prepare_cached(sql)
            .and_then(|mut asked| asked.query_row([root], |row| row.get(0)))
            .map_err(said)
    }

    /// The tracks `ids` were not found where they were: they go at the scan's end
    /// ([`Index::let_go`]).
    pub(crate) fn going(&self, ids: &[i64]) -> Result<(), String> {
        let mut gone = self
            .db
            .prepare_cached("INSERT OR IGNORE INTO gone VALUES (?1)")
            .map_err(said)?;
        for id in ids {
            gone.execute([id]).map_err(said)?;
        }
        Ok(())
    }

    /// The folder with the row `folder` is gone, or no longer picked: it goes at the
    /// scan's end with the tracks in it.
    pub(crate) fn going_folder(&self, folder: i64) -> Result<(), String> {
        self.db
            .execute(
                "INSERT OR IGNORE INTO gone
                 SELECT id FROM track WHERE source = 0 AND folder = ?1",
                [folder],
            )
            .map_err(said)?;
        self.db
            .execute("INSERT OR IGNORE INTO gone_folder VALUES (?1)", [folder])
            .map(|_| ())
            .map_err(said)
    }

    /// Whether the scan found a track or a folder gone.
    pub(crate) fn any_gone(&self) -> Result<bool, String> {
        let sql = "SELECT EXISTS (SELECT 1 FROM gone) OR EXISTS (SELECT 1 FROM gone_folder)";
        self.db
            .prepare_cached(sql)
            .and_then(|mut asked| asked.query_row([], |row| row.get(0)))
            .map_err(said)
    }

    /// Takes out what the scan found gone, and says how many tracks went. First, a file
    /// filed since `since`, never played, that has the size and the date of one that
    /// goes takes over when that one was added and how often it was played: it is the
    /// same file at another place or under another name.
    pub(crate) fn let_go(&self, since: i64) -> Result<usize, String> {
        self.db
            .execute(
                "UPDATE track SET plays = was.plays, last_played = was.last_played,
                                  added = was.added,
                                  rating = CASE WHEN track.rating = 0 THEN was.rating ELSE track.rating END
                 FROM (SELECT t.file_size, t.file_time, t.plays, t.last_played, t.added, t.rating
                       FROM gone g JOIN track t ON t.id = g.id
                       WHERE t.source = 0 AND t.file_size > 0) was
                 WHERE track.source = 0 AND track.added >= ?1 AND track.plays = 0
                   AND track.file_size = was.file_size AND track.file_time = was.file_time
                   AND track.id NOT IN (SELECT id FROM gone)",
                [since],
            )
            .map_err(said)?;
        let gone = self
            .db
            .execute("DELETE FROM track WHERE id IN (SELECT id FROM gone)", [])
            .map_err(said)?;
        self.run(
            "DELETE FROM folder WHERE (id IN (SELECT id FROM gone_folder) OR root = -1)
                 AND NOT EXISTS (SELECT 1 FROM track t WHERE t.folder = folder.id);
             DELETE FROM gone; DELETE FROM gone_folder;",
        )?;
        Ok(gone)
    }
}
