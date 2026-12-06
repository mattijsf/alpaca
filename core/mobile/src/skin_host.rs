// SPDX-License-Identifier: GPL-3.0-or-later

//! Cross-platform `walkit` Winamp skin host for mobile shells (iOS and Android).
//!
//! Runs `alpaca_skin::Skin` on a dedicated single-thread worker (since `Skin` uses `Rc`
//! internally) so `AlpacaMobileSession` remains `Send + Sync` with zero `unsafe` code.
//! Ships both built-in skins (`walkit-classic.wsz` and `walkit-modern.wal`) and the
//! Wasabi base assets embedded in the binary so thin mobile shells need no extra asset
//! bundling.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{self, Sender};
use std::thread;

use alpaca_skin::fonts::Fonts;
use alpaca_skin::Skin;
use walkit::files::MemoryFiles;
use walkit::player::{Status, Track};

const CLASSIC_SKIN_BYTES: &[u8] = include_bytes!("../../resources/skins/walkit-classic.wsz");
const MODERN_SKIN_BYTES: &[u8] = include_bytes!("../../resources/skins/walkit-modern.wal");

const WASABI_FILES: &[(&str, &[u8])] = &[
    (
        "wasabi/aliases.xml",
        include_bytes!("../../resources/wasabi/aliases.xml"),
    ),
    (
        "wasabi/elements.xml",
        include_bytes!("../../resources/wasabi/elements.xml"),
    ),
    (
        "wasabi/groups.xml",
        include_bytes!("../../resources/wasabi/groups.xml"),
    ),
    (
        "wasabi/scrollgrip-h.png",
        include_bytes!("../../resources/wasabi/scrollgrip-h.png"),
    ),
    (
        "wasabi/scrollgrip.png",
        include_bytes!("../../resources/wasabi/scrollgrip.png"),
    ),
    (
        "wasabi/wasabi.xml",
        include_bytes!("../../resources/wasabi/wasabi.xml"),
    ),
];

const BUNDLED_FONTS: &[(&str, &[u8])] = &[
    (
        "LiberationSans.ttf",
        include_bytes!("../../resources/fonts/LiberationSans.ttf"),
    ),
    (
        "LiberationSans-Bold.ttf",
        include_bytes!("../../resources/fonts/LiberationSans-Bold.ttf"),
    ),
    (
        "DejaVuSansCondensed.ttf",
        include_bytes!("../../resources/fonts/DejaVuSansCondensed.ttf"),
    ),
    (
        "DejaVuSansCondensed-Bold.ttf",
        include_bytes!("../../resources/fonts/DejaVuSansCondensed-Bold.ttf"),
    ),
];

/// One rendered skin window returned across FFI.
#[derive(Debug, Clone)]
pub struct SkinWindowFrame {
    /// Engine window identifier.
    pub id: u32,
    /// Left coordinate in layout pixels.
    pub x: i32,
    /// Top coordinate in layout pixels.
    pub y: i32,
    /// Width in layout pixels.
    pub width: u32,
    /// Height in layout pixels.
    pub height: u32,
    /// Monotonic generation counter; increments only when pixels change.
    pub generation: u64,
    /// Premultiplied BGRA8888 pixels (`width * height * 4`), present only when `generation` changed.
    pub bgra: Option<Vec<u8>>,
}

/// Action requested by clicking a button inside the Winamp skin.
#[derive(Debug, Clone)]
pub struct SkinHostAction {
    /// Action name (e.g. `"play"`, `"pause"`, `"stop"`, `"next"`, `"previous"`, `"eject"`, `"MAINMENU"`).
    pub name: String,
    /// Optional parameter string.
    pub param: Option<String>,
}

/// Snapshot returned by [`SkinHost::step`].
#[derive(Debug, Clone)]
pub struct SkinStepResult {
    /// Visible windows in bottom-to-top paint order.
    pub windows: Vec<SkinWindowFrame>,
    /// Milliseconds until the skin next needs a tick (`-1` when idle).
    pub next_due_ms: i64,
    /// Actions emitted by skin controls since the last step.
    pub actions: Vec<SkinHostAction>,
}

