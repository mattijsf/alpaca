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

/// Files looked at between two moments the scan lets others see what it has so far.
const BATCH: usize = 500;
/// How long the scan holds the index for itself at most, once it wrote something: looking
/// at files that are as they were can take long on a slow disk.
const HELD: Duration = Duration::from_millis(250);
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
        open: None,
        marked: false,
        away: Vec::new(),
        now: now(),
        settled: Instant::now(),
        settling: Duration::ZERO,
    };
    index.run(GONE)?;
    // what a scan before this one left to put in order is put in order first, not after
    // every folder was looked at: until then the lists of artists and albums lack it
    if index.number(UNSETTLED)? != 0 && index.generation()? > 0 {
        index.settle()?;
    }
    let walked = run.all(told).and_then(|()| run.let_go());
    // what was done stays, also when it ended early or badly
    let kept = run.rest();
    walked?;
    kept?;
    // also what a scan before this one changed and did not get to put in order
    if index.number(UNSETTLED)? != 0 || index.generation()? == 0 {
        index.settle()?;
    }
    told(run.done);
    Ok(run.done)
}

/// The name of the number that says the tracks changed since the library was last put in
/// order.
pub(crate) const UNSETTLED: &str = "unsettled";

/// The name of the number that says when the last scan began that went through everything.
const WHOLE: &str = "scanned";

/// The lists of what a scan found gone, emptied: the tracks and the folders that go at
/// its end.
const GONE: &str = "DELETE FROM gone; DELETE FROM gone_folder;";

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
    /// Since when the scan is writing: it holds the index for itself only from its first
    /// change until others next see what it has, so that a scan which finds all as it
    /// was keeps nobody waiting.
    open: Option<Instant>,
    /// Whether the index was told that its tracks changed since it was put in order.
    marked: bool,
    /// The folders inside the picked ones that could not be read: what the index has of
    /// them stays.
    away: Vec<PathBuf>,
    now: i64,
    /// When what it has was last put in order, and how long that took.
    settled: Instant,
    settling: Duration,
}

