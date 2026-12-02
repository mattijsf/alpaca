// SPDX-License-Identifier: GPL-3.0-or-later

//! Reading album covers for the library's window ([`Reader`]). A cover is read from one
//! of the album's files, or from a picture beside it, or asked of the music source the
//! album is of. That is done off the main thread, on one thread for files and one for
//! sources, so a slow source does not hold up the files' covers. A file's cover is not
//! stored: it costs its reading the first time its row comes into sight. A picture a
//! source gave is kept in a folder ([`Store`]), so that the source is asked for it once:
//! the next run reads it there, on the thread for files, also while the source is away.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use alpaca_browse::{Answer, Ask, Read, Reader, Where};
use alpaca_sources::MusicSource;
use alpaca_ui::paint::Picture;

use super::kept::Store;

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

/// Where an album's cover is read from: one of its tracks.
pub(crate) enum From {
    /// A file: the picture it carries, or one beside it.
    File(PathBuf),
    /// A music source's track, or an album it named, by its id there: the source is
    /// asked.
    Source(Arc<dyn MusicSource>, String),
}

/// A cover for a thread to read: what was asked, where that is on this system, and for
/// a source's track whether only what is kept of it is looked at, the source not asked.
struct Job {
    ask: Ask,
    from: From,
    kept: bool,
}

/// What came of a [`Job`].
enum Done {
    /// The answer.
    Read(Answer),
    /// No picture of the source's track is kept: the source is to be asked.
    NotKept(Job),
}

/// Reads covers from files and from the music sources, on two threads started as they
/// are first needed.
#[derive(Default)]
pub(crate) struct Files {
    /// The sources there are: where a cover of theirs is read from.
    pub(crate) sources: Vec<Arc<dyn MusicSource>>,
    /// To the thread that reads files, and to the one that asks sources.
    asks: [Option<Sender<Job>>; 2],
    /// Where both threads answer, and the end they write to.
    done: Option<(Sender<Done>, Receiver<Done>)>,
    /// The sources' pictures kept between runs; none for an app with no folder for them.
    store: Option<Arc<Store>>,
}

impl Files {
    /// The sources' pictures are kept in a folder of `config`, the folder of the settings.
    /// The first folder said stays.
    pub(crate) fn keep_in(&mut self, config: Option<&Path>) {
        if let (None, Some(config)) = (&self.store, config) {
            self.store = Some(Arc::new(Store::new(config.join(FOLDER), MOST)));
        }
    }

    /// Where `at` is on this system: a file, or a track or an album of a source there is.
    fn from(&self, at: &Where) -> Option<From> {
        let source = |id: &str| self.sources.iter().find(|s| s.id() == id).cloned();
        match at {
            Where::Track(location) => {
                let file = PathBuf::from(location);
                match alpaca_sources::parts(&file) {
                    None => Some(From::File(file)),
                    Some((id, track)) => Some(From::Source(source(&id)?, track)),
                }
            }
            Where::Lent(id, album) => Some(From::Source(source(id)?, album.clone())),
        }
    }

    /// Hands `job` to a thread, which is started when this is its first. False when there
    /// is no such thread.
    fn send(&mut self, thread: usize, job: Job) -> bool {
        let done = &self.done.get_or_insert_with(channel).0;
        if self.asks[thread].is_none() {
            let (asks, asked) = channel();
            let done = done.clone();
            let store = self.store.clone();
            let name = ["library covers", "library source covers"][thread];
            let reading = std::thread::Builder::new().name(name.into());
            let read = move || read_all(&asked, &done, store.as_deref());
            if reading.spawn(read).is_ok() {
                self.asks[thread] = Some(asks);
            }
        }
        let asks = self.asks[thread].as_ref();
        asks.is_some_and(|asks| asks.send(job).is_ok())
    }
}

impl Reader for Files {
    fn ask(&mut self, ask: Ask) -> bool {
        let Some(from) = self.from(&ask.from) else {
            return false;
        };
        // a source's picture is looked for among those kept first
        let kept = matches!(from, From::Source(..)) && self.store.is_some();
        let thread = match from {
            From::Source(..) if !kept => SOURCES,
            _ => FILES,
        };
        self.send(thread, Job { ask, from, kept })
    }

