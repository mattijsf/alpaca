// SPDX-License-Identifier: GPL-3.0-or-later

//! Going through the listener's folders: what is new or changed is read and filed, what is
//! gone is taken out, and what is as it was costs a look at its date and size. After the
//! folders the catalogs are asked what they have, a page at a time.
//!
//! A scan runs on the thread that calls [`scan`], which is the caller's to start. It is
//! handed a function that says what a folder holds and one that reads a file's tags:
//! [`listed`] is the first for folders on a disk. It can be told to stop; what it did until
//! then stays.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::{guess, Catalog, Index, Read};

/// Files read between two moments the scan lets others see what it has so far.
const BATCH: usize = 500;
/// The least time between two moments a long scan puts what it has so far in order, so
/// that a window shows it: no less than this, and no less than ten times what putting in
/// order took the last time.
const SHOWN_EVERY: Duration = Duration::from_secs(5);

/// Something a folder holds: a folder, or a music file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Its name in the folder.
    pub name: String,
    /// Whether it is a folder.
    pub folder: bool,
    /// When a file was last changed, in seconds since 1970, and its size in bytes: a file
    /// with the same two as at the last scan is not read again.
    pub stamp: (i64, i64),
}

/// What a scan is told to do.
pub struct Job<'a> {
    /// The folders the listener picked. A folder the index has from an earlier scan that
    /// is not among them goes, with its tracks.
    pub folders: &'a [PathBuf],
    /// The folders and the music files a folder holds; `None` for a folder that cannot be
    /// read. [`listed`] says it of a folder on a disk.
    pub list: &'a dyn Fn(&Path) -> Option<Vec<Entry>>,
    /// What a file's tags say; `None` for a file that cannot be read as music, which is
    /// then left out.
    pub read: &'a dyn Fn(&Path) -> Option<Read>,
    /// Set by another thread to end the scan early.
    pub stop: &'a AtomicBool,
    /// The catalogs, in the order their copies of an album come after the files' copy. A
    /// catalog the index has from an earlier scan that is not among them goes, with its
    /// tracks.
    pub catalogs: &'a [Catalog],
    /// A page of a catalog's tracks, the first being 0: each track's id there with what is
    /// known of it, and whether another page follows. `None` for a catalog that cannot
    /// say now, which is then left as the index has it. A catalog with the stamp it had
    /// when it was last listed whole is not asked.
    pub page: &'a dyn Fn(&Catalog, u32) -> Option<Page>,
    /// The artists a catalog lists, whether or not a track of theirs is among its tracks:
    /// each as its id there and its name. `None` for a catalog that cannot say now, whose
    /// artists then stay as the index has them and are asked for at the next scan. A
    /// catalog with the stamp it had when they were last listed is not asked.
    pub artists: &'a dyn Fn(&Catalog) -> Option<Artists>,
}

/// A page of a catalog's tracks, and whether another follows.
pub type Page = (Vec<(String, Read)>, bool);

/// The artists a catalog lists: each as its id there and its name.
pub type Artists = Vec<(String, String)>;

/// A scan's `page` for no catalogs at all.
pub fn no_page(_: &Catalog, _: u32) -> Option<Page> {
    None
}

/// A scan's `artists` for catalogs that list none.
pub fn no_artists(_: &Catalog) -> Option<Artists> {
    Some(Vec::new())
}

/// What the folder `folder` on a disk holds: its folders, and the files `is_music` says
/// are music by their names. What a system hides is left out, with the files a Mac writes
/// beside a file on another system's disk, and so is a link to a folder, which may lead
/// back to where it is.
pub fn listed(folder: &Path, is_music: &dyn Fn(&Path) -> bool) -> Option<Vec<Entry>> {
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(folder).ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        if kind.is_dir() {
            let (folder, stamp) = (true, (0, 0));
            entries.push(Entry {
                name,
                folder,
                stamp,
            });
        } else if is_music(&entry.path()) {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let changed = meta.modified().ok();
            let since = changed.and_then(|at| at.duration_since(UNIX_EPOCH).ok());
            let stamp = (since.map_or(0, |at| at.as_secs() as i64), meta.len() as i64);
            entries.push(Entry {
                name,
                folder: false,
                stamp,
            });
        }
    }
    Some(entries)
}

/// What a scan did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Done {
    /// Files it looked at, and tracks catalogs listed.
    pub files: usize,
    /// Files that were new or had changed, and were read; and catalogs' tracks that were
    /// new or had changed.
    pub read: usize,
    /// Tracks taken out: their files, their folders or their catalogs are gone.
    pub gone: usize,
    /// Whether it was stopped before the end.
    pub stopped: bool,
}

