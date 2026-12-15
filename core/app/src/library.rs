// SPDX-License-Identifier: GPL-3.0-or-later

//! The Media Library: the folders the listener picked, the index of what is in them and
//! of what the music sources have ([`alpaca_library`]), the scan that keeps it up to date
//! on a thread of its own, and the window it is browsed in ([`window`]).
//!
//! The index is `Library.db` beside the settings. The app asks it on the main thread; a
//! scan opens the same file again on its thread, reads tags with [`alpaca_tags`], and the
//! two do not wait for each other.

mod art;
mod input;
mod kept;
mod shown;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use alpaca_browse::Covers;
use alpaca_library::scan::{listed, scan, Artists, Done, Job, Page};
use alpaca_library::{Catalog, Index, Read, Track};
use alpaca_player::{Entry, AUDIO_TYPES};
use alpaca_sources::{Account, MusicSource, Question};
use alpaca_ui::panel::{Kind, Row};

use super::accounts::News;
use super::{App, Ask, Request};

/// The id of the library's window among the windows a shell shows.
pub const LIBRARY_WINDOW: u32 = 0x8000_0005;

/// How tracks of the library go into the playlist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Put {
    /// In its place, and the one at this place among them plays: the track the listener
    /// asked for.
    From(usize),
    /// In its place, played as a list no track of was asked for: from the first, or
    /// with shuffle on from any.
    Whole,
    /// After what it holds.
    After,
}

/// The index's file, beside the settings.
const FILE: &str = "Library.db";
/// The setting that keeps the folders: their paths, a line each.
const FOLDERS: &str = "library.folders";
/// How much of a long song has to be heard for its play to count: four minutes.
const HEARD_MS: i32 = 4 * 60 * 1000;
/// How long a scan waits for the app's own writing of the index before it gives up.
const PATIENCE: Duration = Duration::from_secs(10);
/// How long the app's own index waits for a scan that writes: it is on the thread that
/// draws.
const ASKED_PATIENCE: Duration = Duration::from_millis(100);
/// How long after the index did not take a play it is told again.
const AGAIN: Duration = Duration::from_secs(1);

/// The library as the app holds it.
#[derive(Default)]
pub(super) struct Library {
    /// The index, once something asked for it; `None` when it could not be opened.
    index: Option<Index>,
    /// Whether opening the index was tried.
    opened: bool,
    scan: Option<Scan>,
    /// Whether another scan is wanted when the one that runs is over: the folders changed
    /// under it.
    again: bool,
    /// What the last scan did, or how far the one that runs is.
    done: Done,
    /// Why the last scan ended badly; empty when it did not.
    failed: String,
    window: Option<alpaca_browse::Window>,
    /// The covers of the albums the window shows, and the large one of the album picked.
    covers: Covers<art::Files>,
    cover: Covers<art::Files>,
    /// What the window asked the music sources, and their answers.
    asks: alpaca_shelves::Asks,
    /// The file that plays, and whether its play was counted yet.
    heard: Option<(PathBuf, bool)>,
    /// Plays counted that the index did not take yet, each with when it was: a scan was
    /// writing. They are said again once a second.
    owed: Vec<(PathBuf, i64)>,
    /// When the index was last told of a play.
    told: Option<std::time::Instant>,
    /// How many plays the index took so far: what a window shows of the plays is out
    /// of date when it is another.
    counted: u64,
    /// Set when the window came, went or moved: the next step says so.
    moved: bool,
}

/// A scan that runs.
struct Scan {
    stop: Arc<AtomicBool>,
    told: Arc<Mutex<Done>>,
    thread: Option<JoinHandle<Result<Done, String>>>,
    /// The sources the listener signed out of, whose tracks this scan takes out.
    left: Vec<String>,
}

