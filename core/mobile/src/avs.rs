// SPDX-License-Identifier: GPL-3.0-or-later

//! Cross-platform AVS preset library, favorites, and CPU frame runner for mobile shells
//! (Android and iOS).
//!
//! Stores the built-in 12-preset `"Alpaca Pack"` and user-imported `.avs` preset packs under
//! `<data_dir>/avs/` and persists active pack, favorites, shuffle, lock, and auto-cycle settings
//! in `<data_dir>/avs/state.json`.

use std::collections::BTreeSet;
use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use alpaca_avs::{
    AlpacaPack, AvsAudio, AvsAudioFrame, AvsBeat, AvsEngine, AvsIdlePreset, AvsImage, AvsImages,
    AvsParser, OPAQUE,
};
use serde::{Deserialize, Serialize};

const STARTER_PACK_NAME: &str = "Alpaca Pack";
const STARTER_PACK_VERSION: u32 = 1;
const IMPORTED_PACK_NAME: &str = "Imported";
const MAX_PACK_NAME_LEN: usize = 64;
const DEFAULT_CYCLE_SECONDS: u32 = 25;
const MIN_DIM: usize = 32;
const MAX_DIM: usize = 384;

/// One installed AVS preset pack on disk.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AvsPackVm {
    /// Display and directory name of the pack.
    pub name: String,
    /// Number of `.avs` presets in this pack.
    pub preset_count: usize,
    /// Whether this is the built-in `"Alpaca Pack"`.
    pub built_in: bool,
}

/// One `.avs` preset row in the active source listing.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AvsPresetVm {
    /// Absolute filesystem path to the `.avs` file.
    pub path: String,
    /// Cleaned display title derived from the filename.
    pub title: String,
    /// Relative folder/pack path shown under the title.
    pub place: Option<String>,
    /// Whether this preset is starred in favorites.
    pub favorite: bool,
}

/// Complete AVS visualizer UI and engine state snapshot.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AvsStateVm {
    /// Active pack name, or `None` for the built-in Idle preset.
    pub active_pack: Option<String>,
    /// Whether the Favorites source is currently selected.
    pub favorites_on: bool,
    /// Total starred favorites across all installed packs.
    pub favorite_count: usize,
    /// Whether next-preset stepping picks randomly.
    pub shuffle: bool,
    /// Whether automatic preset cycling is paused.
    pub locked: bool,
    /// Seconds between automatic preset changes (`0` disables auto-cycle).
    pub auto_cycle_seconds: u32,
    /// Filesystem path of the currently active `.avs` preset, or `None` for Idle.
    pub current_path: Option<String>,
    /// Display name of the currently active preset.
    pub current_name: String,
    /// Subtitle (pack / folder) of the currently active preset.
    pub current_place: Option<String>,
    /// Whether the currently active preset is starred.
    pub current_favorite: bool,
    /// All installed packs on disk.
    pub packs: Vec<AvsPackVm>,
    /// Presets belonging to the currently active source.
    pub presets: Vec<AvsPresetVm>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedAvsState {
    active_pack: Option<String>,
    favorites_on: bool,
    favorites: Vec<String>,
    shuffle: bool,
    locked: bool,
    auto_cycle_seconds: u32,
    current_path: Option<String>,
}

impl Default for PersistedAvsState {
    fn default() -> Self {
        Self {
            active_pack: Some(STARTER_PACK_NAME.to_string()),
            favorites_on: false,
            favorites: Vec::new(),
            shuffle: false,
            locked: false,
            auto_cycle_seconds: DEFAULT_CYCLE_SECONDS,
            current_path: None,
        }
    }
}

#[derive(Debug, Clone)]
struct ScannedAvsPack {
    name: String,
    dir: PathBuf,
    files: Vec<PathBuf>,
}

/// Persistent AVS preset store shared across Android and iOS.
pub struct AvsStore {
    root: PathBuf,
    state: PersistedAvsState,
    rng_seed: u64,
}