/// Brings `index` up to date with the folders and the catalogs of `job`, and tells `told`
/// how far it is now and then. A picked folder that cannot be read, as a disk that is not
/// plugged in, is left as the index has it, and so is a catalog that cannot say what it
/// has.
///
/// # Errors
/// Says why the index could not be written.
pub fn scan(index: &Index, job: &Job, told: &mut dyn FnMut(Done)) -> Result<Done, String> {
    let mut run = Run {
        index,
        job,
        done: Done::default(),
        waiting: 0,
        moved: false,
        now: now(),
        settled: Instant::now(),
        settling: Duration::ZERO,
    };
    index.run("BEGIN IMMEDIATE")?;
    let walked = run.all(told);
    // what was done stays, also when it ended early or badly
    let kept = index.run("COMMIT");
    walked?;
    kept?;
    if run.done.read > 0 || run.done.gone > 0 || run.moved || index.generation()? == 0 {
        index.settle()?;
    }
    told(run.done);
    Ok(run.done)
}

/// Seconds since 1970.
fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs() as i64)
}

/// A scan under way.
struct Run<'a> {
    index: &'a Index,
    job: &'a Job<'a>,
    done: Done,
    /// Files read since others last saw what the scan has.
    waiting: usize,
    /// Whether the catalogs come in another order than at the last scan, or list other
    /// artists: the library's order is worked out again.
    moved: bool,
    now: i64,
    /// When what it has was last put in order, and how long that took.
    settled: Instant,
    settling: Duration,
}

