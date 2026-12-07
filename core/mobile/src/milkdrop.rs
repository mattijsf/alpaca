// SPDX-License-Identifier: GPL-3.0-or-later

//! Cross-platform Milkdrop preset library, favorites, and playback state for mobile shells.
//!
//! Stores built-in and user-imported `.milk` preset packs under `<data_dir>/milkdrop/` and
//! persists active source, favorites, shuffle, lock, and auto-cycle settings in
//! `<data_dir>/milkdrop/state.json`.

use std::collections::BTreeSet;
use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

const STARTER_PACK_NAME: &str = "Alpaca Starter";
const STARTER_PACK_VERSION: u32 = 1;
const IMPORTED_PACK_NAME: &str = "Imported";
const MAX_PACK_NAME_LEN: usize = 64;
const DEFAULT_CYCLE_SECONDS: u32 = 25;

/// One installed preset pack on disk.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MilkdropPackVm {
    /// Display and directory name of the pack.
    pub name: String,
    /// Number of `.milk` presets in this pack.
    pub preset_count: usize,
    /// Texture search directories inside this pack for Milkdrop shaders.
    pub texture_dirs: Vec<String>,
    /// Whether this is the built-in starter pack.
    pub built_in: bool,
}

/// One `.milk` preset row in the active source listing.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MilkdropPresetVm {
    /// Absolute filesystem path to the `.milk` file.
    pub path: String,
    /// Cleaned display title derived from the filename.
    pub title: String,
    /// Relative folder/pack path shown under the title.
    pub place: Option<String>,
    /// Whether this preset is starred in favorites.
    pub favorite: bool,
}

/// Complete Milkdrop visualizer UI and engine state snapshot.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MilkdropStateVm {
    /// Active pack name, or `None` for projectM's built-in Idle preset.
    pub active_pack: Option<String>,
    /// Whether the Favorites source is currently selected.
    pub favorites_on: bool,
    /// Total starred favorites across all installed packs.
    pub favorite_count: usize,
    /// Whether next-preset stepping picks randomly.
    pub shuffle: bool,
    /// Whether automatic preset cycling is paused (held on current preset).
    pub locked: bool,
    /// Seconds between automatic preset changes (`0` disables auto-cycle).
    pub auto_cycle_seconds: u32,
    /// Filesystem path of the currently active `.milk` preset, or `None` for Idle.
    pub current_path: Option<String>,
    /// Display name of the currently active preset.
    pub current_name: String,
    /// Subtitle (pack / folder) of the currently active preset.
    pub current_place: Option<String>,
    /// Whether the currently active preset is starred.
    pub current_favorite: bool,
    /// Texture search paths for the pack containing `current_path`.
    pub current_texture_dirs: Vec<String>,
    /// All installed packs on disk.
    pub packs: Vec<MilkdropPackVm>,
    /// Presets belonging to the currently active source (empty for Idle).
    pub presets: Vec<MilkdropPresetVm>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedMilkdropState {
    active_pack: Option<String>,
    favorites_on: bool,
    favorites: Vec<String>,
    shuffle: bool,
    locked: bool,
    auto_cycle_seconds: u32,
    current_path: Option<String>,
}

impl Default for PersistedMilkdropState {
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
struct ScannedPack {
    name: String,
    dir: PathBuf,
    files: Vec<PathBuf>,
    texture_dirs: Vec<PathBuf>,
    wrapper: Option<String>,
}

/// Persistent Milkdrop preset store shared across mobile platforms.
pub struct MilkdropStore {
    root: PathBuf,
    state: PersistedMilkdropState,
    rng_seed: u64,
}

impl MilkdropStore {
    /// Opens the Milkdrop store under `<data_dir>/milkdrop`, installing the built-in
    /// starter pack on first launch.
    pub fn open(data_dir: &Path) -> Self {
        let root = data_dir.join("milkdrop");
        let _ = std::fs::create_dir_all(&root);
        let first_install = install_starter_pack(&root);
        let mut state = load_state(&root);
        if first_install && state.active_pack.is_none() && !state.favorites_on {
            state.active_pack = Some(STARTER_PACK_NAME.to_string());
        }
        let mut store = Self {
            root,
            state,
            rng_seed: 0,
        };
        store.reconcile();
        store.save();
        store
    }

