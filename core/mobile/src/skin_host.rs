// SPDX-License-Identifier: GPL-3.0-or-later

//! Cross-platform `walkit` Winamp skin + `alpaca-player` + `rackkit` host for mobile shells.
//!
//! Runs `alpaca_skin::Skin` and `alpaca_player::Player` (including the 10-band EQ, 75-band FFT
//! spectrum, waveform, VU meters, and 11 bundled Lua DSP effects in `alpaca_player::rack::Rack`)
//! on a dedicated single-thread worker so `AlpacaSkinSession` remains `Send + Sync` with zero
//! `unsafe` code.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

pub use alpaca_player::rack_api::{
    RackChoiceVm, RackEffectVm, RackParamVm, RackPresetValueVm, RackPresetVm, RackUiNodeVm,
};
use alpaca_player::rack_api::{RackPort, PINNED_INPUT_ID};
use alpaca_player::{Entry, Player, Status as PlayerStatus, EQ_PRESETS, REQUEST_OPEN_FILES};
use alpaca_skin::fonts::Fonts;
use alpaca_skin::host::Picture;
use alpaca_skin::Skin;
use alpaca_sources::MusicSource;
use serde::{Deserialize, Serialize};
use walkit::classic::vis::VisMode;
use walkit::files::MemoryFiles;
use walkit::player::{AlbumArt, Status as SkinStatus, Track};

use crate::audio_out;
use crate::connect::{self, ConnectPeerVm};
use crate::eq_presets::{EqPresetMenuStateVm, EqPresetStore};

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

const BUNDLED_EFFECTS: &[&str] = &[
    include_str!("../../resources/plugins/preamp.lua"),
    include_str!("../../resources/plugins/tone.lua"),
    include_str!("../../resources/plugins/eq_24.lua"),
    include_str!("../../resources/plugins/virtualbass.lua"),
    include_str!("../../resources/plugins/width.lua"),
    include_str!("../../resources/plugins/crossfeed.lua"),
    include_str!("../../resources/plugins/reverb.lua"),
    include_str!("../../resources/plugins/chorus.lua"),
    include_str!("../../resources/plugins/flanger.lua"),
    include_str!("../../resources/plugins/phaser.lua"),
    include_str!("../../resources/plugins/leveler.lua"),
    include_str!("../../resources/plugins/karaoke.lua"),
];

/// One rendered skin window returned across FFI.
#[derive(Debug, Clone)]
pub struct SkinWindowFrame {
    /// Engine window identifier.
    pub id: u32,
    /// Left coordinate in frame pixels.
    pub x: i32,
    /// Top coordinate in frame pixels.
    pub y: i32,
    /// Width in frame pixels.
    pub width: u32,
    /// Height in frame pixels.
    pub height: u32,
    /// Monotonic generation counter; increments only when pixels change.
    pub generation: u64,
    /// Premultiplied BGRA8888 pixels (`width * height * 4`), present only when `generation` changed.
    pub bgra: Option<Vec<u8>>,
}

/// Action requested by clicking a button inside the Winamp skin.
#[derive(Debug, Clone)]
pub struct SkinHostAction {
    /// Action name (e.g. `"open_library"`, `"MAINMENU"`).
    pub name: String,
    /// Optional parameter string.
    pub param: Option<String>,
}

/// Live playback & audio-device snapshot returned with every [`SkinHost::step`].
#[derive(Debug, Clone, Default)]
pub struct SkinNowPlaying {
    /// Active track location (file path or `<source>:<id>`), if any.
    pub location: Option<String>,
    /// Display title of the active track.
    pub title: String,
    /// Artist of the active track.
    pub artist: String,
    /// Elapsed position in milliseconds.
    pub position_ms: i32,
    /// Duration in milliseconds.
    pub length_ms: i32,
    /// Playback status (`0` stopped, `1` playing, `2` paused).
    pub status: u8,
    /// Whether the Rust audio device is currently running and expecting PCM pulls.
    pub audio_running: bool,
    /// Sample rate (Hz) requested by `alpaca-player` for the audio output device.
    pub audio_sample_rate: u32,
}

/// Native surface slot within the rendered skin, in frame pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkinVisArea {
    /// Left coordinate in frame pixels (matching [`SkinWindowFrame::x`]).
    pub x: i32,
    /// Top coordinate in frame pixels (matching [`SkinWindowFrame::y`]).
    pub y: i32,
    /// Width in frame pixels.
    pub width: i32,
    /// Height in frame pixels.
    pub height: i32,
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
    /// Live playback and audio-output snapshot from `alpaca-player`.
    pub now_playing: SkinNowPlaying,
    /// Embedded visualizer surface rectangle when the skin's visualizer window is open.
    pub vis_area: Option<SkinVisArea>,
    /// Visible inline Media Library slot in frame pixels.
    pub library_area: Option<SkinVisArea>,
    /// Visible effects rack in frame pixels.
    pub rack_area: Option<SkinVisArea>,
    /// Skin's rack highlight in 0xRRGGBB, or -1 for the host default.
    pub rack_accent: i32,
}

/// One track queued into `alpaca-player` from Media Library.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkinQueueTrack {
    /// File path or `<source>:<id>` location.
    pub location: String,
    /// Track title.
    pub title: String,
    /// Track artist.
    #[serde(default)]
    pub artist: String,
    /// Duration in milliseconds.
    #[serde(default)]
    pub length_ms: i32,
}

/// Live output peak-limiter state and gain-reduction readout.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PeakReadingVm {
    /// Whether the output peak limiter is enabled.
    pub limiter_on: bool,
    /// Current gain reduction in dB (`<= 0.0`) while holding peaks.
    pub holding_db: f32,
    /// Whether any output sample exceeded full scale in the last 2 seconds.
    pub clipped_recently: bool,
}

/// Persisted Player display & touch presentation preferences (`walkit::Presentation`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerPrefsVm {
    /// Whether the classic playlist uses the skin's pixel bitmap font (`text.bmp`).
    pub skin_list_font: bool,
    /// Classic playlist row height preset: `"classic"`, `"roomy"`, or `"large"`.
    pub row_height: String,
    /// Whether touch targets around small skin buttons are widened (`touch_slop = 6`).
    pub tap_assist: bool,
}

impl Default for PlayerPrefsVm {
    fn default() -> Self {
        Self {
            skin_list_font: false,
            row_height: "roomy".to_string(),
            tap_assist: true,
        }
    }
}

/// One user-installed `.lua` DSP effect plugin stored under `<data_dir>/plugins/`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserPluginVm {
    /// Plugin identifier.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Version string.
    pub version: String,
    /// Author string.
    pub author: String,
    /// Short description.
    pub about: String,
}

/// One row in the current Winamp playlist, used by the Jump-to-file dialog.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlaylistEntryVm {
    /// Zero-based playlist index.
    pub index: usize,
    /// Track display title.
    pub title: String,
    /// Formatted duration (`"m:ss"` or empty if unknown).
    pub duration: String,
}

/// One named 10-band Winamp EQ preset.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EqPresetVm {
    /// Preset index in `alpaca_player::EQ_PRESETS`.
    pub index: usize,
    /// Display name.
    pub name: String,
}

/// Live UI/menu state snapshot used to populate Winamp's hierarchical Main Menu & Preferences.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SkinMenuStateVm {
    /// Whether a classic (`.wsz`) skin is active (vs a modern `.wal` skin).
    pub classic: bool,
    /// Whether the classic Playlist Editor window is open.
    pub pl_open: bool,
    /// Whether the classic Equalizer window is open.
    pub eq_open: bool,
    /// Whether the skin's embedded visualizer (Milkdrop) window is open.
    pub vis_open: bool,
    /// Whether Repeat is enabled.
    pub repeat: bool,
    /// Whether Shuffle is enabled.
    pub shuffle: bool,
    /// Whether Crossfade is enabled.
    pub crossfade: bool,
    /// Whether Stop After Current Track is armed.
    pub stop_after_current: bool,
    /// Whether the main window clock displays remaining time instead of elapsed time.
    pub time_remaining: bool,
    /// Classic visualizer mode (`"analyzer"`, `"scope"`, `"off"`).
    pub vis_mode: String,
    /// Whether a track is currently loaded.
    pub has_track: bool,
    /// Total tracks in the active playlist.
    pub track_count: usize,
    /// Current playlist track index.
    pub current_index: usize,
    /// Available color themes for modern skins.
    pub color_themes: Vec<String>,
    /// Active color theme name, if any.
    pub active_theme: Option<String>,
}

/// Detailed metadata for the currently selected or playing track.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackInfoVm {
    /// File path, `<source>:<id>`, or stream URL.
    pub location: String,
    /// Track title.
    pub title: String,
    /// Artist tag.
    pub artist: String,
    /// Album tag.
    pub album: String,
    /// Genre tag.
    pub genre: String,
    /// Year tag.
    pub year: String,
    /// Decoder codec name (e.g. `"flac"`, `"mp3"`).
    pub codec: String,
    /// Bitrate in kbps.
    pub bitrate_kbps: i32,
    /// Sample rate in Hz.
    pub sample_rate: u32,
    /// Channel count.
    pub channels: u32,
    /// Duration in milliseconds.
    pub length_ms: i32,
}

/// Bridges `walkit::player::Player` directly to desktop's `alpaca_player::Player`.
struct MobileSkinPlayer {
    player: Rc<RefCell<Player>>,
    pending: Rc<RefCell<Vec<SkinHostAction>>>,
    art_cache: Rc<RefCell<Sleeve>>,
}

/// Keep at most one source request in flight. A slow server must never block
/// skin input or replace the current artwork after the listener skips a track.
#[derive(Default)]
struct Sleeve {
    sources: bool,
    path: Option<PathBuf>,
    art: Option<AlbumArt>,
    loading: Option<thread::JoinHandle<Option<Picture>>>,
}

impl Sleeve {
    fn current(&mut self, player: &Player) -> Option<AlbumArt> {
        let path = player.entry().map(|e| &e.path);
        if let Some(task) = self.loading.take() {
            if !task.is_finished() {
                self.loading = Some(task);
                return None;
            }
            self.art = task.join().ok().flatten().map(sleeve_image);
        }
        if path != self.path.as_ref() {
            self.path = path.cloned();
            self.art = None;
            let path = path?;
            if let Some((id, track)) = alpaca_sources::parts(path) {
                if self.sources {
                    let source = player.sources().iter().find(|s| s.id() == id)?.clone();
                    self.loading = thread::Builder::new()
                        .name("skin-cover".into())
                        .spawn(move || {
                            let bytes = source.picture(&track).ok()?;
                            alpaca_skin::host::read_picture(&bytes)
                        })
                        .ok();
                }
            } else {
                self.art = decode_mobile_album_art(path);
            }
        }
        self.art.clone()
    }
}

/// Decodes embedded or sidecar front cover art for a local audio file.
fn decode_mobile_album_art(path: &Path) -> Option<AlbumArt> {
    if !path.is_file() {
        return None;
    }
    let bytes = alpaca_tags::picture(path).map(|p| p.bytes).or_else(|| {
        let dir = path.parent()?;
        for entry in std::fs::read_dir(dir).ok()?.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let stem = p.file_stem()?.to_string_lossy().to_ascii_lowercase();
            let ext = p.extension()?.to_string_lossy().to_ascii_lowercase();
            if matches!(
                stem.as_str(),
                "cover" | "folder" | "front" | "album" | "albumart"
            ) && matches!(ext.as_str(), "jpg" | "jpeg" | "png")
            {
                if let Ok(meta) = p.metadata() {
                    if meta.len() > 0 && meta.len() <= 24 * 1024 * 1024 {
                        if let Ok(bytes) = std::fs::read(&p) {
                            return Some(bytes);
                        }
                    }
                }
            }
        }
        None
    })?;
    let pic = alpaca_skin::host::read_picture(&bytes)?;
    if pic.w <= 0 || pic.h <= 0 {
        return None;
    }
    Some(sleeve_image(pic))
}