/// Playback state snapshot pushed from the shell into the skin engine.
#[derive(Debug, Clone, Default)]
pub struct SkinPlaybackSnapshot {
    /// Current track title.
    pub title: String,
    /// Elapsed position in milliseconds.
    pub position_ms: i32,
    /// Track duration in milliseconds.
    pub length_ms: i32,
    /// Playback status (`0` stopped, `1` playing, `2` paused).
    pub status: u8,
}

/// One track row pushed into the skin's Playlist window.
#[derive(Debug, Clone, Default)]
pub struct SkinPlaylistTrack {
    /// Display title shown in the Winamp Playlist Editor.
    pub title: String,
    /// Track duration in milliseconds (`<= 0` if unknown).
    pub length_ms: i32,
}

#[derive(Default)]
struct PlayerShared {
    title: String,
    position_ms: i32,
    length_ms: i32,
    status: u8,
    volume: i32,
    pan: i32,
    shuffle: bool,
    repeat: bool,
    eq_enabled: bool,
    eq_preamp: i32,
    eq_bands: [i32; 10],
    tracks: Vec<Track>,
    track_index: i32,
    playlist_version: u64,
    pending: Vec<SkinHostAction>,
}

struct MobileSkinPlayer {
    shared: Rc<RefCell<PlayerShared>>,
}

impl MobileSkinPlayer {
    fn new(shared: Rc<RefCell<PlayerShared>>) -> Self {
        Self { shared }
    }

    fn push(&self, name: &str, param: Option<String>) {
        self.shared.borrow_mut().pending.push(SkinHostAction {
            name: name.to_string(),
            param,
        });
    }
}

impl walkit::player::Player for MobileSkinPlayer {
    fn status(&self) -> Status {
        match self.shared.borrow().status {
            1 => Status::Playing,
            2 => Status::Paused,
            _ => Status::Stopped,
        }
    }

    fn position_ms(&self) -> i32 {
        self.shared.borrow().position_ms
    }

    fn length_ms(&self) -> i32 {
        self.shared.borrow().length_ms
    }

    fn title(&self) -> String {
        let s = self.shared.borrow();
        if s.title.is_empty() {
            "Alpaca".to_string()
        } else {
            s.title.clone()
        }
    }

    fn bitrate_kbps(&self) -> i32 {
        320
    }

    fn sample_rate_khz(&self) -> i32 {
        44
    }

    fn channels(&self) -> i32 {
        2
    }

    fn tags(&self) -> BTreeMap<String, String> {
        BTreeMap::new()
    }

    fn decoder_name(&self) -> String {
        "MP3".to_string()
    }

    fn volume(&self) -> i32 {
        self.shared.borrow().volume
    }

    fn set_volume(&mut self, v: i32) {
        self.shared.borrow_mut().volume = v.clamp(0, 255);
        self.push("volume", Some(v.to_string()));
    }

    fn shuffle(&self) -> bool {
        self.shared.borrow().shuffle
    }

    fn set_shuffle(&mut self, on: bool) {
        self.shared.borrow_mut().shuffle = on;
        self.push("shuffle", Some(on.to_string()));
    }

    fn repeat(&self) -> bool {
        self.shared.borrow().repeat
    }

    fn set_repeat(&mut self, on: bool) {
        self.shared.borrow_mut().repeat = on;
        self.push("repeat", Some(on.to_string()));
    }

    fn crossfade(&self) -> bool {
        false
    }

    fn set_crossfade(&mut self, _on: bool) {}

    fn eq_enabled(&self) -> bool {
        self.shared.borrow().eq_enabled
    }

    fn set_eq_enabled(&mut self, on: bool) {
        self.shared.borrow_mut().eq_enabled = on;
    }

    fn eq_bands(&self) -> Vec<i32> {
        self.shared.borrow().eq_bands.to_vec()
    }

