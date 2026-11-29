// SPDX-License-Identifier: GPL-3.0-or-later

//! Music from somewhere else than a file or a radio stream: a source. A source says what it
//! has, a page at a time, and hands over a track's sound as plain samples, which the player
//! runs through the same chain as a file: the equalizer, the effects, the volume, the
//! visualizer.
//!
//! [`MusicSource`] is what the player needs of one. [`ProgramSource`] is a source that is a
//! program of its own, started for each question and for each track: the listener puts it in
//! a folder of the app's `Sources` folder, with a `source.txt` beside it that says what it is
//! called and how it is run. The program answers on its standard output in lines of text, the
//! parts with tabs between, and writes a track's sound there as 16-bit samples, two channels,
//! 44,100 a second, the low byte first.
//!
//! ```text
//! <program> describe            api<TAB>1
//!                               name<TAB>What it is called
//! <program> ask <kind> <id> <page>
//!                               track<TAB>id<TAB>title<TAB>artist<TAB>album<TAB>milliseconds
//!                               group<TAB>id<TAB>name<TAB>detail
//!                               more              (when another page follows)
//! <program> audio <track> <milliseconds>
//!                               the samples from there on, until the track is over
//! ```
//!
//! `kind` is `tracks` (every track, or with an id those of a group), `albums`, `artists`,
//! `playlists`, `search` (the id is what to look for) or `track` (the one with that id).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;

/// The version of the lines a program source answers in.
pub const API: u32 = 1;
/// The sample rate of a source's sound.
pub const SAMPLE_RATE: u32 = 44_100;
/// What a playlist entry of a source starts with, before the source's id, a slash and the
/// track's id.
pub const SCHEME: &str = "source:";

/// One track a source has.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Track {
    /// What the source knows it by.
    pub id: String,
    /// Its title.
    pub title: String,
    /// Who plays it; empty when not known.
    pub artist: String,
    /// The album it is on; empty when not known.
    pub album: String,
    /// How long it is, in milliseconds; 0 when not known.
    pub length_ms: i32,
}

/// Something that holds tracks: an album, an artist, a playlist.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Group {
    /// What the source knows it by.
    pub id: String,
    /// Its name.
    pub name: String,
    /// A word more about it: an album's artist, how many tracks.
    pub detail: String,
}

/// What a source is asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Question {
    /// The tracks of the group with this id; every track with an empty one.
    Tracks(String),
    /// The albums.
    Albums,
    /// The artists.
    Artists,
    /// The playlists.
    Playlists,
    /// What matches these words.
    Search(String),
    /// The track with this id.
    Track(String),
}

impl Question {
    /// The kind and the id a program source is asked by.
    fn words(&self) -> (&'static str, &str) {
        match self {
            Question::Tracks(id) => ("tracks", id),
            Question::Albums => ("albums", ""),
            Question::Artists => ("artists", ""),
            Question::Playlists => ("playlists", ""),
            Question::Search(words) => ("search", words),
            Question::Track(id) => ("track", id),
        }
    }
}

/// One page of what a source has.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Answer {
    /// The tracks on the page.
    pub tracks: Vec<Track>,
    /// The groups on the page.
    pub groups: Vec<Group>,
    /// Whether another page follows.
    pub more: bool,
}

impl Answer {
    /// The answer in the lines a program source wrote: a `track`, a `group` or `more` a line.
    /// A line that is none of these is passed over.
    pub fn read(text: &str) -> Answer {
        let mut answer = Answer::default();
        for line in text.lines() {
            let parts: Vec<&str> = line.trim_end_matches('\r').split('\t').collect();
            let part = |n: usize| parts.get(n).copied().unwrap_or("").to_string();
            match parts.first().copied() {
                Some("track") if parts.len() >= 3 => answer.tracks.push(Track {
                    id: part(1),
                    title: part(2),
                    artist: part(3),
                    album: part(4),
                    length_ms: part(5).parse().unwrap_or(0),
                }),
                Some("group") if parts.len() >= 3 => answer.groups.push(Group {
                    id: part(1),
                    name: part(2),
                    detail: part(3),
                }),
                Some("more") => answer.more = true,
                _ => {}
            }
        }
        answer
    }
}

