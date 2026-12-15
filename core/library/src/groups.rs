// SPDX-License-Identifier: GPL-3.0-or-later

//! The lists a window narrows its tracks by: artists, albums, genres, folders, and the
//! catalogs. Each is counted and asked for a page at a time, narrowed to what a search
//! found or whole ([`Index::narrow`]), in its own order or in the one asked for
//! ([`Index::arrange`]). One of them is found by its name, with the row it has in its
//! list: what a window needs to pick it again when the list is another one.

use rusqlite::params_from_iter;
use rusqlite::types::Value;

use crate::ask::having;
use crate::{said, Group, Index};

/// One of the lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The artists.
    Artists,
    /// The albums.
    Albums,
    /// The folders.
    Folders,
    /// The genres.
    Genres,
}

/// What a list is ordered by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum By {
    /// The list's own order: artists, genres and folders in the alphabet, albums artist
    /// after artist and an artist's by year.
    #[default]
    Own,
    /// By name, or an album's title.
    Name,
    /// By the year an album came out, those with none last.
    Year,
    /// By how many albums an artist has, the most first.
    Albums,
    /// By how many tracks it has, the most first.
    Tracks,
}

/// A list as a question: what a row of it reads, where its rows come from with what
/// that is asked with, and the order it has by itself.
struct List {
    kind: Kind,
    id: &'static str,
    name: &'static str,
    by: &'static str,
    year: &'static str,
    albums: &'static str,
    tracks: &'static str,
    /// `FROM … WHERE …`, to which a condition can be added with `AND`.
    from: String,
    values: Vec<Value>,
    own: &'static str,
    /// Whether it is the whole list, not only those with a name in them.
    whole: bool,
}

/// How many tracks a folder holds.
const IN_FOLDER: &str = "(SELECT count(*) FROM track t WHERE t.folder = f.id)";

impl Index {
    /// Has the list `kind` come ordered `by`, turned round or not, until it is told
    /// otherwise. [`By::Own`] not turned round is how every list starts.
    pub fn arrange(&self, kind: Kind, by: By, turned: bool) {
        let mut orders = self.orders.get();
        orders[kind as usize] = (by, turned);
        self.orders.set(orders);
    }

    /// The order `list` is asked in, as what follows `ORDER BY`.
    fn ordered(&self, list: &List) -> String {
        let (by, turned) = self.orders.get()[list.kind as usize];
        let own = list.own;
        let (term, most_first) = match by {
            By::Own if turned => {
                let terms: Vec<String> = own.split(", ").map(|t| format!("{t} DESC")).collect();
                return terms.join(", ");
            }
            By::Own => return own.to_string(),
            By::Name => (list.name, false),
            By::Year => (list.year, false),
            By::Albums => (list.albums, true),
            By::Tracks => (list.tracks, true),
        };
        match (most_first != turned, by) {
            (true, _) => format!("{term} DESC, {own}"),
            // an album with no year comes after those that have one
            (false, By::Year) => format!("{term} = 0, {term}, {own}"),
            (false, _) => format!("{term}, {own}"),
        }
    }

    /// The artists of `source` whose name has `named` in it: all the music's, or those
    /// one source has a track of or lists.
    fn artists_list(&self, source: Option<i64>, named: &str) -> Result<List, String> {
        let narrowed = self.narrowed.get();
        let join = if narrowed {
            "JOIN found_artist fa ON fa.id = a.id"
        } else {
            ""
        };
        let like = "a.name LIKE ? ESCAPE '\\'";
        let list = |albums, tracks, from, values, own| List {
            kind: Kind::Artists,
            id: "a.id",
            name: "a.name",
            by: "''",
            year: "0",
            albums,
            tracks,
            from,
            values,
            own,
            whole: named.is_empty(),
        };
        Ok(match self.part(source)?.source {
            None => list(
                if narrowed { "fa.albums" } else { "a.albums" },
                if narrowed { "fa.tracks" } else { "a.tracks" },
                format!("FROM artist a {join} WHERE {like}"),
                vec![Value::Text(having(named))],
                "a.id",
            ),
            Some(source) => list(
                if narrowed { "fa.albums" } else { "i.albums" },
                if narrowed { "fa.tracks" } else { "i.tracks" },
                format!(
                    "FROM source_artist i JOIN artist a ON a.id = i.artist {join}
                     WHERE i.source = ? AND {like}"
                ),
                vec![Value::Integer(source), Value::Text(having(named))],
                "i.artist",
            ),
        })
    }