impl AvsStore {
    /// Opens the AVS store under `<data_dir>/avs`, seeding the built-in `"Alpaca Pack"`.
    pub fn open(data_dir: &Path) -> Self {
        let root = data_dir.join("avs");
        let _ = ensure_starter_pack(&root);
        let state_path = root.join("state.json");
        let mut state: PersistedAvsState = std::fs::read_to_string(&state_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let packs = scan_packs(&root);
        normalize_state(&mut state, &packs);
        let store = Self {
            root,
            state,
            rng_seed: 0xA750_5EED,
        };
        store.save();
        store
    }

    /// Returns the current [`AvsStateVm`] snapshot.
    pub fn state(&mut self) -> AvsStateVm {
        let packs = scan_packs(&self.root);
        normalize_state(&mut self.state, &packs);
        build_vm(&self.state, &packs)
    }

    /// Serializes [`Self::state`] as JSON for `UniFFI` callers.
    pub fn state_json(&mut self) -> String {
        serde_json::to_string(&self.state()).unwrap_or_else(|_| "{}".to_string())
    }

    /// Selects a `.avs` preset by filesystem path.
    pub fn select_preset(&mut self, path: &str) -> AvsStateVm {
        if Path::new(path).is_file() {
            self.state.current_path = Some(path.to_string());
        }
        self.save();
        self.state()
    }

    /// Steps to the next preset in the active source (or random when shuffle is enabled).
    pub fn next_preset(&mut self) -> AvsStateVm {
        self.step_preset(1)
    }

    /// Steps to the previous preset in the active source.
    pub fn previous_preset(&mut self) -> AvsStateVm {
        self.step_preset(-1)
    }

    /// Selects a pack by name (`None` selects the built-in Idle preset).
    pub fn select_pack(&mut self, pack_name: Option<String>) -> AvsStateVm {
        self.state.favorites_on = false;
        self.state.active_pack = pack_name;
        self.state.current_path = None;
        self.save();
        self.state()
    }

    /// Switches to the starred Favorites source.
    pub fn select_favorites(&mut self) -> AvsStateVm {
        self.state.favorites_on = true;
        self.state.current_path = None;
        self.save();
        self.state()
    }

    /// Stars or unstars a `.avs` preset path.
    pub fn toggle_favorite(&mut self, path: &str) -> AvsStateVm {
        if let Some(pos) = self.state.favorites.iter().position(|p| p == path) {
            self.state.favorites.remove(pos);
        } else if Path::new(path).is_file() {
            self.state.favorites.push(path.to_string());
            self.state.favorites.sort();
            self.state.favorites.dedup();
        }
        self.save();
        self.state()
    }

    /// Enables or disables shuffle stepping.
    pub fn set_shuffle(&mut self, on: bool) -> AvsStateVm {
        self.state.shuffle = on;
        self.save();
        self.state()
    }

    /// Locks or unlocks automatic preset cycling.
    pub fn set_locked(&mut self, locked: bool) -> AvsStateVm {
        self.state.locked = locked;
        self.save();
        self.state()
    }

    /// Updates automatic preset cycling interval in seconds (`0` disables auto-cycle).
    pub fn set_auto_cycle_seconds(&mut self, seconds: u32) -> AvsStateVm {
        self.state.auto_cycle_seconds = seconds.min(600);
        self.save();
        self.state()
    }

    /// Imports raw bytes of a `.avs` file or `.zip` archive of `.avs` presets and pack bitmaps.
    ///
    /// # Errors
    /// Returns an error message if the file is unreadable, invalid, or contains no `.avs` presets.
    pub fn import_bytes(&mut self, file_name: &str, bytes: &[u8]) -> Result<AvsStateVm, String> {
        if Path::new(file_name)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("avs"))
        {
            let safe = sanitize_file_name(file_name);
            let dir = self.root.join(IMPORTED_PACK_NAME);
            std::fs::create_dir_all(&dir)
                .map_err(|e| format!("Could not create Imported pack: {e}"))?;
            let dest = dir.join(safe);
            std::fs::write(&dest, bytes).map_err(|e| format!("Could not save preset: {e}"))?;
            self.state.favorites_on = false;
            self.state.active_pack = Some(IMPORTED_PACK_NAME.to_string());
            self.state.current_path = Some(dest.to_string_lossy().into_owned());
            self.save();
            return Ok(self.state());
        }
        let clean = sanitize_pack_name(file_name);
        if clean == STARTER_PACK_NAME {
            return Err("Cannot overwrite the built-in Alpaca Pack".to_string());
        }
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
            .map_err(|e| format!("Invalid preset archive: {e}"))?;
        std::fs::create_dir_all(&self.root)
            .map_err(|e| format!("Could not create AVS folder: {e}"))?;
        let dir = self.root.join(&clean);
        let staging = self.root.join(format!(".staging-{clean}"));
        let _ = std::fs::remove_dir_all(&staging);
        std::fs::create_dir_all(&staging).map_err(|e| format!("Could not stage pack: {e}"))?;

        let mut written = 0usize;
        for idx in 0..archive.len() {
            let mut entry = archive
                .by_index(idx)
                .map_err(|e| format!("Could not read archive entry: {e}"))?;
            if entry.is_dir() {
                continue;
            }
            let Ok(entry_name) = entry.name() else {
                continue;
            };
            let Some(rel) = safe_relative_path(&entry_name) else {
                continue;
            };
            if !is_wanted_pack_file(&rel) {
                continue;
            }
            let dest = staging.join(&rel);
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Could not create folder: {e}"))?;
            }
            let mut buf = Vec::new();
            entry
                .read_to_end(&mut buf)
                .map_err(|e| format!("Could not extract entry: {e}"))?;
            std::fs::write(&dest, &buf).map_err(|e| format!("Could not write entry: {e}"))?;
            if is_avs_file(&rel) {
                written += 1;
            }
        }
        if written == 0 {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(format!("{clean}: no .avs presets found in archive"));
        }
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::rename(&staging, &dir).map_err(|e| {
            let _ = std::fs::remove_dir_all(&staging);
            format!("Could not finalize pack: {e}")
        })?;
        self.state.favorites_on = false;
        self.state.active_pack = Some(clean);
        self.state.current_path = None;
        self.save();
        Ok(self.state())
    }

    /// Deletes a user-imported pack by name (refusing to remove the built-in `"Alpaca Pack"`).
    pub fn delete_pack(&mut self, name: &str) -> AvsStateVm {
        let clean = sanitize_pack_name(name);
        if clean != STARTER_PACK_NAME {
            let dir = self.root.join(&clean);
            if dir.is_dir() {
                let _ = std::fs::remove_dir_all(&dir);
            }
            if self.state.active_pack.as_deref() == Some(clean.as_str()) {
                self.state.active_pack = Some(STARTER_PACK_NAME.to_string());
                self.state.current_path = None;
            }
        }
        self.save();
        self.state()
    }

    fn step_preset(&mut self, delta: isize) -> AvsStateVm {
        let packs = scan_packs(&self.root);
        normalize_state(&mut self.state, &packs);
        let active = active_files(&self.state, &packs);
        if active.is_empty() {
            return build_vm(&self.state, &packs);
        }
        let current_idx = self
            .state
            .current_path
            .as_deref()
            .and_then(|cur| active.iter().position(|p| p.to_string_lossy() == cur))
            .unwrap_or(0);
        let next_idx = if self.state.shuffle && delta > 0 && active.len() > 1 {
            self.rng_seed ^= self.rng_seed << 13;
            self.rng_seed ^= self.rng_seed >> 7;
            self.rng_seed ^= self.rng_seed << 17;
            let step = 1 + (self.rng_seed as usize) % (active.len() - 1);
            (current_idx + step) % active.len()
        } else {
            (current_idx as isize + delta).rem_euclid(active.len() as isize) as usize
        };
        self.state.current_path = Some(active[next_idx].to_string_lossy().into_owned());
        self.save();
        build_vm(&self.state, &packs)
    }

    fn save(&self) {
        let _ = std::fs::create_dir_all(&self.root);
        if let Ok(json) = serde_json::to_string_pretty(&self.state) {
            let _ = std::fs::write(self.root.join("state.json"), json);
        }
    }
}