fn sleeve_image(pic: Picture) -> AlbumArt {
    AlbumArt {
        w: pic.w,
        h: pic.h,
        argb: Rc::from(pic.argb),
    }
}

impl walkit::player::Player for MobileSkinPlayer {
    fn status(&self) -> SkinStatus {
        match self.player.borrow().status() {
            PlayerStatus::Stopped => SkinStatus::Stopped,
            PlayerStatus::Playing => SkinStatus::Playing,
            PlayerStatus::Paused => SkinStatus::Paused,
        }
    }

    fn position_ms(&self) -> i32 {
        self.player.borrow().position_ms()
    }

    fn length_ms(&self) -> i32 {
        self.player.borrow().length_ms()
    }

    fn title(&self) -> String {
        let p = self.player.borrow();
        if let Some(trouble) = p.trouble(Duration::from_secs(6)) {
            return trouble;
        }
        p.entry()
            .map(|e| e.title.clone())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| "Alpaca".to_string())
    }

    fn bitrate_kbps(&self) -> i32 {
        self.player
            .borrow()
            .entry()
            .map_or(0, |e| e.info.bitrate_kbps)
    }

    fn sample_rate_khz(&self) -> i32 {
        self.player
            .borrow()
            .entry()
            .map_or(0, |e| (e.info.sample_rate / 1000) as i32)
    }

    fn channels(&self) -> i32 {
        self.player
            .borrow()
            .entry()
            .map_or(0, |e| e.info.channels as i32)
    }

    fn tags(&self) -> BTreeMap<String, String> {
        let player = self.player.borrow();
        let Some(entry) = player.entry() else {
            return BTreeMap::new();
        };
        let mut tags = entry.info.tags.clone();
        // Winamp's srate field passes through a whole-kHz readout. Preserve
        // fractional rates for skins that request the decoder's actual Hz.
        if entry.info.sample_rate > 0 {
            tags.insert(
                "alpaca.sample_rate_hz".into(),
                entry.info.sample_rate.to_string(),
            );
        }
        tags
    }

    fn decoder_name(&self) -> String {
        self.player
            .borrow()
            .entry()
            .map(|e| e.info.codec.clone())
            .unwrap_or_default()
    }

    fn album_art(&self) -> Option<AlbumArt> {
        self.art_cache.borrow_mut().current(&self.player.borrow())
    }

    fn rating(&self) -> i32 {
        let r = self.player.borrow().rating();
        i32::from(((u16::from(r.min(100)) + 10) / 20).min(5))
    }

    fn set_rating(&mut self, rating: i32) {
        let stars = rating.clamp(0, 5) as u8;
        self.player
            .borrow_mut()
            .request_rating(stars.saturating_mul(20));
    }

    fn volume(&self) -> i32 {
        self.player.borrow().volume()
    }

    fn set_volume(&mut self, v: i32) {
        self.player.borrow_mut().set_volume(v);
    }

    fn shuffle(&self) -> bool {
        self.player.borrow().shuffle()
    }

    fn set_shuffle(&mut self, on: bool) {
        self.player.borrow_mut().set_shuffle(on);
    }

    fn repeat(&self) -> bool {
        self.player.borrow().repeat()
    }

    fn set_repeat(&mut self, on: bool) {
        self.player.borrow_mut().set_repeat(on);
    }

    fn crossfade(&self) -> bool {
        self.player.borrow().crossfade()
    }

    fn set_crossfade(&mut self, on: bool) {
        self.player.borrow_mut().set_crossfade(on);
    }

    fn eq_enabled(&self) -> bool {
        self.player.borrow().eq_enabled()
    }

    fn set_eq_enabled(&mut self, on: bool) {
        self.player.borrow_mut().set_eq_enabled(on);
    }

    fn eq_bands(&self) -> Vec<i32> {
        self.player.borrow().eq_bands().to_vec()
    }

    fn eq_preamp(&self) -> i32 {
        self.player.borrow().eq_preamp()
    }

    fn set_eq_preamp(&mut self, v: i32) {
        self.player.borrow_mut().set_eq_preamp(v);
    }

    fn pan(&self) -> i32 {
        self.player.borrow().pan()
    }

    fn set_pan(&mut self, v: i32) {
        self.player.borrow_mut().set_pan(v);
    }

    fn play(&mut self) {
        self.player.borrow_mut().play();
    }

    fn pause(&mut self) {
        self.player.borrow_mut().pause();
    }

    fn stop(&mut self) {
        self.player.borrow_mut().stop();
    }

    fn next(&mut self) {
        self.player.borrow_mut().next();
    }

    fn previous(&mut self) {
        self.player.borrow_mut().previous();
    }

    fn eject(&mut self) {
        self.pending.borrow_mut().push(SkinHostAction {
            name: "open_library".to_string(),
            param: None,
        });
    }

    fn seek_to(&mut self, ms: i32) {
        self.player.borrow_mut().seek_to(ms);
    }

    fn set_eq_band(&mut self, band: i32, value: i32) {
        if let Ok(idx) = usize::try_from(band) {
            self.player.borrow_mut().set_eq_band(idx, value);
        }
    }

    fn tracks(&self) -> Vec<Track> {
        self.player
            .borrow()
            .entries()
            .iter()
            .map(|e| Track {
                title: e.title.clone(),
                length_ms: e.info.length_ms,
            })
            .collect()
    }

    fn playlist_version(&self) -> Option<u64> {
        Some(self.player.borrow().playlist_version())
    }

    fn track_index(&self) -> i32 {
        self.player.borrow().index() as i32
    }

    fn play_track(&mut self, index: i32) {
        if let Ok(idx) = usize::try_from(index) {
            self.player.borrow_mut().play_index(idx);
        }
    }

    fn spectrum(&self) -> Vec<f32> {
        self.player.borrow().spectrum()
    }

    fn waveform(&self) -> Vec<f32> {
        self.player.borrow().waveform()
    }

    fn vu(&self) -> (i32, i32) {
        self.player.borrow().vu()
    }
}

enum Cmd {
    SetViewport(i32, i32),
    SetVisTitle(String),
    SelectSkin(String, Sender<Result<(), String>>),
    PointerDown(i32, i32),
    PointerMove(i32, i32),
    PointerUp(i32, i32),
    SetSources(Vec<Arc<dyn MusicSource>>),
    PlayTracks(Vec<SkinQueueTrack>, usize),
    EnqueueTracks(Vec<SkinQueueTrack>),
    TogglePlayPause,
    Stop,
    Next,
    Previous,
    RackVm(Sender<Vec<RackEffectVm>>),
    SetEffectOn(usize, bool),
    SetEffectParam(usize, usize, f32),
    ApplyEffectPreset(usize, usize),
    MoveEffect(usize, usize),
    RememberEffect(usize),
    RestoreEffect(usize),
    ApplyEffectValues(usize, Vec<(usize, f32)>),
    ResetEffect(usize),
    SetLimiterOn(bool),
    ApplyEqPreset(Option<usize>),
    EqPresetMenuState(Sender<EqPresetMenuStateVm>),
    EqPresetAction(String, String),
    PlayUrl(String, Option<String>),
    PlaylistAction(String),
    CurrentTrackInfo(Sender<Option<TrackInfoVm>>),
    SetCrossfade(bool),
    PlaybackFlags(Sender<(bool, bool)>),
    ImportLuaPlugin(String, Sender<Result<String, String>>),
    UserPlugins(Sender<Vec<UserPluginVm>>),
    RemoveUserPlugin(String, Sender<bool>),
    PlayerPrefs(Sender<PlayerPrefsVm>),
    SetPlayerPrefs(PlayerPrefsVm),
    MenuState(Sender<SkinMenuStateVm>),
    ToggleWindow(String),
    SelectColorTheme(String),
    SetTimeRemaining(bool),
    SetVisMode(String),
    SetRepeat(bool),
    SetShuffle(bool),
    Play,
    Pause,
    SeekBySeconds(i32),
    SeekToMs(i32),
    PlayIndex(usize),
    Step(HashMap<u32, u64>, Sender<SkinStepResult>),
    PollNowPlaying(Sender<SkinNowPlaying>),
    LoadPlaylistFile(PathBuf, Sender<Result<usize, String>>),
    SavePlaylistFile(PathBuf, Sender<Result<(), String>>),
    PlaylistEntries(Sender<Vec<PlaylistEntryVm>>),
    ConnectPeers(Sender<Vec<ConnectPeerVm>>),
    HandoffToPeer(String, Sender<Result<(), String>>),
    SendRemoteCommand(String, String, i32, Sender<Result<(), String>>),
}

/// Thread-safe handle to the background `walkit` skin + `alpaca-player` + `rackkit` worker.
pub struct SkinHost {
    tx: Sender<Cmd>,
}

impl SkinHost {
    /// Starts the skin + player worker, restoring the last selected skin, player state, and DSP rack.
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

    /// Sets the classic skin's visualizer window title bar text (`"AVS"` or `"Milkdrop"`).
    pub fn set_vis_title(&self, title: &str) {
        let _ = self.tx.send(Cmd::SetVisTitle(title.to_string()));
    }

    /// Switches between `"classic"`, `"modern"`, or `"installed:<md5>"`.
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

    /// Sends a primary pointer press at frame coordinates `(x, y)`.
    pub fn pointer_down(&self, x: i32, y: i32) {
        let _ = self.tx.send(Cmd::PointerDown(x, y));
    }

    /// Sends a pointer move at frame coordinates `(x, y)`.
    pub fn pointer_move(&self, x: i32, y: i32) {
        let _ = self.tx.send(Cmd::PointerMove(x, y));
    }

    /// Sends a pointer release at frame coordinates `(x, y)`.
    pub fn pointer_up(&self, x: i32, y: i32) {
        let _ = self.tx.send(Cmd::PointerUp(x, y));
    }

    /// Hands configured music source handles to `alpaca-player` for remote stream decoding.
    pub fn set_sources(&self, sources: Vec<Arc<dyn MusicSource>>) {
        let _ = self.tx.send(Cmd::SetSources(sources));
    }

    /// Replaces the playlist with `tracks` and starts playing at `start_index`.
    pub fn play_tracks(&self, tracks: Vec<SkinQueueTrack>, start_index: usize) {
        let _ = self.tx.send(Cmd::PlayTracks(tracks, start_index));
    }

    /// Appends `tracks` to the playlist (starting playback if currently stopped and empty).
    pub fn enqueue_tracks(&self, tracks: Vec<SkinQueueTrack>) {
        let _ = self.tx.send(Cmd::EnqueueTracks(tracks));
    }

    /// Toggles play/pause on `alpaca-player`.
    pub fn toggle_play_pause(&self) {
        let _ = self.tx.send(Cmd::TogglePlayPause);
    }

    /// Stops playback.
    pub fn stop(&self) {
        let _ = self.tx.send(Cmd::Stop);
    }

    /// Advances to the next track.
    pub fn next_track(&self) {
        let _ = self.tx.send(Cmd::Next);
    }

    /// Goes to the previous track.
    pub fn previous_track(&self) {
        let _ = self.tx.send(Cmd::Previous);
    }

    /// Returns the current Effects Rack view model (all 11 Lua DSP effects and their controls).
    pub fn rack_vm(&self) -> Vec<RackEffectVm> {
        let (reply_tx, reply_rx) = mpsc::channel();
        let _ = self.tx.send(Cmd::RackVm(reply_tx));
        reply_rx.recv().unwrap_or_default()
    }