    /// Returns the full view-model snapshot for UI and native renderer synchronization.
    pub fn vm(&self) -> MilkdropStateVm {
        let packs = self.scan_packs();
        let fav_set: BTreeSet<&str> = self.state.favorites.iter().map(String::as_str).collect();
        let active_files = self.active_file_list(&packs);
        let presets: Vec<MilkdropPresetVm> = active_files
            .iter()
            .map(|path| {
                let path_str = path.to_string_lossy().into_owned();
                let owner = pack_holding(&packs, path);
                MilkdropPresetVm {
                    title: preset_title(path),
                    place: preset_place(path, owner, self.state.favorites_on),
                    favorite: fav_set.contains(path_str.as_str()),
                    path: path_str,
                }
            })
            .collect();

        let (current_name, current_place, current_favorite, current_texture_dirs) =
            if let Some(ref cur) = self.state.current_path {
                let p = Path::new(cur);
                let owner = pack_holding(&packs, p);
                let tex_dirs = owner
                    .map(|pk| {
                        pk.texture_dirs
                            .iter()
                            .map(|d| d.to_string_lossy().into_owned())
                            .collect()
                    })
                    .unwrap_or_default();
                (
                    preset_title(p),
                    preset_place(p, owner, true),
                    fav_set.contains(cur.as_str()),
                    tex_dirs,
                )
            } else {
                ("Built-in Idle".to_string(), None, false, Vec::new())
            };

        let pack_vms = packs
            .iter()
            .map(|pk| MilkdropPackVm {
                name: pk.name.clone(),
                preset_count: pk.files.len(),
                texture_dirs: pk
                    .texture_dirs
                    .iter()
                    .map(|d| d.to_string_lossy().into_owned())
                    .collect(),
                built_in: pk.name == STARTER_PACK_NAME,
            })
            .collect();

        MilkdropStateVm {
            active_pack: self.state.active_pack.clone(),
            favorites_on: self.state.favorites_on,
            favorite_count: self.state.favorites.len(),
            shuffle: self.state.shuffle,
            locked: self.state.locked,
            auto_cycle_seconds: self.state.auto_cycle_seconds,
            current_path: self.state.current_path.clone(),
            current_name,
            current_place,
            current_favorite,
            current_texture_dirs,
            packs: pack_vms,
            presets,
        }
    }

    /// Selects a specific `.milk` preset by path and returns the updated state.
    pub fn select_preset(&mut self, path: &str) -> MilkdropStateVm {
        let p = Path::new(path);
        if p.is_file() {
            self.state.current_path = Some(path.to_string());
            self.save();
        }
        self.vm()
    }

    /// Advances to the next preset in the active source (or a random one if shuffle is on).
    pub fn next_preset(&mut self) -> MilkdropStateVm {
        let packs = self.scan_packs();
        let files = self.active_file_list(&packs);
        if files.is_empty() {
            self.state.current_path = None;
            self.save();
            return self.vm();
        }
        let cur_idx = self
            .state
            .current_path
            .as_deref()
            .and_then(|c| files.iter().position(|p| p.to_string_lossy() == c));
        let next_idx = if self.state.shuffle && files.len() > 1 {
            let pick = self.next_rand() % (files.len() - 1);
            match cur_idx {
                Some(i) if pick >= i => pick + 1,
                _ => pick,
            }
        } else {
            match cur_idx {
                Some(i) => (i + 1) % files.len(),
                None => 0,
            }
        };
        self.state.current_path = Some(files[next_idx].to_string_lossy().into_owned());
        self.save();
        self.vm()
    }

    /// Steps back to the previous preset in the active source.
    pub fn previous_preset(&mut self) -> MilkdropStateVm {
        let packs = self.scan_packs();
        let files = self.active_file_list(&packs);
        if files.is_empty() {
            self.state.current_path = None;
            self.save();
            return self.vm();
        }
        let cur_idx = self
            .state
            .current_path
            .as_deref()
            .and_then(|c| files.iter().position(|p| p.to_string_lossy() == c));
        let prev_idx = match cur_idx {
            Some(0) | None => files.len() - 1,
            Some(i) => i - 1,
        };
        self.state.current_path = Some(files[prev_idx].to_string_lossy().into_owned());
        self.save();
        self.vm()
    }

    /// Switches the active source to `pack_name` (`None` selects the built-in Idle preset).
    pub fn select_pack(&mut self, pack_name: Option<String>) -> MilkdropStateVm {
        self.state.favorites_on = false;
        self.state.active_pack = pack_name;
        self.reconcile();
        self.save();
        self.vm()
    }

    /// Switches the active source to starred Favorites (when at least one favorite exists).
    pub fn select_favorites(&mut self) -> MilkdropStateVm {
        if !self.state.favorites.is_empty() {
            self.state.favorites_on = true;
            self.reconcile();
            self.save();
        }
        self.vm()
    }