    /// The albums of `source`, by `artist` or by anyone, whose title has `named` in it.
    fn albums_list(
        &self,
        (source, artist): (Option<i64>, Option<i64>),
        named: &str,
    ) -> Result<List, String> {
        let narrowed = self.narrowed.get();
        let like = "b.title LIKE ? ESCAPE '\\'";
        let list = |tracks, from, values, own| List {
            kind: Kind::Albums,
            id: "b.id",
            name: "b.title",
            by: "a.name",
            year: "b.year",
            albums: "0",
            tracks,
            from,
            values,
            own,
            whole: named.is_empty(),
        };
        let mut list = match (self.part(source)?.source, artist) {
            (None, None) => {
                let join = if narrowed {
                    "JOIN found_album fb ON fb.id = b.id"
                } else {
                    ""
                };
                let from =
                    format!("FROM album b JOIN artist a ON a.id = b.artist {join} WHERE {like}");
                list(
                    if narrowed { "fb.tracks" } else { "b.tracks" },
                    from,
                    vec![],
                    "b.id",
                )
            }
            (None, Some(artist_id)) => {
                let join = if narrowed {
                    "JOIN found_artist_album fb ON fb.artist = aa.artist AND fb.album = aa.album"
                } else {
                    ""
                };
                let from = format!(
                    "FROM artist_album aa JOIN album b ON b.id = aa.album
                     JOIN artist a ON a.id = b.artist {join}
                     WHERE aa.artist = ? AND {like}"
                );
                list(
                    if narrowed { "fb.tracks" } else { "aa.tracks" },
                    from,
                    vec![Value::Integer(artist_id)],
                    "aa.album",
                )
            }
            (Some(source), None) => {
                let join = if narrowed {
                    "JOIN found_album fb ON fb.id = b.id"
                } else {
                    ""
                };
                let from = format!(
                    "FROM source_album i JOIN album b ON b.id = i.album
                     JOIN artist a ON a.id = b.artist {join}
                     WHERE i.source = ? AND i.artist = b.artist AND {like}"
                );
                list(
                    if narrowed { "fb.tracks" } else { "i.tracks" },
                    from,
                    vec![Value::Integer(source)],
                    "i.artist, i.album",
                )
            }
            (Some(source), Some(artist_id)) => {
                let join = if narrowed {
                    "JOIN found_artist_album fb ON fb.artist = i.artist AND fb.album = i.album"
                } else {
                    ""
                };
                let from = format!(
                    "FROM source_album i JOIN album b ON b.id = i.album
                     JOIN artist a ON a.id = b.artist {join}
                     WHERE i.source = ? AND i.artist = ? AND {like}"
                );
                list(
                    if narrowed { "fb.tracks" } else { "i.tracks" },
                    from,
                    vec![Value::Integer(source), Value::Integer(artist_id)],
                    "i.artist, i.album",
                )
            }
        };
        list.values.push(Value::Text(having(named)));
        Ok(list)
    }

    /// The albums that have tracks in `genre`, whose title has `named` in it.
    fn genre_albums_list(&self, genre: i64, named: &str) -> List {
        let narrowed = self.narrowed.get();
        let join = if narrowed {
            "JOIN found_album fb ON fb.id = b.id"
        } else {
            ""
        };
        let from = format!(
            "FROM (SELECT t.album_id AS album, count(*) AS tracks FROM track t \
             WHERE t.genre_id = ? GROUP BY t.album_id) ga \
             JOIN album b ON b.id = ga.album JOIN artist a ON a.id = b.artist {join} \
             WHERE b.title LIKE ? ESCAPE '\\'"
        );
        List {
            kind: Kind::Albums,
            id: "b.id",
            name: "b.title",
            by: "a.name",
            year: "b.year",
            albums: "0",
            tracks: if narrowed { "fb.tracks" } else { "ga.tracks" },
            from,
            values: vec![Value::Integer(genre), Value::Text(having(named))],
            own: "b.id",
            whole: named.is_empty(),
        }
    }