    fn answers(&mut self) -> Vec<Answer> {
        let done: Vec<Done> = self
            .done
            .iter()
            .flat_map(|done| done.1.try_iter())
            .collect();
        let mut answers = Vec::new();
        for done in done {
            match done {
                Done::Read(answer) => answers.push(answer),
                // not kept: the source is asked, or the album has none when it cannot be
                Done::NotKept(job) => {
                    let ask = job.ask.clone();
                    let job = Job { kept: false, ..job };
                    if !self.send(SOURCES, job) {
                        answers.push(Answer::to(&ask, Read::None));
                    }
                }
            }
        }
        answers
    }
}

/// A thread: reads the covers asked of it until nobody asks any more. With more waiting
/// than a window shows, the oldest are answered unread.
fn read_all(asked: &Receiver<Job>, done: &Sender<Done>, store: Option<&Store>) {
    let mut waiting: VecDeque<Job> = VecDeque::new();
    loop {
        if waiting.is_empty() {
            match asked.recv() {
                Ok(job) => waiting.push_back(job),
                Err(_) => return,
            }
        }
        waiting.extend(asked.try_iter());
        while waiting.len() > WAITING {
            if let Some(job) = waiting.pop_front() {
                if done
                    .send(Done::Read(Answer::to(&job.ask, Read::LetGo)))
                    .is_err()
                {
                    return;
                }
            }
        }
        // the one asked for last is the one most likely still in sight
        let Some(job) = waiting.pop_back() else {
            continue;
        };
        let read = match read(job.from, job.ask.side, job.kept, store) {
            Ok(read) => Done::Read(Answer::to(&job.ask, read)),
            Err(from) => Done::NotKept(Job { from, ..job }),
        };
        if done.send(read).is_err() {
            return;
        }
    }
}

/// The cover of the album the track `from` is on, as a square of `side` pixels: the
/// picture a file carries, else a picture beside it by one of the usual names; or the
/// picture of a source's track. With `kept` that is the one in `store` when it is not too
/// old, and `from` back when there is none, for the source to be asked; without, the one
/// the source gives, which is kept from then on, and the one that was kept when the
/// source gives none now.
fn read(from: From, side: i32, kept: bool, store: Option<&Store>) -> Result<Read, From> {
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
                    Some(cover) => Ok(Read::Cover(cover)),
                    None => Err(from),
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
    Ok(cover.map_or(Read::None, Read::Cover))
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

    use alpaca_sources::{Answer as Answered, Question};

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

        fn ask(&self, _: &Question, _: u32) -> Result<Answered, String> {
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
        assert!(kept(true, Some(&store)).is_err());
        assert!(matches!(kept(false, Some(&store)), Ok(Read::Cover(_))));
        assert!(matches!(kept(true, Some(&store)), Ok(Read::Cover(_))));
        assert_eq!(asked(), 1);
        // an old one is asked for again
        store.aged("shop\tr1", AGED + Duration::from_secs(60));
        assert!(kept(true, Some(&store)).is_err());
        assert!(matches!(kept(false, Some(&store)), Ok(Read::Cover(_))));
        assert!(matches!(kept(true, Some(&store)), Ok(Read::Cover(_))));
        assert_eq!(asked(), 2);
        // and shows as it is kept while the source gives none
        store.aged("shop\tr1", AGED + Duration::from_secs(60));
        shop.shut.store(true, Ordering::Relaxed);
        assert!(kept(true, Some(&store)).is_err());
        assert!(matches!(kept(false, Some(&store)), Ok(Read::Cover(_))));
        // with nowhere to keep them there is the source alone
        assert!(matches!(kept(false, None), Ok(Read::None)));
        // what is kept and is no picture is asked for again
        store.put("shop\tr1", b"not a picture");
        assert!(kept(true, Some(&store)).is_err());
    }
}