    /// Stars or unstars the preset at `path`.
    pub fn toggle_favorite(&mut self, path: &str) -> MilkdropStateVm {
        if let Some(pos) = self.state.favorites.iter().position(|p| p == path) {
            self.state.favorites.remove(pos);
        } else if Path::new(path).is_file() {
            self.state.favorites.push(path.to_string());
            self.state
                .favorites
                .sort_by(|a, b| preset_title(Path::new(a)).cmp(&preset_title(Path::new(b))));
        }
        if self.state.favorites.is_empty() && self.state.favorites_on {
            self.state.favorites_on = false;
        }
        self.reconcile();
        self.save();
        self.vm()
    }

    /// Toggles shuffle mode.
    pub fn set_shuffle(&mut self, on: bool) -> MilkdropStateVm {
        self.state.shuffle = on;
        self.save();
        self.vm()
    }

    /// Locks or unlocks preset auto-cycling.
    pub fn set_locked(&mut self, locked: bool) -> MilkdropStateVm {
        self.state.locked = locked;
        self.save();
        self.vm()
    }

    /// Sets automatic preset cycle duration in seconds (`0` disables auto-cycling).
    pub fn set_auto_cycle_seconds(&mut self, seconds: u32) -> MilkdropStateVm {
        self.state.auto_cycle_seconds = seconds.min(600);
        self.save();
        self.vm()
    }

    /// Extracts a `.zip` archive of `.milk` presets (and optional textures) into a named pack,
    /// selects the new pack, and returns the updated state.
    ///
    /// # Errors
    /// Returns an error string if the zip is invalid or contains no `.milk` files.
    pub fn import_zip(&mut self, name: &str, bytes: &[u8]) -> Result<MilkdropStateVm, String> {
        let clean = sanitize_pack_name(name);
        let dir = self.root.join(&clean);
        let staging = self.root.join(format!(".staging-{clean}"));
        let _ = std::fs::remove_dir_all(&staging);
        std::fs::create_dir_all(&staging).map_err(|e| format!("create staging dir: {e}"))?;

        let cursor = Cursor::new(bytes);
        let mut archive =
            zip::ZipArchive::new(cursor).map_err(|e| format!("invalid preset zip: {e}"))?;
        let mut milk_written = 0usize;

        for idx in 0..archive.len() {
            let mut entry = archive
                .by_index(idx)
                .map_err(|e| format!("read zip entry: {e}"))?;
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
                std::fs::create_dir_all(parent).map_err(|e| format!("mkdir: {e}"))?;
            }
            let mut buf = Vec::new();
            entry
                .read_to_end(&mut buf)
                .map_err(|e| format!("extract entry: {e}"))?;
            std::fs::write(&dest, &buf).map_err(|e| format!("write entry: {e}"))?;
            if is_milk_file(&rel) {
                milk_written += 1;
            }
        }

        if milk_written == 0 {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(format!("{clean}: no .milk presets found in archive"));
        }

        let _ = std::fs::remove_dir_all(&dir);
        std::fs::rename(&staging, &dir).map_err(|e| format!("finalize pack: {e}"))?;

        self.state.favorites_on = false;
        self.state.active_pack = Some(clean);
        self.state.current_path = None;
        self.reconcile();
        self.save();
        Ok(self.vm())
    }

    /// Imports a single `.milk` file into the `"Imported"` pack and selects it immediately.
    ///
    /// # Errors
    /// Returns an error string if the filename or filesystem write fails.
    pub fn import_milk_file(
        &mut self,
        filename: &str,
        bytes: &[u8],
    ) -> Result<MilkdropStateVm, String> {
        let base = Path::new(filename)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("preset.milk");
        let safe_name = sanitize_file_name(base);
        let file_name = if safe_name.to_lowercase().ends_with(".milk") {
            safe_name
        } else {
            format!("{safe_name}.milk")
        };
        let dir = self.root.join(IMPORTED_PACK_NAME);
        std::fs::create_dir_all(&dir).map_err(|e| format!("create Imported pack: {e}"))?;
        let dest = dir.join(file_name);
        std::fs::write(&dest, bytes).map_err(|e| format!("write preset: {e}"))?;

        self.state.favorites_on = false;
        self.state.active_pack = Some(IMPORTED_PACK_NAME.to_string());
        self.state.current_path = Some(dest.to_string_lossy().into_owned());
        self.reconcile();
        self.save();
        Ok(self.vm())
    }