impl Run<'_> {
    /// The index to change: the scan holds it for itself from here until others next see
    /// what it has ([`Run::rest`]).
    fn noting(&mut self) -> Result<&Index, String> {
        if self.open.is_none() {
            self.index.run("BEGIN IMMEDIATE")?;
            self.open = Some(Instant::now());
        }
        Ok(self.index)
    }

    /// The index to change what the library's order comes from. The index is told so
    /// first: a scan that ends before it put the library in order leaves that to the
    /// next one.
    fn writing(&mut self) -> Result<&Index, String> {
        self.noting()?;
        if !self.marked {
            self.index.set_number(UNSETTLED, 1)?;
            self.marked = true;
        }
        Ok(self.index)
    }

    /// Lets others see what the scan has so far, and change the index themselves.
    fn rest(&mut self) -> Result<(), String> {
        if self.open.take().is_some() {
            self.index.run("COMMIT")?;
        }
        Ok(())
    }

    fn all(&mut self, told: &mut dyn FnMut(Done)) -> Result<(), String> {
        self.unpicked()?;
        for folder in self.job.folders {
            // not there, as a disk that is not plugged in: what the index has of it stays
            let Some(entries) = (self.job.list)(folder) else {
                continue;
            };
            let known = self.index.folder_id(&text(folder))?;
            // nor is it there when it holds nothing where it held music: a disk that is
            // not plugged in can leave its empty folder behind
            if entries.is_empty() && self.index.has_music(known.unwrap_or(0))? {
                continue;
            }
            let root = match known {
                Some(root) => root,
                None => self.writing()?.folder(&text(folder), 0)?,
            };
            let mut visited = HashSet::new();
            self.folder((folder, root), folder, entries, &mut visited, told)?;
            if self.stopped() {
                break;
            }
            // folders the index has that are no longer on the disk
            for (id, path) in self.index.folders_of(root)? {
                let away = self
                    .away
                    .iter()
                    .any(|away| Path::new(&path).starts_with(away));
                if !visited.contains(&id) && !away {
                    self.writing()?.going_folder(id)?;
                }
            }
        }
        self.catalogs(told)
    }

    /// A folder the listener no longer has in the list goes, with the folders in it. One
    /// of them that lies in a folder still picked stays, as that folder's: its tracks
    /// keep when they were added and how often they were played.
    fn unpicked(&mut self) -> Result<(), String> {
        let picked: Vec<String> = self.job.folders.iter().map(|f| text(f)).collect();
        for (root, path) in self.index.roots()? {
            if picked.contains(&path) {
                continue;
            }
            for (folder, at) in self.index.folders_of(root)? {
                let inside = self.job.folders.iter();
                let inside = inside.filter(|picked| Path::new(&at).starts_with(picked));
                let home = inside.max_by_key(|picked| picked.as_os_str().len());
                match home {
                    Some(home) => {
                        let index = self.writing()?;
                        let home = index.folder(&text(home), 0)?;
                        index.set_root(folder, home)?;
                    }
                    None => self.writing()?.going_folder(folder)?,
                }
            }
        }
        Ok(())
    }

    /// The end of a scan that went through everything: what it found gone is taken out.
    /// A file that is new with the size and the date of one that is gone is that file,
    /// moved or named anew, and keeps its plays. A scan that was stopped takes nothing
    /// out: where a file went may be what it did not get to.
    fn let_go(&mut self) -> Result<(), String> {
        if self.stopped() {
            return Ok(());
        }
        // a file is new since the last scan that got this far: one before this may
        // have filed it and ended before it took the old one out
        let since = match self.index.number(WHOLE)? {
            0 => self.now,
            since => since.min(self.now),
        };
        if self.index.any_gone()? {
            self.done.gone += self.writing()?.let_go(since)?;
        }
        let now = self.now;
        self.noting()?.set_number(WHOLE, now)
    }

    /// Brings what the index has of the catalogs up to date with what they list.
    fn catalogs(&mut self, told: &mut dyn FnMut(Done)) -> Result<(), String> {
        let catalogs = self.job.catalogs;
        for (row, key) in self.index.catalog_rows()? {
            if !catalogs.iter().any(|catalog| catalog.key == key) {
                // the artists it listed go too
                self.done.gone += self.writing()?.forget_catalog(row)?;
            }
        }
        for (rank, catalog) in catalogs.iter().enumerate() {
            if self.stopped() {
                break;
            }
            let row = match self.index.catalog_as(catalog, rank as i64 + 1)? {
                Some(row) => row,
                // new, or at another rank, which changes whose copy of an album shows
                None => self.writing()?.catalog(catalog, rank as i64 + 1)?,
            };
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
            // nobody waits for the scan while the catalog is asked
            self.rest()?;
            if let Some(artists) = (self.job.artists)(catalog) {
                if self.noting()?.lend(row, &artists)? {
                    self.writing()?;
                }
                self.noting()?.set_lent_stamp(row, &catalog.stamp)?;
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
        // each track the index has of it, its folder row, and whether the catalog listed it this time
        let mut known: HashMap<String, (i64, i64, bool)> = self
            .index
            .listed(row)?
            .into_iter()
            .map(|(name, id, folder)| (name, (id, folder, false)))
            .collect();
        let mut whole = false;
        for page in 0.. {
            if self.stopped() {
                break;
            }
            // nobody waits for the scan while the catalog is asked
            self.rest()?;
            let Some((tracks, more)) = (self.job.page)(catalog, page) else {
                break;
            };
            let mut fresh = false;
            for (name, read) in tracks {
                let seen = known.entry(name.clone()).or_insert((0, 0, false));
                if std::mem::replace(&mut seen.2, true) {
                    continue;
                }
                let existing = (seen.0 != 0).then_some((seen.0, seen.1));
                fresh = true;
                self.done.files += 1;
                let now = self.now;
                if self.noting()?.list((row, &name), existing, &read, now)? {
                    self.writing()?;
                    self.done.read += 1;
                }
                self.wrote(told)?;
            }
            if !more {
                whole = true;
                break;
            }
            // a page that lists nothing new while more is said to follow: the catalog
            // goes round. It ends here, and nothing is taken out on its word
            if !fresh {
                break;
            }
        }
        if whole {
            // what the index has of it and the catalog has no more
            let gone: Vec<i64> = known
                .into_values()
                .filter_map(|(id, _, seen)| (!seen).then_some(id))
                .collect();
            if !gone.is_empty() {
                self.done.gone += gone.len();
                self.writing()?.forget(&gone)?;
            }
        }
        // a listing that broke off is done again the next time, whatever the stamp
        let stamp = if whole { catalog.stamp.as_str() } else { "" };
        if self.index.stamp(row)? != stamp {
            self.noting()?.set_stamp(row, stamp)?;
        }
        Ok(())
    }

    /// A track was looked at: now and then others see what the scan has so far, and a
    /// long scan puts it in order for a window to show.
    fn wrote(&mut self, told: &mut dyn FnMut(Done)) -> Result<(), String> {
        self.waiting += 1;
        let held = self.open.is_some_and(|since| since.elapsed() >= HELD);
        if self.waiting < BATCH && !held {
            return Ok(());
        }
        self.waiting = 0;
        self.rest()?;
        if self.marked && self.settled.elapsed() >= SHOWN_EVERY.max(self.settling * 10) {
            let began = Instant::now();
            self.index.settle()?;
            self.marked = false;
            self.settling = began.elapsed();
            self.settled = Instant::now();
        }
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
            let id = match self.index.folder_id(&text(folder))? {
                Some(id) => id,
                None => self.writing()?.folder(&text(folder), root)?,
            };
            visited.insert(id);
            self.files(top, (folder, id), files, told)?;
        }
        let mut inside: Vec<PathBuf> = inside.iter().map(|e| folder.join(&e.name)).collect();
        inside.sort();
        for folder in inside {
            if self.stopped() {
                break;
            }
            match (self.job.list)(&folder) {
                Some(entries) => self.folder((top, root), &folder, entries, visited, told)?,
                // it cannot be read now: what the index has of it stays
                None => self.away.push(folder),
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
                self.wrote(told)?;
                continue;
            }
            let path = folder.join(&name);
            // a file the index has that cannot be read now, as one that is being
            // written, stays as it is and is read at the next scan
            if let Some(read) = (self.job.read)(&path) {
                let read = filled(read, top, &path);
                let now = self.now;
                self.writing()?.put((id, &name), stamp, &read, now)?;
                self.done.read += 1;
            }
            self.wrote(told)?;
        }
        // what the index has of the folder and the disk has not
        let gone: Vec<i64> = known.into_values().map(|had| had.id).collect();
        if !gone.is_empty() {
            self.writing()?.going(&gone)?;
        }
        Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Scope, View};

    #[test]
    fn what_a_scan_changed_and_did_not_put_in_order_is_put_in_order_by_the_next() {
        let index = Index::in_memory().unwrap();
        let folders = [PathBuf::from("/music")];
        let late = Entry {
            name: "late.mp3".into(),
            folder: false,
            stamp: (1, 1),
        };
        let job = |files: Vec<Entry>| {
            let list = move |_: &Path| Some(files.clone());
            let done = scan(
                &index,
                &Job {
                    folders: &folders,
                    list: &list,
                    read: &|_| None,
                    stop: &AtomicBool::new(false),
                    catalogs: &[],
                    page: &no_page,
                    artists: &no_artists,
                },
                &mut |_| {},
            );
            done.unwrap()
        };
        job(Vec::new());
        // as a scan leaves the index that ended after it filed a track and before it put
        // the library in order: the app was quit
        let folder = index.folder("/music", 0).unwrap();
        let read = Read {
            title: "Late".into(),
            ..Read::default()
        };
        index.put((folder, "late.mp3"), (1, 1), &read, 1).unwrap();
        index.set_number(UNSETTLED, 1).unwrap();
        assert_eq!(index.count(&View::of(Scope::All)).unwrap(), 0);
        // the next scan finds the file as the index has it, and reads nothing
        let done = job(vec![late]);
        assert_eq!((done.files, done.read), (1, 0));
        assert_eq!(index.count(&View::of(Scope::All)).unwrap(), 1);
        assert_eq!(index.number(UNSETTLED).unwrap(), 0);
    }
}