impl Drop for Scan {
    /// A scan the app no longer waits for, as at its end, is told to stop: what it did so
    /// far stays in the index.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// What a file's tags say, as the index takes it; `None` for a file that is not music.
fn read(file: &Path) -> Option<Read> {
    let tags = alpaca_tags::read(file).ok()?;
    let text = |name: &str| tags.get(name).unwrap_or_default().to_string();
    let number = |name: &str| tags.number(name).unwrap_or(0);
    Some(Read {
        title: text("title"),
        artist: text("artist"),
        album: text("album"),
        album_artist: text("albumartist"),
        genre: text("genre"),
        year: number("year"),
        track: number("track"),
        disc: number("disc"),
        length_ms: tags.length_ms,
        added: 0,
        folder: String::new(),
        rating: tags.rating(),
    })
}

/// A music source as the index files it: by its id, its tracks at their places in a
/// playlist, with the stamp it gives now, which it is asked for. One that nobody is
/// signed in to (`out`) is not asked, and has none.
fn catalog(source: &dyn MusicSource, out: bool) -> Catalog {
    let place = alpaca_sources::address(source.id(), "");
    let stamp = (!out)
        .then(|| source.ask(&Question::Stamp, 0).ok())
        .flatten();
    Catalog {
        key: source.id().to_string(),
        name: source.name().to_string(),
        place: place.to_string_lossy().into_owned(),
        stamp: stamp.map(|answer| answer.stamp).unwrap_or_default(),
    }
}

/// A page of all that `source` has, as the index takes it; `None` when it cannot answer.
fn page(source: &dyn MusicSource, page: u32) -> Option<Page> {
    let answer = source.ask(&Question::Tracks(String::new()), page).ok()?;
    let tracks = answer.tracks.into_iter().map(|track| {
        let read = Read {
            title: track.title,
            artist: track.artist,
            album: track.album,
            album_artist: track.album_artist,
            genre: track.genre,
            year: track.year,
            track: track.number,
            disc: track.disc,
            length_ms: track.length_ms,
            added: 0,
            folder: String::new(),
            rating: track.rating,
        };
        (track.id, read)
    });
    Some((tracks.collect(), answer.more))
}

/// The most artists a source is taken to list.
const KEPT_ARTISTS: usize = 5000;

/// The artists `source` lists, each as its id there and its name; `None` when it cannot
/// answer.
fn artists(source: &dyn MusicSource) -> Option<Artists> {
    let mut all = Vec::new();
    for page in 0.. {
        let answer = source.ask(&Question::Artists, page).ok()?;
        let none = answer.groups.is_empty();
        all.extend(
            answer
                .groups
                .into_iter()
                .map(|group| (group.id, group.name)),
        );
        if !answer.more || none || all.len() >= KEPT_ARTISTS {
            break;
        }
    }
    all.truncate(KEPT_ARTISTS);
    Some(all)
}

/// Whether a file is music, by its name's ending.
fn is_music(file: &Path) -> bool {
    let ending = file.extension().map(|e| e.to_string_lossy().to_lowercase());
    ending.is_some_and(|ending| AUDIO_TYPES.contains(&ending.as_str()))
}

impl App {
    /// The folders the listener picked for the library.
    pub fn library_folders(&self) -> Vec<PathBuf> {
        let kept = self.settings.get(FOLDERS).unwrap_or_default();
        kept.lines()
            .filter(|line| !line.is_empty())
            .map(PathBuf::from)
            .collect()
    }

    fn set_library_folders(&mut self, folders: &[PathBuf]) {
        let lines: Vec<String> = folders
            .iter()
            .map(|f| f.to_string_lossy().into_owned())
            .collect();
        let kept = lines.join("\n");
        self.settings
            .set(FOLDERS, (!kept.is_empty()).then_some(kept.as_str()));
        self.panels_stale = true;
        self.scan_library();
    }

    /// Adds `folders` to those of the library, and scans.
    pub fn add_library_folders(&mut self, folders: &[String]) {
        let mut all = self.library_folders();
        for folder in folders.iter().map(PathBuf::from) {
            if !all.contains(&folder) {
                all.push(folder);
            }
        }
        self.set_library_folders(&all);
    }