/// Resolves AVS pack images on mobile via `alpaca_skin::host::read_picture`.
struct MobilePackImages {
    roots: Vec<PathBuf>,
}

impl MobilePackImages {
    fn for_preset(preset_path: &Path) -> Self {
        let mut roots = Vec::new();
        if let Some(dir) = preset_path.parent() {
            roots.push(dir.to_path_buf());
            if let Some(parent) = dir.parent() {
                roots.push(parent.to_path_buf());
            }
        }
        Self { roots }
    }
}

impl AvsImages for MobilePackImages {
    fn load(&self, name: &str) -> Option<AvsImage> {
        let normalized = name.replace('\\', "/");
        let rel = safe_relative_path(&normalized)?;
        let file_name = rel.file_name()?.to_string_lossy().to_ascii_lowercase();
        let mut found = None;
        for root in &self.roots {
            let direct = root.join(&rel);
            if direct.is_file() {
                found = Some(direct);
                break;
            }
            if let Ok(entries) = std::fs::read_dir(root) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_file()
                        && path
                            .file_name()
                            .is_some_and(|n| n.to_string_lossy().to_ascii_lowercase() == file_name)
                    {
                        found = Some(path);
                        break;
                    }
                }
            }
            if found.is_some() {
                break;
            }
        }
        let bytes = std::fs::read(found?).ok()?;
        let pic = alpaca_skin::host::read_picture(&bytes)?;
        if pic.w <= 0 || pic.h <= 0 {
            return None;
        }
        let pixels: Vec<u32> = pic.argb.into_iter().map(|p| p | OPAQUE).collect();
        Some(AvsImage::new(pic.w as usize, pic.h as usize, pixels))
    }
}

