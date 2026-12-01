// SPDX-License-Identifier: GPL-3.0-or-later

//! What the index's tests share: a folder of music files made for a test, with what each
//! file's tags say written in the test, and the scan of it.

#![allow(dead_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use alpaca_library::scan::{listed, no_artists, no_page, scan, Done, Entry, Job};
use alpaca_library::{Index, Read, Scope, View};

pub(crate) fn scratch(name: &str) -> PathBuf {
    alpaca_scratch::folder(name)
}

/// What a folder on the disk holds, with the files ending in `.mp3` as its music.
pub(crate) fn on_disk(folder: &Path) -> Option<Vec<Entry>> {
    listed(folder, &|file| file.extension().is_some_and(|e| e == "mp3"))
}

/// A music folder and what its files' tags say.
pub(crate) struct Music {
    pub(crate) root: PathBuf,
    pub(crate) tags: RefCell<HashMap<PathBuf, Read>>,
    /// The files read since the last look.
    pub(crate) read: RefCell<Vec<PathBuf>>,
}

impl Music {
    pub(crate) fn new(name: &str) -> Music {
        Music {
            root: scratch(name),
            tags: RefCell::default(),
            read: RefCell::default(),
        }
    }

    /// A file at `path` under the folder, with the tags `artist`, `album`, track `number`
    /// and `title`.
    pub(crate) fn song(
        &self,
        path: &str,
        artist: &str,
        album: &str,
        number: i32,
        title: &str,
    ) -> PathBuf {
        let read = Read {
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            track: number,
            length_ms: 200_000,
            ..Read::default()
        };
        self.file(path, read)
    }

    pub(crate) fn file(&self, path: &str, read: Read) -> PathBuf {
        let file = self.root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, path).unwrap();
        self.tags.borrow_mut().insert(file.clone(), read);
        file
    }

    pub(crate) fn scan(&self, index: &Index) -> Done {
        self.scan_of(index, std::slice::from_ref(&self.root))
    }

    pub(crate) fn scan_of(&self, index: &Index, folders: &[PathBuf]) -> Done {
        let job = Job {
            folders,
            list: &on_disk,
            read: &|file| {
                self.read.borrow_mut().push(file.to_path_buf());
                self.tags.borrow().get(file).cloned()
            },
            stop: &AtomicBool::new(false),
            catalogs: &[],
            page: &no_page,
            artists: &no_artists,
        };
        scan(index, &job, &mut |_| {}).unwrap()
    }

    /// The names of the files read since the last look.
    pub(crate) fn read(&self) -> Vec<String> {
        let read = std::mem::take(&mut *self.read.borrow_mut());
        let mut names: Vec<String> = read
            .iter()
            .map(|file| file.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

/// The titles of `view`, all of them.
pub(crate) fn titles(index: &Index, view: &View) -> Vec<String> {
    let count = index.count(view).unwrap();
    let tracks = index.tracks(view, 0, 1000).unwrap();
    assert_eq!(tracks.len(), count, "count and rows agree");
    tracks.into_iter().map(|track| track.title).collect()
}

pub(crate) fn all() -> View {
    View::of(Scope::All)
}

/// Two artists, three albums, one of two discs.
pub(crate) fn small(name: &str) -> (Music, Index) {
    let music = Music::new(name);
    music.song("b/Zebra/Stripes/02 Hoof.mp3", "Zebra", "Stripes", 2, "Hoof");
    music.song("b/Zebra/Stripes/01 Mane.mp3", "Zebra", "Stripes", 1, "Mane");
    music.song("a/apple/Core/01 Seed.mp3", "apple", "Core", 1, "Seed");
    for (disc, title) in [(2, "Late"), (1, "Early")] {
        let read = Read {
            title: title.into(),
            artist: "apple".into(),
            album: "Both Sides".into(),
            track: 1,
            disc,
            year: 1999,
            genre: "Folk".into(),
            ..Read::default()
        };
        music.file(&format!("a/apple/Both Sides/{disc}-01 {title}.mp3"), read);
    }
    let index = Index::in_memory().unwrap();
    music.scan(&index);
    (music, index)
}