    /// Takes the library's folder at `place` off the list: its tracks go with the next
    /// scan, which starts now.
    pub fn remove_library_folder(&mut self, place: usize) {
        let mut all = self.library_folders();
        if place < all.len() {
            all.remove(place);
            self.set_library_folders(&all);
        }
    }

    /// Where the index is kept; `None` for an app with no folder for its settings.
    fn library_file(&self) -> Option<PathBuf> {
        self.config.as_ref().map(|config| config.join(FILE))
    }

    /// The index, opened when this is the first to ask.
    pub(super) fn library_index(&mut self) -> Option<&Index> {
        if !self.library.opened {
            self.library.opened = true;
            let file = self.library_file();
            if let Some(folder) = file.as_deref().and_then(Path::parent) {
                let _ = std::fs::create_dir_all(folder);
            }
            let opened = file.as_deref().map(Index::open);
            match opened {
                Some(Ok(index)) => self.library.index = Some(index),
                Some(Err(why)) => self.library.failed = format!("The library's index: {why}"),
                None => {}
            }
        }
        self.library.index.as_ref()
    }

    /// Starts a scan of the library's folders and of what the music sources have, on a
    /// thread of its own; while one runs, another follows it. Nothing happens in an app
    /// with no folder for its settings.
    ///
    /// A source that nobody is signed in to is not asked what it has, and what the index
    /// holds of it stays: a sign-in that ran out does not empty the library. Its tracks
    /// go when the listener signed out of it since the last scan.
    pub fn scan_library(&mut self) {
        let Some(file) = self.library_file() else {
            return;
        };
        if self.library.scan.is_some() {
            self.library.again = true;
            return;
        }
        // the app's own index first, so the file and its tables are there
        if self.library_index().is_none() {
            return;
        }
        let folders = self.library_folders();
        self.find_sources();
        let sources = self.player.borrow().sources().to_vec();
        let (left, seen) = (self.accounts.take_left(), self.accounts.telling());
        let leaving = left.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let told = Arc::new(Mutex::new(Done::default()));
        let (stopping, telling) = (stop.clone(), told.clone());
        let work = move || {
            let index = Index::open(&file)?;
            index.set_patience(PATIENCE)?;
            // whether nobody is signed in to each source, which the app hears of too
            let out = |source: &Arc<dyn MusicSource>| {
                let account = source.account();
                let out = account == Account::Out;
                let _ = seen.send((source.id().to_string(), News::Seen(account)));
                out
            };
            let out: HashMap<&str, bool> = sources.iter().map(|s| (s.id(), out(s))).collect();
            let signed_out = |key: &str| out.get(key).copied().unwrap_or(false);
            let catalogs: Vec<Catalog> = sources
                .iter()
                .map(|s| catalog(s.as_ref(), signed_out(s.id())))
                .collect();
            let job = Job {
                folders: &folders,
                list: &|folder| listed(folder, &is_music),
                read: &read,
                stop: &stopping,
                catalogs: &catalogs,
                page: &|catalog, at| {
                    if signed_out(&catalog.key) {
                        // left as it is, or listed as having nothing
                        return leaving.contains(&catalog.key).then(|| (Vec::new(), false));
                    }
                    let source = sources.iter().find(|s| s.id() == catalog.key)?;
                    page(source.as_ref(), at)
                },
                artists: &|catalog| {
                    if signed_out(&catalog.key) {
                        return leaving.contains(&catalog.key).then(Vec::new);
                    }
                    let source = sources.iter().find(|s| s.id() == catalog.key)?;
                    artists(source.as_ref())
                },
            };
            scan(&index, &job, &mut |done| {
                if let Ok(mut told) = telling.lock() {
                    *told = done;
                }
            })
        };
        let started = std::thread::Builder::new()
            .name("library scan".into())
            .spawn(work);
        match started {
            Ok(thread) => {
                self.library.failed.clear();
                self.library.done = Done::default();
                self.library.scan = Some(Scan {
                    stop,
                    told,
                    thread: Some(thread),
                    left,
                });
            }
            Err(why) => {
                self.library.failed = format!("The scan did not start: {why}");
                self.accounts.put_back(left);
            }
        }
    }

