// SPDX-License-Identifier: GPL-3.0-or-later

//! The covers the window shows: of the albums in sight, small at the start of each track
//! in sight, and large in the card over the tracks of the album picked. Those not known
//! yet are asked for ([`Covers`]); the window shows what came so far.

use std::sync::Arc;

use alpaca_library::{Index, Scope, View};
use alpaca_ui::browser::{Pane, HEAD_PICTURE};
use alpaca_ui::list::{PICTURE, THUMB, TILE_PICTURE};
use alpaca_ui::paint::Picture;

use crate::covers::{Covers, Reader, Where};
use crate::screen::Pictures;
use crate::window::{Pages, Window};

/// The pictures the window shows beside the covers in its list of albums.
#[derive(Default)]
pub struct Art {
    /// The small picture of each track that shows, row for row; none for a list whose
    /// tracks have no pictures.
    pub thumbs: Vec<Option<Arc<Picture>>>,
    /// The cover of the album picked, for the card over its tracks.
    pub cover: Option<Arc<Picture>>,
    /// The cover of each album that shows, row for row, made as large as its tile shows
    /// it; empty for albums in rows, whose covers show as they were read.
    pub tiles: Vec<Option<Arc<Picture>>>,
}

impl Art {
    /// The pictures to paint: these, and the albums' covers that `covers` gives.
    pub fn with(self, covers: &dyn Fn(i64) -> Option<Arc<Picture>>) -> Pictures<'_> {
        Pictures {
            covers,
            thumbs: self.thumbs,
            cover: self.cover,
            tiles: self.tiles,
        }
    }
}

impl Window {
    /// Asks for the covers the window shows on `pages` where they are not known yet, of
    /// `covers` for its lists and of `large` for the card over the tracks, and gives those
    /// that are known, on a screen of `scale` pixels a unit.
    pub fn pictures<R: Reader>(
        &self,
        (index, pages): (&Index, &Pages),
        (covers, large): (&mut Covers<R>, &mut Covers<R>),
        scale: f32,
    ) -> Art {
        // a track of an album, for its cover to be read from
        let first = |album: i64| {
            let first = index.tracks(&View::of(Scope::Album(album)), 0, 1);
            let track = first.ok().and_then(|mut found| found.pop())?;
            Some(Where::Track(track.location))
        };
        // an album a source found, by its id there
        let lent = |shelf: usize, id: &str| {
            let key = &self.sources.get(shelf)?.key;
            Some(Where::Lent(key.clone(), id.to_string()))
        };
        let px = |units: i32| (units as f32 * scale).round() as i32;
        let generation = index.generation().unwrap_or(0);
        // albums as tiles show their covers larger
        let tiles = self.browser.list(Pane::Albums).tiles();
        // Keep one consistent cover size in compact mode so switching between Albums
        // (tiles) and track/artist views reuses cached covers via `covers.small` instead
        // of evicting and reloading every cover.
        let side = if tiles || self.browser.compact() {
            px(TILE_PICTURE).min(2 * TILE_PICTURE)
        } else {
            px(PICTURE)
        };
        covers.fresh(generation, side);
        covers.at_least(pages.ids.len() + pages.of.len());
        covers.take();
        large.fresh(generation, px(HEAD_PICTURE));
        large.take();
        // the albums in sight
        for album in pages.ids.iter().flatten() {
            if covers.asked(*album) {
                continue;
            }
            let found = pages.lent.iter().find(|(key, ..)| key == album);
            let from = match found {
                Some((_, shelf, id)) => lent(*shelf, id),
                None => first(*album),
            };
            if let Some(from) = from {
                covers.ask(*album, from);
            }
        }
        let mut art = Art::default();
        // a tile's cover as large as the tile shows it
        if tiles {
            let side = px(self.browser.list(Pane::Albums).tile_picture());
            let made = pages.ids.iter().map(|album| covers.small((*album)?, side));
            art.tiles = made.collect();
        }
        // the albums the tracks in sight are on, small at each track's start
        if self.browser.list(Pane::Tracks).pictured() {
            let side = px(self.browser.list(Pane::Tracks).picture_side().max(THUMB));
            for (album, location) in &pages.of {
                if *album != 0 && !covers.asked(*album) {
                    covers.ask(*album, Where::Track(location.clone()));
                }
                art.thumbs.push(covers.small(*album, side));
            }
        }
        // the album picked, large in the card over its tracks: the index's, or one a
        // source found
        let found = self.found.album.as_ref().and_then(|(shelf, group)| {
            let key = crate::key(&self.sources.get(*shelf)?.key, &group.id);
            Some((key, lent(*shelf, &group.id)))
        });
        let picked = match (found, self.album) {
            (Some(found), _) => Some(found),
            (None, Some(album)) => Some((album, None)),
            (None, None) => None,
        };
        if let Some((album, from)) = picked.filter(|_| self.browser.head.is_some()) {
            if !large.asked(album) {
                // an album of the index is read from a track of it
                if let Some(from) = from.or_else(|| first(album)) {
                    large.ask(album, from);
                }
            }
            // until it is read, the small one the list of albums has
            art.cover = large.of(album).or_else(|| covers.of(album));
        }
        art
    }
}
