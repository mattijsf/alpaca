// SPDX-License-Identifier: GPL-3.0-or-later

//! Album covers for the window: which are wanted, and those kept. A cover is read off the
//! thread that draws by the host's [`Reader`], which knows where pictures are on its
//! system: in a file or beside it, from a music source, from a phone's media index. What
//! the reader gives is kept while it is likely to be looked at again, made as small as
//! the list shows it.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use alpaca_ui::paint::Picture;

/// How many covers are kept at most: those last asked for.
const KEPT: usize = 240;
/// The memory the covers kept may take, in bytes: of large ones fewer are kept.
const MEMORY: usize = 12 * 1024 * 1024;

/// Where an album's cover is read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Where {
    /// A track of the album, by where it plays from.
    Track(String),
    /// An album a music source found: the source's id, and the album's id there.
    Lent(String, String),
}

/// A cover to read: the album it is for, among the albums of one ordering of the index,
/// where it is read from, and the side of the square it is to be, in pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    /// The album, by what its cover is kept by ([`crate::key`]).
    pub album: i64,
    /// The ordering of the index the album's id is of.
    pub generation: i64,
    /// Where the cover is read from.
    pub from: Where,
    /// The side of the square it is made to, in pixels.
    pub side: i32,
}

/// What came of reading a cover.
#[derive(Debug, Clone)]
pub enum Read {
    /// It was let go unread: more were asked for than a window shows. It is asked for
    /// again when its row is still in sight.
    LetGo,
    /// The album has none.
    None,
    /// The cover: best a square of the side asked for, made so off the thread that
    /// draws; another is made one when it is taken.
    Cover(Picture),
}

/// What came of an [`Ask`]: its album, generation and side, and what was read.
#[derive(Debug, Clone)]
pub struct Answer {
    /// The album.
    pub album: i64,
    /// The ordering of the index the album's id is of.
    pub generation: i64,
    /// The side the cover was asked at: one asked at another than is wanted now is of
    /// no use.
    pub side: i32,
    /// What was read.
    pub read: Read,
}

impl Answer {
    /// The answer to `ask`: `read`.
    pub fn to(ask: &Ask, read: Read) -> Answer {
        Answer {
            album: ask.album,
            generation: ask.generation,
            side: ask.side,
            read,
        }
    }
}

/// What reads covers for [`Covers`], off the thread that draws: the host's.
pub trait Reader {
    /// Takes `ask` on, to be answered later. False when it cannot be read at all.
    fn ask(&mut self, ask: Ask) -> bool;

    /// The answers since the last look.
    fn answers(&mut self) -> Vec<Answer>;
}

/// The covers the window has, and the reader that reads more.
pub struct Covers<R> {
    reader: R,
    /// The ordering of the index the albums' ids are of, and the side covers are made to.
    generation: i64,
    side: i32,
    /// The covers by album: `None` for an album that has none.
    have: HashMap<i64, Option<Arc<Picture>>>,
    /// The albums of `have`, the one asked for longest ago first.
    order: VecDeque<i64>,
    /// The albums asked for and not answered yet.
    waiting: Vec<i64>,
    /// Covers made smaller than they were read, by album and by the side they are made
    /// to: for a row or a tile that shows them smaller.
    small: HashMap<(i64, i32), Arc<Picture>>,
    /// How many covers are kept, when fewer than [`KEPT`] are wanted; 0 for that many.
    most: usize,
    /// The album last asked for: its cover is the one that shows, and stays.
    last: Option<i64>,
    /// Whether `most` follows the size of the covers, not what the maker said.
    sized: bool,
}

impl<R: Reader + Default> Default for Covers<R> {
    fn default() -> Covers<R> {
        Covers::new(R::default())
    }
}

impl<R: Reader> Covers<R> {
    /// No covers yet, read by `reader`; as many kept as some megabytes hold.
    pub fn new(reader: R) -> Covers<R> {
        Covers {
            reader,
            generation: 0,
            side: 0,
            have: HashMap::new(),
            order: VecDeque::new(),
            waiting: Vec::new(),
            small: HashMap::new(),
            most: 0,
            last: None,
            sized: false,
        }
    }