    /// Whether the library has something to scan: a folder the listener picked, or a
    /// music source.
    pub(super) fn library_has_music(&self) -> bool {
        !self.library_folders().is_empty() || !self.player.borrow().sources().is_empty()
    }

    /// Puts `tracks` of the library in the playlist as `put` says: in its place and
    /// played, or after what it holds. A source's track joins the list as the library
    /// has it, with no question to its source. Tracks of a source that nobody is signed
    /// in to stay out, and the listener is told why.
    pub(super) fn play_library(&mut self, tracks: &[Track], put: Put) {
        let source = |track: &Track| alpaca_sources::parts(Path::new(&track.location));
        let refused = |track: &Track| source(track).filter(|(id, _)| self.accounts.out(id));
        if let Some((id, _)) = tracks.iter().find_map(refused) {
            let all = tracks.iter().all(|track| refused(track).is_some());
            self.say_signed_out(&id);
            if all {
                return;
            }
        }
        let plays = put != Put::After;
        if plays {
            self.change_list(|player| player.clear());
        }
        // where the track to start with came to lie: a file that is gone joins nothing
        let (mut added, mut start) = (0, 0);
        {
            let mut player = self.player.borrow_mut();
            for (at, track) in tracks.iter().enumerate() {
                if Put::From(at) == put {
                    start = added;
                }
                let location = Path::new(&track.location);
                let Some((id, _)) = alpaca_sources::parts(location) else {
                    if location.is_file() {
                        let shown = match (track.artist.is_empty(), track.title.is_empty()) {
                            (false, false) => format!("{} - {}", track.artist, track.title),
                            (true, false) => track.title.clone(),
                            _ => Entry::name_of(location),
                        };
                        player.add_entry(Entry::unread(location, &shown, track.length_ms));
                        added += 1;
                    }
                    continue;
                };
                if self.accounts.out(&id) {
                    continue;
                }
                let (title, artist) = (&track.title, &track.artist);
                player.add_entry(Entry::of_source(location, title, artist, track.length_ms));
                added += 1;
            }
        }
        self.refresh_skin();
        if plays && added > 0 {
            let mut player = self.player.borrow_mut();
            match put {
                Put::From(_) => player.play_index(start.min(added - 1)),
                // no track of them was asked for: with shuffle on, any starts
                _ => player.play_from_start(crate::commands::any_number()),
            }
        }
    }

    /// How many tracks the index holds of each music source, by the source's id.
    pub(super) fn library_holds(&self) -> HashMap<String, i64> {
        let index = self.library.index.as_ref();
        let catalogs = index.and_then(|index| index.catalogs().ok());
        let held = catalogs.unwrap_or_default().into_iter();
        held.map(|catalog| (catalog.by, catalog.tracks)).collect()
    }

    /// Lets go of what the library's window asked the music sources: it asks again.
    pub(super) fn library_forget_asks(&mut self) {
        self.library.asks.forget();
    }

    /// Whether a scan of the library runs.
    pub fn library_scanning(&self) -> bool {
        self.library.scan.is_some()
    }

    /// Whether the library has already scanned in this run.
    pub(super) fn library_scanned(&self) -> bool {
        self.library.done != Done::default()
    }

    /// Looks how far the scan is, and takes its end. True when what there is to say of it
    /// changed.
    pub(super) fn follow_scan(&mut self) -> bool {
        let Some(scan) = self.library.scan.as_ref() else {
            return false;
        };
        let now = scan.told.lock().map_or(self.library.done, |told| *told);
        let mut changed = now != self.library.done;
        self.library.done = now;
        if scan.thread.as_ref().is_none_or(JoinHandle::is_finished) {
            let mut scan = self.library.scan.take();
            let left = scan.as_mut().map(|scan| std::mem::take(&mut scan.left));
            let thread = scan.and_then(|mut scan| scan.thread.take());
            match thread.map(JoinHandle::join) {
                Some(Ok(Ok(done))) => self.library.done = done,
                Some(Ok(Err(why))) => self.library.failed = format!("The scan: {why}"),
                _ => self.library.failed = "The scan broke off".into(),
            }
            // a scan that failed took nothing out: the next one does
            if !self.library.failed.is_empty() {
                self.accounts.put_back(left.unwrap_or_default());
            }
            changed = true;
            self.panels_stale = true;
            if std::mem::take(&mut self.library.again) {
                self.scan_library();
            }
        }
        changed
    }