/// Real-time CPU AVS frame runner shared by Android and iOS native visualizer views.
pub struct AvsRunner {
    engine: AvsEngine,
    audio: AvsAudio,
    beat: AvsBeat,
    audio_frame: AvsAudioFrame,
    mono_scratch: Vec<f32>,
}

impl AvsRunner {
    /// Creates a new runner with an internal framebuffer clamped to `32..=384` per axis.
    pub fn new(width: usize, height: usize) -> Self {
        let w = width.clamp(MIN_DIM, MAX_DIM);
        let h = height.clamp(MIN_DIM, MAX_DIM);
        let mut engine = AvsEngine::new(w, h);
        engine.load(&AvsIdlePreset::preset());
        Self {
            engine,
            audio: AvsAudio::new(),
            beat: AvsBeat::new(),
            audio_frame: AvsAudioFrame::silent(),
            mono_scratch: Vec::with_capacity(1024),
        }
    }

    /// Current framebuffer width in pixels.
    #[inline]
    pub fn width(&self) -> usize {
        self.engine.frame().width()
    }

    /// Current framebuffer height in pixels.
    #[inline]
    pub fn height(&self) -> usize {
        self.engine.frame().height()
    }

    /// Resizes the internal framebuffer (clamped to `32..=384` per axis).
    pub fn resize(&mut self, width: usize, height: usize) {
        self.engine.resize(
            width.clamp(MIN_DIM, MAX_DIM),
            height.clamp(MIN_DIM, MAX_DIM),
        );
    }

    /// Loads a `.avs` file from disk (or falls back to [`AvsIdlePreset`] when `None` or invalid).
    /// Returns any unimplemented component names reported by the engine.
    pub fn load_file(&mut self, path: Option<&Path>) -> Vec<String> {
        let preset = path
            .and_then(|p| {
                self.engine
                    .set_images(Arc::new(MobilePackImages::for_preset(p)));
                std::fs::read(p)
                    .ok()
                    .and_then(|bytes| AvsParser::parse(&bytes).ok())
            })
            .unwrap_or_else(AvsIdlePreset::preset);
        self.engine.load(&preset);
        self.engine.unimplemented().to_vec()
    }

    /// Loads raw `.avs` preset bytes (or falls back to [`AvsIdlePreset`] on parse error).
    pub fn load_bytes(&mut self, bytes: &[u8]) -> Vec<String> {
        let preset = AvsParser::parse(bytes).unwrap_or_else(|_| AvsIdlePreset::preset());
        self.engine.load(&preset);
        self.engine.unimplemented().to_vec()
    }