    /// Enables or disables one effect in the DSP rack.
    pub fn set_effect_on(&self, index: usize, on: bool) {
        let _ = self.tx.send(Cmd::SetEffectOn(index, on));
    }

    /// Updates one parameter on an effect in the DSP rack.
    pub fn set_effect_param(&self, effect_index: usize, param_index: usize, value: f32) {
        let _ = self
            .tx
            .send(Cmd::SetEffectParam(effect_index, param_index, value));
    }

    /// Resets one effect in the DSP rack back to its defaults.
    pub fn reset_effect(&self, effect_index: usize) {
        let _ = self.tx.send(Cmd::ResetEffect(effect_index));
    }

    /// Applies a plugin's built-in preset to effect `effect_index`.
    pub fn apply_effect_preset(&self, effect_index: usize, preset_index: usize) {
        let _ = self
            .tx
            .send(Cmd::ApplyEffectPreset(effect_index, preset_index));
    }

    /// Moves effect `from_index` to `to_index` in the audio signal chain.
    pub fn move_effect(&self, from_index: usize, to_index: usize) {
        let _ = self.tx.send(Cmd::MoveEffect(from_index, to_index));
    }

    /// Saves the current parameter values of effect `effect_index` so they can be restored later.
    pub fn remember_effect(&self, effect_index: usize) {
        let _ = self.tx.send(Cmd::RememberEffect(effect_index));
    }

    /// Restores previously saved parameter values for effect `effect_index`.
    pub fn restore_effect(&self, effect_index: usize) {
        let _ = self.tx.send(Cmd::RestoreEffect(effect_index));
    }

    /// Applies several `(param_index, value)` pairs to effect `effect_index` in one step (e.g. Undo).
    pub fn apply_effect_values(&self, effect_index: usize, values: Vec<(usize, f32)>) {
        let _ = self.tx.send(Cmd::ApplyEffectValues(effect_index, values));
    }

    /// Enables or disables the output peak limiter and persists the preference.
    pub fn set_limiter_on(&self, on: bool) {
        let _ = self.tx.send(Cmd::SetLimiterOn(on));
    }

    /// Returns the live output peak-limiter reading.
    pub fn peak_reading() -> PeakReadingVm {
        let (limiter_on, holding_db, clipped_recently) = audio_out::peak_reading();
        PeakReadingVm {
            limiter_on,
            holding_db,
            clipped_recently,
        }
    }

    /// Returns the list of built-in 10-band Winamp EQ presets.
    pub fn eq_presets() -> Vec<EqPresetVm> {
        EQ_PRESETS
            .iter()
            .enumerate()
            .map(|(index, (name, _, _))| EqPresetVm {
                index,
                name: (*name).to_string(),
            })
            .collect()
    }

    /// Applies one of the built-in EQ presets (`None` resets to Flat).
    pub fn apply_eq_preset(&self, index: Option<usize>) {
        let _ = self.tx.send(Cmd::ApplyEqPreset(index));
    }

    /// Returns the full EQ Presets menu state (factory, user-saved, default, and auto-load).
    pub fn eq_preset_menu_state(&self) -> EqPresetMenuStateVm {
        let (tx, rx) = mpsc::channel();
        if self.tx.send(Cmd::EqPresetMenuState(tx)).is_ok() {
            if let Ok(state) = rx.recv() {
                return state;
            }
        }
        EqPresetMenuStateVm {
            factory: Self::eq_presets(),
            user: Vec::new(),
            auto_presets: Vec::new(),
            has_default: false,
            current_track_key: None,
            current_track_name: None,
            has_current_auto: false,
        }
    }

    /// Executes an EQ preset persistence/load operation (`load_user`, `load_default`, `load_auto`,
    /// `save_user`, `save_auto`, `save_default`, `delete_users`, `delete_autos`).
    pub fn eq_preset_action(&self, action: &str, payload: &str) {
        let _ = self
            .tx
            .send(Cmd::EqPresetAction(action.to_string(), payload.to_string()));
    }