    /// Covers of which only `most` are kept: for large ones, of which few show.
    pub fn few(most: usize, reader: R) -> Covers<R> {
        Covers {
            most,
            ..Covers::new(reader)
        }
    }

    /// The reader.
    pub fn reader(&mut self) -> &mut R {
        &mut self.reader
    }

    /// The covers are for the index as ordered at `generation`, `side` pixels a side:
    /// when either is another than before, what was kept is of no use.
    pub fn fresh(&mut self, generation: i64, side: i32) {
        if (generation, side) != (self.generation, self.side) {
            (self.generation, self.side) = (generation, side);
            // as many as some megabytes hold: fewer of large ones
            if self.most == 0 || self.sized {
                let each = (side.max(1) as usize).pow(2) * 4;
                (self.most, self.sized) = ((MEMORY / each).clamp(24, KEPT), true);
            }
            self.have.clear();
            self.order.clear();
            self.waiting.clear();
            self.small.clear();
        }
    }

    /// The cover of `album` as a square of `side` pixels, made from the one that was
    /// read; `None` when that was not read yet, or there is none.
    pub fn small(&mut self, album: i64, side: i32) -> Option<Arc<Picture>> {
        let cover = self.have.get(&album).cloned().flatten()?;
        // as it is, when it is no larger than asked for
        if cover.w <= side {
            return Some(cover);
        }
        if let Some(small) = self.small.get(&(album, side)) {
            return Some(small.clone());
        }
        // those of covers that are let go meanwhile go in one sweep
        if self.small.len() > 2 * KEPT {
            self.small.clear();
        }
        let small = Arc::new(cover.square(side)?);
        self.small.insert((album, side), small.clone());
        Some(small)
    }

    /// As many covers are kept as show at once, `shown`, however large they are: fewer
    /// and each that came would push out one that shows.
    pub fn at_least(&mut self, shown: usize) {
        if self.sized {
            self.most = self.most.max(shown + shown / 4);
        }
    }

    /// The cover of `album`, when it was read and there is one.
    pub fn of(&self, album: i64) -> Option<Arc<Picture>> {
        self.have.get(&album).cloned().flatten()
    }

    /// Whether `album`'s cover was read, or is asked for.
    pub fn asked(&self, album: i64) -> bool {
        self.have.contains_key(&album) || self.waiting.contains(&album)
    }

    /// Asks the reader for the cover of `album`, to be read from `from`.
    pub fn ask(&mut self, album: i64, from: Where) {
        let ask = Ask {
            album,
            generation: self.generation,
            from,
            side: self.side,
        };
        self.last = Some(album);
        if self.reader.ask(ask) {
            self.waiting.push(album);
        }
    }

    /// Takes the covers read since the last look. True when one came that shows.
    pub fn take(&mut self) -> bool {
        let mut came = false;
        for answer in self.reader.answers() {
            if answer.generation != self.generation {
                continue;
            }
            self.waiting.retain(|album| *album != answer.album);
            let cover = match answer.read {
                // it is asked for again when its row is still in sight; so is one that
                // was read as large as covers were wanted before
                Read::LetGo => continue,
                _ if answer.side != self.side => continue,
                Read::None => None,
                Read::Cover(cover) if (cover.w, cover.h) == (self.side, self.side) => {
                    Some(Arc::new(cover))
                }
                Read::Cover(cover) => cover.square(self.side).map(Arc::new),
            };
            came |= cover.is_some();
            self.have.insert(answer.album, cover);
            self.order.push_back(answer.album);
            let most = if self.most == 0 { KEPT } else { self.most };
            while self.order.len() > most {
                // the oldest goes, but not the one that was asked for last
                let old = self.order.iter().position(|old| Some(*old) != self.last);
                let Some(old) = old.and_then(|at| self.order.remove(at)) else {
                    break;
                };
                self.have.remove(&old);
            }
        }
        came
    }