    /// Deletes an installed pack by name and returns the updated state.
    pub fn delete_pack(&mut self, name: &str) -> MilkdropStateVm {
        let clean = sanitize_pack_name(name);
        let dir = self.root.join(&clean);
        if dir.is_dir() {
            let _ = std::fs::remove_dir_all(&dir);
        }
        if self.state.active_pack.as_deref() == Some(&clean) {
            self.state.active_pack = None;
        }
        self.reconcile();
        self.save();
        self.vm()
    }

    fn scan_packs(&self) -> Vec<ScannedPack> {
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return Vec::new();
        };
        let mut packs = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || !path.is_dir() {
                continue;
            }
            if let Some(scanned) = inspect_pack(&name, &path) {
                packs.push(scanned);
            }
        }
        packs.sort_by_key(|a| a.name.to_lowercase());
        packs
    }

    fn active_file_list(&self, packs: &[ScannedPack]) -> Vec<PathBuf> {
        if self.state.favorites_on {
            return self
                .state
                .favorites
                .iter()
                .map(PathBuf::from)
                .filter(|p| p.is_file())
                .collect();
        }
        match self.state.active_pack.as_deref() {
            None => Vec::new(),
            Some(pack_name) => packs
                .iter()
                .find(|p| p.name == pack_name)
                .map(|p| p.files.clone())
                .unwrap_or_default(),
        }
    }

    fn reconcile(&mut self) {
        self.state.favorites.retain(|p| Path::new(p).is_file());
        if self.state.favorites_on && self.state.favorites.is_empty() {
            self.state.favorites_on = false;
        }
        let packs = self.scan_packs();
        if let Some(ref pack_name) = self.state.active_pack {
            if !packs.iter().any(|p| &p.name == pack_name) {
                self.state.active_pack = None;
            }
        }
        let files = self.active_file_list(&packs);
        if files.is_empty() {
            self.state.current_path = None;
        } else {
            let valid = self
                .state
                .current_path
                .as_deref()
                .is_some_and(|c| files.iter().any(|f| f.to_string_lossy() == c));
            if !valid {
                self.state.current_path = Some(files[0].to_string_lossy().into_owned());
            }
        }
    }

    fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(&self.state) {
            let _ = std::fs::write(self.root.join("state.json"), json);
        }
    }

    fn next_rand(&mut self) -> usize {
        if self.rng_seed == 0 {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(1, |d| d.as_nanos() as u64);
            self.rng_seed = now | 1;
        }
        self.rng_seed ^= self.rng_seed << 13;
        self.rng_seed ^= self.rng_seed >> 7;
        self.rng_seed ^= self.rng_seed << 17;
        (self.rng_seed >> 1) as usize
    }
}

fn load_state(root: &Path) -> PersistedMilkdropState {
    std::fs::read_to_string(root.join("state.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn install_starter_pack(root: &Path) -> bool {
    let clean = sanitize_pack_name(STARTER_PACK_NAME);
    let dir = root.join(&clean);
    let stamp = root.join(format!(".{clean}-version"));
    let first = !stamp.exists();
    let current = std::fs::read_to_string(&stamp)
        .ok()
        .map(|s| s.trim().to_string());
    if !first && (current.as_deref() == Some(&STARTER_PACK_VERSION.to_string()) || !dir.exists()) {
        return false;
    }
    let _ = std::fs::remove_dir_all(&dir);
    if std::fs::create_dir_all(&dir).is_err() {
        return false;
    }
    for (file_name, content) in STARTER_PRESETS {
        let _ = std::fs::write(dir.join(file_name), content.as_bytes());
    }
    let _ = std::fs::write(&stamp, STARTER_PACK_VERSION.to_string());
    first
}

fn inspect_pack(name: &str, dir: &Path) -> Option<ScannedPack> {
    let mut files = Vec::new();
    let mut tex_dirs = BTreeSet::new();
    walk_pack(dir, &mut files, &mut tex_dirs);
    if files.is_empty() {
        return None;
    }
    tex_dirs.insert(dir.to_path_buf());
    files.sort_by(|a, b| {
        preset_title(a)
            .to_lowercase()
            .cmp(&preset_title(b).to_lowercase())
            .then_with(|| a.cmp(b))
    });

    let mut top_dirs = BTreeSet::new();
    for file in &files {
        if let Ok(rel) = file.strip_prefix(dir) {
            let mut comps = rel.components();
            if let (Some(Component::Normal(first)), Some(_second)) = (comps.next(), comps.next()) {
                top_dirs.insert(first.to_string_lossy().into_owned());
            } else {
                top_dirs.insert(String::new());
            }
        }
    }
    let wrapper = if top_dirs.len() == 1 {
        top_dirs.into_iter().next().filter(|s| !s.is_empty())
    } else {
        None
    };

    Some(ScannedPack {
        name: name.to_string(),
        dir: dir.to_path_buf(),
        files,
        texture_dirs: tex_dirs.into_iter().collect(),
        wrapper,
    })
}

fn walk_pack(dir: &Path, files: &mut Vec<PathBuf>, tex_dirs: &mut BTreeSet<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if entry
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case("textures")
            {
                tex_dirs.insert(path.clone());
            }
            walk_pack(&path, files, tex_dirs);
        } else if is_milk_file(&path) {
            files.push(path);
        }
    }
}

