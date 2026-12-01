// SPDX-License-Identifier: GPL-3.0-or-later

//! Album covers for the library's window. A cover is read from one of the album's files,
//! or from a picture beside it, or asked of the music source the album is of. That is
//! done off the main thread, on one thread for files and one for sources, so a slow
//! source does not hold up the files' covers. A cover is made as small as the list shows
//! it and kept while it is likely to be looked at again. A file's cover is not stored: it
//! costs its reading the first time its row comes into sight. A picture a source gave is
//! kept in a folder ([`Store`]), so that the source is asked for it once: the next run
//! reads it there, on the thread for files, also while the source is away.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use alpaca_sources::MusicSource;
use alpaca_ui::paint::Picture;

use super::kept::Store;

/// How many covers are kept at most: those last asked for.
const KEPT: usize = 240;
/// The memory the covers kept may take, in bytes: of large ones fewer are kept.
const MEMORY: usize = 12 * 1024 * 1024;
/// How many covers wait to be read at most: a list scrolled fast asks for more than it
/// goes on to show, and the oldest of them are let go.
const WAITING: usize = 32;
/// The names a folder's picture of its album goes by, without their endings.
const NAMES: [&str; 5] = ["cover", "folder", "front", "album", "albumart"];
/// The endings of such a picture.
const ENDINGS: [&str; 3] = ["jpg", "jpeg", "png"];
/// The largest picture file that is read, in bytes.
const LARGEST: u64 = 24 * 1024 * 1024;
/// The folder, beside the settings, the sources' pictures are kept in.
const FOLDER: &str = "Covers";
/// The most that folder holds, in bytes: some thousands of albums' pictures.
const MOST: u64 = 256 * 1024 * 1024;
/// How long a picture kept is taken for the one the source has. After that the source is
/// asked again, and the picture kept shows when it does not answer.
const AGED: Duration = Duration::from_secs(90 * 24 * 60 * 60);
/// The threads: the one that reads files, and the one that asks sources.
const FILES: usize = 0;
const SOURCES: usize = 1;

