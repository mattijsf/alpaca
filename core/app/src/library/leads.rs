// SPDX-License-Identifier: GPL-3.0-or-later

//! Where a cell of a track leads: its artist's name to the artist, its album's title to
//! the album, its source's name to the source. The window goes there as by the picks
//! the listener would make: the place, the artist, the album; what was searched for is
//! emptied, so that all of it shows. A name the library does not list is searched for
//! instead, which also asks the music sources for it.

use alpaca_library::{Index, Track};
use alpaca_ui::browser::Pane;
use alpaca_ui::field::Field;

use super::again::Keep;
use super::window::{Col, Place, SideRow, Window, NARROWED_BY};

impl Window {
    /// What the track at `row` says in the column at `column` was pressed: the window
    /// shows what it names. Nothing for a column that leads nowhere.
    pub(super) fn led(&mut self, index: &Index, row: usize, column: usize) {
        let Some(track) = self.tracks(index, row, 1).pop() else {
            return;
        };
        // a second press right after it would be on whatever is under the mouse then
        self.last_row = None;
        match self.cols.get(column) {
            Some(Col::Artist) if !track.artist.is_empty() => self.show_artist(index, &track),
            Some(Col::Album) if !track.album.is_empty() => self.show_album(index, &track),
            Some(Col::Source) => {
                self.browser.field = Field::default();
                self.go(index, Place::Source(track.source));
            }
            _ => {}
        }
    }

    /// Picks `place` down the side, as a press on its row does. Nothing when it is
    /// picked, or not there.
    fn go(&mut self, index: &Index, place: Place) {
        let is = |row: &SideRow| matches!(row, SideRow::At(at, ..) if *at == place);
        let row = self.side.iter().position(is);
        if row.is_none() || place == self.place() {
            return;
        }
        self.browser.choose(Pane::Side, row);
        self.picked(index, Pane::Side);
    }

    /// Goes where artists and albums are listed, all of them: the place picked when it
    /// has them, else all the music; nothing is searched for, and nothing is picked.
    fn home(&mut self, index: &Index) {
        self.browser.field = Field::default();
        if !self.by_artist() {
            self.go(index, Place::Audio);
        }
        // the lists whole, for a name to be found among them
        self.narrow(index, NARROWED_BY);
        (self.artist, self.album, self.album_of) = (None, None, None);
        (self.found.artist, self.found.album) = (None, None);
    }

    /// Shows the artist `track` is by: picked among the artists, with all the albums and
    /// tracks of it.
    fn show_artist(&mut self, index: &Index, track: &Track) {
        self.home(index);
        let listed = index.artist_named(self.source(), &track.artist);
        if !matches!(listed, Ok(Some(_))) {
            return self.search(index, &track.artist);
        }
        // by its name: the lists are counted again, and it is picked at its row
        self.artist = Some((0, track.artist.clone()));
        self.again(index, Keep::Picked, NARROWED_BY);
    }

    /// Shows the album `track` is on: picked among the albums of who it is by.
    fn show_album(&mut self, index: &Index, track: &Track) {
        self.home(index);
        let source = self.source();
        // a track the index does not hold says its album by its title alone
        let listed = match track.album_id {
            0 => {
                let named = index.album_named(source, None, (&track.album, &track.artist));
                named.map(|found| found.map(|(_, album)| album))
            }
            id => index.album_with_id(source, id),
        };
        let Ok(Some(album)) = listed else {
            return self.search(index, &format!("{} {}", track.artist, track.album));
        };
        // both by their names: the lists are counted again, and each is picked at its row
        self.artist = Some((0, album.by.clone()));
        (self.album, self.album_of) = (Some(album.id), Some(album));
        self.again(index, Keep::Picked, NARROWED_BY);
    }

    /// Searches for `text` in the place picked, as if it were typed.
    fn search(&mut self, index: &Index, text: &str) {
        self.browser.field = Field::new(text.trim());
        self.searched(index);
    }
}