    /// Counts a play of the song that plays, once enough of it was heard: half of it, or
    /// four minutes. A song stopped and started again is counted again.
    pub(super) fn count_play(&mut self) {
        let (file, position, length) = {
            let player = self.player.borrow();
            let playing = player.status() != alpaca_player::Status::Stopped;
            let file = player
                .entry()
                .filter(|_| playing)
                .map(|entry| entry.path.clone());
            (file, player.position_ms(), player.length_ms())
        };
        let Some(file) = file else {
            self.library.heard = None;
            return;
        };
        if self
            .library
            .heard
            .as_ref()
            .is_none_or(|(heard, _)| *heard != file)
        {
            self.library.heard = Some((file.clone(), false));
        }
        let enough = (length / 2).min(HEARD_MS);
        let counted = self
            .library
            .heard
            .as_ref()
            .is_some_and(|(_, counted)| *counted);
        if counted || length <= 0 || position < enough {
            return;
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        let now = now.map_or(0, |since| since.as_secs() as i64);
        self.library.heard = Some((file.clone(), true));
        // with no index open there is no library to count it in
        if self.library.index.is_some() {
            self.library.owed.push((file, now));
            self.library.told = None;
        }
    }

    /// Tells the index of the plays counted. While a scan writes, the index is the
    /// scan's: the app does not wait for it, and says them again a second later.
    pub(super) fn tell_plays(&mut self) {
        let library = &mut self.library;
        let waited = library.told.is_none_or(|at| at.elapsed() >= AGAIN);
        let (false, true, Some(index)) = (library.owed.is_empty(), waited, &library.index) else {
            return;
        };
        library.told = Some(std::time::Instant::now());
        let _ = index.set_patience(Duration::ZERO);
        let before = library.owed.len();
        library
            .owed
            .retain(|(file, at)| index.played(file, *at).is_err());
        let _ = index.set_patience(ASKED_PATIENCE);
        if library.owed.len() < before {
            library.counted += 1;
            if let Some(window) = library.window.as_mut() {
                window.played(index);
            }
        }
    }

    /// The app ends: the plays the index did not take yet are said once more, and waited
    /// for a moment.
    pub(super) fn tell_plays_at_the_end(&mut self) {
        let library = &mut self.library;
        if let (false, Some(index)) = (library.owed.is_empty(), &library.index) {
            let _ = index.set_patience(Duration::from_millis(500));
            library
                .owed
                .retain(|(file, at)| index.played(file, *at).is_err());
            let _ = index.set_patience(ASKED_PATIENCE);
        }
    }

    /// Whether a play waits to be written, so that the app looks again soon.
    pub(super) fn plays_owed(&self) -> bool {
        !self.library.owed.is_empty()
    }

    /// Milliseconds until the library is looked at again: a few times a second while a scan
    /// runs and the window or the Preferences show it, oftener while covers are read.
    /// `None` with nothing to look at.
    pub(super) fn scan_due_ms(&self) -> Option<i64> {
        // covers that are being read show as soon as they are there
        let reading = self.library.covers.reading() || self.library.cover.reading();
        if self.library.window.is_some() && reading {
            return Some(40);
        }
        // and so does what a source answers
        if self.library_asking() {
            return Some(50);
        }
        let shown = self.library.window.is_some() || !self.panels.is_empty();
        if self.library.scan.is_some() && shown {
            return Some(250);
        }
        // a play the index did not take yet is said again, and a source that could not
        // answer is asked again
        let again = self.plays_owed() || self.library.asks.failed();
        again.then_some(1000)
    }

    /// The Preferences' page for the library: its folders, each with a way to take it off
    /// the list, a way to add one, how much the index holds and a scan on request.
    pub(super) fn library_rows(&self) -> Vec<Row> {
        let row = |id: &str, label: &str, kind: Kind| Row {
            id: id.to_string(),
            label: label.to_string(),
            kind,
            off: false,
            help: String::new(),
        };
        let mut rows = vec![row("", "Folders", Kind::Heading)];
        let folders = self.library_folders();
        if folders.is_empty() {
            rows.push(row("", "None yet", Kind::Text(String::new())));
        }
        for (place, folder) in folders.iter().enumerate() {
            let said = folder.to_string_lossy();
            rows.push(row("", "Folder", Kind::Text(said.into_owned())));
            let id = format!("library.remove.{place}");
            rows.push(row(&id, "Take This Folder Off the List", Kind::Action));
        }
        rows.push(row("library.add", "Add Folder…", Kind::Action));
        rows.push(row("", "Index", Kind::Heading));
        // the index is opened by the first scan, or by the window
        let all = alpaca_library::View::of(alpaca_library::Scope::All);
        let tracks = self
            .library
            .index
            .as_ref()
            .and_then(|index| index.count(&all).ok());
        let holds = tracks.map_or("Nothing yet".to_string(), |tracks| {
            format!("{tracks} tracks")
        });
        rows.push(row("", "Holds", Kind::Text(holds)));
        rows.push(row("", "Scan", Kind::Text(self.scan_says())));
        rows.push(row("library.scan", "Scan Now", Kind::Action));
        rows.push(row("library.show", "Show the Library", Kind::Action));
        rows.push(row(
            "library.write_ratings",
            "Write Ratings to Audio Files",
            Kind::Toggle(self.write_ratings_to_files()),
        ));
        rows
    }

    /// Whether rating a local track also writes the rating tag (`POPM` / `RATING` / `rate`)
    /// into the audio file on disk. Off by default so local ratings stay in the library DB
    /// without modifying files.
    pub fn write_ratings_to_files(&self) -> bool {
        self.settings.get("library.write_ratings") == Some("1")
    }

    /// Returns the rating (`0..=100`) stored in the library index for `location`, or `0` when
    /// unrated or not indexed.
    pub fn library_rating(&self, location: &Path) -> u8 {
        self.library
            .index
            .as_ref()
            .and_then(|index| index.rating(location).ok())
            .unwrap_or(0)
    }

    /// Updates the rating (`0..=100`) in the library index for `location` and refreshes an
    /// open Media Library window. Returns `true` if the track exists in the index and was
    /// updated.
    pub fn set_library_rating(&mut self, location: &Path, rating: u8) -> bool {
        let Some(index) = self.library.index.as_ref() else {
            return false;
        };
        let updated = index.set_rating(location, rating).unwrap_or(false);
        if updated {
            self.library.counted += 1;
            if let Some(window) = self.library.window.as_mut() {
                window.rated(index);
            }
        }
        updated
    }

    /// What there is to say of the scan: how far it is, what the last one did, or why it
    /// failed.
    pub(super) fn scan_says(&self) -> String {
        let done = self.library.done;
        if !self.library.failed.is_empty() {
            self.library.failed.clone()
        } else if self.library_scanning() {
            format!("Scanning: {} files so far, {} read", done.files, done.read)
        } else if done.files > 0 || done.gone > 0 {
            format!(
                "{} files, {} read, {} gone",
                done.files, done.read, done.gone
            )
        } else {
            "Not scanned in this run".into()
        }
    }

    /// Does what a row of the Preferences' library page asks. False for a row that is not
    /// one of them.
    pub(super) fn set_library_row(&mut self, id: &str) -> bool {
        match id {
            "library.add" => self.request(Request::Ask(Ask::LibraryFolders)),
            "library.scan" => self.scan_library(),
            "library.show" => self.show_library(true),
            _ => {
                let Some(place) = id.strip_prefix("library.remove.") else {
                    return false;
                };
                if let Ok(place) = place.parse() {
                    self.remove_library_folder(place);
                }
            }
        }
        true
    }
}
