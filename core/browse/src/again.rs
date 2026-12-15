// SPDX-License-Identifier: GPL-3.0-or-later

//! The library's window when its lists become other ones under what is picked: a search
//! narrows them, a column's title puts one in another order, a scan puts the library in
//! order anew. What was picked is found again by its name, at the row it has now.

use std::time::Instant;

use alpaca_library::{By, Index, Kind};
use alpaca_ui::browser::Pane;

use crate::window::{Place, SideRow, Window, BROADLY, NARROWED_BY};

/// How much of what the window shows stays when its lists are counted again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// The lists are the same but for what a scan changed: they stay where they were
    /// scrolled to, the tracks picked stay picked while there are as many, and so does
    /// an artist or an album of a source.
    All,
    /// The same lists in another order: what is picked stays picked, at its new row.
    Picked,
    /// Other lists, as a search makes them: what is picked in the index's lists stays
    /// while it is among them.
    Named,
}

impl Window {
    /// What the first list over the tracks is a list of; `None` where there is none, or
    /// it is the sources' to say.
    pub fn kind(&self) -> Option<Kind> {
        match self.place() {
            Place::Audio | Place::Artists | Place::Source(_) => Some(Kind::Artists),
            Place::Albums => Some(Kind::Albums),
            Place::Folders => Some(Kind::Folders),
            Place::Genres => Some(Kind::Genres),
            _ => None,
        }
    }

    /// Narrows the lists over the tracks to what the search finds, when it finds no
    /// more than `most` tracks; in a place with no such list they are whole.
    pub fn narrow(&mut self, index: &Index, most: usize) {
        let typed = match self.kind() {
            Some(_) => self.browser.field.text().to_string(),
            None => String::new(),
        };
        let narrowed = index.narrow(self.source(), &typed, most).unwrap_or(false);
        self.broad = !narrowed && !typed.trim().is_empty() && most < BROADLY;
        self.narrowed_by = most;
    }

    /// What is searched for changed. The lists over the tracks are those it finds, and
    /// what is picked in them stays picked while it is among them; in a place without
    /// such lists the tracks are searched.
    pub fn searched(&mut self, index: &Index) {
        self.typed = Some(Instant::now());
        match self.place() {
            // a playlist's tracks are searched where they are kept
            Place::Playlists | Place::List(_) => {}
            _ if self.kind().is_some() => self.again(index, Keep::Named, NARROWED_BY),
            _ => self.count(index, Pane::Tracks),
        }
    }

    /// A press on a column's title of one of the lists over the tracks asked for
    /// another order: the list says which column and whether turned round, or that its
    /// own order is back. What is picked stays picked, at its new row.
    pub fn arranged(&mut self, index: &Index, pane: Pane) {
        let kind = match pane {
            Pane::Artists => self.kind(),
            Pane::Albums if self.has_albums() => Some(Kind::Albums),
            _ => None,
        };
        // the playlists stay in the order their sources have them
        let Some(kind) = kind else {
            self.browser.list_mut(pane).sorted = None;
            return;
        };
        let by = |column: usize| match (kind, column) {
            (_, 0) => Some(By::Name),
            (Kind::Artists, 1) => Some(By::Albums),
            (Kind::Albums, 1) => Some(By::Year),
            (Kind::Folders | Kind::Genres, 1) => Some(By::Tracks),
            (_, 2) => Some(By::Tracks),
            _ => None,
        };
        // a column with nothing in it is no way to sort
        let asked = self.browser.list(pane).sorted;
        let asked = asked.and_then(|(column, turned)| Some((column, by(column)?, turned)));
        self.marks[kind as usize] = asked.map(|(column, _, turned)| (column, turned));
        self.browser.list_mut(pane).sorted = self.marks[kind as usize];
        match asked {
            Some((_, by, turned)) => index.arrange(kind, by, turned),
            None => index.arrange(kind, By::Own, false),
        }
        self.again(index, Keep::Picked, self.narrowed_by);
    }