    /// Whether covers are being read.
    pub fn reading(&self) -> bool {
        !self.waiting.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reader that keeps what it is asked, and answers what a test hands it.
    #[derive(Default)]
    struct Hand {
        asked: Vec<Ask>,
        answers: Vec<Answer>,
    }

    impl Reader for Hand {
        fn ask(&mut self, ask: Ask) -> bool {
            self.asked.push(ask);
            true
        }

        fn answers(&mut self) -> Vec<Answer> {
            std::mem::take(&mut self.answers)
        }
    }

    /// A picture of one color, `side` pixels a side.
    fn picture(side: i32) -> Picture {
        Picture {
            w: side,
            h: side,
            pixels: vec![0xff11_2233; (side * side) as usize],
        }
    }

    fn track(n: i64) -> Where {
        Where::Track(format!("track {n}"))
    }

    #[test]
    fn a_cover_asked_for_is_kept_as_large_as_asked_once_it_is_read() {
        let mut covers = Covers::new(Hand::default());
        covers.fresh(1, 8);
        covers.ask(5, track(5));
        assert!(covers.asked(5) && covers.reading());
        let ask = covers.reader().asked.remove(0);
        assert_eq!((ask.album, ask.generation, ask.side), (5, 1, 8));
        // read larger than asked, it is made to the side asked for
        covers
            .reader()
            .answers
            .push(Answer::to(&ask, Read::Cover(picture(32))));
        assert!(covers.take());
        assert!(!covers.reading());
        assert_eq!(covers.of(5).map(|cover| cover.w), Some(8));
        assert_eq!(covers.small(5, 4).map(|cover| cover.w), Some(4));
        // an album with none is known to have none
        covers.ask(6, track(6));
        let ask = covers.reader().asked.remove(0);
        covers.reader().answers.push(Answer::to(&ask, Read::None));
        assert!(!covers.take());
        assert!(covers.asked(6) && covers.of(6).is_none());
    }

    #[test]
    fn what_was_let_go_or_asked_for_another_order_or_size_is_asked_for_again() {
        let mut covers = Covers::new(Hand::default());
        covers.fresh(1, 8);
        covers.ask(5, track(5));
        let ask = covers.reader().asked.remove(0);
        covers.reader().answers.push(Answer::to(&ask, Read::LetGo));
        covers.take();
        assert!(!covers.asked(5), "let go: to be asked again");
        // read for the index as it was ordered before: of no use
        covers.ask(5, track(5));
        let ask = covers.reader().asked.remove(0);
        covers.fresh(2, 8);
        covers
            .reader()
            .answers
            .push(Answer::to(&ask, Read::Cover(picture(8))));
        assert!(!covers.take());
        assert!(!covers.asked(5));
        // read at another size than is wanted now
        covers.ask(5, track(5));
        let mut ask = covers.reader().asked.remove(0);
        ask.side = 16;
        covers
            .reader()
            .answers
            .push(Answer::to(&ask, Read::Cover(picture(16))));
        assert!(!covers.take());
        assert!(!covers.asked(5));
    }

    #[test]
    fn the_oldest_covers_go_but_not_the_one_asked_for_last() {
        let mut covers = Covers::few(2, Hand::default());
        covers.fresh(1, 4);
        for album in [1, 2, 3] {
            covers.ask(album, track(album));
        }
        let asked = std::mem::take(&mut covers.reader().asked);
        // the one asked for last comes first, and stays while the others push in
        for ask in asked.iter().rev() {
            covers
                .reader()
                .answers
                .push(Answer::to(ask, Read::Cover(picture(4))));
        }
        covers.take();
        assert!(covers.of(3).is_some(), "asked for last");
        assert!(covers.of(2).is_none(), "the oldest of the others");
        assert!(covers.of(1).is_some());
    }
}
