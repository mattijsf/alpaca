// SPDX-License-Identifier: GPL-3.0-or-later

//! A view of tracks kept as a list: one in another order than the library's, or of
//! tracks no index finds, is worked out once into a table of rows, and a page of it then
//! costs what a page of all the music does.

use rusqlite::params_from_iter;

use crate::ask::{conditions, order, track, words};
use crate::{said, Index, Scope, Sort, Track, View};

/// The same of the tracks of the list kept ([`Index::keep`]), from its rows.
const KEPT_TRACK: &str = "SELECT t.id, f.path, t.name, t.title, t.artist, t.album, t.genre,
    t.year, t.track, t.length_ms, t.plays, t.source, s.place, t.album_id, t.rating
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
pub(crate) fn by_place(view: &View) -> bool {
    let plain = view.sort == Sort::Library && !view.turned;
    plain
        && match view.scope {
            Scope::All => true,
            Scope::Artist(_)
            | Scope::Album(_)
            | Scope::ArtistAlbum(_, _)
            | Scope::Genre(_)
            | Scope::GenreAlbum(_, _)
            | Scope::Folder(_) => words(&view.search).is_empty(),
            Scope::Played | Scope::Unplayed | Scope::Rated => false,
        }
}

impl Index {
    /// Keeps the tracks of `view` as a list, each under its row, and says how many there
    /// are: a view in another order than the library's, or of tracks no index finds, is
    /// worked out once, and a page of it then costs what a page of all the music does.
    /// The list is made again when the view is another, when the library was put in
    /// order again and when a play was counted.
    pub(crate) fn keep(&self, view: &View) -> Result<usize, String> {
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
    pub(crate) fn unkeep(&self) {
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

    /// A rating changed: a list kept that goes by rating is another one now.
    pub(crate) fn unkeep_ratings(&self) {
        let by_rating = |kept: &Kept| {
            matches!(kept.view.scope, Scope::Rated) || matches!(kept.view.sort, Sort::Rating)
        };
        if self.kept.borrow().as_ref().is_some_and(by_rating) {
            self.unkeep();
        }
    }

    /// A page of the list kept of `view`, which is made when it is not there.
    pub(crate) fn kept_page(
        &self,
        view: &View,
        from: i64,
        most: i64,
    ) -> Result<(Vec<Track>, i64), String> {
        let count = self.keep(view)? as i64;
        let sql = format!("{KEPT_TRACK} WHERE k.row > ?1 AND k.row <= ?2 ORDER BY k.row");
        let mut asked = self.db.prepare_cached(&sql).map_err(said)?;
        let rows = asked
            .query_map([from, from.saturating_add(most)], track)
            .map_err(said)?;
        let rows: Vec<Track> = rows.collect::<Result<_, _>>().map_err(said)?;
        Ok((rows, (count - from).clamp(0, most)))
    }
}