    /// The index was put in order again since the lists were counted: ids are other ones
    /// now, and rows may be. What was picked is found again by its name, and the lists
    /// stay where they were scrolled to ([`Window::again`]).
    pub fn refresh(&mut self, index: &Index) {
        let generation = index.generation().unwrap_or(0);
        if generation == self.seen {
            return;
        }
        // a window that is new finds the lists in their own order, whatever the one
        // before it left them in
        if self.seen < 0 {
            for kind in [Kind::Artists, Kind::Albums, Kind::Folders, Kind::Genres] {
                index.arrange(kind, By::Own, false);
            }
        }
        self.seen = generation;
        // a source that was listed anew may have other playlists
        self.relist = true;
        self.sources(index);
        // the place the window was left at the last time
        let wanted = self.wanted.take().and_then(|wanted| {
            let is = |row: &SideRow| matches!(row, SideRow::At(_, name) if *name == wanted);
            self.side.iter().position(is)
        });
        if let Some(row) = wanted.filter(|row| self.browser.list(Pane::Side).chosen() != Some(*row))
        {
            self.browser.choose(Pane::Side, Some(row));
            self.picked(index, Pane::Side);
        }
        // narrowed as it was: a search that was narrowed once the typing rested is not
        // counted as typed anew
        self.again(index, Keep::All, self.narrowed_by);
    }

    /// Counts the lists again, narrowed to what a search of no more than `most` tracks
    /// finds, and picks what was picked again by its name: an artist, a folder or a genre
    /// and an album, each at the row it has now. `keep` says what else stays; unless it
    /// is all, each list shows what is picked in it, and the tracks from their start.
    pub fn again(&mut self, index: &Index, keep: Keep, most: usize) {
        let kept = keep == Keep::All;
        let lends = keep != Keep::Named;
        let place = self.place();
        // the playlists are the sources' to say, and nothing of them is the index's
        if place.in_list() {
            return;
        }
        let lists = [Pane::Artists, Pane::Albums, Pane::Tracks];
        let firsts = lists.map(|pane| self.browser.list(pane).first());
        let tracks = self.indexed;
        let artist = self.artist.take().map(|(_, name)| name);
        let album = self.album.take().and(self.album_of.take());
        let lent = (self.found.artist.take(), self.found.album.take());
        (self.keeping, self.putting_off) = (kept, true);
        self.narrow(index, most);
        self.count(index, Pane::Side);
        let again = artist.and_then(|name| {
            let found = match place {
                Place::Folders => index.folder_named(&name),
                Place::Genres => index.genre_named(&name),
                _ => index.artist_named(self.source(), &name),
            };
            found.ok().flatten()
        });
        if let Some((row, group)) = again {
            // after the row for all of them
            self.browser.choose(Pane::Artists, Some(row + 1));
            self.artist_bare = group.tracks == 0 && self.by_artist();
            self.artist = Some((group.id, group.name));
            self.count(index, Pane::Artists);
        } else if lent.0.is_some() && lends {
            // an artist found at a source is picked again when the source says it again
            self.found.artist = lent.0;
            self.count(index, Pane::Artists);
        }
        let first = self.artist.as_ref().map(|(id, _)| *id);
        let again = album.filter(|_| self.has_albums()).and_then(|album| {
            let found = match (place, first) {
                (Place::Genres, Some(genre)) => {
                    index.genre_album_named(genre, (&album.name, &album.by))
                }
                _ => index.album_named(
                    self.source(),
                    first.filter(|_| self.by_artist()),
                    (&album.name, &album.by),
                ),
            };
            found.ok().flatten()
        });
        if let Some((row, group)) = again {
            self.browser.choose(Pane::Albums, Some(row + 1));
            self.album = Some(group.id);
            self.album_of = Some(group);
            self.count(index, Pane::Albums);
        } else if lent.1.is_some() && lends {
            self.found.album = lent.1;
        }
        // the tracks, once: of what is picked now
        self.putting_off = false;
        self.count(index, Pane::Tracks);
        self.keeping = false;
        if !kept {
            return;
        }
        // other tracks than before: the rows picked would be other tracks
        if self.indexed != tracks {
            self.browser.choose(Pane::Tracks, None);
        }
        for (pane, first) in lists.into_iter().zip(firsts) {
            self.browser.list_mut(pane).set_first(first);
        }
    }
}