    fn eq_preamp(&self) -> i32 {
        self.shared.borrow().eq_preamp
    }

    fn set_eq_preamp(&mut self, v: i32) {
        self.shared.borrow_mut().eq_preamp = v;
    }

    fn pan(&self) -> i32 {
        self.shared.borrow().pan
    }

    fn set_pan(&mut self, v: i32) {
        self.shared.borrow_mut().pan = v.clamp(-127, 127);
    }

    fn play(&mut self) {
        self.push("play", None);
    }

    fn pause(&mut self) {
        self.push("pause", None);
    }

    fn stop(&mut self) {
        self.push("stop", None);
    }

    fn next(&mut self) {
        self.push("next", None);
    }

    fn previous(&mut self) {
        self.push("previous", None);
    }

    fn eject(&mut self) {
        self.push("open_library", None);
    }

    fn seek_to(&mut self, ms: i32) {
        self.push("seek", Some(ms.to_string()));
    }

    fn set_eq_band(&mut self, band: i32, value: i32) {
        if let Ok(idx) = usize::try_from(band) {
            if idx < 10 {
                self.shared.borrow_mut().eq_bands[idx] = value;
            }
        }
    }

    fn tracks(&self) -> Vec<Track> {
        self.shared.borrow().tracks.clone()
    }

    fn playlist_version(&self) -> Option<u64> {
        Some(self.shared.borrow().playlist_version)
    }

    fn track_index(&self) -> i32 {
        self.shared.borrow().track_index
    }

    fn play_track(&mut self, index: i32) {
        self.push("play_track", Some(index.to_string()));
    }

    fn spectrum(&self) -> Vec<f32> {
        vec![0.0; 75]
    }

    fn waveform(&self) -> Vec<f32> {
        vec![0.0; 75]
    }

    fn vu(&self) -> (i32, i32) {
        (0, 0)
    }
}

enum Cmd {
    SetViewport(i32, i32),
    SelectSkin(String, Sender<Result<(), String>>),
    PointerDown(i32, i32),
    PointerMove(i32, i32),
    PointerUp(i32, i32),
    SyncPlayback(SkinPlaybackSnapshot),
    SyncPlaylist(Vec<Track>, i32),
    Step(HashMap<u32, u64>, Sender<SkinStepResult>),
}

/// Thread-safe handle to the background `walkit` skin worker.
pub struct SkinHost {
    tx: Sender<Cmd>,
}

impl SkinHost {
    /// Starts the skin worker, restoring the last selected skin (defaulting to `walkit-classic.wsz`).
    ///
    /// # Panics
    /// Panics if the OS refuses to spawn the skin worker thread.
    pub fn start(data_dir: &Path) -> Self {
        let data_dir_owned = data_dir.to_path_buf();
        let fonts_dir = ensure_fonts_dir(data_dir);
        let (tx, rx) = mpsc::channel::<Cmd>();
        thread::Builder::new()
            .name("alpaca-mobile-skin".to_string())
            .spawn(move || worker_loop(&data_dir_owned, &fonts_dir, &rx))
            .expect("spawn mobile skin worker");
        Self { tx }
    }

    /// Updates the skin viewport in layout pixels.
    pub fn set_viewport(&self, width: i32, height: i32) {
        let _ = self.tx.send(Cmd::SetViewport(width, height));
    }