    /// Plays an HTTP/HTTPS internet radio URL or local path immediately.
    pub fn play_url(&self, url: &str, title: Option<&str>) {
        let _ = self.tx.send(Cmd::PlayUrl(
            url.trim().to_string(),
            title
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty()),
        ));
    }

    /// Runs a playlist operation (`"clear"`, `"reverse"`, `"randomize"`, `"sort_title"`,
    /// `"remove_duplicates"`, `"stop_after_current"`).
    pub fn playlist_action(&self, op: &str) {
        let _ = self.tx.send(Cmd::PlaylistAction(op.to_string()));
    }

    /// Returns detailed metadata for the currently active track, if any.
    pub fn current_track_info(&self) -> Option<TrackInfoVm> {
        let (reply_tx, reply_rx) = mpsc::channel();
        let _ = self.tx.send(Cmd::CurrentTrackInfo(reply_tx));
        reply_rx.recv().ok().flatten()
    }

    /// Enables or disables crossfade on `alpaca-player`.
    pub fn set_crossfade(&self, on: bool) {
        let _ = self.tx.send(Cmd::SetCrossfade(on));
    }

    /// Returns `(crossfade, stop_after_current)` flags from `alpaca-player`.
    pub fn playback_flags(&self) -> (bool, bool) {
        let (reply_tx, reply_rx) = mpsc::channel();
        let _ = self.tx.send(Cmd::PlaybackFlags(reply_tx));
        reply_rx.recv().unwrap_or((false, false))
    }

    /// Imports a user `.lua` DSP effect plugin into the live rack and persists it under `<data_dir>/plugins/`.
    ///
    /// # Errors
    /// Returns an error string if the Lua plugin fails validation.
    pub fn import_lua_plugin(&self, source: &str) -> Result<String, String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        let _ = self
            .tx
            .send(Cmd::ImportLuaPlugin(source.to_string(), reply_tx));
        reply_rx
            .recv()
            .unwrap_or_else(|_| Err("skin worker stopped".to_string()))
    }

    /// Lists user-installed `.lua` DSP effect plugins stored under `<data_dir>/plugins/`.
    pub fn user_plugins(&self) -> Vec<UserPluginVm> {
        let (reply_tx, reply_rx) = mpsc::channel();
        let _ = self.tx.send(Cmd::UserPlugins(reply_tx));
        reply_rx.recv().unwrap_or_default()
    }

    /// Removes a user-installed `.lua` plugin by its plugin `id`.
    pub fn remove_user_plugin(&self, id: &str) -> bool {
        let (reply_tx, reply_rx) = mpsc::channel();
        let _ = self
            .tx
            .send(Cmd::RemoveUserPlugin(id.to_string(), reply_tx));
        reply_rx.recv().unwrap_or(false)
    }

    /// Returns persisted Player display preferences (`skin_list_font`, `row_height`, `tap_assist`).
    pub fn player_prefs(&self) -> PlayerPrefsVm {
        let (reply_tx, reply_rx) = mpsc::channel();
        let _ = self.tx.send(Cmd::PlayerPrefs(reply_tx));
        reply_rx.recv().unwrap_or_default()
    }

    /// Updates and persists Player display preferences and refreshes the live skin immediately.
    pub fn set_player_prefs(&self, prefs: PlayerPrefsVm) {
        let _ = self.tx.send(Cmd::SetPlayerPrefs(prefs));
    }

    /// Returns the live Winamp menu & window state snapshot.
    pub fn menu_state(&self) -> SkinMenuStateVm {
        let (reply_tx, reply_rx) = mpsc::channel();
        let _ = self.tx.send(Cmd::MenuState(reply_tx));
        reply_rx.recv().unwrap_or_default()
    }

    /// Toggles a classic skin window (`"pledit"` or `"equalizer"`).
    pub fn toggle_window(&self, container: &str) {
        let _ = self.tx.send(Cmd::ToggleWindow(container.to_string()));
    }

    /// Selects a color theme on the active modern skin.
    pub fn select_color_theme(&self, name: &str) {
        let _ = self.tx.send(Cmd::SelectColorTheme(name.to_string()));
    }

    /// Sets whether the main clock shows time remaining (`true`) or time elapsed (`false`).
    pub fn set_time_remaining(&self, on: bool) {
        let _ = self.tx.send(Cmd::SetTimeRemaining(on));
    }

    /// Sets the classic visualizer mode (`"analyzer"`, `"scope"`, `"off"`).
    pub fn set_vis_mode(&self, mode: &str) {
        let _ = self.tx.send(Cmd::SetVisMode(mode.to_string()));
    }

    /// Sets repeat mode.
    pub fn set_repeat(&self, on: bool) {
        let _ = self.tx.send(Cmd::SetRepeat(on));
    }

    /// Sets shuffle mode.
    pub fn set_shuffle(&self, on: bool) {
        let _ = self.tx.send(Cmd::SetShuffle(on));
    }

    /// Starts playback.
    pub fn play(&self) {
        let _ = self.tx.send(Cmd::Play);
    }

    /// Pauses playback.
    pub fn pause(&self) {
        let _ = self.tx.send(Cmd::Pause);
    }

    /// Seeks relative to the current position by `delta_s` seconds.
    pub fn seek_by_seconds(&self, delta_s: i32) {
        let _ = self.tx.send(Cmd::SeekBySeconds(delta_s));
    }

    /// Seeks directly to an absolute position in milliseconds.
    pub fn seek_to_ms(&self, position_ms: i32) {
        let _ = self.tx.send(Cmd::SeekToMs(position_ms));
    }

    /// Jumps to and plays playlist index `index`.
    pub fn play_index(&self, index: usize) {
        let _ = self.tx.send(Cmd::PlayIndex(index));
    }

    /// Returns currently discovered LAN Alpaca peers for handoff and remote control.
    pub fn connect_peers(&self) -> Vec<ConnectPeerVm> {
        let (reply_tx, reply_rx) = mpsc::channel();
        let _ = self.tx.send(Cmd::ConnectPeers(reply_tx));
        reply_rx.recv().unwrap_or_default()
    }

    /// Hands off the active playlist, position, and EQ to LAN peer `peer_id`.
    ///
    /// # Errors
    /// Returns an error message if Connect is unavailable or the transfer fails.
    pub fn handoff_to_peer(&self, peer_id: &str) -> Result<(), String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        let _ = self
            .tx
            .send(Cmd::HandoffToPeer(peer_id.to_string(), reply_tx));
        reply_rx
            .recv()
            .unwrap_or_else(|_| Err("skin worker stopped".to_string()))
    }

    /// Sends a remote transport or volume command to LAN peer `peer_id`.
    ///
    /// # Errors
    /// Returns an error message if the command name is invalid or the peer request fails.
    pub fn send_remote_command(
        &self,
        peer_id: &str,
        command: &str,
        value: i32,
    ) -> Result<(), String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        let _ = self.tx.send(Cmd::SendRemoteCommand(
            peer_id.to_string(),
            command.to_string(),
            value,
            reply_tx,
        ));
        reply_rx
            .recv()
            .unwrap_or_else(|_| Err("skin worker stopped".to_string()))
    }

    /// Steps the player and skin engine, returning visible windows and live playback/audio state.
    pub fn step(&self, known_generations: HashMap<u32, u64>) -> SkinStepResult {
        let (reply_tx, reply_rx) = mpsc::channel();
        let _ = self.tx.send(Cmd::Step(known_generations, reply_tx));
        reply_rx.recv().unwrap_or(SkinStepResult {
            windows: Vec::new(),
            next_due_ms: -1,
            actions: Vec::new(),
            now_playing: SkinNowPlaying::default(),
            vis_area: None,
            library_area: None,
            rack_area: None,
            rack_accent: -1,
        })
    }

    /// Polls playback state without stepping `walkit` or copying skin BGRA pixel buffers.
    pub fn poll_now_playing(&self) -> SkinNowPlaying {
        let (reply_tx, reply_rx) = mpsc::channel();
        let _ = self.tx.send(Cmd::PollNowPlaying(reply_tx));
        reply_rx.recv().unwrap_or_default()
    }

    /// Replaces the playlist with entries parsed from an `.m3u`, `.m3u8`, or `.pls` file.
    ///
    /// # Errors
    /// Returns an error string if the playlist file cannot be read or the worker stopped.
    pub fn load_playlist_file(&self, path: &Path) -> Result<usize, String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        let _ = self
            .tx
            .send(Cmd::LoadPlaylistFile(path.to_path_buf(), reply_tx));
        reply_rx
            .recv()
            .unwrap_or_else(|_| Err("skin worker stopped".to_string()))
    }

    /// Exports the current playlist as an `.m3u8` file at `path`.
    ///
    /// # Errors
    /// Returns an error string if writing fails or the worker stopped.
    pub fn save_playlist_file(&self, path: &Path) -> Result<(), String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        let _ = self
            .tx
            .send(Cmd::SavePlaylistFile(path.to_path_buf(), reply_tx));
        reply_rx
            .recv()
            .unwrap_or_else(|_| Err("skin worker stopped".to_string()))
    }

    /// Returns the current playlist rows for the Jump-to-file dialog.
    pub fn playlist_entries(&self) -> Vec<PlaylistEntryVm> {
        let (reply_tx, reply_rx) = mpsc::channel();
        let _ = self.tx.send(Cmd::PlaylistEntries(reply_tx));
        reply_rx.recv().unwrap_or_default()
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

fn source_entry(path: &Path, track: &SkinQueueTrack) -> Entry {
    let mut entry = Entry::of_source(path, &track.title, &track.artist, track.length_ms);
    // Keep the combined playlist label as well as the two fields a skin lays out separately.
    entry.info.tags.insert("title".into(), track.title.clone());
    entry
        .info
        .tags
        .insert("artist".into(), track.artist.clone());
    entry
}

fn make_entry(track: &SkinQueueTrack) -> Entry {
    let path = Path::new(&track.location);
    if alpaca_sources::parts(path).is_some() {
        return source_entry(path, track);
    }
    if let Some((scheme, item_id)) = track.location.split_once(':') {
        let is_music_source = !scheme.is_empty()
            && !item_id.is_empty()
            && !item_id.starts_with("//")
            && !matches!(
                scheme.to_ascii_lowercase().as_str(),
                "http" | "https" | "file" | "content" | "source"
            )
            && scheme
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        if is_music_source {
            let addr = alpaca_sources::address(scheme, item_id);
            return source_entry(&addr, track);
        }
    }
    let shown = match (track.artist.is_empty(), track.title.is_empty()) {
        (false, false) => format!("{} - {}", track.artist, track.title),
        (true, false) => track.title.clone(),
        _ => Entry::name_of(path),
    };
    Entry::unread(path, &shown, track.length_ms)
}

type RememberedMap = HashMap<String, Vec<(String, f32)>>;

fn load_remembered(data_dir: &Path) -> RememberedMap {
    std::fs::read_to_string(data_dir.join("effects_remembered.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_remembered(data_dir: &Path, map: &RememberedMap) {
    if let Ok(json) = serde_json::to_string(map) {
        let _ = std::fs::write(data_dir.join("effects_remembered.json"), json);
    }
}

fn build_rack_vm(data_dir: &Path, player: &Player) -> Vec<RackEffectVm> {
    let remembered = load_remembered(data_dir);
    let mut effects = player.rack.rack_effects();
    for effect in &mut effects {
        effect.has_remembered = remembered.contains_key(&effect.id);
    }
    effects
}

fn load_player_prefs(data_dir: &Path) -> PlayerPrefsVm {
    std::fs::read_to_string(data_dir.join("player_prefs.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_player_prefs(data_dir: &Path, prefs: &PlayerPrefsVm) {
    if let Ok(json) = serde_json::to_string(prefs) {
        let _ = std::fs::write(data_dir.join("player_prefs.json"), json);
    }
}

/// A single resizable player can opt into filling the safe area of a phone.
/// Fit its minimum size first, then give spare space back to the layout.
fn fit_portrait(skin: &mut Skin, viewport: (i32, i32)) -> (i32, i32) {
    let Some(main) = skin.runtime.main_window().filter(|_| !skin.classic) else {
        return viewport;
    };
    if !skin
        .runtime
        .object_info("alpaca.portrait")
        .is_some_and(|o| o.window == main && o.visible)
    {
        return viewport;
    }
    let layout = skin.runtime.window_info(main);
    let (mw, mh) = (layout.min_w, layout.min_h);
    if !layout.resizable_both_ways || !(1..=640).contains(&mw) || !(1..=1200).contains(&mh) {
        return viewport;
    }
    let (w, h) = viewport;
    // The tablet canvas places windows directly, while phones fit the returned frame.
    let phone = w < 550 && h >= w;
    skin.set_high_density(phone);
    let size = if phone {
        let fit = (w as f32 / mw as f32).min(h as f32 / mh as f32);
        (
            ((w as f32 / fit).round() as i32).clamp(mw, 640),
            ((h as f32 / fit).round() as i32).clamp(mh, 1200),
        )
    } else {
        (w.clamp(mw, 640), h.clamp(mh, 1200))
    };
    if layout.size != size {
        skin.runtime.resize_window(main, size.0, size.1);
    }
    if phone {
        size
    } else {
        viewport
    }
}

fn apply_mobile_presentation(skin: &mut Skin, viewport: (i32, i32), prefs: &PlayerPrefsVm) {
    let viewport = fit_portrait(skin, viewport);
    let mut presentation = skin.runtime.presentation();
    let tablet_free = viewport.0 >= 550 && viewport.1 >= 360;
    let landscape_two_col = !tablet_free && viewport.0 > viewport.1 && viewport.0 >= 500;
    let free = tablet_free || (landscape_two_col && skin.classic);
    let was_free = presentation.free_windows;
    presentation.free_windows = free;
    presentation.columns = if landscape_two_col && !free { 2 } else { 1 };
    presentation.column_width = if landscape_two_col && !free { 275 } else { 0 };
    // Keep stretch_last off so Playlist and Milkdrop (`gen.bmp`) resize grips stay live on mobile.
    presentation.stretch_last = false;
    presentation.touch = true;
    presentation.touch_slop = if prefs.tap_assist { 12 } else { 8 };
    presentation.skin_list_font = prefs.skin_list_font;
    presentation.list_row_extra = match prefs.row_height.as_str() {
        "classic" => 0,
        "large" => 8,
        _ => 4,
    };
    presentation.view_size = Some(viewport);
    presentation.viewport = viewport;
    skin.runtime.set_presentation(&presentation);
    skin.set_viewport(viewport.0, viewport.1);
    if free && !was_free && skin.classic {
        // Place classic windows in a clean 2-column Winamp arrangement (Main + EQ on the left,
        // Playlist and Milkdrop docked to the right at x = 275).
        let ids = skin.runtime.window_ids();
        let mut left_y = 0;
        let mut right_y = 0;
        for (idx, id) in ids.into_iter().enumerate() {
            let h = skin.runtime.window_size(id).1;
            if idx < 2 {
                skin.place_window(id.0, 0, left_y);
                left_y += h;
            } else {
                skin.place_window(id.0, 275, right_y);
                right_y += h;
            }
        }
    }
}

fn open_skin(
    name: &str,
    data_dir: &Path,
    fonts: &Rc<Fonts>,
    viewport: (i32, i32),
    prefs: &PlayerPrefsVm,
    player: &Rc<RefCell<Player>>,
    pending: &Rc<RefCell<Vec<SkinHostAction>>>,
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
    let sleeve = Rc::new(RefCell::new(Sleeve::default()));
    let art_cache = Rc::clone(&sleeve);
    let player_clone = Rc::clone(player);
    let pending_clone = Rc::clone(pending);
    // MAKI can offer ratings on hosts that forward them to the player. The Android
    // Walkit bridge lacks that API, so the same skin offers balance there.
    let mut capabilities = alpaca_skin::Kept::default();
    capabilities
        .settings
        .ints
        .insert("alpaca/ratings".into(), 1);
    let mut skin = Skin::open(
        bytes,
        &file_name,
        base,
        wasabi,
        fonts,
        None,
        viewport,
        Some(&capabilities),
        move |_clock| {
            Box::new(MobileSkinPlayer {
                player: player_clone,
                pending: pending_clone,
                art_cache,
            })
        },
    )?;
    // Mobile phone mode: full-height docked stack with touch menus & expanded Playlist.
    apply_mobile_presentation(&mut skin, viewport, prefs);
    sleeve.borrow_mut().sources = skin.runtime.object_info("alpaca.portrait").is_some();
    skin.set_switch("doublesize", true);
    skin.step();
    Ok(skin)
}

fn save_audio_state(data_dir: &Path, player: &Player) {
    let _ = std::fs::write(data_dir.join("player.state"), player.state());
    let _ = std::fs::write(data_dir.join("effects.state"), player.rack.state());
}

fn snapshot_now_playing(player: &Player) -> SkinNowPlaying {
    let (audio_running, audio_sample_rate) = audio_out::audio_state();
    let status = match player.status() {
        PlayerStatus::Stopped => 0,
        PlayerStatus::Playing => 1,
        PlayerStatus::Paused => 2,
    };
    let entry = player.entry();
    let location = entry.map(|e| e.path.to_string_lossy().into_owned());
    let title = entry
        .map(|e| e.title.clone())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "Alpaca".to_string());
    let artist = entry
        .and_then(|e| e.info.tags.get("artist").cloned())
        .unwrap_or_default();
    SkinNowPlaying {
        location,
        title,
        artist,
        position_ms: player.position_ms(),
        length_ms: player.length_ms(),
        status,
        audio_running,
        audio_sample_rate,
    }
}

fn step_skin(
    skin: Option<&mut Skin>,
    player: &Rc<RefCell<Player>>,
    pending: &Rc<RefCell<Vec<SkinHostAction>>>,
    known: &HashMap<u32, u64>,
) -> SkinStepResult {
    {
        let mut p = player.borrow_mut();
        p.poll();
        if (p.take_requests() & REQUEST_OPEN_FILES) != 0 {
            pending.borrow_mut().push(SkinHostAction {
                name: "open_library".to_string(),
                param: None,
            });
        }
        for (path, rating) in p.take_rating_requests() {
            pending.borrow_mut().push(SkinHostAction {
                name: "rate_track".to_string(),
                param: Some(format!("{rating}\t{}", path.to_string_lossy())),
            });
        }
    }
    let now_playing = snapshot_now_playing(&player.borrow());
    let Some(s) = skin else {
        return SkinStepResult {
            windows: Vec::new(),
            next_due_ms: -1,
            actions: Vec::new(),
            now_playing,
            vis_area: None,
            library_area: None,
            rack_area: None,
            rack_accent: -1,
        };
    };
    s.step();
    let mut actions: Vec<SkinHostAction> = s
        .take_actions()
        .into_iter()
        .map(|a| SkinHostAction {
            name: a.name,
            param: a.param,
        })
        .collect();
    actions.append(&mut pending.borrow_mut());
    let density = s.pixel_density();
    let windows: Vec<SkinWindowFrame> = s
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
                x: w.rect.left * density,
                y: w.rect.top * density,
                width: w.canvas.w.max(0) as u32,
                height: w.canvas.h.max(0) as u32,
                generation: w.generation,
                bgra,
            }
        })
        .collect();
    let area = |(win_id, rect): (u32, walkit::draw::Rect)| {
        windows
            .iter()
            .find(|w| w.id == win_id)
            .map(|w| SkinVisArea {
                x: w.x + rect.left * density,
                y: w.y + rect.top * density,
                width: rect.width.max(0) * density,
                height: rect.height.max(0) * density,
            })
    };
    let vis_area = s.vis_area().and_then(area);
    let library_area = if density == 2 {
        s.runtime
            .object_info("alpaca.library.inline")
            .filter(|o| o.visible && Some(o.window) == s.runtime.main_window())
            .filter(|o| {
                let r = o.rect;
                let (w, h) = s.runtime.window_size(o.window);
                r.left >= 0
                    && r.top >= 0
                    && r.width >= 240
                    && r.height >= 160
                    && r.left.saturating_add(r.width) <= w
                    && r.top.saturating_add(r.height) <= h
            })
            .and_then(|o| area((o.window.0, o.rect)))
    } else {
        None
    };
    // A portrait skin owns one main window. Walkit clips holders through all
    // ancestors and omits hidden groups. Skip the lookup on visualizer frames.
    let rack_area = if density == 2 && vis_area.is_none() && library_area.is_none() {
        s.runtime.main_window().and_then(|main| {
            let slot = s.runtime.window_contents(main).into_iter().find(|slot| {
                slot.guid == "alpaca.rack" && slot.rect.width >= 300 && slot.rect.height >= 160
            })?;
            area((main.0, slot.rect))
        })
    } else {
        None
    };
    let rack_accent = rack_area
        .and_then(|_| s.runtime.skin_color("alpaca.rack.accent"))
        .map_or(-1, |rgb| (rgb.0 & 0x00ff_ffff) as i32);
    SkinStepResult {
        windows,
        next_due_ms: s.next_due_ms(),
        actions,
        now_playing,
        vis_area,
        library_area,
        rack_area,
        rack_accent,
    }
}

fn init_player(data_dir: &Path) -> Rc<RefCell<Player>> {
    let mut raw_player = Player::new(audio_out::open_pull_device);
    audio_out::set_vis_shared(raw_player.vis_shared());
    raw_player.rack.ensure_builtin_eq();
    for src in BUNDLED_EFFECTS {
        let _ = raw_player.rack.add(src);
    }
    // Keep the pinned Preamp first in the mobile rack ahead of the built-in 10-Band EQ.
    if let Some(preamp_idx) = raw_player.rack.index_of(PINNED_INPUT_ID) {
        if preamp_idx != 0 {
            raw_player.rack.move_effect(preamp_idx, 0);
        }
    }
    let user_plugins = data_dir.join("plugins");
    if let Ok(entries) = std::fs::read_dir(&user_plugins) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("lua") {
                if let Ok(src) = std::fs::read_to_string(&p) {
                    let _ = raw_player.rack.add(&src);
                }
            }
        }
    }
    if let Ok(saved) = std::fs::read_to_string(data_dir.join("player.state")) {
        raw_player.restore(&saved);
    }
    if let Ok(saved) = std::fs::read_to_string(data_dir.join("effects.state")) {
        // Restore saved signal-chain order before restoring parameter values.
        let mut target_pos = 0usize;
        for line in saved.lines() {
            let Some(id) = line.split('\t').next() else {
                continue;
            };
            if let Some(cur) = raw_player
                .rack
                .effects()
                .iter()
                .position(|e| e.plugin.info.id == id)
            {
                if cur != target_pos && target_pos < raw_player.rack.effects().len() {
                    raw_player.rack.move_effect(cur, target_pos);
                }
                target_pos += 1;
            }
        }
        // Keep the pinned Input stage first in the chain.
        if let Some(pin) = raw_player
            .rack
            .effects()
            .iter()
            .position(|e| e.plugin.info.id == PINNED_INPUT_ID)
        {
            if pin != 0 {
                raw_player.rack.move_effect(pin, 0);
            }
        }
        raw_player.rack.restore(&saved);
    }
    if let Ok(saved) = std::fs::read_to_string(data_dir.join("limiter.state")) {
        audio_out::set_limiter_on(saved.trim() == "1");
    }
    Rc::new(RefCell::new(raw_player))
}