    /// The folders that hold tracks and whose path has `named` in it.
    fn folders_list(&self, named: &str) -> List {
        let (tracks, from) = if self.narrowed.get() {
            (
                "ff.tracks",
                "FROM folder f JOIN found_folder ff ON ff.id = f.id
                 WHERE f.path LIKE ? ESCAPE '\\'"
                    .to_string(),
            )
        } else {
            (
                IN_FOLDER,
                "FROM folder f WHERE f.path LIKE ? ESCAPE '\\'
                 AND EXISTS (SELECT 1 FROM track t WHERE t.folder = f.id)"
                    .to_string(),
            )
        };
        List {
            kind: Kind::Folders,
            id: "f.id",
            name: "f.path",
            by: "''",
            year: "0",
            albums: "0",
            tracks,
            from,
            values: vec![Value::Text(having(named))],
            own: "f.path",
            whole: named.is_empty(),
        }
    }

    /// The genres of all the music.
    fn genres_list(&self) -> List {
        let (tracks, from) = if self.narrowed.get() {
            (
                "fg.tracks",
                "FROM genre g JOIN found_genre fg ON fg.id = g.id WHERE g.tracks > 0".to_string(),
            )
        } else {
            ("g.tracks", "FROM genre g WHERE g.tracks > 0".to_string())
        };
        List {
            kind: Kind::Genres,
            id: "g.id",
            name: "g.name",
            by: "''",
            year: "0",
            albums: "0",
            tracks,
            from,
            values: Vec::new(),
            own: "g.id",
            whole: true,
        }
    }

    /// How many rows `list` has.
    fn count_of(&self, list: List) -> Result<usize, String> {
        let sql = format!("SELECT count(*) {}", list.from);
        let mut asked = self.db.prepare_cached(&sql).map_err(said)?;
        let count: i64 = asked
            .query_row(params_from_iter(list.values), |row| row.get(0))
            .map_err(said)?;
        Ok(count.max(0) as usize)
    }

    /// What a row of `list` reads, as what follows `SELECT`.
    fn read(list: &List) -> String {
        let List {
            id,
            name,
            by,
            year,
            albums,
            tracks,
            ..
        } = list;
        format!("{id}, {name}, {by}, {year}, {albums}, {tracks}")
    }

    /// Whether `list` comes in its own order, which its rows are filed in.
    fn own(&self, list: &List) -> bool {
        self.orders.get()[list.kind as usize] == (By::Own, false)
    }

    /// Puts the rows of `list` in the order asked for, each id under its row in the
    /// table `ranked`, unless they are there: a list in another order than its own is
    /// sorted once, and a page of it then costs what a page in its own order does. It
    /// is sorted again when the order, what it is narrowed to or the library is another.
    fn rank(&self, list: &List) -> Result<(), String> {
        let kind = list.kind as usize;
        let order = self.ordered(list);
        let made_for = format!(
            "{order}\n{}\n{:?}\n{}\n{}",
            list.from,
            list.values,
            self.narrows.get(),
            self.generation()?
        );
        if self.ranks.borrow()[kind] == made_for {
            return Ok(());
        }
        self.ranks.borrow_mut()[kind].clear();
        self.db
            .execute("DELETE FROM ranked WHERE kind = ?1", [kind as i64])
            .map_err(said)?;
        let sql = format!(
            "INSERT INTO ranked (kind, row, id)
             SELECT {kind}, row_number() OVER (ORDER BY {order}) - 1, {} {}",
            list.id, list.from
        );
        let mut asked = self.db.prepare_cached(&sql).map_err(said)?;
        asked
            .execute(params_from_iter(list.values.iter()))
            .map_err(said)?;
        self.ranks.borrow_mut()[kind] = made_for;
        Ok(())
    }