    /// Switches between `"classic"` (`walkit-classic.wsz`) and `"modern"` (`walkit-modern.wal`).
    ///
    /// # Errors
    /// Returns an error string if the skin archive fails to load.
    pub fn select_skin(&self, name: &str) -> Result<(), String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        let _ = self.tx.send(Cmd::SelectSkin(name.to_string(), reply_tx));
        reply_rx
            .recv()
            .unwrap_or_else(|_| Err("skin worker stopped".to_string()))
    }

    /// Sends a primary pointer press at layout coordinates `(x, y)`.
    pub fn pointer_down(&self, x: i32, y: i32) {
        let _ = self.tx.send(Cmd::PointerDown(x, y));
    }

    /// Sends a pointer move at layout coordinates `(x, y)`.
    pub fn pointer_move(&self, x: i32, y: i32) {
        let _ = self.tx.send(Cmd::PointerMove(x, y));
    }

    /// Sends a pointer release at layout coordinates `(x, y)`.
    pub fn pointer_up(&self, x: i32, y: i32) {
        let _ = self.tx.send(Cmd::PointerUp(x, y));
    }

    /// Updates the playback state reflected by the skin's title, time, and transport buttons.
    pub fn sync_playback(&self, snap: SkinPlaybackSnapshot) {
        let _ = self.tx.send(Cmd::SyncPlayback(snap));
    }

    /// Updates the active playlist queue and current track index shown in the Playlist window.
    pub fn sync_playlist(&self, tracks: Vec<SkinPlaylistTrack>, current_index: i32) {
        let mapped = tracks
            .into_iter()
            .map(|t| Track {
                title: t.title,
                length_ms: t.length_ms,
            })
            .collect();
        let _ = self.tx.send(Cmd::SyncPlaylist(mapped, current_index));
    }

    /// Steps the skin engine and returns visible windows (with BGRA pixels only for changed generations).
    pub fn step(&self, known_generations: HashMap<u32, u64>) -> SkinStepResult {
        let (reply_tx, reply_rx) = mpsc::channel();
        let _ = self.tx.send(Cmd::Step(known_generations, reply_tx));
        reply_rx.recv().unwrap_or(SkinStepResult {
            windows: Vec::new(),
            next_due_ms: -1,
            actions: Vec::new(),
        })
    }
}

fn ensure_fonts_dir(data_dir: &Path) -> PathBuf {
    let dir = data_dir.join("fonts");
    let _ = std::fs::create_dir_all(&dir);
    for (name, bytes) in BUNDLED_FONTS {
        let target = dir.join(name);
        if !target.exists() {
            let _ = std::fs::write(&target, bytes);
        }
    }
    dir
}

fn wasabi_files() -> MemoryFiles {
    let mut mem = MemoryFiles::new();
    for (path, bytes) in WASABI_FILES {
        mem.insert(path, bytes.to_vec());
    }
    mem
}

fn open_skin(
    name: &str,
    data_dir: &Path,
    fonts: &Rc<Fonts>,
    viewport: (i32, i32),
    shared: &Rc<RefCell<PlayerShared>>,
) -> Result<Skin, String> {
    let (bytes, file_name): (Vec<u8>, String) = if let Some(md5) = name.strip_prefix("installed:") {
        let (path, fname) = crate::skin_museum::resolve_installed_archive(data_dir, md5)
            .ok_or_else(|| format!("installed skin not found: {md5}"))?;
        let raw = std::fs::read(&path).map_err(|e| format!("read skin failed: {e}"))?;
        (raw, fname)
    } else if name.eq_ignore_ascii_case("modern") {
        (MODERN_SKIN_BYTES.to_vec(), "walkit-modern.wal".to_string())
    } else {
        (
            CLASSIC_SKIN_BYTES.to_vec(),
            "walkit-classic.wsz".to_string(),
        )
    };
    let base = alpaca_skin::unzip(CLASSIC_SKIN_BYTES.to_vec()).ok();
    let wasabi = Some(wasabi_files());
    let shared_clone = Rc::clone(shared);
    let mut skin = Skin::open(
        bytes,
        &file_name,
        base,
        wasabi,
        fonts,
        None,
        viewport,
        None,
        move |_clock| Box::new(MobileSkinPlayer::new(shared_clone)),
    )?;
    // Mobile phone mode: docked stack (no free-floating draggable windows) + finger touch slop.
    let mut presentation = skin.runtime.presentation();
    presentation.free_windows = false;
    presentation.touch_slop = 6;
    skin.runtime.set_presentation(&presentation);
    skin.set_switch("doublesize", true);
    skin.step();
    Ok(skin)
}