fn build_track_info(player: &Player) -> Option<TrackInfoVm> {
    let entry = player.entry()?;
    let tag = |k: &str| entry.info.tags.get(k).cloned().unwrap_or_default();
    Some(TrackInfoVm {
        location: entry.path.to_string_lossy().into_owned(),
        title: entry.title.clone(),
        artist: tag("artist"),
        album: tag("album"),
        genre: tag("genre"),
        year: tag("year"),
        codec: entry.info.codec.clone(),
        bitrate_kbps: entry.info.bitrate_kbps,
        sample_rate: entry.info.sample_rate,
        channels: entry.info.channels,
        length_ms: entry.info.length_ms,
    })
}

fn run_playlist_action(player: &Rc<RefCell<Player>>, op: &str) {
    let mut p = player.borrow_mut();
    match op {
        "clear" => {
            p.stop();
            p.clear();
        }
        "reverse" => p.reverse(),
        "randomize" => {
            let seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(42, |d| d.as_nanos() as u64);
            p.randomize(seed);
        }
        "sort_title" => p.sort_by_title(),
        "remove_duplicates" => {
            let _ = p.remove_duplicates();
        }
        "stop_after_current" => {
            let next = !p.stop_after_current();
            p.set_stop_after_current(next);
        }
        _ => {}
    }
}

fn import_plugin_source(
    data_dir: &Path,
    player: &Rc<RefCell<Player>>,
    source: &str,
) -> Result<String, String> {
    let mut p = player.borrow_mut();
    let idx = p.rack.add(source)?;
    let info = p.rack.effects()[idx].plugin.info.clone();
    let dir = data_dir.join("plugins");
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join(format!("{}.lua", info.id)), source);
    save_audio_state(data_dir, &p);
    Ok(info.name)
}

fn list_user_plugins(data_dir: &Path, player: &Player) -> Vec<UserPluginVm> {
    let dir = data_dir.join("plugins");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut installed_ids = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("lua") {
            if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                installed_ids.push(stem.to_string());
            }
        }
    }
    let mut out: Vec<UserPluginVm> = player
        .rack
        .effects()
        .iter()
        .filter(|e| installed_ids.iter().any(|id| id == &e.plugin.info.id))
        .map(|e| UserPluginVm {
            id: e.plugin.info.id.clone(),
            name: e.plugin.info.name.clone(),
            version: e.plugin.info.version.clone(),
            author: e.plugin.info.author.clone(),
            about: e.plugin.info.about.clone(),
        })
        .collect();
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

fn remove_user_plugin(data_dir: &Path, player: &Rc<RefCell<Player>>, id: &str) -> bool {
    let mut p = player.borrow_mut();
    let file = data_dir.join("plugins").join(format!("{id}.lua"));
    let existed = file.exists();
    let _ = std::fs::remove_file(&file);
    if let Some(idx) = p.rack.effects().iter().position(|e| e.plugin.info.id == id) {
        p.rack.remove(idx);
        save_audio_state(data_dir, &p);
        return true;
    }
    existed
}

fn apply_queue_tracks(
    player: &Rc<RefCell<Player>>,
    tracks: &[SkinQueueTrack],
    start: Option<usize>,
) {
    let mut p = player.borrow_mut();
    if let Some(start_index) = start {
        p.clear();
        for t in tracks {
            p.add_entry(make_entry(t));
        }
        if !tracks.is_empty() {
            p.play_index(start_index.min(tracks.len() - 1));
        }
    } else {
        let was_empty = p.entries().is_empty();
        for t in tracks {
            p.add_entry(make_entry(t));
        }
        if was_empty && !tracks.is_empty() && p.status() == PlayerStatus::Stopped {
            p.play_index(0);
        }
    }
}

fn build_menu_state(skin: Option<&mut Skin>, player: &Player) -> SkinMenuStateVm {
    let (classic, pl_open, eq_open, vis_open, time_remaining, vis_mode, color_themes, active_theme) =
        if let Some(s) = skin {
            let mode = match s.runtime.classic_vis_mode() {
                VisMode::Scope => "scope",
                VisMode::Off => "off",
                VisMode::Analyzer => "analyzer",
            };
            let vis_open = s.vis_area().is_some()
                || s.window_shown(alpaca_skin::VIS_CONTAINER).unwrap_or(false);
            (
                s.classic,
                s.window_shown("pledit").unwrap_or(false),
                s.window_shown("equalizer").unwrap_or(false),
                vis_open,
                s.runtime.classic_time_remaining(),
                mode.to_string(),
                s.runtime.color_themes().clone(),
                s.runtime.color_theme().map(str::to_string),
            )
        } else {
            (
                true,
                true,
                true,
                false,
                false,
                "analyzer".to_string(),
                Vec::new(),
                None,
            )
        };
    SkinMenuStateVm {
        classic,
        pl_open,
        eq_open,
        vis_open,
        repeat: player.repeat(),
        shuffle: player.shuffle(),
        crossfade: player.crossfade(),
        stop_after_current: player.stop_after_current(),
        time_remaining,
        vis_mode,
        has_track: player.entry().is_some(),
        track_count: player.entries().len(),
        current_index: player.index(),
        color_themes,
        active_theme,
    }
}

fn handle_audio_cmd(data_dir: &Path, player: &Rc<RefCell<Player>>, cmd: Cmd) -> bool {
    match cmd {
        Cmd::SetSources(sources) => {
            player.borrow_mut().set_sources(sources);
            false
        }
        Cmd::PlayTracks(tracks, start_index) => {
            apply_queue_tracks(player, &tracks, Some(start_index));
            true
        }
        Cmd::EnqueueTracks(tracks) => {
            apply_queue_tracks(player, &tracks, None);
            true
        }
        Cmd::TogglePlayPause => {
            let mut p = player.borrow_mut();
            if p.status() == PlayerStatus::Playing {
                p.pause();
            } else {
                p.play();
            }
            true
        }
        Cmd::Play => {
            player.borrow_mut().play();
            true
        }
        Cmd::Pause => {
            player.borrow_mut().pause();
            true
        }
        Cmd::Stop => {
            player.borrow_mut().stop();
            true
        }
        Cmd::Next => {
            player.borrow_mut().next();
            true
        }
        Cmd::Previous => {
            player.borrow_mut().previous();
            true
        }
        Cmd::SeekBySeconds(delta_s) => {
            let mut p = player.borrow_mut();
            let len = p.length_ms();
            let pos = p.position_ms();
            if len > 0 {
                p.seek_to((pos + delta_s * 1000).clamp(0, len));
            }
            true
        }
        Cmd::SeekToMs(target_ms) => {
            let mut p = player.borrow_mut();
            let len = p.length_ms();
            if len > 0 {
                p.seek_to(target_ms.clamp(0, len));
            }
            true
        }
        Cmd::PlayIndex(index) => {
            let mut p = player.borrow_mut();
            let count = p.entries().len();
            if count > 0 {
                p.play_index(index.min(count - 1));
            }
            true
        }
        Cmd::PlayUrl(url, title) => {
            let label = title.unwrap_or_else(|| url.clone());
            let track = SkinQueueTrack {
                location: url,
                title: label,
                artist: String::new(),
                length_ms: 0,
            };
            apply_queue_tracks(player, &[track], Some(0));
            true
        }
        Cmd::PlaylistAction(op) => {
            run_playlist_action(player, &op);
            true
        }
        Cmd::PollNowPlaying(reply) => {
            player.borrow_mut().poll();
            let _ = reply.send(snapshot_now_playing(&player.borrow()));
            false
        }
        Cmd::LoadPlaylistFile(path, reply) => {
            let res = load_playlist_from_file(player, &path);
            let ok = res.is_ok();
            let _ = reply.send(res);
            ok
        }
        Cmd::SavePlaylistFile(path, reply) => {
            let _ = reply.send(player.borrow().save_list(&path));
            false
        }
        Cmd::PlaylistEntries(reply) => {
            let _ = reply.send(build_playlist_entries(&player.borrow()));
            false
        }
        other => handle_rack_and_settings_cmd(data_dir, player, other),
    }
}

