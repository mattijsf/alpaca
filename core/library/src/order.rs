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
        let catalogs = self.has_catalogs()?;
        self.run("BEGIN IMMEDIATE")?;
        let done = self
            .run(&settling(catalogs))
            .and_then(|()| self.set_number("generation", generation))
            .and_then(|()| self.set_number(crate::scan::UNSETTLED, 0))
            .and_then(|()| self.run("COMMIT"));
        if done.is_err() {
            let _ = self.run("ROLLBACK");
        }
        done
    }
}

/// How far apart the places of two sources' tracks are: a source's tracks have its row
/// and one more, times this, and their places among its tracks.
pub(crate) const APART: i64 = 1 << 32;

/// The statements, in order:
///
/// 1. An album is by its album artist when one is said. With none, the files of one
///    album in one folder that are by more than one artist make it Various Artists'; else
///    it is by the song's artist.
/// 2. With catalogs: an album shows from the first source that has it, the files before
///    the catalogs and those in their order; a track with no album likewise, by its artist
///    and title.
/// 3. The artists that albums are by and those a catalog lists, the first in the alphabet
///    as 1, those with no name last; the albums, an artist's together and by year; the
///    genres. They count the tracks that show: none for an artist that is only listed,
///    whose name is spelled as the tracks spell it where they name it too.
/// 4. Each track gets the rows it belongs to, and one that shows its place: by album, disc
///    and number.
/// 5. With catalogs: each track's place among those of its source, and how many tracks
///    each source has of an artist and of an album; an artist a catalog lists is among
///    that catalog's also with none.
/// 6. The words of every track that shows, filed under its place; with catalogs, those of
///    every track under its place in its source.
///
/// Who an album is by is compared letter for letter, capitals too: the column itself is
/// compared without them, and "the band" would never become "The Band".
fn settling(catalogs: bool) -> String {
    let shown = "
UPDATE track SET shown = s.shown
    FROM (SELECT t.id, ifnull(r.rank, 0) = min(ifnull(r.rank, 0)) OVER (
              PARTITION BY t.album_by, t.album,
                           CASE WHEN t.album = '' THEN t.title ELSE '' END COLLATE NOCASE
          ) AS shown
          FROM track t LEFT JOIN source r ON r.id = t.source) s
    WHERE s.id = track.id AND track.shown <> s.shown;
";
    let by_source = format!(
        "
UPDATE track SET spot = o.place
    FROM (SELECT id, (source + 1) * {APART} + row_number() OVER (
              PARTITION BY source ORDER BY album_id, max(disc, 1), track, title, id
          ) AS place
          FROM track) o
    WHERE o.id = track.id AND track.spot IS NOT o.place;

DELETE FROM source_artist;
INSERT INTO source_artist (source, artist, albums, tracks)
    SELECT source, artist, count(DISTINCT album_id), count(*)
    FROM (SELECT source, artist_id AS artist, album_id FROM track
          UNION ALL
          SELECT source, track_artist_id AS artist, album_id FROM track
          WHERE track_artist_id > 0)
    GROUP BY source, artist;

INSERT OR IGNORE INTO source_artist (source, artist, albums, tracks)
    SELECT l.source, a.id, 0, 0 FROM lent l JOIN artist a ON a.name = l.name;

DELETE FROM source_album;
INSERT INTO source_album (source, artist, album, tracks)
    SELECT source, artist, album_id, count(*)
    FROM (SELECT source, artist_id AS artist, album_id FROM track
          UNION ALL
          SELECT source, track_artist_id AS artist, album_id FROM track
          WHERE track_artist_id > 0)
    GROUP BY source, artist, album_id;
"
    );
    let filed = "
INSERT INTO search_source (rowid, title, artist, album)
    SELECT spot, title, artist, album FROM track;
";
    let (shown, by_source, filed) = if catalogs {
        (shown, by_source.as_str(), filed)
    } else {
        ("", "", "")
    };
    format!(
        "
UPDATE track SET album_by = whose.album_by
    FROM (SELECT id, CASE
            WHEN album_artist <> '' THEN album_artist
            WHEN source = 0 AND album <> '' THEN CASE WHEN (
                SELECT count(DISTINCT o.artist) FROM track o
                WHERE o.source = 0 AND o.folder = t.folder AND o.album = t.album
            ) > 1 THEN '{VARIOUS}' ELSE artist END
            ELSE artist END AS album_by
          FROM track t) whose
    WHERE whose.id = track.id AND whose.album_by IS NOT track.album_by COLLATE BINARY;
{shown}
DELETE FROM artist;
INSERT INTO artist (id, name, albums, tracks)
    SELECT row_number() OVER (ORDER BY name = '', name COLLATE NOCASE), name, 0, 0
    FROM (SELECT album_by AS name FROM track WHERE shown
          UNION ALL
          SELECT artist AS name FROM track WHERE shown AND artist <> '' AND artist <> album_by
          UNION ALL
          SELECT name FROM lent)
    GROUP BY name COLLATE NOCASE;

DELETE FROM album;
INSERT INTO album (id, artist, title, year, tracks, length_ms)
    SELECT row_number() OVER (ORDER BY a.id, max(t.year), t.album), a.id, t.album,
           max(t.year), count(*), sum(t.length_ms)
    FROM track t JOIN artist a ON a.name = t.album_by
    WHERE t.shown GROUP BY a.id, t.album;

DELETE FROM genre;
INSERT INTO genre (id, name, tracks)
    SELECT row_number() OVER (ORDER BY genre = '', genre), genre, sum(shown)
    FROM track GROUP BY genre;

UPDATE track SET artist_id = a.id,
                 track_artist_id = CASE
                     WHEN track.artist <> '' AND track.artist <> track.album_by
                     THEN ifnull((SELECT id FROM artist WHERE name = track.artist), 0)
                     ELSE 0 END,
                 album_id = b.id,
                 genre_id = g.id
    FROM artist a, album b, genre g
    WHERE a.name = track.album_by AND b.artist = a.id AND b.title = track.album
      AND g.name = track.genre
      AND (track.artist_id <> a.id
           OR track.track_artist_id <> CASE
               WHEN track.artist <> '' AND track.artist <> track.album_by
               THEN ifnull((SELECT id FROM artist WHERE name = track.artist), 0)
               ELSE 0 END
           OR track.album_id <> b.id
           OR track.genre_id <> g.id);

DELETE FROM artist_album;
INSERT INTO artist_album (artist, album, tracks)
    SELECT artist, album_id, count(*)
    FROM (SELECT artist_id AS artist, album_id FROM track WHERE shown
          UNION ALL
          SELECT track_artist_id AS artist, album_id FROM track
          WHERE shown AND track_artist_id > 0)
    GROUP BY artist, album_id;

UPDATE artist SET
    albums = ifnull((SELECT count(*) FROM artist_album WHERE artist = artist.id), 0),
    tracks = ifnull((SELECT sum(tracks) FROM artist_album WHERE artist = artist.id), 0);

UPDATE track SET pos = o.place
    FROM (SELECT id, CASE WHEN shown THEN row_number() OVER (
              PARTITION BY shown ORDER BY album_id, max(disc, 1), track, title, id
          ) END AS place
          FROM track) o
    WHERE o.id = track.id AND track.pos IS NOT o.place;
{by_source}
INSERT INTO search (search) VALUES ('delete-all');
INSERT INTO search (rowid, title, artist, album)
    SELECT pos, title, artist, album FROM track WHERE pos NOT NULL;
INSERT INTO search_source (search_source) VALUES ('delete-all');
{filed}"
    )
}
