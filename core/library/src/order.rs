// SPDX-License-Identifier: GPL-3.0-or-later

//! After a scan changed something: who each album is by, the artists, albums and genres
//! as rows of their tables, every track's place in the library's order, and its words
//! filed under that place. All of it is worked out again from the tracks, in one go that
//! others see whole or not at all.

use crate::{Index, VARIOUS};

impl Index {
    /// Works the library's order out again: some seconds for 300,000 tracks. A track that
    /// keeps what it had is not written again.
    pub(crate) fn settle(&self) -> Result<(), String> {
        let generation = self.number("generation")? + 1;
        self.run("BEGIN IMMEDIATE")?;
        let done = self
            .run(&settling())
            .and_then(|()| self.set_number("generation", generation))
            .and_then(|()| self.run("COMMIT"));
        if done.is_err() {
            let _ = self.run("ROLLBACK");
        }
        done
    }
}

/// The statements, in order:
///
/// 1. An album is by its album artist when a tag says so. With none, the songs of one
///    album in one folder that are by more than one artist make it Various Artists'; else
///    it is by the song's artist.
/// 2. The artists that albums are by, the first in the alphabet as 1, those with no name
///    last; the albums, an artist's together and by year; the genres.
/// 3. Each track gets the rows it belongs to, and its place: by album, disc and number.
/// 4. The words of every track, filed under its place.
///
/// Who an album is by is compared letter for letter, capitals too: the column itself is
/// compared without them, and "the band" would never become "The Band".
fn settling() -> String {
    format!(
        "
UPDATE track SET album_by = whose.album_by
    FROM (SELECT id, CASE
            WHEN album_artist <> '' THEN album_artist
            WHEN album <> '' AND (
                SELECT count(DISTINCT o.artist) FROM track o
                WHERE o.source = t.source AND o.folder = t.folder AND o.album = t.album
            ) > 1 THEN '{VARIOUS}'
            ELSE artist END AS album_by
          FROM track t) whose
    WHERE whose.id = track.id AND whose.album_by IS NOT track.album_by COLLATE BINARY;

DELETE FROM artist;
INSERT INTO artist (id, name, albums, tracks)
    SELECT row_number() OVER (ORDER BY album_by = '', album_by), album_by,
           count(DISTINCT album), count(*)
    FROM track GROUP BY album_by;

DELETE FROM album;
INSERT INTO album (id, artist, title, year, tracks, length_ms)
    SELECT row_number() OVER (ORDER BY a.id, max(t.year), t.album), a.id, t.album,
           max(t.year), count(*), sum(t.length_ms)
    FROM track t JOIN artist a ON a.name = t.album_by
    GROUP BY a.id, t.album;

DELETE FROM genre;
INSERT INTO genre (id, name, tracks)
    SELECT row_number() OVER (ORDER BY genre = '', genre), genre, count(*)
    FROM track GROUP BY genre;

UPDATE track SET artist_id = a.id, album_id = b.id, genre_id = g.id
    FROM artist a, album b, genre g
    WHERE a.name = track.album_by AND b.artist = a.id AND b.title = track.album
      AND g.name = track.genre
      AND (track.artist_id <> a.id OR track.album_id <> b.id OR track.genre_id <> g.id);

UPDATE track SET pos = o.place
    FROM (SELECT id, row_number() OVER (ORDER BY album_id, disc, track, title, id) AS place
          FROM track) o
    WHERE o.id = track.id AND track.pos IS NOT o.place;

INSERT INTO search (search) VALUES ('delete-all');
INSERT INTO search (rowid, title, artist, album) SELECT pos, title, artist, album FROM track;
"
    )
}