fn remember_effect_state(data_dir: &Path, player: &Player, eff_idx: usize) {
    if let Some(eff) = player.rack.effects().get(eff_idx) {
        let mut map = load_remembered(data_dir);
        let saved_vals: Vec<(String, f32)> = eff
            .plugin
            .params
            .iter()
            .zip(&eff.values)
            .map(|(param, &val)| (param.id.clone(), val))
            .collect();
        map.insert(eff.plugin.info.id.clone(), saved_vals);
        save_remembered(data_dir, &map);
    }
}

fn restore_effect_state(data_dir: &Path, player: &mut Player, eff_idx: usize) {
    let updates: Option<Vec<(usize, f32)>> = player.rack.effects().get(eff_idx).and_then(|eff| {
        let map = load_remembered(data_dir);
        let saved_vals = map.get(&eff.plugin.info.id)?;
        Some(
            saved_vals
                .iter()
                .filter_map(|(id, val)| {
                    eff.plugin
                        .params
                        .iter()
                        .position(|param| param.id == *id)
                        .map(|idx| (idx, *val))
                })
                .collect(),
        )
    });
    if let Some(values) = updates {
        player.rack.set_values(eff_idx, &values);
        save_audio_state(data_dir, player);
    }
}

fn mutate_effect(
    data_dir: &Path,
    player: &Rc<RefCell<Player>>,
    eff_idx: usize,
    edit: impl FnOnce(&mut Player),
) -> bool {
    let mut p = player.borrow_mut();
    edit(&mut p);
    save_audio_state(data_dir, &p);
    p.rack.eq_index() == Some(eff_idx)
}

fn handle_rack_and_settings_cmd(data_dir: &Path, player: &Rc<RefCell<Player>>, cmd: Cmd) -> bool {
    match cmd {
        Cmd::RackVm(reply) => {
            let _ = reply.send(build_rack_vm(data_dir, &player.borrow()));
            false
        }
        Cmd::SetEffectOn(idx, on) => {
            mutate_effect(data_dir, player, idx, |p| p.rack.set_on(idx, on))
        }
        Cmd::SetEffectParam(eff_idx, param_idx, val) => {
            mutate_effect(data_dir, player, eff_idx, |p| {
                p.rack.set_value(eff_idx, param_idx, val);
            })
        }
        Cmd::ApplyEffectPreset(eff_idx, preset_idx) => {
            mutate_effect(data_dir, player, eff_idx, |p| {
                p.rack.apply_preset(eff_idx, preset_idx);
            })
        }
        Cmd::MoveEffect(from_idx, to_idx) => {
            let mut p = player.borrow_mut();
            let pinned_from = p
                .rack
                .effects()
                .get(from_idx)
                .is_some_and(|e| e.plugin.info.id == PINNED_INPUT_ID);
            let pinned_to = p
                .rack
                .effects()
                .get(to_idx)
                .is_some_and(|e| e.plugin.info.id == PINNED_INPUT_ID);
            if !pinned_from && !pinned_to {
                p.rack.move_effect(from_idx, to_idx);
                save_audio_state(data_dir, &p);
            }
            false
        }
        Cmd::RememberEffect(eff_idx) => {
            remember_effect_state(data_dir, &player.borrow(), eff_idx);
            false
        }
        Cmd::RestoreEffect(eff_idx) => {
            let mut p = player.borrow_mut();
            restore_effect_state(data_dir, &mut p, eff_idx);
            p.rack.eq_index() == Some(eff_idx)
        }
        Cmd::ApplyEffectValues(eff_idx, values) => {
            let mut p = player.borrow_mut();
            p.rack.set_values(eff_idx, &values);
            save_audio_state(data_dir, &p);
            p.rack.eq_index() == Some(eff_idx)
        }
        Cmd::ResetEffect(eff_idx) => {
            let mut p = player.borrow_mut();
            p.rack.reset(eff_idx);
            save_audio_state(data_dir, &p);
            p.rack.eq_index() == Some(eff_idx)
        }
        Cmd::SetLimiterOn(on) => {
            audio_out::set_limiter_on(on);
            let _ = std::fs::write(data_dir.join("limiter.state"), if on { "1" } else { "0" });
            false
        }
        Cmd::ApplyEqPreset(idx) => {
            let mut p = player.borrow_mut();
            p.apply_eq_preset(idx);
            save_audio_state(data_dir, &p);
            true
        }
        Cmd::EqPresetMenuState(reply) => {
            send_eq_preset_menu_state(data_dir, &player.borrow(), &reply);
            false
        }
        Cmd::EqPresetAction(action, payload) => {
            handle_eq_preset_action(data_dir, player, &action, &payload)
        }
        Cmd::CurrentTrackInfo(reply) => {
            let _ = reply.send(build_track_info(&player.borrow()));
            false
        }
        Cmd::SetCrossfade(on) => {
            let mut p = player.borrow_mut();
            p.set_crossfade(on);
            save_audio_state(data_dir, &p);
            false
        }
        Cmd::SetRepeat(on) => {
            let mut p = player.borrow_mut();
            p.set_repeat(on);
            save_audio_state(data_dir, &p);
            true
        }
        Cmd::SetShuffle(on) => {
            let mut p = player.borrow_mut();
            p.set_shuffle(on);
            save_audio_state(data_dir, &p);
            true
        }
        Cmd::PlaybackFlags(reply) => {
            let p = player.borrow();
            let _ = reply.send((p.crossfade(), p.stop_after_current()));
            false
        }
        Cmd::ImportLuaPlugin(src, reply) => {
            let _ = reply.send(import_plugin_source(data_dir, player, &src));
            false
        }
        Cmd::UserPlugins(reply) => {
            let _ = reply.send(list_user_plugins(data_dir, &player.borrow()));
            false
        }
        Cmd::RemoveUserPlugin(id, reply) => {
            let _ = reply.send(remove_user_plugin(data_dir, player, &id));
            false
        }
        _ => false,
    }
}

fn box_dist2(px: i32, py: i32, (bx, by, bw, bh): (i32, i32, i32, i32)) -> i32 {
    let dx = (bx - px).max(px - (bx + bw - 1)).max(0);
    let dy = (by - py).max(py - (by + bh - 1)).max(0);
    dx * dx + dy * dy
}

/// Touch-slop override for the unshaded classic main window's upper bezel (`y = 14..24`, between
/// the 14 px title bar and the LCD row at `y = 24`), so a press slightly under the title bar
/// drags the window instead of snapping to the song ticker (`117..267, 24..36`) or time display
/// (`36..97, 26..40`). Neighboring small buttons keep up to 6 px of slop when closer than both.
fn classic_main_bezel_slop(skin: &mut Skin, x: i32, y: i32) -> Option<i32> {
    const TITLE_BAR_H: i32 = 14;
    const BEZEL_BOTTOM: i32 = 24;
    const SMALL_BUTTON_SLOP: i32 = 6;
    const SMALL_BUTTONS: [(i32, i32, i32, i32); 5] = [
        (5, 3, 13, 11),   // Menu
        (244, 3, 10, 10), // Minimize
        (254, 3, 9, 10),  // Shade
        (264, 3, 9, 10),  // Close
        (11, 24, 9, 8),   // Clutter O
    ];
    const DISPLAYS: [(i32, i32, i32, i32); 2] = [
        (36, 26, 61, 14),   // Time
        (117, 24, 150, 12), // TitleText
    ];

    if !skin.classic {
        return None;
    }
    let slop = skin.runtime.presentation().touch_slop;
    if slop <= 0 {
        return None;
    }
    let main = skin.runtime.main_window()?;
    let top = skin
        .runtime
        .drawn_window_ids()
        .into_iter()
        .rev()
        .find(|&id| {
            let r = skin.runtime.window_rect(id);
            x >= r.left && x < r.left + r.width && y >= r.top && y < r.top + r.height
        })?;
    if top != main {
        return None;
    }
    let rect = skin.runtime.window_rect(main);
    if rect.height <= TITLE_BAR_H {
        return None;
    }
    let (px, py) = (x - rect.left, y - rect.top);
    if !(TITLE_BAR_H..BEZEL_BOTTOM).contains(&py) {
        return None;
    }
    let reach = slop.min(SMALL_BUTTON_SLOP);
    let d2_small = SMALL_BUTTONS
        .into_iter()
        .map(|b| box_dist2(px, py, b))
        .min()
        .unwrap_or(i32::MAX);
    let d2_display = DISPLAYS
        .into_iter()
        .map(|b| box_dist2(px, py, b))
        .min()
        .unwrap_or(i32::MAX);
    if d2_small <= reach * reach && d2_small < d2_display {
        Some(reach)
    } else {
        Some(0)
    }
}

fn skin_pointer_down(skin: &mut Skin, x: i32, y: i32, touch: i32) {
    if let Some(override_slop) = classic_main_bezel_slop(skin, x, y) {
        let saved = skin.runtime.presentation().touch_slop;
        skin.runtime.set_touch_slop(override_slop);
        skin.runtime.pointer_down(x, y, touch);
        skin.runtime.set_touch_slop(saved);
    } else {
        skin.runtime.pointer_down(x, y, touch);
    }
}

fn toggle_skin_window(
    skin: Option<&mut Skin>,
    container: &str,
    viewport: (i32, i32),
    prefs: &PlayerPrefsVm,
) {
    if let Some(s) = skin {
        if container == alpaca_skin::VIS_CONTAINER {
            let shown = s.vis_area().is_some()
                || s.window_shown(alpaca_skin::VIS_CONTAINER).unwrap_or(false);
            s.show_vis_window(!shown);
        } else {
            s.toggle_window(container);
        }
        apply_mobile_presentation(s, viewport, prefs);
        s.refresh();
    }
}

fn step_mobile_connect(
    node: Option<&alpaca_connect::ConnectNode>,
    player: &Rc<RefCell<Player>>,
    skin: Option<&mut Skin>,
    last_sync: &mut Instant,
) {
    if let Some(n) = node {
        connect::step_node(n, player, skin, last_sync);
    }
}

fn handle_connect_cmd(
    node: Option<&alpaca_connect::ConnectNode>,
    player: &Rc<RefCell<Player>>,
    skin: Option<&mut Skin>,
    cmd: Cmd,
) -> Option<Cmd> {
    match cmd {
        Cmd::ConnectPeers(reply) => {
            let peers = node
                .map(|n| n.peers().into_iter().map(ConnectPeerVm::from).collect())
                .unwrap_or_default();
            let _ = reply.send(peers);
            None
        }
        Cmd::HandoffToPeer(peer_id, reply) => {
            let _ = reply.send(handle_mobile_handoff(node, player, skin, &peer_id));
            None
        }
        Cmd::SendRemoteCommand(peer_id, command, value, reply) => {
            let res = node
                .ok_or_else(|| "connect node unavailable".to_string())
                .and_then(|n| {
                    connect::parse_remote_command(&command, value)
                        .and_then(|c| n.send_command(&peer_id, &c).map_err(|e| e.to_string()))
                });
            let _ = reply.send(res);
            None
        }
        other => Some(other),
    }
}