fn worker_loop(data_dir: &Path, fonts_dir: &Path, rx: &mpsc::Receiver<Cmd>) {
    let fonts = Rc::new(Fonts::stand_ins(fonts_dir));
    let shared = Rc::new(RefCell::new(PlayerShared {
        volume: 200,
        ..PlayerShared::default()
    }));
    let mut viewport = (275, 500);
    let initial = crate::skin_museum::load_active_skin_id(data_dir);
    let mut skin = open_skin(&initial, data_dir, &fonts, viewport, &shared)
        .or_else(|_| open_skin("classic", data_dir, &fonts, viewport, &shared))
        .ok();

    while let Ok(cmd) = rx.recv() {
        match cmd {
            Cmd::SetViewport(w, h) => {
                viewport = (w.max(275), h.max(232));
                if let Some(s) = skin.as_mut() {
                    s.set_viewport(viewport.0, viewport.1);
                }
            }
            Cmd::SelectSkin(name, reply) => {
                let res = open_skin(&name, data_dir, &fonts, viewport, &shared).map(|next| {
                    skin = Some(next);
                    crate::skin_museum::save_active_skin_id(data_dir, &name);
                });
                let _ = reply.send(res);
            }
            Cmd::PointerDown(x, y) => {
                if let Some(s) = skin.as_mut() {
                    s.runtime.pointer_down(x, y, 1);
                    s.refresh();
                }
            }
            Cmd::PointerMove(x, y) => {
                if let Some(s) = skin.as_mut() {
                    s.runtime.pointer_move(x, y);
                    s.refresh();
                }
            }
            Cmd::PointerUp(x, y) => {
                if let Some(s) = skin.as_mut() {
                    s.runtime.pointer_up(x, y);
                    s.refresh();
                }
            }
            Cmd::SyncPlayback(snap) => {
                {
                    let mut p = shared.borrow_mut();
                    p.title = snap.title;
                    p.position_ms = snap.position_ms;
                    p.length_ms = snap.length_ms;
                    p.status = snap.status;
                }
                if let Some(s) = skin.as_mut() {
                    s.refresh();
                }
            }
            Cmd::SyncPlaylist(tracks, current_index) => {
                {
                    let mut p = shared.borrow_mut();
                    p.tracks = tracks;
                    p.track_index = current_index;
                    p.playlist_version = p.playlist_version.wrapping_add(1);
                }
                if let Some(s) = skin.as_mut() {
                    s.refresh();
                }
            }
            Cmd::Step(known, reply) => {
                let result = if let Some(s) = skin.as_mut() {
                    s.step();
                    let mut actions: Vec<SkinHostAction> = s
                        .take_actions()
                        .into_iter()
                        .map(|a| SkinHostAction {
                            name: a.name,
                            param: a.param,
                        })
                        .collect();
                    actions.append(&mut shared.borrow_mut().pending);
                    let windows = s
                        .windows()
                        .iter()
                        .map(|w| {
                            let changed = known.get(&w.id).copied() != Some(w.generation);
                            let bgra = if changed {
                                let mut out = Vec::with_capacity(w.canvas.pixels.len() * 4);
                                for &px in &w.canvas.pixels {
                                    out.extend_from_slice(&px.to_le_bytes());
                                }
                                Some(out)
                            } else {
                                None
                            };
                            SkinWindowFrame {
                                id: w.id,
                                x: w.rect.left,
                                y: w.rect.top,
                                width: w.canvas.w.max(0) as u32,
                                height: w.canvas.h.max(0) as u32,
                                generation: w.generation,
                                bgra,
                            }
                        })
                        .collect();
                    SkinStepResult {
                        windows,
                        next_due_ms: s.next_due_ms(),
                        actions,
                    }
                } else {
                    SkinStepResult {
                        windows: Vec::new(),
                        next_due_ms: -1,
                        actions: Vec::new(),
                    }
                };
                let _ = reply.send(result);
            }
        }
    }
}