    /// The rows of `list` from row `from`, `most` at most, in the order it is asked in.
    fn page_of(&self, list: List, from: usize, most: usize) -> Result<Vec<Group>, String> {
        // a list of what has a name in it is asked once, for a look, and sorted as it
        // is: the list kept in order is the one a window pages through
        if !self.own(&list) && list.whole {
            self.rank(&list)?;
            // the ids at those rows first: the list is then asked for a handful of ids
            let (kind, id) = (list.kind as usize, list.id);
            let sql = format!(
                "SELECT {} {} AND {id} IN (
                     SELECT id FROM ranked WHERE kind = {kind} AND row >= ? AND row < ?)
                 ORDER BY (SELECT row FROM ranked WHERE kind = {kind} AND id = {id})",
                Index::read(&list),
                list.from
            );
            let mut values = list.values;
            let (from, most) = (from as i64, most as i64);
            values.extend([
                Value::Integer(from),
                Value::Integer(from.saturating_add(most)),
            ]);
            return self.groups(&sql, values);
        }
        let sql = format!(
            "SELECT {} {} ORDER BY {} LIMIT ? OFFSET ?",
            Index::read(&list),
            list.from,
            self.ordered(&list)
        );
        let mut values = list.values;
        values.extend([Value::Integer(most as i64), Value::Integer(from as i64)]);
        self.groups(&sql, values)
    }

    /// The one row of `list` that also meets `which`, asked with `with` after the list's
    /// own, and the row it has in the list as it is ordered now.
    fn find_in(
        &self,
        list: List,
        which: &str,
        with: Vec<Value>,
    ) -> Result<Option<(usize, Group)>, String> {
        let sql = format!(
            "SELECT {} {} AND {which} LIMIT 1",
            Index::read(&list),
            list.from
        );
        let values = list.values.iter().cloned().chain(with).collect();
        let Some(group) = self.groups(&sql, values)?.pop() else {
            return Ok(None);
        };
        if !self.own(&list) && list.whole {
            self.rank(&list)?;
            let sql = "SELECT row FROM ranked WHERE kind = ?1 AND id = ?2";
            let mut asked = self.db.prepare_cached(sql).map_err(said)?;
            let row: i64 = asked
                .query_row([list.kind as i64, group.id], |row| row.get(0))
                .map_err(said)?;
            return Ok(Some((row.max(0) as usize, group)));
        }
        // in its own order a list is filed by its ids, the folders by their paths: the
        // rows before this one are those with less
        let (less, than) = match list.kind {
            Kind::Folders => ("f.path < ?".to_string(), Value::Text(group.name.clone())),
            _ => (format!("{} < ?", list.id), Value::Integer(group.id)),
        };
        let sql = format!("SELECT count(*) {} AND {less}", list.from);
        let mut values = list.values;
        values.push(than);
        let mut asked = self.db.prepare_cached(&sql).map_err(said)?;
        let row: i64 = asked
            .query_row(params_from_iter(values), |row| row.get(0))
            .map_err(said)?;
        Ok(Some((row.max(0) as usize, group)))
    }

    /// How many artists `source` has whose name has `named` in it; all of them for an
    /// empty `named`.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn artist_count(&self, source: Option<i64>, named: &str) -> Result<usize, String> {
        self.count_of(self.artists_list(source, named)?)
    }

    /// The artists that the albums of `source` are by, and those it lists, from row
    /// `from`: those whose name has `named` in it, all of them for an empty `named`.
    /// They count the albums and the tracks `source` has of them. In the alphabet,
    /// unless another order was asked for ([`Index::arrange`]).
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
        self.page_of(self.artists_list(source, named)?, from, most)
    }

    /// The artist called `name` among those [`Index::artists`] gives of `source`, narrowed
    /// or not and ordered as they are now, and its row there; `None` when it is not
    /// among them.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn artist_named(
        &self,
        source: Option<i64>,
        name: &str,
    ) -> Result<Option<(usize, Group)>, String> {
        let list = self.artists_list(source, "")?;
        self.find_in(list, "a.name = ?", vec![Value::Text(name.into())])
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
        self.count_of(self.albums_list((source, artist), named)?)
    }

    /// The albums of `source`, by `artist` or by anyone, whose title has `named` in it,
    /// from row `from`: an artist's by year, artists in the alphabet, unless another
    /// order was asked for ([`Index::arrange`]). They count the tracks `source` has of
    /// them.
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
        self.page_of(self.albums_list((source, artist), named)?, from, most)
    }

    /// The album titled `title` by the artist called `by` among those [`Index::albums`]
    /// gives of `source` and `artist`, and its row there; `None` when it is not among
    /// them.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn album_named(
        &self,
        source: Option<i64>,
        artist: Option<i64>,
        (title, by): (&str, &str),
    ) -> Result<Option<(usize, Group)>, String> {
        let list = self.albums_list((source, artist), "")?;
        let with = vec![Value::Text(by.into()), Value::Text(title.into())];
        self.find_in(list, "a.name = ? AND b.title = ?", with)
    }

    /// How many albums have tracks in `genre` and whose title has `named` in it.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn genre_album_count(&self, genre: i64, named: &str) -> Result<usize, String> {
        self.count_of(self.genre_albums_list(genre, named))
    }

    /// The albums that have tracks in `genre`, from row `from`, whose title has `named`
    /// in it.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn genre_albums(
        &self,
        genre: i64,
        named: &str,
        from: usize,
        most: usize,
    ) -> Result<Vec<Group>, String> {
        self.page_of(self.genre_albums_list(genre, named), from, most)
    }

    /// The album titled `title` by `by` among those [`Index::genre_albums`] gives, and
    /// its row there; `None` when it is not among them.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn genre_album_named(
        &self,
        genre: i64,
        (title, by): (&str, &str),
    ) -> Result<Option<(usize, Group)>, String> {
        let list = self.genre_albums_list(genre, "");
        let with = vec![Value::Text(by.into()), Value::Text(title.into())];
        self.find_in(list, "a.name = ? AND b.title = ?", with)
    }

    /// The album with the id `id` among those [`Index::albums`] gives of `source`, by
    /// anyone; `None` when it is not among them.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn album_with_id(&self, source: Option<i64>, id: i64) -> Result<Option<Group>, String> {
        let list = self.albums_list((source, None), "")?;
        let sql = format!(
            "SELECT {} {} AND b.id = ? LIMIT 1",
            Index::read(&list),
            list.from
        );
        let mut values = list.values;
        values.push(Value::Integer(id));
        Ok(self.groups(&sql, values)?.pop())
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
        self.count_of(self.folders_list(named))
    }

    /// The folders that hold tracks, from row `from`: each with its path as its name and
    /// how many tracks are in it. By their paths in the alphabet, unless another order
    /// was asked for ([`Index::arrange`]).
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn folders(&self, named: &str, from: usize, most: usize) -> Result<Vec<Group>, String> {
        self.page_of(self.folders_list(named), from, most)
    }

    /// The folder at `path` among those [`Index::folders`] gives, and its row there.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn folder_named(&self, path: &str) -> Result<Option<(usize, Group)>, String> {
        let with = vec![Value::Text(path.into())];
        self.find_in(self.folders_list(""), "f.path = ?", with)
    }

    /// The genres of all the music, from row `from`: in the alphabet, unless another
    /// order was asked for ([`Index::arrange`]).
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn genres(&self, from: usize, most: usize) -> Result<Vec<Group>, String> {
        self.page_of(self.genres_list(), from, most)
    }

    /// How many genres all the music has.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn genre_count(&self) -> Result<usize, String> {
        self.count_of(self.genres_list())
    }

    /// The genre called `name` among those [`Index::genres`] gives, and its row there.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn genre_named(&self, name: &str) -> Result<Option<(usize, Group)>, String> {
        let with = vec![Value::Text(name.into())];
        self.find_in(self.genres_list(), "g.name = ?", with)
    }

    /// The catalogs the index has, in their order: each with its row as its id, for
    /// [`View::within`], its key and how many tracks it has. The listener's files are not
    /// among them.
    ///
    /// # Errors
    /// Says why the file could not be read.
    ///
    /// [`View::within`]: crate::View::within
    pub fn catalogs(&self) -> Result<Vec<Group>, String> {
        let sql = "SELECT s.id, s.name, s.key, 0, 0,
                          (SELECT count(*) FROM track t WHERE t.source = s.id)
                   FROM source s ORDER BY s.rank";
        self.groups(sql, vec![])
    }

    /// The groups `sql` finds, asked with `values`.
    fn groups(&self, sql: &str, values: Vec<Value>) -> Result<Vec<Group>, String> {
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
