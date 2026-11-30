// SPDX-License-Identifier: GPL-3.0-or-later

//! Pictures kept in a folder between runs, each under a name. The folder holds no more
//! than a number of bytes: past that, the pictures kept longest ago go. A file starts
//! with the name it was kept under, so a picture is never given for another name.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};

/// After how many pictures kept the folder's size is looked at again.
const LOOKED_EVERY: u32 = 64;
/// How long a file half written is left alone: one older was left by a run that ended.
const HALF_WRITTEN: Duration = Duration::from_secs(60 * 60);
/// The ending of a file that is being written.
const PART: &str = "part";

/// The pictures kept in one folder.
pub(crate) struct Store {
    folder: PathBuf,
    /// The most bytes the folder holds.
    most: u64,
    /// How many pictures this run kept.
    kept: AtomicU32,
}

impl Store {
    /// The pictures in `folder`, which is made when the first is kept, `most` bytes of
    /// them at most.
    pub(crate) fn new(folder: PathBuf, most: u64) -> Self {
        Self {
            folder,
            most,
            kept: AtomicU32::new(0),
        }
    }

    /// The picture kept under `name`, and how long ago that was.
    pub(crate) fn get(&self, name: &str) -> Option<(Vec<u8>, Duration)> {
        let file = self.file(name);
        let mut bytes = std::fs::read(&file).ok()?;
        let rest = bytes.strip_prefix(name.as_bytes())?.strip_prefix(b"\n")?;
        let from = bytes.len() - rest.len();
        bytes.drain(..from);
        let since = std::fs::metadata(&file).and_then(|meta| meta.modified());
        let age = since.ok().and_then(|since| since.elapsed().ok());
        Some((bytes, age.unwrap_or_default()))
    }

    /// Keeps `bytes` under `name`, in place of what was kept under it. A picture that
    /// cannot be written is not kept, and nothing is said of it.
    pub(crate) fn put(&self, name: &str, bytes: &[u8]) {
        if name.contains('\n') {
            return;
        }
        let file = self.file(name);
        // written whole beside its place, then moved there: no run reads half a picture
        let part = file.with_extension(format!("{}.{PART}", std::process::id()));
        let mut all = Vec::with_capacity(name.len() + 1 + bytes.len());
        all.extend(name.as_bytes());
        all.push(b'\n');
        all.extend(bytes);
        let written = std::fs::write(&part, &all).or_else(|_| {
            std::fs::create_dir_all(&self.folder)?;
            std::fs::write(&part, &all)
        });
        if written
            .and_then(|()| std::fs::rename(&part, &file))
            .is_err()
        {
            let _ = std::fs::remove_file(&part);
            return;
        }
        let kept = self.kept.fetch_add(1, Ordering::Relaxed);
        if kept.is_multiple_of(LOOKED_EVERY) {
            self.trim();
        }
    }

    /// Says the picture under `name` was kept `ago` before now.
    #[cfg(test)]
    pub(crate) fn aged(&self, name: &str, ago: Duration) {
        let file = std::fs::File::options().write(true).open(self.file(name));
        file.unwrap().set_modified(SystemTime::now() - ago).unwrap();
    }

    /// The file a picture named `name` is kept in.
    fn file(&self, name: &str) -> PathBuf {
        // FNV-1a: the same on every system and in every version of the compiler
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in name.bytes() {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
        self.folder.join(format!("{hash:016x}"))
    }

    /// Brings the folder under the most it holds: the pictures kept longest ago go, some
    /// more than needed so that not every picture kept after this makes it look again.
    fn trim(&self) {
        let Ok(entries) = std::fs::read_dir(&self.folder) else {
            return;
        };
        let now = SystemTime::now();
        let mut files: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let path = entry.path();
            let since = meta.modified().unwrap_or(now);
            if half_written(&path) {
                let old = now
                    .duration_since(since)
                    .is_ok_and(|age| age > HALF_WRITTEN);
                if old {
                    let _ = std::fs::remove_file(&path);
                }
                continue;
            }
            files.push((since, meta.len(), path));
        }
        let mut held: u64 = files.iter().map(|file| file.1).sum();
        if held <= self.most {
            return;
        }
        files.sort();
        let enough = self.most / 8 * 7;
        for (_, bytes, path) in files {
            if held <= enough {
                break;
            }
            if std::fs::remove_file(&path).is_ok() {
                held -= bytes;
            }
        }
    }
}

/// Whether `path` is a file a run was writing.
fn half_written(path: &Path) -> bool {
    path.extension().is_some_and(|ending| ending == PART)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        // not there yet: the first picture kept makes it
        let dir = alpaca_scratch::place(name);
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_picture_kept_is_there_under_its_name_and_no_other() {
        let store = Store::new(scratch("names"), 1 << 20);
        assert_eq!(store.get("shop\tr1"), None);
        store.put("shop\tr1", b"first\nand more");
        store.put("shop\tr2", b"");
        let (bytes, age) = store.get("shop\tr1").unwrap();
        assert_eq!(bytes, b"first\nand more");
        assert!(age < Duration::from_secs(60));
        assert_eq!(store.get("shop\tr2").map(|kept| kept.0), Some(Vec::new()));
        assert_eq!(store.get("shop\tr"), None);
        // kept again, it is the later one, and how long ago is counted from then
        store.aged("shop\tr1", Duration::from_secs(3 * 24 * 60 * 60));
        let age = store.get("shop\tr1").unwrap().1;
        assert!(age > Duration::from_secs(2 * 24 * 60 * 60));
        store.put("shop\tr1", b"second");
        let (bytes, age) = store.get("shop\tr1").unwrap();
        assert_eq!(bytes, b"second");
        assert!(age < Duration::from_secs(60));
        // a file that is another name's is not this name's picture
        std::fs::copy(store.file("shop\tr1"), store.file("shop\tr3")).unwrap();
        assert_eq!(store.get("shop\tr3"), None);
        // and another run finds what this one kept
        let later = Store::new(store.folder.clone(), 1 << 20);
        assert_eq!(later.get("shop\tr1").unwrap().0, b"second");
    }

    #[test]
    fn the_pictures_kept_longest_ago_go_when_the_folder_is_full() {
        // room for four pictures of 100 bytes and their names
        let store = Store::new(scratch("full"), 440);
        let picture = [7u8; 100];
        for n in 0..4u64 {
            let name = format!("p{n}");
            store.put(&name, &picture);
            store.aged(&name, Duration::from_secs(1000 - n * 100));
        }
        // a file a run that ended left half written, and one that is being written
        let left = store.folder.join("0000.1.part");
        std::fs::write(&left, b"half").unwrap();
        let file = std::fs::File::options().write(true).open(&left).unwrap();
        file.set_modified(SystemTime::now() - 2 * HALF_WRITTEN)
            .unwrap();
        let busy = store.folder.join("0001.1.part");
        std::fs::write(&busy, b"half").unwrap();
        store.trim();
        let have = |store: &Store| -> Vec<bool> {
            let names = (0..6).map(|n| format!("p{n}"));
            names.map(|name| store.get(&name).is_some()).collect()
        };
        assert_eq!(have(&store), [true, true, true, true, false, false]);
        assert!(!left.exists() && busy.exists());
        // two more are too many: the oldest go until an eighth of the room is free
        store.put("p4", &picture);
        store.put("p5", &picture);
        store.trim();
        assert_eq!(have(&store), [false, false, false, true, true, true]);
    }
}