    /// Advances one frame from interleaved stereo PCM (`[L, R, L, R, ...]`) and returns the
    /// rendered `0xAARRGGBB` pixel buffer.
    pub fn render_stereo(&mut self, interleaved_stereo: &[f32]) -> &[u32] {
        self.mono_scratch.clear();
        for pair in interleaved_stereo.chunks_exact(2) {
            self.mono_scratch.push(f32::midpoint(pair[0], pair[1]));
        }
        if !self.mono_scratch.is_empty() {
            self.audio.feed(&self.mono_scratch);
        }
        let _bins = self.audio.capture();
        let is_beat = self.beat.update(self.audio.captured_waveform());
        self.audio.fill_frame(is_beat, &mut self.audio_frame);
        self.engine.render(&self.audio_frame).pixels()
    }

    /// Advances one frame from mono PCM samples (`-1.0..=1.0`) and returns `0xAARRGGBB` pixels.
    pub fn render_mono(&mut self, mono: &[f32]) -> &[u32] {
        if !mono.is_empty() {
            self.audio.feed(mono);
        }
        let _bins = self.audio.capture();
        let is_beat = self.beat.update(self.audio.captured_waveform());
        self.audio.fill_frame(is_beat, &mut self.audio_frame);
        self.engine.render(&self.audio_frame).pixels()
    }
}

fn ensure_starter_pack(root: &Path) -> Option<PathBuf> {
    let dir = root.join(STARTER_PACK_NAME);
    let stamp = root.join(format!(".{STARTER_PACK_NAME}-version"));
    let version = STARTER_PACK_VERSION.to_string();
    if dir.is_dir() && std::fs::read_to_string(&stamp).is_ok_and(|s| s.trim() == version) {
        return Some(dir);
    }
    let _ = std::fs::create_dir_all(root);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).ok()?;
    for (name, bytes) in AlpacaPack::files() {
        let _ = std::fs::write(dir.join(name), &bytes);
    }
    let _ = std::fs::write(&stamp, version);
    Some(dir)
}

fn scan_packs(root: &Path) -> Vec<ScannedAvsPack> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut packs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || !path.is_dir() {
            continue;
        }
        let mut files = Vec::new();
        collect_avs(&path, &mut files);
        files.sort();
        if !files.is_empty() {
            packs.push(ScannedAvsPack {
                name,
                dir: path,
                files,
            });
        }
    }
    packs.sort_by(|a, b| {
        let a_bi = a.name == STARTER_PACK_NAME;
        let b_bi = b.name == STARTER_PACK_NAME;
        b_bi.cmp(&a_bi).then_with(|| a.name.cmp(&b.name))
    });
    packs
}

fn collect_avs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_avs(&path, out);
        } else if is_avs_file(&path) {
            out.push(path);
        }
    }
}

fn normalize_state(state: &mut PersistedAvsState, packs: &[ScannedAvsPack]) {
    state.favorites.retain(|p| Path::new(p).is_file());
    if state.favorites_on && state.favorites.is_empty() {
        state.favorites_on = false;
    }
    if let Some(active) = &state.active_pack {
        if !packs.iter().any(|p| &p.name == active) {
            state.active_pack = packs.first().map(|p| p.name.clone());
        }
    }
    let files = active_files(state, packs);
    let valid_cur = state
        .current_path
        .as_deref()
        .is_some_and(|cur| files.iter().any(|f| f.to_string_lossy() == cur));
    if !valid_cur {
        state.current_path = files.first().map(|f| f.to_string_lossy().into_owned());
    }
}

fn active_files(state: &PersistedAvsState, packs: &[ScannedAvsPack]) -> Vec<PathBuf> {
    if state.favorites_on {
        return state.favorites.iter().map(PathBuf::from).collect();
    }
    let Some(name) = state.active_pack.as_deref() else {
        return Vec::new();
    };
    packs
        .iter()
        .find(|p| p.name == name)
        .map_or_else(Vec::new, |p| p.files.clone())
}

