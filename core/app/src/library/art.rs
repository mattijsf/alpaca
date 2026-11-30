// SPDX-License-Identifier: GPL-3.0-or-later

//! Album covers for the library's window. A cover is read from one of the album's files,
//! or from a picture beside it, or asked of the music source the album is of. That is
//! done off the main thread, on one thread for files and one for sources, so a slow
//! source does not hold up the files' covers. A cover is made as small as the list shows
//! it and kept while it is likely to be looked at again. Nothing is stored: a cover costs
//! its reading the first time its row comes into sight.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

use alpaca_sources::MusicSource;
use alpaca_ui::paint::Picture;

/// How many covers are kept: those last asked for.
const KEPT: usize = 240;
/// How many covers wait to be read at most: a list scrolled fast asks for more than it
/// goes on to show, and the oldest of them are let go.
const WAITING: usize = 32;
/// The names a folder's picture of its album goes by, without their endings.
const NAMES: [&str; 5] = ["cover", "folder", "front", "album", "albumart"];
/// The endings of such a picture.
const ENDINGS: [&str; 3] = ["jpg", "jpeg", "png"];
/// The largest picture file that is read, in bytes.
const LARGEST: u64 = 24 * 1024 * 1024;

/// Where an album's cover is read from: one of its tracks.
pub(crate) enum From {
    /// A file: the picture it carries, or one beside it.
    File(PathBuf),
    /// A music source's track, by its id there: the source is asked.
    Source(Arc<dyn MusicSource>, String),
}

/// A cover to read: the album it is for, among the albums of one ordering of the index, a
/// track of that album, and the side of the square it is to be, in pixels.
struct Ask {
    album: i64,
    generation: i64,
    from: From,
    side: i32,
}

/// What came of reading a cover.
enum Read {
    /// It was let go unread: more were asked for than a window shows.
    LetGo,
    /// The album has none.
    None,
    /// The cover.
    Cover(Picture),
}

/// What came of an [`Ask`].
struct Answer {
    album: i64,
    generation: i64,
    read: Read,
}

/// The covers the window has, and the thread that reads more.
#[derive(Default)]
pub(crate) struct Covers {
    /// To the thread that reads files, and to the one that asks sources.
    asks: [Option<Sender<Ask>>; 2],
    /// Where the answers of both come, and the end the threads write to.
    answers: Option<(Sender<Answer>, Receiver<Answer>)>,
    /// The ordering of the index the albums' ids are of, and the side covers are made to.
    generation: i64,
    side: i32,
    /// The covers by album: `None` for an album that has none.
    have: HashMap<i64, Option<Arc<Picture>>>,
    /// The albums of `have`, the one asked for longest ago first.
    order: VecDeque<i64>,
    /// The albums asked for and not answered yet.
    waiting: Vec<i64>,
}

impl Covers {
    /// The covers are for the index as ordered at `generation`, `side` pixels a side:
    /// when either is another than before, what was kept is of no use.
    pub(crate) fn fresh(&mut self, generation: i64, side: i32) {
        if (generation, side) != (self.generation, self.side) {
            (self.generation, self.side) = (generation, side);
            self.have.clear();
            self.order.clear();
            self.waiting.clear();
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

    /// Asks for the cover of `album`, to be read from `from`, one of its tracks.
    pub(crate) fn ask(&mut self, album: i64, from: From) {
        let (thread, name) = match from {
            From::File(_) => (0, "library covers"),
            From::Source(..) => (1, "library source covers"),
        };
        let answering = &self.answers.get_or_insert_with(channel).0;
        if self.asks[thread].is_none() {
            let (asks, asked) = channel();
            let answering = answering.clone();
            let reading = std::thread::Builder::new().name(name.into());
            if reading.spawn(move || read_all(&asked, &answering)).is_ok() {
                self.asks[thread] = Some(asks);
            }
        }
        let ask = Ask {
            album,
            generation: self.generation,
            from,
            side: self.side,
        };
        let asks = self.asks[thread].as_ref();
        if asks.is_some_and(|asks| asks.send(ask).is_ok()) {
            self.waiting.push(album);
        }
    }

    /// Takes the covers read since the last look. True when one came that shows.
    pub(crate) fn take(&mut self) -> bool {
        let Some((_, answers)) = self.answers.as_ref() else {
            return false;
        };
        let mut came = false;
        while let Ok(answer) = answers.try_recv() {
            if answer.generation != self.generation {
                continue;
            }
            self.waiting.retain(|album| *album != answer.album);
            let cover = match answer.read {
                // it is asked for again when its row is still in sight
                Read::LetGo => continue,
                Read::None => None,
                Read::Cover(cover) => Some(Arc::new(cover)),
            };
            came |= cover.is_some();
            self.have.insert(answer.album, cover);
            self.order.push_back(answer.album);
            while self.order.len() > KEPT {
                if let Some(old) = self.order.pop_front() {
                    self.have.remove(&old);
                }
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
fn read_all(asked: &Receiver<Ask>, answers: &Sender<Answer>) {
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
            read: cover(&ask.from, ask.side).map_or(Read::None, Read::Cover),
        };
        if answers.send(answer).is_err() {
            return;
        }
    }
}

/// The cover of the album the track `from` is on, as a square of `side` pixels: the
/// picture a file carries, else a picture beside it by one of the usual names; or the
/// picture its source gives of the track.
fn cover(from: &From, side: i32) -> Option<Picture> {
    let bytes = match from {
        From::File(file) => {
            let carried = alpaca_tags::picture(file).map(|picture| picture.bytes);
            carried.or_else(|| beside(file))?
        }
        From::Source(source, track) => source.picture(track).ok()?,
    };
    let read = alpaca_skin::host::read_picture(&bytes)?;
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