impl Run<'_> {
    fn all(&mut self, told: &mut dyn FnMut(Done)) -> Result<(), String> {
        let picked: Vec<String> = self.job.folders.iter().map(|f| text(f)).collect();
        // a folder the listener no longer has in the list goes
        for (root, path) in self.index.roots()? {
            if !picked.contains(&path) {
                for (folder, _) in self.index.folders_of(root)? {
                    self.done.gone += self.index.forget_folder(folder)?;
                }
            }
        }
        for folder in self.job.folders {
            // not there, as a disk that is not plugged in: what the index has of it stays
            let Some(entries) = (self.job.list)(folder) else {
                continue;
            };
            let root = self.index.folder(&text(folder), 0)?;
            let mut visited = HashSet::new();
            self.folder((folder, root), folder, entries, &mut visited, told)?;
            if self.stopped() {
                break;
            }
            // folders the index has that are no longer on the disk
            for (id, _) in self.index.folders_of(root)? {
                if !visited.contains(&id) {
                    self.done.gone += self.index.forget_folder(id)?;
                }
            }
        }
        self.catalogs(told)
    }

    /// Brings what the index has of the catalogs up to date with what they list.
    fn catalogs(&mut self, told: &mut dyn FnMut(Done)) -> Result<(), String> {
        let catalogs = self.job.catalogs;
        for (row, key) in self.index.catalog_rows()? {
            if !catalogs.iter().any(|catalog| catalog.key == key) {
                self.done.gone += self.index.forget_catalog(row)?;
                // the artists it listed go too
                self.moved = true;
            }
        }
        for (rank, catalog) in catalogs.iter().enumerate() {
            if self.stopped() {
                break;
            }
            let (row, moved) = self.index.catalog(catalog, rank as i64 + 1)?;
            self.moved |= moved;
            // one that says it is as it was when it was last listed is not listed again
            let stamped = !catalog.stamp.is_empty();
            if !(stamped && self.index.stamp(row)? == catalog.stamp) {
                self.tracks(row, catalog, told)?;
            }
            // the artists it lists besides, likewise. One that cannot say them keeps
            // those it had and is asked again the next time, its tracks unasked
            if self.stopped() || (stamped && self.index.lent_stamp(row)? == catalog.stamp) {
                continue;
            }
            if let Some(artists) = (self.job.artists)(catalog) {
                self.moved |= self.index.lend(row, &artists)?;
                self.index.set_lent_stamp(row, &catalog.stamp)?;
            }
        }
        Ok(())
    }

    /// Brings the tracks the index has of `catalog`, whose row is `row`, up to date with
    /// what it lists.
    fn tracks(
        &mut self,
        row: i64,
        catalog: &Catalog,
        told: &mut dyn FnMut(Done),
    ) -> Result<(), String> {
        // each track the index has of it, and whether the catalog listed it this time
        let mut known: HashMap<String, (i64, bool)> = self
            .index
            .listed(row)?
            .into_iter()
            .map(|(name, id)| (name, (id, false)))
            .collect();
        let mut whole = false;
        for page in 0.. {
            if self.stopped() {
                break;
            }
            let Some((tracks, more)) = (self.job.page)(catalog, page) else {
                break;
            };
            let mut fresh = false;
            for (name, read) in tracks {
                let seen = known.entry(name.clone()).or_insert((0, false));
                if std::mem::replace(&mut seen.1, true) {
                    continue;
                }
                fresh = true;
                self.done.files += 1;
                if self.index.list((row, &name), &read, self.now)? {
                    self.done.read += 1;
                }
                self.wrote(told)?;
            }
            // a page that lists nothing new ends it, whatever it says of more
            if !more || !fresh {
                whole = true;
                break;
            }
        }
        if whole {
            // what the index has of it and the catalog has no more
            let gone: Vec<i64> = known
                .into_values()
                .filter_map(|(id, seen)| (!seen).then_some(id))
                .collect();
            self.done.gone += gone.len();
            self.index.forget(&gone)?;
        }
        // a listing that broke off is done again the next time, whatever the stamp
        let stamp = if whole { catalog.stamp.as_str() } else { "" };
        self.index.set_stamp(row, stamp)
    }

    /// A track was looked at: now and then others see what the scan has so far, and a
    /// long scan puts it in order for a window to show.
    fn wrote(&mut self, told: &mut dyn FnMut(Done)) -> Result<(), String> {
        self.waiting += 1;
        if self.waiting < BATCH {
            return Ok(());
        }
        self.waiting = 0;
        self.index.run("COMMIT")?;
        if self.settled.elapsed() >= SHOWN_EVERY.max(self.settling * 10) {
            let began = Instant::now();
            self.index.settle()?;
            self.settling = began.elapsed();
            self.settled = Instant::now();
        }
        self.index.run("BEGIN IMMEDIATE")?;
        told(self.done);
        Ok(())
    }

    fn stopped(&mut self) -> bool {
        self.done.stopped = self.done.stopped || self.job.stop.load(Ordering::Relaxed);
        self.done.stopped
    }

    /// Goes through `folder`, which holds `entries` and lies in the picked folder `top`
    /// with the row `root`, and the folders in it.
    fn folder(
        &mut self,
        (top, root): (&Path, i64),
        folder: &Path,
        entries: Vec<Entry>,
        visited: &mut HashSet<i64>,
        told: &mut dyn FnMut(Done),
    ) -> Result<(), String> {
        let (inside, files): (Vec<Entry>, Vec<Entry>) =
            entries.into_iter().partition(|entry| entry.folder);
        if !files.is_empty() || folder == top {
            let id = self.index.folder(&text(folder), root)?;
            visited.insert(id);
            self.files(top, (folder, id), files, told)?;
        }
        let mut inside: Vec<PathBuf> = inside.iter().map(|e| folder.join(&e.name)).collect();
        inside.sort();
        for folder in inside {
            if self.stopped() {
                break;
            }
            if let Some(entries) = (self.job.list)(&folder) {
                self.folder((top, root), &folder, entries, visited, told)?;
            }
        }
        Ok(())
    }

    /// Brings the folder `folder`, with the row `id`, up to date with the music `files`
    /// in it.
    fn files(
        &mut self,
        top: &Path,
        (folder, id): (&Path, i64),
        files: Vec<Entry>,
        told: &mut dyn FnMut(Done),
    ) -> Result<(), String> {
        let mut known: HashMap<String, _> = self.index.known(id)?.into_iter().collect();
        for Entry { name, stamp, .. } in files {
            if self.stopped() {
                // the rest is as the index has it
                return Ok(());
            }
            self.done.files += 1;
            let had = known.remove(&name);
            if had
                .as_ref()
                .is_some_and(|had| (had.time, had.size) == stamp)
            {
                continue;
            }
            let path = folder.join(&name);
            match (self.job.read)(&path) {
                Some(read) => {
                    let read = filled(read, top, &path);
                    self.index.put((id, &name), stamp, &read, self.now)?;
                    self.done.read += 1;
                }
                // it was music and is no more
                None => {
                    if let Some(had) = had {
                        self.index.forget(&[had.id])?;
                        self.done.gone += 1;
                    }
                }
            }
            self.wrote(told)?;
        }
        // what the index has of the folder and the disk has not
        let gone: Vec<i64> = known.into_values().map(|had| had.id).collect();
        self.done.gone += gone.len();
        self.index.forget(&gone)
    }
}

/// `read` with what its tags leave out taken from where the file lies.
fn filled(mut read: Read, top: &Path, file: &Path) -> Read {
    if !read.title.is_empty() && !read.artist.is_empty() && !read.album.is_empty() {
        return read;
    }
    let guessed = guess(top, file);
    // a file with no tags at all is taken whole from its place; one with some keeps them
    let bare = read.title.is_empty() && read.artist.is_empty() && read.album.is_empty();
    if read.title.is_empty() {
        read.title = guessed.title;
        if read.track == 0 {
            read.track = guessed.track;
        }
    }
    if bare {
        read.artist = guessed.artist;
        read.album = guessed.album;
        if read.disc == 0 {
            read.disc = guessed.disc;
        }
    }
    read
}

/// A path as the index keeps it.
fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