fn build_vm(state: &PersistedAvsState, packs: &[ScannedAvsPack]) -> AvsStateVm {
    let fav_set: BTreeSet<&str> = state.favorites.iter().map(String::as_str).collect();
    let files = active_files(state, packs);
    let pack_vms: Vec<AvsPackVm> = packs
        .iter()
        .map(|p| AvsPackVm {
            built_in: p.name == STARTER_PACK_NAME,
            name: p.name.clone(),
            preset_count: p.files.len(),
        })
        .collect();
    let preset_vms: Vec<AvsPresetVm> = files
        .iter()
        .map(|f| {
            let path_str = f.to_string_lossy().into_owned();
            let place = place_for(f, packs);
            AvsPresetVm {
                title: preset_title(f),
                favorite: fav_set.contains(path_str.as_str()),
                place,
                path: path_str,
            }
        })
        .collect();
    let (current_name, current_place, current_favorite) =
        if let Some(cur) = state.current_path.as_deref() {
            let p = Path::new(cur);
            (preset_title(p), place_for(p, packs), fav_set.contains(cur))
        } else {
            ("Idle".to_string(), None, false)
        };
    AvsStateVm {
        active_pack: state.active_pack.clone(),
        favorites_on: state.favorites_on,
        favorite_count: state.favorites.len(),
        shuffle: state.shuffle,
        locked: state.locked,
        auto_cycle_seconds: state.auto_cycle_seconds,
        current_path: state.current_path.clone(),
        current_name,
        current_place,
        current_favorite,
        packs: pack_vms,
        presets: preset_vms,
    }
}

fn place_for(path: &Path, packs: &[ScannedAvsPack]) -> Option<String> {
    for pack in packs {
        if let Ok(rel) = path.strip_prefix(&pack.dir) {
            if let Some(parent) = rel.parent().filter(|p| !p.as_os_str().is_empty()) {
                return Some(format!("{}/{}", pack.name, parent.to_string_lossy()));
            }
            return Some(pack.name.clone());
        }
    }
    None
}

fn preset_title(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Preset")
        .replace('_', " ")
        .trim()
        .to_string()
}

fn is_avs_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("avs"))
}

fn is_wanted_pack_file(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        matches!(
            e.to_ascii_lowercase().as_str(),
            "avs" | "bmp" | "png" | "jpg" | "jpeg" | "gif"
        )
    })
}

fn sanitize_pack_name(name: &str) -> String {
    let stem = name
        .strip_suffix(".zip")
        .or_else(|| name.strip_suffix(".ZIP"))
        .unwrap_or(name);
    let cleaned: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, ' ' | '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .take(MAX_PACK_NAME_LEN)
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "presets".to_string()
    } else {
        trimmed.to_string()
    }
}

fn sanitize_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, ' ' | '.' | '_' | '-' | '(' | ')') {
                c
            } else {
                '_'
            }
        })
        .take(120)
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "preset.avs".to_string()
    } else {
        trimmed.to_string()
    }
}

fn safe_relative_path(entry_name: &str) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for comp in Path::new(entry_name).components() {
        match comp {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avs_store_seeds_12_presets_and_runner_renders_non_black_frame() {
        let root = alpaca_scratch::folder("mobile-avs-store");
        let mut store = AvsStore::open(&root);
        let vm = store.state();
        assert_eq!(vm.packs.len(), 1);
        assert_eq!(vm.packs[0].name, STARTER_PACK_NAME);
        assert_eq!(vm.packs[0].preset_count, 12);
        assert_eq!(vm.presets.len(), 12);
        let first = vm.current_path.clone().expect("first preset selected");

        let mut runner = AvsRunner::new(128, 96);
        let missing = runner.load_file(Some(Path::new(&first)));
        assert!(missing.is_empty(), "missing: {missing:?}");
        let stereo = vec![0.5_f32; 1024];
        let mut lit = 0;
        for _ in 0..8 {
            let pixels = runner.render_stereo(&stereo);
            lit = lit.max(pixels.iter().filter(|&&p| p != OPAQUE).count());
        }
        assert!(
            lit > 50,
            "expected AVS mobile runner to draw pixels, got {lit}"
        );
    }
}