fn pack_holding<'a>(packs: &'a [ScannedPack], file: &Path) -> Option<&'a ScannedPack> {
    packs.iter().find(|pk| file.starts_with(&pk.dir))
}

fn preset_title(path: &Path) -> String {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Preset");
    stem.replace('_', " ").trim().to_string()
}

fn preset_place(path: &Path, pack: Option<&ScannedPack>, include_pack: bool) -> Option<String> {
    let pk = pack?;
    let rel = path.strip_prefix(&pk.dir).ok()?;
    let parent = rel.parent()?;
    let mut segments: Vec<String> = parent
        .components()
        .filter_map(|c| match c {
            Component::Normal(os) => Some(os.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    if let Some(ref wrap) = pk.wrapper {
        if segments.first().is_some_and(|first| first == wrap) {
            segments.remove(0);
        }
    }
    if include_pack {
        segments.insert(0, pk.name.clone());
    }
    if segments.is_empty() {
        None
    } else {
        Some(segments.join(" / "))
    }
}

fn sanitize_pack_name(name: &str) -> String {
    let stem = name.strip_suffix(".zip").unwrap_or(name);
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
        "preset.milk".to_string()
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

fn is_milk_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("milk"))
}

fn is_wanted_pack_file(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "milk" | "jpg" | "jpeg" | "png" | "tga" | "bmp" | "dds" | "gif"
    )
}

const STARTER_PRESETS: &[(&str, &str)] = &[
    (
        "Alpaca - Metal Vortex Bloom.milk",
        r"MILKDROP_PRESET_VERSION=201
PSVERSION=2
PSVERSION_WARP=2
PSVERSION_COMP=2
[preset00]
fRating=5.000
fGammaAdj=1.800
fDecay=0.960
fVideoEchoZoom=1.000
fVideoEchoAlpha=0.000
nVideoEchoOrientation=0
nWaveMode=0
bAdditiveWaves=1
bWaveDots=0
bWaveThick=1
bModWaveAlphaByVolume=0
bMaximizeWaveColor=1
bTexWrap=1
fWaveAlpha=0.900
fWaveScale=1.200
fWaveSmoothing=0.600
fWarpAnimSpeed=1.000
fWarpScale=1.331
fZoomExponent=1.00000
zoom=1.01500
rot=0.02000
cx=0.500
cy=0.500
warp=0.12000
sx=1.00000
sy=1.00000
wave_r=0.350
wave_g=0.850
wave_b=1.000
wave_x=0.500
wave_y=0.500
nMotionVectorsX=24.000
nMotionVectorsY=16.000
mv_l=1.200
mv_r=0.400
mv_g=0.950
mv_b=0.850
mv_a=0.450
per_frame_1=wave_r = 0.55 + 0.45 * sin(time * 0.9);
per_frame_2=wave_g = 0.55 + 0.45 * sin(time * 1.3 + 2.1);
per_frame_3=wave_b = 0.55 + 0.45 * sin(time * 1.7 + 4.2);
per_frame_4=rot = 0.025 * sin(time * 0.4) + 0.03 * (bass_att - 1.0);
per_frame_5=zoom = 1.018 + 0.025 * max(0, bass - 0.8);
per_pixel_1=zoom = zoom + 0.015 * sin(rad * 8.0 - time * 2.5);
warp_1=`shader_body
warp_2=`{
warp_3=`    float2 d = uv - 0.5;
warp_4=`    float r = length(d);
warp_5=`    float a = atan2(d.y, d.x) + 0.03 * sin(r * 10.0 - time * 1.5);
warp_6=`    float2 warped = 0.5 + float2(cos(a), sin(a)) * (r * 0.985);
warp_7=`    float3 col = tex2D(sampler_main, warped).xyz;
warp_8=`    float3 noise = tex2D(sampler_noise_lq, uv * 2.0 + float2(time * 0.05, -time * 0.03)).xyz;
warp_9=`    ret = col * 0.965 + (noise - 0.5) * 0.015;
warp_10=`}
comp_1=`shader_body
comp_2=`{
comp_3=`    float3 main_col = tex2D(sampler_main, uv).xyz;
comp_4=`    float3 glow = GetBlur1(uv) * 0.55;
comp_5=`    ret = main_col + glow;
comp_6=`    ret = pow(saturate(ret), 0.92);
comp_7=`}
",
    ),
    (
        "Alpaca - Spiral Wave Trails.milk",
        r"MILKDROP_PRESET_VERSION=201
[preset00]
fRating=5.000
fGammaAdj=1.900
fDecay=0.955
fVideoEchoZoom=1.007
fVideoEchoAlpha=0.350
nVideoEchoOrientation=1
nWaveMode=4
bAdditiveWaves=1
bWaveDots=0
bWaveThick=1
bMaximizeWaveColor=1
bTexWrap=1
fWaveAlpha=1.000
fWaveScale=1.600
fWaveSmoothing=0.500
fWarpAnimSpeed=1.000
fWarpScale=1.772
fZoomExponent=1.00000
zoom=1.03000
rot=0.04000
cx=0.500
cy=0.500
warp=0.35000
sx=1.00000
sy=1.00000
wave_r=1.000
wave_g=0.550
wave_b=0.200
wave_x=0.500
wave_y=0.500
nMotionVectorsX=32.000
nMotionVectorsY=24.000
mv_l=1.500
mv_r=1.000
mv_g=0.750
mv_b=0.300
mv_a=0.600
per_frame_1=wave_r = 0.6 + 0.4 * sin(time * 1.1);
per_frame_2=wave_g = 0.6 + 0.4 * sin(time * 0.7 + 2.0);
per_frame_3=wave_b = 0.6 + 0.4 * sin(time * 1.5 + 4.0);
per_frame_4=rot = 0.04 * cos(time * 0.35);
per_frame_5=zoom = 1.02 + 0.03 * sin(time * 0.8);
per_pixel_1=rot = rot + 0.06 * (1.0 - rad);
wavecode_0_enabled=1
wavecode_0_samples=256
wavecode_0_bDrawThick=1
wavecode_0_bAdditive=1
wavecode_0_scaling=1.00000
wavecode_0_smoothing=0.50000
wavecode_0_r=0.300
wavecode_0_g=0.950
wavecode_0_b=0.750
wavecode_0_a=1.000
wave_0_per_point1=a = sample * 6.28318 * 3.0 + time * 1.4;
wave_0_per_point2=r0 = 0.14 + 0.24 * sample + value1 * 0.12;
wave_0_per_point3=x = 0.5 + cos(a) * r0;
wave_0_per_point4=y = 0.5 + sin(a) * r0;
wave_0_per_point5=r = 0.5 + 0.5 * sin(sample * 6.28 + time);
wave_0_per_point6=g = 0.5 + 0.5 * sin(sample * 6.28 + time + 2.09);
wave_0_per_point7=b = 0.5 + 0.5 * sin(sample * 6.28 + time + 4.18);
",
    ),
    (
        "Alpaca - Lime Plasma Tunnel.milk",
        r"MILKDROP_PRESET_VERSION=201
PSVERSION=2
PSVERSION_WARP=2
PSVERSION_COMP=2
[preset00]
fRating=5.000
fGammaAdj=1.700
fDecay=0.965
nWaveMode=0
bAdditiveWaves=1
bWaveThick=1
bMaximizeWaveColor=1
bTexWrap=1
fWaveAlpha=0.950
fWaveScale=1.350
fWaveSmoothing=0.550
zoom=1.04500
rot=0.01500
cx=0.500
cy=0.500
warp=0.18000
wave_r=0.720
wave_g=0.960
wave_b=0.300
per_frame_1=zoom = 1.035 + 0.03 * max(0, bass_att - 0.85);
per_frame_2=rot = 0.025 * sin(time * 0.55);
per_frame_3=wave_r = 0.55 + 0.40 * sin(time * 0.8);
per_frame_4=wave_g = 0.85 + 0.15 * cos(time * 0.6);
per_frame_5=wave_b = 0.35 + 0.45 * sin(time * 1.2 + 1.8);
warp_1=`shader_body
warp_2=`{
warp_3=`    float2 c = uv - 0.5;
warp_4=`    float r = length(c);
warp_5=`    float2 dir = c / max(r, 0.001);
warp_6=`    float2 uv2 = uv - dir * (0.012 + 0.008 * sin(r * 16.0 - time * 3.0));
warp_7=`    float3 prev = tex2D(sampler_main, uv2).xyz;
warp_8=`    float3 tint = float3(0.95, 0.98, 0.92);
warp_9=`    ret = prev * tint * 0.96;
warp_10=`}
comp_1=`shader_body
comp_2=`{
comp_3=`    float3 c = tex2D(sampler_main, uv).xyz;
comp_4=`    float3 b = GetBlur1(uv);
comp_5=`    ret = c + b * float3(0.45, 0.70, 0.25);
comp_6=`}
",
    ),
    (
        "Alpaca - Kaleidoscope Prism.milk",
        r"MILKDROP_PRESET_VERSION=201
PSVERSION=2
PSVERSION_WARP=2
PSVERSION_COMP=2
[preset00]
fRating=5.000
fGammaAdj=1.850
fDecay=0.950
nWaveMode=2
bAdditiveWaves=1
bWaveThick=1
bMaximizeWaveColor=1
bTexWrap=1
fWaveAlpha=0.920
fWaveScale=1.400
fWaveSmoothing=0.400
zoom=1.02000
rot=0.03000
cx=0.500
cy=0.500
warp=0.22000
wave_r=0.950
wave_g=0.350
wave_b=0.850
per_frame_1=wave_r = 0.6 + 0.4 * sin(time * 1.4);
per_frame_2=wave_g = 0.5 + 0.5 * sin(time * 0.9 + 2.2);
per_frame_3=wave_b = 0.65 + 0.35 * cos(time * 1.1);
per_frame_4=rot = 0.03 * sin(time * 0.5);
warp_1=`shader_body
warp_2=`{
warp_3=`    float2 p = uv - 0.5;
warp_4=`    float a = atan2(p.y, p.x);
warp_5=`    float r = length(p);
warp_6=`    float sector = 3.14159 / 3.0;
warp_7=`    a = abs(fmod(a + 3.14159, sector) - sector * 0.5) + time * 0.15;
warp_8=`    float2 k = 0.5 + float2(cos(a), sin(a)) * (r * 0.98);
warp_9=`    ret = tex2D(sampler_main, k).xyz * 0.95;
warp_10=`}
comp_1=`shader_body
comp_2=`{
comp_3=`    float3 col = tex2D(sampler_main, uv).xyz;
comp_4=`    float3 blur = GetBlur1(uv);
comp_5=`    ret = col * 0.85 + blur * 0.75;
comp_6=`}
",
    ),
    (
        "Alpaca - Horizon Pulse Scope.milk",
        r"MILKDROP_PRESET_VERSION=201
[preset00]
fRating=4.500
fGammaAdj=1.800
fDecay=0.960
fVideoEchoZoom=1.015
fVideoEchoAlpha=0.450
nVideoEchoOrientation=2
nWaveMode=7
bAdditiveWaves=1
bWaveThick=1
bMaximizeWaveColor=1
bTexWrap=0
fWaveAlpha=1.000
fWaveScale=1.700
fWaveSmoothing=0.500
zoom=1.01000
rot=0.00000
cx=0.500
cy=0.500
dy=-0.01200
warp=0.08000
wave_r=0.250
wave_g=0.900
wave_b=1.000
nMotionVectorsX=20.000
nMotionVectorsY=14.000
mv_l=1.100
mv_r=0.200
mv_g=0.800
mv_b=1.000
mv_a=0.400
per_frame_1=dy = -0.012 - 0.008 * max(0, mid - 0.8);
per_frame_2=wave_r = 0.35 + 0.35 * sin(time * 0.6);
per_frame_3=wave_g = 0.75 + 0.25 * cos(time * 0.8);
per_frame_4=wave_b = 0.85 + 0.15 * sin(time * 0.5 + 1.2);
per_pixel_1=zoom = zoom + 0.02 * (y - 0.5);
",
    ),
    (
        "Alpaca - Solar Flare Rings.milk",
        r"MILKDROP_PRESET_VERSION=201
PSVERSION=2
PSVERSION_WARP=2
PSVERSION_COMP=2
[preset00]
fRating=5.000
fGammaAdj=1.900
fDecay=0.955
nWaveMode=0
bAdditiveWaves=1
bWaveThick=1
bMaximizeWaveColor=1
bTexWrap=1
fWaveAlpha=0.950
fWaveScale=1.450
fWaveSmoothing=0.450
zoom=1.02800
rot=-0.02200
cx=0.500
cy=0.500
warp=0.25000
wave_r=1.000
wave_g=0.650
wave_b=0.150
per_frame_1=rot = -0.025 * cos(time * 0.45);
per_frame_2=zoom = 1.022 + 0.03 * max(0, treb - 0.85);
per_frame_3=wave_r = 0.95;
per_frame_4=wave_g = 0.45 + 0.35 * sin(time * 1.1);
per_frame_5=wave_b = 0.15 + 0.30 * cos(time * 0.9);
wavecode_0_enabled=1
wavecode_0_samples=180
wavecode_0_bDrawThick=1
wavecode_0_bAdditive=1
wavecode_0_r=1.000
wavecode_0_g=0.720
wavecode_0_b=0.220
wavecode_0_a=0.950
wave_0_per_point1=a = sample * 6.28318 * 2.0 - time * 1.2;
wave_0_per_point2=rad0 = 0.22 + 0.08 * sin(sample * 18.85 + time * 2.0) + value1 * 0.14;
wave_0_per_point3=x = 0.5 + cos(a) * rad0;
wave_0_per_point4=y = 0.5 + sin(a) * rad0;
warp_1=`shader_body
warp_2=`{
warp_3=`    float2 d = uv - 0.5;
warp_4=`    float r = length(d);
warp_5=`    float2 n = tex2D(sampler_noise_lq, uv * 3.0 + float2(0.0, time * 0.08)).xy - 0.5;
warp_6=`    float2 uv2 = 0.5 + d * (0.978 + 0.01 * sin(r * 12.0 - time * 2.0)) + n * 0.008;
warp_7=`    ret = tex2D(sampler_main, uv2).xyz * 0.955;
warp_8=`}
comp_1=`shader_body
comp_2=`{
comp_3=`    float3 c = tex2D(sampler_main, uv).xyz;
comp_4=`    float3 g = GetBlur1(uv);
comp_5=`    ret = c + g * float3(0.80, 0.45, 0.18);
comp_6=`}
",
    ),
];

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut cursor);
            let options = zip::write::SimpleFileOptions::default();
            for (name, bytes) in entries {
                writer.start_file(*name, options).expect("start entry");
                writer.write_all(bytes).expect("write entry");
            }
            writer.finish().expect("finish zip");
        }
        cursor.into_inner()
    }

    #[test]
    fn installs_starter_pack_and_cycles_favorites() {
        let dir = alpaca_scratch::folder("milkdrop-starter");
        let mut store = MilkdropStore::open(&dir);
        let vm = store.vm();
        assert_eq!(vm.active_pack.as_deref(), Some(STARTER_PACK_NAME));
        assert_eq!(vm.presets.len(), STARTER_PRESETS.len());
        assert!(vm.current_path.is_some());

        let first = vm.presets[0].path.clone();
        let second = vm.presets[1].path.clone();
        assert_eq!(vm.current_path.as_deref(), Some(first.as_str()));

        let after_next = store.next_preset();
        assert_eq!(after_next.current_path.as_deref(), Some(second.as_str()));

        let after_prev = store.previous_preset();
        assert_eq!(after_prev.current_path.as_deref(), Some(first.as_str()));

        let after_star = store.toggle_favorite(&second);
        assert_eq!(after_star.favorite_count, 1);

        let fav_vm = store.select_favorites();
        assert!(fav_vm.favorites_on);
        assert_eq!(fav_vm.presets.len(), 1);
        assert_eq!(fav_vm.current_path.as_deref(), Some(second.as_str()));
    }

    #[test]
    fn imports_zip_with_zip_slip_protection_and_deletes_pack() {
        let dir = alpaca_scratch::folder("milkdrop-zip");
        let mut store = MilkdropStore::open(&dir);
        let archive = make_zip(&[
            ("pack/sub/Glow.milk", b"[preset00]\nzoom=1.01\n"),
            ("pack/textures/noise.png", b"png-bytes"),
            ("../escape.milk", b"evil"),
        ]);
        let vm = store
            .import_zip("Cream Pack.zip", &archive)
            .expect("import zip");
        assert_eq!(vm.active_pack.as_deref(), Some("Cream Pack"));
        assert_eq!(vm.presets.len(), 1);
        assert_eq!(vm.presets[0].title, "Glow");
        assert_eq!(vm.presets[0].place.as_deref(), Some("sub"));
        assert!(!dir.join("escape.milk").exists());
        assert!(!vm.current_texture_dirs.is_empty());

        let after_del = store.delete_pack("Cream Pack");
        assert!(after_del.active_pack.is_none());
        assert!(after_del.packs.iter().all(|p| p.name != "Cream Pack"));
    }
}