fn handle_mobile_handoff(
    node: Option<&alpaca_connect::ConnectNode>,
    player: &Rc<RefCell<Player>>,
    skin: Option<&mut Skin>,
    peer_id: &str,
) -> Result<(), String> {
    let Some(node) = node else {
        return Err("connect node unavailable".to_string());
    };
    let sources: Vec<Arc<dyn MusicSource>> = player.borrow().sources().to_vec();
    if !sources.is_empty() {
        node.set_source_proxy(Some(Arc::new(move |loc, range| {
            connect::proxy_source_stream(&sources, loc, range)
        })));
    }
    let payload = connect::build_handoff(node, &player.borrow());
    node.handoff_to(peer_id, payload)
        .map_err(|e| e.to_string())?;
    if player.borrow().status() == PlayerStatus::Playing {
        player.borrow_mut().pause();
        if let Some(s) = skin {
            s.refresh();
        }
    }
    connect::sync_state(node, &player.borrow());
    Ok(())
}

fn apply_vis_title(skin: &mut Option<Skin>, title: &str) {
    if let Some(s) = skin.as_mut() {
        s.set_vis_title(title);
        s.refresh();
    }
}

fn worker_loop(data_dir: &Path, fonts_dir: &Path, rx: &mpsc::Receiver<Cmd>) {
    let fonts = Rc::new(Fonts::stand_ins(fonts_dir));
    let player = init_player(data_dir);
    let pending: Rc<RefCell<Vec<SkinHostAction>>> = Rc::new(RefCell::new(Vec::new()));

    let mut viewport = (275, 500);
    let mut prefs = load_player_prefs(data_dir);
    let initial = crate::skin_museum::load_active_skin_id(data_dir);
    let mut skin = open_skin(
        &initial, data_dir, &fonts, viewport, &prefs, &player, &pending,
    )
    .or_else(|_| {
        open_skin(
            "classic", data_dir, &fonts, viewport, &prefs, &player, &pending,
        )
    })
    .ok();

    let mut taps = TapTracker::default();
    let mut last_auto_eq_key: Option<String> = None;
    let connect_node = connect::start_node(data_dir);
    let mut last_connect_sync = Instant::now();

    while let Ok(cmd) = rx.recv() {
        match cmd {
            Cmd::SetViewport(w, h) => {
                viewport = (w.max(275), h.max(232));
                if let Some(s) = skin.as_mut() {
                    apply_mobile_presentation(s, viewport, &prefs);
                    s.refresh();
                }
            }
            Cmd::SetVisTitle(title) => apply_vis_title(&mut skin, &title),
            Cmd::SelectSkin(name, reply) => {
                let res = open_skin(&name, data_dir, &fonts, viewport, &prefs, &player, &pending)
                    .map(|next| {
                        skin = Some(next);
                        crate::skin_museum::save_active_skin_id(data_dir, &name);
                    });
                let _ = reply.send(res);
            }
            Cmd::PlayerPrefs(reply) => {
                let _ = reply.send(prefs.clone());
            }
            Cmd::SetPlayerPrefs(next) => {
                prefs = next;
                save_player_prefs(data_dir, &prefs);
                if let Some(s) = skin.as_mut() {
                    apply_mobile_presentation(s, viewport, &prefs);
                    s.refresh();
                }
            }
            Cmd::PointerDown(x, y) => {
                if let Some(s) = skin.as_mut() {
                    let d = s.pixel_density();
                    let (x, y) = (x.div_euclid(d), y.div_euclid(d));
                    let (touch, is_double) = taps.press(x, y);
                    skin_pointer_down(s, x, y, touch);
                    if is_double {
                        s.runtime.double_tap(x, y, touch);
                    }
                    s.refresh();
                }
            }
            Cmd::PointerMove(x, y) => {
                if let Some(s) = skin.as_mut() {
                    let d = s.pixel_density();
                    s.runtime.pointer_move(x.div_euclid(d), y.div_euclid(d));
                    s.refresh();
                }
            }
            Cmd::PointerUp(x, y) => {
                if let Some(s) = skin.as_mut() {
                    let d = s.pixel_density();
                    s.runtime.pointer_up(x.div_euclid(d), y.div_euclid(d));
                    s.refresh();
                }
                save_audio_state(data_dir, &player.borrow());
            }
            Cmd::MenuState(reply) => {
                let _ = reply.send(build_menu_state(skin.as_mut(), &player.borrow()));
            }
            Cmd::ToggleWindow(container) => {
                toggle_skin_window(skin.as_mut(), &container, viewport, &prefs);
            }
            Cmd::SelectColorTheme(name) => {
                if let Some(s) = skin.as_mut() {
                    s.runtime.select_color_theme(&name);
                    s.refresh();
                }
            }
            Cmd::SetTimeRemaining(on) => {
                if let Some(s) = skin.as_mut() {
                    s.runtime.set_classic_time_remaining(on);
                    s.refresh();
                }
            }
            Cmd::SetVisMode(mode) => set_skin_vis_mode(skin.as_mut(), &mode),
            Cmd::Step(known, reply) => {
                step_mobile_connect(
                    connect_node.as_ref(),
                    &player,
                    skin.as_mut(),
                    &mut last_connect_sync,
                );
                let result = step_skin(skin.as_mut(), &player, &pending, &known);
                if maybe_apply_auto_eq(data_dir, &player, &mut last_auto_eq_key) {
                    skin.as_mut().map(Skin::refresh);
                }
                let _ = reply.send(result);
            }
            other => {
                if let Some(cmd) =
                    handle_connect_cmd(connect_node.as_ref(), &player, skin.as_mut(), other)
                {
                    if handle_audio_cmd(data_dir, &player, cmd)
                        | maybe_apply_auto_eq(data_dir, &player, &mut last_auto_eq_key)
                    {
                        skin.as_mut().map(Skin::refresh);
                    }
                }
            }
        }
    }
}

#[derive(Default)]
struct TapTracker {
    touch_seq: i32,
    last_press: Option<(Instant, i32, i32)>,
}

impl TapTracker {
    const WINDOW: Duration = Duration::from_millis(450);
    const SLOP: i32 = 12;

    fn press(&mut self, x: i32, y: i32) -> (i32, bool) {
        self.touch_seq = self.touch_seq.wrapping_add(1);
        let now = Instant::now();
        let is_double = self.last_press.is_some_and(|(when, px, py)| {
            now.saturating_duration_since(when) <= Self::WINDOW
                && (px - x).abs() <= Self::SLOP
                && (py - y).abs() <= Self::SLOP
        });
        self.last_press = if is_double { None } else { Some((now, x, y)) };
        (self.touch_seq, is_double)
    }
}

fn send_eq_preset_menu_state(
    data_dir: &Path,
    player: &Player,
    reply: &Sender<EqPresetMenuStateVm>,
) {
    let (key, name) = current_track_identity(player);
    let _ = reply.send(EqPresetStore::open(data_dir).menu_state(key, name));
}

fn current_track_identity(player: &Player) -> (Option<String>, Option<String>) {
    let Some(entry) = player.entry() else {
        return (None, None);
    };
    let raw = entry.path.to_string_lossy().to_string();
    let key = match alpaca_sources::parts(&entry.path) {
        Some((scheme, id)) => format!("{scheme}:{id}"),
        None => raw,
    };
    let name = if entry.title.trim().is_empty() {
        key.clone()
    } else {
        entry.title.clone()
    };
    (Some(key), Some(name))
}

fn apply_eq_curve(player: &mut Player, preamp: i32, bands: [i32; 10]) {
    for (idx, value) in bands.into_iter().enumerate() {
        player.set_eq_band(idx, value);
    }
    player.set_eq_preamp(preamp);
}

fn set_skin_vis_mode(skin: Option<&mut Skin>, mode: &str) {
    if let Some(s) = skin {
        let m = match mode {
            "scope" => VisMode::Scope,
            "off" => VisMode::Off,
            _ => VisMode::Analyzer,
        };
        s.runtime.set_classic_vis_mode(m);
        s.refresh();
    }
}

fn maybe_apply_auto_eq(
    data_dir: &Path,
    player: &Rc<RefCell<Player>>,
    last_key: &mut Option<String>,
) -> bool {
    let (key, _) = current_track_identity(&player.borrow());
    if key == *last_key {
        return false;
    }
    last_key.clone_from(&key);
    let Some(track_key) = key else {
        return false;
    };
    let store = EqPresetStore::open(data_dir);
    let Some(preset) = store.auto_for(&track_key).cloned() else {
        return false;
    };
    let mut p = player.borrow_mut();
    apply_eq_curve(&mut p, preset.preamp, preset.bands);
    save_audio_state(data_dir, &p);
    true
}

fn load_playlist_from_file(player: &Rc<RefCell<Player>>, path: &Path) -> Result<usize, String> {
    let mut p = player.borrow_mut();
    p.clear();
    let added = p.add_list(path)?;
    if added > 0 {
        p.play_index(0);
    }
    Ok(added)
}

fn build_playlist_entries(player: &Player) -> Vec<PlaylistEntryVm> {
    player
        .entries()
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let secs = entry.info.length_ms / 1000;
            let duration = if secs > 0 {
                format!("{}:{:02}", secs / 60, secs % 60)
            } else {
                String::new()
            };
            PlaylistEntryVm {
                index,
                title: entry.title.clone(),
                duration,
            }
        })
        .collect()
}