/// What the player needs of a source.
pub trait MusicSource: Send + Sync {
    /// What the source is known by: the first part of its tracks' places in the playlist.
    fn id(&self) -> &str;
    /// What it is called.
    fn name(&self) -> &str;
    /// One page of what it has, the first being 0; or why it cannot say.
    fn ask(&self, question: &Question, page: u32) -> Result<Answer, String>;
    /// The sound of `track` from `from_ms` on: 16-bit samples, two channels, 44,100 a second,
    /// the low byte first, until the track is over. Dropping the reader ends it.
    fn audio(&self, track: &str, from_ms: i32) -> Result<Box<dyn Read + Send>, String>;
}

/// The place in the playlist of `track` of the source `source`.
pub fn address(source: &str, track: &str) -> PathBuf {
    PathBuf::from(format!("{SCHEME}{source}/{track}"))
}

/// The source's id and the track's id of a place in the playlist; `None` for a file or a
/// radio stream.
pub fn parts(location: &Path) -> Option<(String, String)> {
    let text = location.to_string_lossy();
    let (source, track) = text.strip_prefix(SCHEME)?.split_once('/')?;
    Some((source.to_string(), track.to_string()))
}

/// A source that is a program of its own, started for each question and each track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramSource {
    id: String,
    name: String,
    /// The program and what goes before the question, as `source.txt` says.
    run: Vec<String>,
    /// The folder it is in, which it is started in.
    folder: PathBuf,
}

impl ProgramSource {
    /// The source in `folder`, whose `source.txt` says in lines of a word, a tab and the
    /// rest what it is called (`name`) and how it is run (`run`, the program and what it is
    /// given first, with tabs between; a program with no folder in its name is looked for
    /// in `folder` first). `None` without the file or without a way to run it. Its id is the
    /// folder's name.
    pub fn open(folder: &Path) -> Option<ProgramSource> {
        let text = std::fs::read_to_string(folder.join("source.txt")).ok()?;
        let id = folder.file_name()?.to_string_lossy().into_owned();
        let (mut name, mut run) = (id.clone(), Vec::new());
        for line in text.lines() {
            let line = line.trim_end_matches('\r');
            match line.split_once('\t') {
                Some(("name", rest)) if !rest.is_empty() => name = rest.to_string(),
                Some(("run", rest)) => run = rest.split('\t').map(str::to_string).collect(),
                _ => {}
            }
        }
        if run.first().is_none_or(String::is_empty) || id.contains('/') {
            return None;
        }
        Some(ProgramSource {
            id,
            name,
            run,
            folder: folder.to_path_buf(),
        })
    }

    /// The program, ready to be given a question.
    fn command(&self) -> Command {
        let first = &self.run[0];
        let own = self.folder.join(first);
        let mut command = if own.is_file() {
            Command::new(own)
        } else {
            Command::new(first)
        };
        command
            .args(&self.run[1..])
            .current_dir(&self.folder)
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        command
    }
}

impl MusicSource for ProgramSource {
    fn id(&self) -> &str {
        &self.id
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn ask(&self, question: &Question, page: u32) -> Result<Answer, String> {
        let (kind, id) = question.words();
        let out = self
            .command()
            .args(["ask", kind, id, &page.to_string()])
            .output()
            .map_err(|e| format!("{}: {e}", self.name))?;
        if !out.status.success() {
            return Err(format!("{} could not answer", self.name));
        }
        Ok(Answer::read(&String::from_utf8_lossy(&out.stdout)))
    }

    fn audio(&self, track: &str, from_ms: i32) -> Result<Box<dyn Read + Send>, String> {
        let mut child = self
            .command()
            .args(["audio", track, &from_ms.max(0).to_string()])
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{}: {e}", self.name))?;
        let out = child.stdout.take().ok_or("the program has no output")?;
        Ok(Box::new(Running { child, out }))
    }
}

/// A program writing a track's sound: read from until it is over, stopped when dropped.
struct Running {
    child: Child,
    out: std::process::ChildStdout,
}

impl Read for Running {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        self.out.read(buffer)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The program sources in the folders of `folder`, by their ids in order: the listener's
/// `Sources` folder.
pub fn find(folder: &Path) -> Vec<Arc<dyn MusicSource>> {
    let mut found: Vec<ProgramSource> = std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|entry| ProgramSource::open(&entry.path()))
                .collect()
        })
        .unwrap_or_default();
    found.sort_by(|a, b| a.id.cmp(&b.id));
    found
        .into_iter()
        .map(|source| Arc::new(source) as Arc<dyn MusicSource>)
        .collect()
}