/// What the cover of something the index does not hold is kept by: an album or a track
/// a source named, by the source's id and the name it gave. Less than 0, where the
/// index's albums count from 1.
pub(crate) fn key(source: &str, what: &str) -> i64 {
    // FNV-1a over both, a line end between them
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in source.bytes().chain(*b"\n").chain(what.bytes()) {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    -((hash >> 1) as i64) - 1
}

/// Where an album's cover is read from: one of its tracks.
pub(crate) enum From {
    /// A file: the picture it carries, or one beside it.
    File(PathBuf),
    /// A music source's track, or an album it named, by its id there: the source is
    /// asked.
    Source(Arc<dyn MusicSource>, String),
}

/// A cover to read: the album it is for, among the albums of one ordering of the index, a
/// track of that album, and the side of the square it is to be, in pixels.
struct Ask {
    album: i64,
    generation: i64,
    from: From,
    side: i32,
    /// For a source's track: only what is kept of it is looked at, the source is not asked.
    kept: bool,
}

/// What came of reading a cover.
enum Read {
    /// It was let go unread: more were asked for than a window shows.
    LetGo,
    /// The album has none.
    None,
    /// The cover.
    Cover(Picture),
    /// No picture of the source's track is kept: the source is to be asked.
    NotKept(From),
}

/// What came of an [`Ask`].
struct Answer {
    album: i64,
    generation: i64,
    /// The side the cover was asked at: one asked at another than is wanted now is of
    /// no use.
    side: i32,
    read: Read,
}

/// The covers the window has, and the thread that reads more.
#[derive(Default)]
pub(crate) struct Covers {
    /// To the thread that reads files, and to the one that asks sources.
    asks: [Option<Sender<Ask>>; 2],
    /// Where the answers of both come, and the end the threads write to.
    answers: Option<(Sender<Answer>, Receiver<Answer>)>,
    /// The sources' pictures kept between runs; none for an app with no folder for them.
    store: Option<Arc<Store>>,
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

impl Covers {
    /// The covers are for the index as ordered at `generation`, `side` pixels a side:
    /// when either is another than before, what was kept is of no use.
    pub(crate) fn fresh(&mut self, generation: i64, side: i32) {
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

    /// Covers of which only `most` are kept: for large ones, of which few show.
    pub(crate) fn few(most: usize) -> Covers {
        Covers {
            most,
            ..Covers::default()
        }
    }

    /// The cover of `album` as a square of `side` pixels, made from the one that was
    /// read; `None` when that was not read yet, or there is none.
    pub(crate) fn small(&mut self, album: i64, side: i32) -> Option<Arc<Picture>> {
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
    pub(crate) fn at_least(&mut self, shown: usize) {
        if self.sized {
            self.most = self.most.max(shown + shown / 4);
        }
    }

    /// The cover of `album`, when it was read and there is one.
    pub(crate) fn of(&self, album: i64) -> Option<Arc<Picture>> {
        self.have.get(&album).cloned().flatten()
    }

    /// Whether `album`'s cover was read, or is asked for.
    pub(crate) fn asked(&self, album: i64) -> bool {
        self.have.contains_key(&album) || self.waiting.contains(&album)
    }

    /// The sources' pictures are kept in a folder of `config`, the folder of the settings.
    /// The first folder said stays.
    pub(crate) fn keep_in(&mut self, config: Option<&Path>) {
        if let (None, Some(config)) = (&self.store, config) {
            self.store = Some(Arc::new(Store::new(config.join(FOLDER), MOST)));
        }
    }

    /// Asks for the cover of `album`, to be read from `from`, one of its tracks.
    pub(crate) fn ask(&mut self, album: i64, from: From) {
        // a source's picture is looked for among those kept first
        let kept = matches!(from, From::Source(..)) && self.store.is_some();
        let thread = match from {
            From::Source(..) if !kept => SOURCES,
            _ => FILES,
        };
        let ask = Ask {
            album,
            generation: self.generation,
            from,
            side: self.side,
            kept,
        };
        self.last = Some(album);
        if self.send(thread, ask) {
            self.waiting.push(album);
        }
    }

    /// Hands `ask` to a thread, which is started when this is its first. False when there
    /// is no such thread.
    fn send(&mut self, thread: usize, ask: Ask) -> bool {
        let answering = &self.answers.get_or_insert_with(channel).0;
        if self.asks[thread].is_none() {
            let (asks, asked) = channel();
            let answering = answering.clone();
            let store = self.store.clone();
            let name = ["library covers", "library source covers"][thread];
            let reading = std::thread::Builder::new().name(name.into());
            let read = move || read_all(&asked, &answering, store.as_deref());
            if reading.spawn(read).is_ok() {
                self.asks[thread] = Some(asks);
            }
        }
        let asks = self.asks[thread].as_ref();
        asks.is_some_and(|asks| asks.send(ask).is_ok())
    }

    /// Takes the covers read since the last look. True when one came that shows.
    pub(crate) fn take(&mut self) -> bool {
        let mut came = false;
        let mut not_kept = Vec::new();
        let answers = self.answers.iter().flat_map(|answers| answers.1.try_iter());
        for answer in answers {
            if answer.generation != self.generation {
                continue;
            }
            let cover = match answer.read {
                Read::NotKept(from) => {
                    not_kept.push((answer.album, from));
                    continue;
                }
                // it is asked for again when its row is still in sight; so is one that
                // was read as large as covers were wanted before
                Read::LetGo | Read::None | Read::Cover(_) if answer.side != self.side => {
                    self.waiting.retain(|album| *album != answer.album);
                    continue;
                }
                Read::LetGo => {
                    self.waiting.retain(|album| *album != answer.album);
                    continue;
                }
                Read::None => None,
                Read::Cover(cover) => Some(Arc::new(cover)),
            };
            self.waiting.retain(|album| *album != answer.album);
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
        for (album, from) in not_kept {
            let ask = Ask {
                album,
                generation: self.generation,
                from,
                side: self.side,
                kept: false,
            };
            if !self.send(SOURCES, ask) {
                self.waiting.retain(|waits| *waits != album);
            }
        }
        came
    }

    /// Whether covers are being read.
    pub(crate) fn reading(&self) -> bool {
        !self.waiting.is_empty()
    }
}

/// A thread: reads the covers asked of it until nobody asks any more. With more waiting
/// than a window shows, the oldest are answered unread.
fn read_all(asked: &Receiver<Ask>, answers: &Sender<Answer>, store: Option<&Store>) {
    let mut waiting: VecDeque<Ask> = VecDeque::new();
    loop {
        if waiting.is_empty() {
            match asked.recv() {
                Ok(ask) => waiting.push_back(ask),
                Err(_) => return,
            }
        }
        waiting.extend(asked.try_iter());
        while waiting.len() > WAITING {
            if let Some(Ask {
                album, generation, ..
            }) = waiting.pop_front()
            {
                let unread = Answer {
                    album,
                    generation,
                    side: -1,
                    read: Read::LetGo,
                };
                if answers.send(unread).is_err() {
                    return;
                }
            }
        }
        // the one asked for last is the one most likely still in sight
        let Some(ask) = waiting.pop_back() else {
            continue;
        };
        let answer = Answer {
            album: ask.album,
            generation: ask.generation,
            side: ask.side,
            read: read(ask.from, ask.side, ask.kept, store),
        };
        if answers.send(answer).is_err() {
            return;
        }
    }
}

/// The cover of the album the track `from` is on, as a square of `side` pixels: the
/// picture a file carries, else a picture beside it by one of the usual names; or the
/// picture of a source's track. With `kept` that is the one in `store` when it is not too
/// old; without, the one the source gives, which is kept from then on, and the one that
/// was kept when the source gives none now.
fn read(from: From, side: i32, kept: bool, store: Option<&Store>) -> Read {
    let bytes = match &from {
        From::File(file) => {
            let carried = alpaca_tags::picture(file).map(|picture| picture.bytes);
            carried.or_else(|| beside(file))
        }
        From::Source(source, track) => {
            let name = format!("{}\t{track}", source.id());
            if kept {
                let had = store.and_then(|store| store.get(&name));
                let recent = had.filter(|had| had.1 < AGED);
                // one that is no picture any more is asked for again as well
                return match recent.and_then(|had| square(&had.0, side)) {
                    Some(cover) => Read::Cover(cover),
                    None => Read::NotKept(from),
                };
            }
            match source.picture(track) {
                Ok(bytes) => {
                    if let Some(store) = store {
                        store.put(&name, &bytes);
                    }
                    Some(bytes)
                }
                Err(_) => store.and_then(|store| store.get(&name)).map(|had| had.0),
            }
        }
    };
    let cover = bytes.and_then(|bytes| square(&bytes, side));
    cover.map_or(Read::None, Read::Cover)
}

/// The picture file `bytes` as a square of `side` pixels.
fn square(bytes: &[u8], side: i32) -> Option<Picture> {
    let read = alpaca_skin::host::read_picture(bytes)?;
    let whole = Picture {
        w: read.w,
        h: read.h,
        pixels: read.argb,
    };
    whole.square(side)
}

/// The picture in the folder of `file` that goes by one of the names an album's picture
/// has.
fn beside(file: &Path) -> Option<Vec<u8>> {
    let found = std::fs::read_dir(file.parent()?)
        .ok()?
        .flatten()
        .find(|entry| {
            let path = entry.path();
            let lower = |part: Option<&std::ffi::OsStr>| {
                part.map(|part| part.to_string_lossy().to_lowercase())
                    .unwrap_or_default()
            };
            NAMES.contains(&lower(path.file_stem()).as_str())
                && ENDINGS.contains(&lower(path.extension()).as_str())
        })?;
    let small = found.metadata().is_ok_and(|meta| meta.len() <= LARGEST);
    small.then(|| std::fs::read(found.path()).ok()).flatten()
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use alpaca_sources::{Answer, Question};

    use super::*;

    /// A picture file of one color: four pixels a side.
    const PNG: [u8; 74] = [
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 4, 0, 0, 0, 4, 8, 2,
        0, 0, 0, 38, 147, 9, 41, 0, 0, 0, 17, 73, 68, 65, 84, 120, 218, 99, 248, 207, 240, 31, 142,
        24, 136, 227, 0, 0, 61, 33, 31, 225, 165, 206, 57, 252, 0, 0, 0, 0, 73, 69, 78, 68, 174,
        66, 96, 130,
    ];

    /// A source with a picture of every track while it is open.
    #[derive(Default)]
    struct Shop {
        shut: AtomicBool,
        asked: AtomicUsize,
    }

    impl MusicSource for Shop {
        fn id(&self) -> &'static str {
            "shop"
        }

        fn name(&self) -> &'static str {
            "The Shop"
        }

        fn ask(&self, _: &Question, _: u32) -> Result<Answer, String> {
            Err("not asked in this test".into())
        }

        fn audio(&self, _: &str, _: i32) -> Result<Box<dyn io::Read + Send>, String> {
            Err("no sound in this test".into())
        }

        fn picture(&self, _: &str) -> Result<Vec<u8>, String> {
            if self.shut.load(Ordering::Relaxed) {
                return Err("shut".into());
            }
            self.asked.fetch_add(1, Ordering::Relaxed);
            Ok(PNG.to_vec())
        }
    }

    #[test]
    fn a_sources_picture_is_asked_for_once_and_again_when_it_is_old() {
        let folder = alpaca_scratch::place("kept");
        let _ = std::fs::remove_dir_all(&folder);
        let store = Store::new(folder, 1 << 20);
        let shop = Arc::new(Shop::default());
        let kept = |kept: bool, store: Option<&Store>| {
            read(From::Source(shop.clone(), "r1".into()), 8, kept, store)
        };
        let asked = || shop.asked.load(Ordering::Relaxed);
        // nothing is kept yet: the source is to be asked, and what it gives is kept
        assert!(matches!(kept(true, Some(&store)), Read::NotKept(_)));
        assert!(matches!(kept(false, Some(&store)), Read::Cover(_)));
        assert!(matches!(kept(true, Some(&store)), Read::Cover(_)));
        assert_eq!(asked(), 1);
        // an old one is asked for again
        store.aged("shop\tr1", AGED + Duration::from_secs(60));
        assert!(matches!(kept(true, Some(&store)), Read::NotKept(_)));
        assert!(matches!(kept(false, Some(&store)), Read::Cover(_)));
        assert!(matches!(kept(true, Some(&store)), Read::Cover(_)));
        assert_eq!(asked(), 2);
        // and shows as it is kept while the source gives none
        store.aged("shop\tr1", AGED + Duration::from_secs(60));
        shop.shut.store(true, Ordering::Relaxed);
        assert!(matches!(kept(true, Some(&store)), Read::NotKept(_)));
        assert!(matches!(kept(false, Some(&store)), Read::Cover(_)));
        // with nowhere to keep them there is the source alone
        assert!(matches!(kept(false, None), Read::None));
        // what is kept and is no picture is asked for again
        store.put("shop\tr1", b"not a picture");
        assert!(matches!(kept(true, Some(&store)), Read::NotKept(_)));
    }
}