fn handle_eq_preset_action(
    data_dir: &Path,
    player: &Rc<RefCell<Player>>,
    action: &str,
    payload: &str,
) -> bool {
    let mut store = EqPresetStore::open(data_dir);
    match action {
        "load_user" => {
            if let Some(preset) = store.user_by_name(payload).cloned() {
                let mut p = player.borrow_mut();
                apply_eq_curve(&mut p, preset.preamp, preset.bands);
                save_audio_state(data_dir, &p);
                return true;
            }
            false
        }
        "load_default" => {
            let (preamp, bands) = store.default_curve();
            let mut p = player.borrow_mut();
            apply_eq_curve(&mut p, preamp, bands);
            save_audio_state(data_dir, &p);
            true
        }
        "load_auto" => {
            let (key, _) = current_track_identity(&player.borrow());
            if let Some(preset) = key.as_deref().and_then(|k| store.auto_for(k)).cloned() {
                let mut p = player.borrow_mut();
                apply_eq_curve(&mut p, preset.preamp, preset.bands);
                save_audio_state(data_dir, &p);
                return true;
            }
            false
        }
        "save_user" => {
            let p = player.borrow();
            store.save_user(payload, p.eq_preamp(), p.eq_bands());
            false
        }
        "save_auto" => {
            let p = player.borrow();
            let (key, default_name) = current_track_identity(&p);
            if let Some(track_key) = key {
                let label = if payload.trim().is_empty() {
                    default_name.unwrap_or_else(|| track_key.clone())
                } else {
                    payload.trim().to_string()
                };
                store.save_auto(&track_key, &label, p.eq_preamp(), p.eq_bands());
            }
            false
        }
        "save_default" => {
            let p = player.borrow();
            store.save_default(p.eq_preamp(), p.eq_bands());
            false
        }
        "delete_users" => {
            if let Ok(names) = serde_json::from_str::<Vec<String>>(payload) {
                store.delete_users(&names);
            }
            false
        }
        "delete_autos" => {
            if let Ok(keys) = serde_json::from_str::<Vec<String>>(payload) {
                store.delete_autos(&keys);
            }
            false
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_test_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "alpaca_skin_host_{tag}_{}_{}",
            std::process::id(),
            nanos
        ));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[cfg(feature = "dev-music")]
    #[test]
    fn portrait_reads_source_art_and_metadata_without_blocking_a_frame() {
        let mut player = Player::silent();
        player.set_sources(vec![alpaca_dev_synth::DevSynthSource::open()]);
        let entry = make_entry(&SkinQueueTrack {
            location: "synth:sw-midnight-freeway".into(),
            title: "Midnight Freeway".into(),
            artist: "Night Drive".into(),
            length_ms: 74000,
        });
        assert_eq!(entry.info.tags["title"], "Midnight Freeway");
        assert_eq!(entry.info.tags["artist"], "Night Drive");
        player.add_entry(entry);
        let mut cover = Sleeve {
            sources: true,
            ..Sleeve::default()
        };
        assert!(cover.current(&player).is_none());
        let deadline = Instant::now() + Duration::from_secs(5);
        while let Some(task) = &cover.loading {
            assert!(Instant::now() < deadline);
            if task.is_finished() {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        let art = cover.current(&player).expect("decoded source cover");
        assert!(art.w > 0 && art.w == art.h);
        player.clear();
        assert!(cover.current(&player).is_none());
    }

    #[test]
    fn signal_switches_between_the_native_visualizer_and_the_library() {
        let dir = unique_test_dir("signal");
        let archive =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mobile/skins/Alpaca Signal.wal");
        let installed = crate::skin_museum::import_skin_file(&dir, &archive).unwrap();
        let host = SkinHost::start(&dir);
        host.select_skin(&installed.id).unwrap();
        let tap = |x, y| {
            host.pointer_down(x, y);
            host.pointer_up(x, y);
            host.step(HashMap::new())
        };
        for (w, h) in [(390, 844), (275, 348)] {
            host.set_viewport(w, h);
            let player = host.step(HashMap::new());
            let frame = &player.windows[0];
            let right = frame.width as i32;
            // Header buttons are anchored to the right in a double-density frame.
            let (art, vis, meters) = (right - 586, right - 496, right - 388);
            assert!(player.library_area.is_none());
            assert!(tap(art, 48).vis_area.is_none());
            let stage = tap(vis, 48)
                .vis_area
                .expect("native visualizer inside the player");
            assert_eq!((stage.x, stage.y, stage.width), (16, 108, right - 32));
            assert_eq!(stage.height, frame.height as i32 - 848);
            assert!(tap(meters, 48).vis_area.is_none());
            assert!(tap(art, 48).vis_area.is_none());
            assert!(tap(vis, 48).vis_area.is_some());
            let library = tap(right / 2 - 90, frame.height as i32 - 56);
            assert!(library.vis_area.is_none());
            assert!(library.library_area.is_some());
            let rack = tap(right / 2 + 270, frame.height as i32 - 56);
            assert!(rack.vis_area.is_none() && rack.library_area.is_none());
            let area = rack.rack_area.expect("inline rack");
            assert_eq!((area.x, area.y, area.width), (0, 92, right));
            assert_eq!(area.height, frame.height as i32 - 372);
            assert_eq!(rack.rack_accent, 0xff893c);
            assert!(tap(right / 2 - 270, frame.height as i32 - 56)
                .vis_area
                .is_some());
        }
    }

    #[test]
    fn playlist_and_milkdrop_windows_are_resizable_via_corner_grip() {
        let dir = unique_test_dir("resize");
        let host = SkinHost::start(&dir);
        host.set_viewport(275, 580);
        host.select_skin("classic").expect("select classic skin");

        let step0 = host.step(HashMap::new());
        let pledit0 = step0
            .windows
            .iter()
            .max_by_key(|w| w.y)
            .expect("classic playlist window");
        let start_h = pledit0.height;
        let grip_x = pledit0.x + pledit0.width as i32 - 8;
        let grip_y = pledit0.y + pledit0.height as i32 - 8;

        host.pointer_down(grip_x, grip_y);
        host.pointer_move(grip_x, grip_y + 90);
        host.pointer_up(grip_x, grip_y + 90);

        let step1 = host.step(HashMap::new());
        let pledit1 = step1
            .windows
            .iter()
            .find(|w| w.id == pledit0.id)
            .expect("playlist after resize");
        assert!(
            pledit1.height > start_h,
            "expected playlist height to grow from {start_h}, got {}",
            pledit1.height
        );

        // Open embedded Milkdrop (`avs` / `gen.bmp`) window and resize it taller via its corner grip.
        host.toggle_window("avs");
        let step2 = host.step(HashMap::new());
        let vis0 = step2.vis_area.expect("embedded milkdrop vis_area");
        let avs0 = step2
            .windows
            .iter()
            .find(|w| w.y <= vis0.y && w.y + w.height as i32 >= vis0.y + vis0.height)
            .expect("milkdrop window");
        let avs_h0 = avs0.height;
        let avs_gx = avs0.x + avs0.width as i32 - 8;
        let avs_gy = avs0.y + avs0.height as i32 - 8;

        host.pointer_down(avs_gx, avs_gy);
        host.pointer_move(avs_gx, avs_gy - 60);
        host.pointer_up(avs_gx, avs_gy - 60);

        let step3 = host.step(HashMap::new());
        let avs1 = step3
            .windows
            .iter()
            .find(|w| w.id == avs0.id)
            .expect("milkdrop after resize");
        let vis1 = step3
            .vis_area
            .expect("embedded milkdrop vis_area after resize");
        assert!(
            avs1.height < avs_h0 && vis1.height < vis0.height,
            "expected milkdrop window and vis_area to shrink: win {avs_h0}->{}, vis {}->{}",
            avs1.height,
            vis0.height,
            vis1.height
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn landscape_uses_two_columns_and_playlist_m3u_roundtrips() {
        let dir = unique_test_dir("landscape_m3u");
        let host = SkinHost::start(&dir);
        host.select_skin("classic").expect("select classic skin");
        host.set_viewport(550, 260);
        let step = host.step(HashMap::new());
        let has_right_column = step.windows.iter().any(|w| w.x >= 275);
        assert!(
            has_right_column,
            "expected 2-column landscape layout with a window at x >= 275, got: {:?}",
            step.windows
                .iter()
                .map(|w| (w.id, w.x, w.y, w.width, w.height))
                .collect::<Vec<_>>()
        );

        let tracks = vec![
            SkinQueueTrack {
                location: "https://example.invalid/one.mp3".to_string(),
                title: "First Song".to_string(),
                artist: "Artist A".to_string(),
                length_ms: 125_000,
            },
            SkinQueueTrack {
                location: "https://example.invalid/two.mp3".to_string(),
                title: "Second Song".to_string(),
                artist: "Artist B".to_string(),
                length_ms: 210_000,
            },
        ];
        host.play_tracks(tracks, 0);
        let entries = host.playlist_entries();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].duration, "2:05");
        assert_eq!(entries[1].duration, "3:30");

        let m3u = dir.join("export.m3u8");
        host.save_playlist_file(&m3u).expect("save m3u8");
        let loaded = host.load_playlist_file(&m3u).expect("load m3u8");
        assert_eq!(loaded, 2);
        assert_eq!(host.playlist_entries().len(), 2);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn eq_24_rack_vm_preserves_faders_rows_collapsed_groups_and_log_taper() {
        let dir = unique_test_dir("eq24_vm");
        let host = SkinHost::start(&dir);

        let effects = host.rack_vm();
        let eq = effects
            .iter()
            .find(|e| e.id == "nl.mattix.rackkit.eq_24")
            .expect("eq_24 ships bundled in rack_vm");

        // Verify log-taper frequency parameters and units survive serialization.
        let lpf_freq = eq
            .params
            .iter()
            .find(|p| p.id == "lpf_freq")
            .expect("lpf_freq param");
        assert_eq!(lpf_freq.taper, "log");
        assert_eq!(lpf_freq.unit, "hz");

        // Verify the 24-band fader bank is serialized as a Group containing a Row of 24 Faders.
        let has_24_fader_row = eq.ui.iter().any(|node| match node {
            RackUiNodeVm::Group { items, .. } => items.iter().any(|child| match child {
                RackUiNodeVm::Row { items, .. } => {
                    items.len() == 24
                        && items
                            .iter()
                            .all(|f| matches!(f, RackUiNodeVm::Fader { .. }))
                }
                _ => false,
            }),
            _ => false,
        });
        assert!(has_24_fader_row, "expected 24-band fader row in rack_vm");

        // Verify the side-by-side Low-Cut / High-Cut row of groups is preserved.
        let has_filter_row = eq.ui.iter().any(|node| match node {
            RackUiNodeVm::Row { items, .. } => {
                items.len() == 2
                    && items.iter().all(|child| {
                        matches!(
                            child,
                            RackUiNodeVm::Group {
                                enabled_by: Some(_),
                                ..
                            }
                        )
                    })
            }
            _ => false,
        });
        assert!(has_filter_row, "expected side-by-side filter groups row");

        // Verify JSON round-trip matches what AlpacaRackScreen.kt parses.
        let json = serde_json::to_string(&eq).expect("serialize RackEffectVm");
        assert!(json.contains("\"type\":\"fader\""));
        assert!(json.contains("\"type\":\"row\""));
        assert!(json.contains("\"taper\":\"log\""));
        assert!(json.contains("\"collapsed\":"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dragging_slightly_under_classic_main_title_bar_moves_window_instead_of_song_ticker() {
        let dir = unique_test_dir("classic_bezel_drag");
        let host = SkinHost::start(&dir);
        host.select_skin("classic").expect("select classic skin");
        host.set_viewport(640, 420);
        let mut prefs = host.player_prefs();
        prefs.tap_assist = true;
        host.set_player_prefs(prefs);
        host.play_tracks(
            vec![SkinQueueTrack {
                location: "https://example.invalid/long.mp3".to_string(),
                title: "This Song Title Is Intentionally Way Too Long To Fit In The Marquee"
                    .to_string(),
                artist: "The Marquee Scrollers".to_string(),
                length_ms: 263_000,
            }],
            0,
        );

        let step0 = host.step(HashMap::new());
        let main0 = step0
            .windows
            .iter()
            .find(|w| w.x == 0 && w.y == 0)
            .expect("classic main window at top-left");

        let grab_x = main0.x + 170;
        let grab_y = main0.y + 18;
        host.pointer_down(grab_x, grab_y);
        host.pointer_move(grab_x + 45, grab_y + 35);
        host.pointer_up(grab_x + 45, grab_y + 35);

        let step1 = host.step(HashMap::new());
        let main1 = step1
            .windows
            .iter()
            .find(|w| w.id == main0.id)
            .expect("classic main window after bezel drag");
        assert!(
            main1.x > main0.x && main1.y > main0.y,
            "expected drag slightly under title bar to move main window from ({}, {}), got ({}, {})",
            main0.x,
            main0.y,
            main1.x,
            main1.y
        );

        let ticker_x = main1.x + 170;
        let ticker_y = main1.y + 29;
        host.pointer_down(ticker_x, ticker_y);
        host.pointer_move(ticker_x - 30, ticker_y + 10);
        host.pointer_up(ticker_x - 30, ticker_y + 10);

        let step2 = host.step(HashMap::new());
        let main2 = step2
            .windows
            .iter()
            .find(|w| w.id == main1.id)
            .expect("classic main window after ticker drag");
        assert_eq!(
            (main2.x, main2.y),
            (main1.x, main1.y),
            "dragging inside the song ticker should scroll the title without moving the window"
        );

        let shade_x = main2.x + 258;
        let shade_y = main2.y + 16;
        host.pointer_down(shade_x, shade_y);
        host.pointer_up(shade_x, shade_y);

        let step3 = host.step(HashMap::new());
        let shaded = step3
            .windows
            .iter()
            .any(|w| w.x == main2.x && w.y == main2.y && w.height == 14);
        assert!(
            shaded,
            "expected tap 3 px below Shade button to shade main window"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
