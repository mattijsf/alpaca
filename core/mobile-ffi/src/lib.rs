// SPDX-License-Identifier: GPL-3.0-or-later

//! `UniFFI` foreign-function interface for Alpaca's cross-platform mobile core.
//!
//! Generates typed Kotlin (Android) and Swift (iOS) bindings from one Rust API,
//! mirroring Brioso's `brioso-ffi` pattern so thin 120 Hz GPU shells never write
//! manual JNI or C-FFI boilerplate.

#![warn(missing_docs)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use alpaca_mobile::audio_out;
use alpaca_mobile::connect::MobileConnectHub;
use alpaca_mobile::skin_host::{SkinHost, SkinQueueTrack};
use alpaca_mobile::skin_museum;
use alpaca_mobile::{Action, AlpacaMobile, MobileError};
use thiserror::Error;

uniffi::setup_scaffolding!();

/// Errors returned across the `UniFFI` boundary to Kotlin and Swift.
#[derive(Debug, Clone, Error, uniffi::Error)]
pub enum FfiError {
    /// SQLite or filesystem storage failure.
    #[error("storage error: {detail}")]
    Storage {
        /// Underlying error details.
        detail: String,
    },
    /// Built-in music source failure.
    #[error("source error: {detail}")]
    Source {
        /// Underlying error details.
        detail: String,
    },
    /// Invalid JSON payload passed across FFI.
    #[error("serialization error: {detail}")]
    Serialization {
        /// Underlying error details.
        detail: String,
    },
    /// Internal session lock was poisoned.
    #[error("internal lock poisoned")]
    LockPoisoned,
}

impl From<MobileError> for FfiError {
    fn from(err: MobileError) -> Self {
        match err {
            MobileError::Storage(detail) => Self::Storage { detail },
            MobileError::Source(detail) => Self::Source { detail },
        }
    }
}

/// Snapshot returned after every [`AlpacaMobileSession::dispatch`] call.
#[derive(Debug, Clone, uniffi::Record)]
pub struct DispatchResult {
    /// Updated `LibraryVm` serialized as JSON.
    pub library_json: String,
    /// Updated `SourcesVm` serialized as JSON.
    pub sources_json: String,
    /// Updated `SettingsVm` serialized as JSON.
    pub settings_json: String,
    /// OS side effects (`Vec<Effect>`) serialized as JSON.
    pub effects_json: String,
}

/// Host-implemented music source callback (e.g. Android companion APK pack) bridged into
/// `AlpacaMobileSession` via `UniFFI`.
#[uniffi::export(with_foreign)]
pub trait ExternalMusicSourceCallback: Send + Sync {
    /// Short source id / URI scheme (e.g. `"subsonic"`).
    fn id(&self) -> String;
    /// Display name shown in the library source switcher.
    fn name(&self) -> String;
    /// Signed-in account label, or `None` when signed out.
    fn account_name(&self) -> Option<String>;
    /// Answers a contract question (`kind`, `id`, `page`) in tab-separated contract lines.
    ///
    /// # Errors
    /// Returns [`FfiError::Source`] when the source cannot answer.
    fn ask(&self, kind: String, id: String, page: u32) -> Result<String, FfiError>;
    /// Fetches cover image bytes for a track or album id, or `None` when unavailable.
    fn picture(&self, id: String) -> Option<Vec<u8>>;
}

struct ExternalSourceAdapter {
    id: String,
    name: String,
    callback: Arc<dyn ExternalMusicSourceCallback>,
}

impl alpaca_sources::MusicSource for ExternalSourceAdapter {
    fn id(&self) -> &str {
        &self.id
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn account(&self) -> alpaca_sources::Account {
        match self.callback.account_name() {
            Some(who) if !who.is_empty() => alpaca_sources::Account::In(who),
            _ => alpaca_sources::Account::Out,
        }
    }

    fn ask(
        &self,
        question: &alpaca_sources::Question,
        page: u32,
    ) -> Result<alpaca_sources::Answer, String> {
        let (kind, about) = question.words();
        let text = self
            .callback
            .ask(kind.to_string(), about.to_string(), page)
            .map_err(|e| e.to_string())?;
        Ok(alpaca_sources::Answer::read(&text))
    }

    fn picture(&self, track: &str) -> Result<Vec<u8>, String> {
        self.callback
            .picture(track.to_string())
            .filter(|b| !b.is_empty())
            .ok_or_else(|| format!("{} has no picture of {track}", self.name))
    }
}

/// Thread-safe mobile core session held by Android (Kotlin) and iOS (Swift) shells.
#[derive(uniffi::Object)]
pub struct AlpacaMobileSession {
    inner: Mutex<AlpacaMobile>,
    connect: MobileConnectHub,
}

#[uniffi::export]
impl AlpacaMobileSession {
    /// Opens a persistent session using `data_dir` (for settings/source data) and `music_db_path`.
    ///
    /// # Errors
    /// Returns [`FfiError::Storage`] if SQLite initialization fails.
    #[uniffi::constructor]
    pub fn open(data_dir: &str, music_db_path: &str) -> Result<Self, FfiError> {
        let mobile = AlpacaMobile::open(Path::new(data_dir), Path::new(music_db_path))?;
        Ok(Self {
            inner: Mutex::new(mobile),
            connect: MobileConnectHub::new(PathBuf::from(data_dir)),
        })
    }

    /// Starts LAN Alpaca Connect discovery and HTTP handoff/remote server with `device_name`.
    pub fn start_connect(&self, device_name: &str) {
        self.connect.start(device_name);
    }

    /// Returns currently discovered LAN Alpaca peers as JSON (`Vec<ConnectPeerVm>`).
    pub fn connect_peers_json(&self) -> String {
        serde_json::to_string(&self.connect.peers()).unwrap_or_else(|_| "[]".to_string())
    }

    /// Updates the local playback snapshot advertised to LAN peers (`LocalState` JSON).
    pub fn update_connect_state_json(&self, state_json: &str) {
        self.connect.update_state_json(state_json);
    }

    /// Drains inbound handoff and remote command events as JSON (`Vec<ConnectEventVm>`).
    pub fn poll_connect_events_json(&self) -> String {
        serde_json::to_string(&self.connect.poll_events()).unwrap_or_else(|_| "[]".to_string())
    }

    /// Sends a JSON-encoded `HandoffPayload` to `peer_id`. Returns `""` on success or an error message.
    pub fn handoff_to_peer_json(&self, peer_id: &str, payload_json: &str) -> String {
        if let Ok(guard) = self.inner.lock() {
            self.connect.set_sources(guard.music_sources());
        }
        self.connect
            .handoff_json(peer_id, payload_json)
            .err()
            .unwrap_or_default()
    }

    /// Sends a remote transport/volume command to `peer_id`. Returns `""` on success or an error message.
    pub fn send_remote_command(&self, peer_id: &str, command: &str, value: i32) -> String {
        self.connect
            .send_command(peer_id, command, value)
            .err()
            .unwrap_or_default()
    }

    /// Dispatches a JSON-encoded `Action` and returns the updated view models and OS `Effect`s.
    ///
    /// # Errors
    /// Returns [`FfiError`] on malformed JSON, storage failure, or source error.
    pub fn dispatch(&self, action_json: &str) -> Result<DispatchResult, FfiError> {
        let action: Action =
            serde_json::from_str(action_json).map_err(|e| FfiError::Serialization {
                detail: e.to_string(),
            })?;
        let mut guard = self.inner.lock().map_err(|_| FfiError::LockPoisoned)?;
        let effects = guard.dispatch(action)?;
        Ok(DispatchResult {
            library_json: to_json(&guard.library_vm())?,
            sources_json: to_json(&guard.sources_vm())?,
            settings_json: to_json(&guard.settings_vm())?,
            effects_json: to_json(&effects)?,
        })
    }

    /// Updates the currently playing track location and active playback flag.
    ///
    /// # Errors
    /// Returns [`FfiError::LockPoisoned`] if the session mutex is poisoned.
    pub fn set_playing(&self, location: Option<String>, active: bool) -> Result<(), FfiError> {
        let mut guard = self.inner.lock().map_err(|_| FfiError::LockPoisoned)?;
        guard.set_playing(location, active);
        Ok(())
    }

    /// Registers or updates an externally hosted music source (such as an Android companion APK
    /// pack) in this session's library and shelf manager.
    ///
    /// # Errors
    /// Returns [`FfiError::LockPoisoned`] if the session mutex is poisoned.
    pub fn register_external_source(
        &self,
        callback: Arc<dyn ExternalMusicSourceCallback>,
    ) -> Result<bool, FfiError> {
        let adapter: Arc<dyn alpaca_sources::MusicSource> = Arc::new(ExternalSourceAdapter {
            id: callback.id(),
            name: callback.name(),
            callback,
        });
        let mut guard = self.inner.lock().map_err(|_| FfiError::LockPoisoned)?;
        Ok(guard.register_external_source(adapter))
    }

    /// Unregisters an externally hosted music source by `id`.
    ///
    /// # Errors
    /// Returns [`FfiError::LockPoisoned`] if the session mutex is poisoned.
    pub fn unregister_external_source(&self, id: &str) -> Result<bool, FfiError> {
        let mut guard = self.inner.lock().map_err(|_| FfiError::LockPoisoned)?;
        Ok(guard.unregister_external_source(id))
    }

    /// Returns the current `LibraryVm` serialized as JSON.
    ///
    /// # Errors
    /// Returns [`FfiError`] if the lock is poisoned or serialization fails.
    pub fn library_vm_json(&self) -> Result<String, FfiError> {
        let guard = self.inner.lock().map_err(|_| FfiError::LockPoisoned)?;
        to_json(&guard.library_vm())
    }

    /// Returns the current `SourcesVm` serialized as JSON.
    ///
    /// # Errors
    /// Returns [`FfiError`] if the lock is poisoned or serialization fails.
    pub fn sources_vm_json(&self) -> Result<String, FfiError> {
        let guard = self.inner.lock().map_err(|_| FfiError::LockPoisoned)?;
        to_json(&guard.sources_vm())
    }

    /// Returns the current `SettingsVm` serialized as JSON.
    ///
    /// # Errors
    /// Returns [`FfiError`] if the lock is poisoned or serialization fails.
    pub fn settings_vm_json(&self) -> Result<String, FfiError> {
        let guard = self.inner.lock().map_err(|_| FfiError::LockPoisoned)?;
        to_json(&guard.settings_vm())
    }

    /// Returns a virtualized page of `AlbumRowVm` items as JSON.
    ///
    /// # Errors
    /// Returns [`FfiError`] if the lock is poisoned or serialization fails.
    pub fn albums_page_json(&self, offset: u32, limit: u32) -> Result<String, FfiError> {
        let guard = self.inner.lock().map_err(|_| FfiError::LockPoisoned)?;
        to_json(&guard.albums_page(offset as usize, limit as usize))
    }

    /// Returns a virtualized page of `ArtistRowVm` items as JSON.
    ///
    /// # Errors
    /// Returns [`FfiError`] if the lock is poisoned or serialization fails.
    pub fn artists_page_json(&self, offset: u32, limit: u32) -> Result<String, FfiError> {
        let guard = self.inner.lock().map_err(|_| FfiError::LockPoisoned)?;
        to_json(&guard.artists_page(offset as usize, limit as usize))
    }

    /// Returns a virtualized page of `GroupRowVm` items (genres/folders) as JSON.
    ///
    /// # Errors
    /// Returns [`FfiError`] if the lock is poisoned or serialization fails.
    pub fn groups_page_json(&self, offset: u32, limit: u32) -> Result<String, FfiError> {
        let guard = self.inner.lock().map_err(|_| FfiError::LockPoisoned)?;
        to_json(&guard.groups_page(offset as usize, limit as usize))
    }

    /// Returns a virtualized page of `TrackRowVm` items as JSON.
    ///
    /// # Errors
    /// Returns [`FfiError`] if the lock is poisoned or serialization fails.
    pub fn tracks_page_json(&self, offset: u32, limit: u32) -> Result<String, FfiError> {
        let guard = self.inner.lock().map_err(|_| FfiError::LockPoisoned)?;
        to_json(&guard.tracks_page(offset as usize, limit as usize))
    }

    /// Fetches raw cover image bytes for a remote `<scheme>:<id>` track or album address.
    ///
    /// # Errors
    /// Returns [`FfiError::LockPoisoned`] if the session mutex is poisoned.
    pub fn cover_bytes(&self, location: &str) -> Result<Option<Vec<u8>>, FfiError> {
        let guard = self.inner.lock().map_err(|_| FfiError::LockPoisoned)?;
        Ok(guard.cover_bytes(location))
    }

    /// Resolves a remote `<scheme>:<id>` track address to a `SourceStreamVm` JSON payload.
    ///
    /// # Errors
    /// Returns [`FfiError`] if the lock is poisoned or serialization fails.
    pub fn resolve_stream_json(&self, location: &str) -> Result<Option<String>, FfiError> {
        let guard = self.inner.lock().map_err(|_| FfiError::LockPoisoned)?;
        guard
            .resolve_stream(location)
            .map(|s| to_json(&s))
            .transpose()
    }

    /// Syncs signed-in built-in music sources into `music-index.db`.
    ///
    /// # Errors
    /// Returns [`FfiError::Storage`] if writing to the index fails.
    pub fn sync_sources(&self) -> Result<bool, FfiError> {
        let guard = self.inner.lock().map_err(|_| FfiError::LockPoisoned)?;
        Ok(guard.sync_sources()?)
    }

    /// Syncs local audio folders (`alpaca-tags` + `alpaca-library`) together with signed-in
    /// built-in music sources into `music.db`.
    ///
    /// # Errors
    /// Returns [`FfiError::Storage`] if writing to the index fails.
    pub fn sync_library(&self, local_folders: Vec<String>) -> Result<bool, FfiError> {
        let guard = self.inner.lock().map_err(|_| FfiError::LockPoisoned)?;
        let paths: Vec<PathBuf> = local_folders
            .into_iter()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .collect();
        Ok(guard.sync_library(&paths)?)
    }

    /// Starts an asynchronous browser/PIN sign-in flow for added source `id`.
    ///
    /// # Errors
    /// Returns [`FfiError`] if the lock is poisoned or `id` is not added.
    pub fn start_source_sign_in(&self, id: &str) -> Result<(), FfiError> {
        let guard = self.inner.lock().map_err(|_| FfiError::LockPoisoned)?;
        Ok(guard.start_source_sign_in(id)?)
    }

    /// Polls the current browser/PIN sign-in flow as JSON (`SourceAuthFlowVm`).
    ///
    /// # Errors
    /// Returns [`FfiError`] if the lock is poisoned or serialization fails.
    pub fn poll_source_sign_in_json(&self) -> Result<String, FfiError> {
        let mut guard = self.inner.lock().map_err(|_| FfiError::LockPoisoned)?;
        to_json(&guard.poll_source_sign_in())
    }

    /// Cancels any active browser/PIN sign-in flow.
    pub fn cancel_source_sign_in(&self) {
        if let Ok(guard) = self.inner.lock() {
            guard.cancel_source_sign_in();
        }
    }

    /// Inspects rich metadata, lyrics, artwork slots, technical specs, and edit capabilities
    /// for `location` (local file, music source track, or radio URL) as JSON (`FileInfo`).
    ///
    /// # Errors
    /// Returns [`FfiError`] if inspection or JSON serialization fails.
    pub fn inspect_file_info_json(&self, location: &str) -> Result<String, FfiError> {
        let guard = self.inner.lock().map_err(|_| FfiError::LockPoisoned)?;
        let info = guard.inspect_file_info(location)?;
        to_json(&info)
    }

    /// Fetches raw image bytes for artwork slot `art_id` of `location`.
    ///
    /// # Errors
    /// Returns [`FfiError::LockPoisoned`] if the session mutex is poisoned.
    pub fn file_info_artwork_bytes(
        &self,
        location: &str,
        art_id: &str,
    ) -> Result<Option<Vec<u8>>, FfiError> {
        let guard = self.inner.lock().map_err(|_| FfiError::LockPoisoned)?;
        Ok(guard.file_info_artwork_bytes(location, art_id))
    }

    /// Applies a JSON-encoded `TagEdit` to `location` and returns the refreshed `FileInfo` JSON.
    ///
    /// # Errors
    /// Returns [`FfiError`] if deserialization, writing, or serialization fails.
    pub fn save_file_info_edit_json(
        &self,
        location: &str,
        edit_json: &str,
    ) -> Result<String, FfiError> {
        let edit = serde_json::from_str(edit_json).map_err(|e| FfiError::Serialization {
            detail: e.to_string(),
        })?;
        let guard = self.inner.lock().map_err(|_| FfiError::LockPoisoned)?;
        let refreshed = guard.save_file_info_edit(location, &edit)?;
        to_json(&refreshed)
    }

    /// Guesses tags from a local file's filename/folders as a JSON object (`Map<String, String>`).
    ///
    /// # Errors
    /// Returns [`FfiError::Serialization`] if serialization fails.
    pub fn guess_tags_from_filename_json(&self, location: &str) -> Result<String, FfiError> {
        to_json(&alpaca_mobile::file_info::guess_filename_tags(location))
    }

    /// Returns all supported audio tag formats and their capabilities as JSON (`Vec<FormatInfo>`).
    ///
    /// # Errors
    /// Returns [`FfiError::Serialization`] if serialization fails.
    pub fn supported_tag_formats_json(&self) -> Result<String, FfiError> {
        to_json(&alpaca_mobile::file_info::supported_formats())
    }
}

/// Inspects a local audio file at `path` directly without requiring an open session.
///
/// # Errors
/// Returns [`FfiError`] if inspection or JSON serialization fails.
#[uniffi::export]
pub fn inspect_local_file_json(path: &str) -> Result<String, FfiError> {
    let info = alpaca_mobile::file_info::inspect_location(path, &[])
        .map_err(|detail| FfiError::Source { detail })?;
    to_json(&info)
}

/// Fetches raw image bytes for artwork slot `art_id` of a local file at `path`.
#[uniffi::export]
pub fn local_file_artwork_bytes(path: &str, art_id: &str) -> Option<Vec<u8>> {
    alpaca_mobile::file_info::artwork_bytes(path, art_id, &[]).ok()
}

/// Applies a JSON-encoded `TagEdit` to a local audio file at `path` and returns refreshed JSON.
///
/// # Errors
/// Returns [`FfiError`] if deserialization, writing, or serialization fails.
#[uniffi::export]
pub fn save_local_file_edit_json(path: &str, edit_json: &str) -> Result<String, FfiError> {
    let edit = serde_json::from_str(edit_json).map_err(|e| FfiError::Serialization {
        detail: e.to_string(),
    })?;
    let refreshed = alpaca_mobile::file_info::save_edit(path, &edit, &[])
        .map_err(|detail| FfiError::Source { detail })?;
    to_json(&refreshed)
}

/// Guesses tags from a local file's filename/folders as JSON.
///
/// # Errors
/// Returns [`FfiError::Serialization`] if serialization fails.
#[uniffi::export]
pub fn guess_local_filename_tags_json(path: &str) -> Result<String, FfiError> {
    to_json(&alpaca_mobile::file_info::guess_filename_tags(path))
}

/// Returns all audio formats supported by `alpaca-tags` as JSON.
///
/// # Errors
/// Returns [`FfiError::Serialization`] if serialization fails.
#[uniffi::export]
pub fn supported_local_tag_formats_json() -> Result<String, FfiError> {
    to_json(&alpaca_mobile::file_info::supported_formats())
}

/// One rendered skin window returned by [`AlpacaSkinSession::step`].
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiSkinWindow {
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

/// Action emitted by a button or menu inside the Winamp skin.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiSkinAction {
    /// Action name (e.g. `"play"`, `"pause"`, `"open_library"`, `"MAINMENU"`).
    pub name: String,
    /// Optional parameter string.
    pub param: Option<String>,
}

/// Realtime-safe C entry point called by the iOS `AVAudioSourceNode` render thread to pull
/// interleaved stereo `f32` PCM samples from `alpaca-player` (after 10-band EQ + Lua DSP rack).
///
/// # Safety
/// `out` must point to a writable buffer of at least `sample_count` `f32` elements.
#[no_mangle]
pub unsafe extern "C" fn alpaca_mobile_audio_fill(out: *mut f32, sample_count: u32) -> u32 {
    if out.is_null() || sample_count == 0 {
        return 0;
    }
    let slice = unsafe { std::slice::from_raw_parts_mut(out, sample_count as usize) };
    audio_out::fill_pcm(slice) as u32
}

/// Drains recently rendered interleaved stereo `f32` samples into `out` for Milkdrop visualization.
///
/// # Safety
/// `out` must point to a writable buffer of at least `max_samples` `f32` elements.
#[no_mangle]
pub unsafe extern "C" fn alpaca_mobile_audio_drain_vis(out: *mut f32, max_samples: u32) -> u32 {
    if out.is_null() || max_samples == 0 {
        return 0;
    }
    let slice = unsafe { std::slice::from_raw_parts_mut(out, max_samples as usize) };
    audio_out::drain_vis_pcm(slice) as u32
}

/// C entry point invoked by `vis/metal/gl_metal.mm` (`glLinkProgram`) to translate a linked
/// `libprojectM` `(vertex_glsl, fragment_glsl)` pair into MSL + uniform reflection JSON.
///
/// Returns a heap-allocated NUL-terminated JSON string (`{"ok": CompiledProgram}` or
/// `{"err": "..."}`) that the caller must free with [`alpaca_milkdrop_free_string`].
///
/// # Safety
/// `vert_glsl` and `frag_glsl` must be valid NUL-terminated UTF-8 C strings.
#[no_mangle]
pub unsafe extern "C" fn alpaca_milkdrop_compile_glsl(
    vert_glsl: *const std::ffi::c_char,
    frag_glsl: *const std::ffi::c_char,
) -> *mut std::ffi::c_char {
    let result = if vert_glsl.is_null() || frag_glsl.is_null() {
        Err("null GLSL shader source".to_string())
    } else {
        let v = unsafe { std::ffi::CStr::from_ptr(vert_glsl) }.to_string_lossy();
        let f = unsafe { std::ffi::CStr::from_ptr(frag_glsl) }.to_string_lossy();
        alpaca_milkdrop_shader::compile_program(&v, &f)
    };
    let json = match result {
        Ok(program) => serde_json::json!({ "ok": program }).to_string(),
        Err(msg) => serde_json::json!({ "err": msg }).to_string(),
    };
    std::ffi::CString::new(json)
        .map(std::ffi::CString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

/// Frees a C string previously returned by [`alpaca_milkdrop_compile_glsl`].
///
/// # Safety
/// `ptr` must be null or a pointer returned by [`alpaca_milkdrop_compile_glsl`], freed at most once.
#[no_mangle]
pub unsafe extern "C" fn alpaca_milkdrop_free_string(ptr: *mut std::ffi::c_char) {
    if !ptr.is_null() {
        let _ = unsafe { std::ffi::CString::from_raw(ptr) };
    }
}

/// Allocates a new CPU AVS runner handle for mobile native visualizer views (`32..=384` per axis).
///
/// The caller owns the returned pointer and must free it with [`alpaca_avs_destroy`].
#[no_mangle]
pub extern "C" fn alpaca_avs_create(width: u32, height: u32) -> *mut alpaca_mobile::avs::AvsRunner {
    Box::into_raw(Box::new(alpaca_mobile::avs::AvsRunner::new(
        width as usize,
        height as usize,
    )))
}

/// Destroys an AVS runner previously created by [`alpaca_avs_create`].
///
/// # Safety
/// `handle` must be null or a valid pointer returned by [`alpaca_avs_create`], freed at most once.
#[no_mangle]
pub unsafe extern "C" fn alpaca_avs_destroy(handle: *mut alpaca_mobile::avs::AvsRunner) {
    if !handle.is_null() {
        let _ = unsafe { Box::from_raw(handle) };
    }
}

/// Resizes an AVS runner's internal framebuffer (`32..=384` per axis).
///
/// # Safety
/// `handle` must be a valid pointer returned by [`alpaca_avs_create`].
#[no_mangle]
pub unsafe extern "C" fn alpaca_avs_resize(
    handle: *mut alpaca_mobile::avs::AvsRunner,
    width: u32,
    height: u32,
) {
    if let Some(runner) = unsafe { handle.as_mut() } {
        runner.resize(width as usize, height as usize);
    }
}

/// Loads a `.avs` preset file from `path` (or the built-in Idle preset when `path` is null/empty).
/// Returns `1` when every component in the preset is supported, `0` otherwise.
///
/// # Safety
/// `handle` must be a valid pointer returned by [`alpaca_avs_create`], and `path` must be null or
/// a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn alpaca_avs_load_file(
    handle: *mut alpaca_mobile::avs::AvsRunner,
    path: *const std::ffi::c_char,
) -> i32 {
    let Some(runner) = (unsafe { handle.as_mut() }) else {
        return 0;
    };
    let loaded = if path.is_null() {
        None
    } else {
        let s = unsafe { std::ffi::CStr::from_ptr(path) }.to_string_lossy();
        if s.is_empty() {
            None
        } else {
            Some(PathBuf::from(s.into_owned()))
        }
    };
    let missing = runner.load_file(loaded.as_deref());
    i32::from(missing.is_empty())
}

/// Renders one AVS frame from interleaved stereo `f32` samples into caller-owned `out_argb`
/// (`0xAARRGGBB`). Returns the number of pixels written.
///
/// # Safety
/// `handle` must be a valid [`alpaca_avs_create`] pointer, `stereo_pcm` must be null or readable
/// for `sample_count` `f32` values, and `out_argb` must be writable for `out_len` `u32` values.
#[no_mangle]
pub unsafe extern "C" fn alpaca_avs_render_frame(
    handle: *mut alpaca_mobile::avs::AvsRunner,
    stereo_pcm: *const f32,
    sample_count: u32,
    out_argb: *mut u32,
    out_len: u32,
) -> u32 {
    let Some(runner) = (unsafe { handle.as_mut() }) else {
        return 0;
    };
    if out_argb.is_null() || out_len == 0 {
        return 0;
    }
    let pcm = if stereo_pcm.is_null() || sample_count == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(stereo_pcm, sample_count as usize) }
    };
    let pixels = runner.render_stereo(pcm);
    let copy_len = pixels.len().min(out_len as usize);
    let dst = unsafe { std::slice::from_raw_parts_mut(out_argb, copy_len) };
    dst.copy_from_slice(&pixels[..copy_len]);
    copy_len as u32
}

/// Drains live player visualization audio directly into the AVS runner and writes one `0xAARRGGBB`
/// frame into `out_argb`. Returns the number of pixels written.
///
/// # Safety
/// `handle` must be a valid [`alpaca_avs_create`] pointer and `out_argb` must be writable for
/// `out_len` `u32` values.
#[no_mangle]
pub unsafe extern "C" fn alpaca_avs_render_from_player(
    handle: *mut alpaca_mobile::avs::AvsRunner,
    out_argb: *mut u32,
    out_len: u32,
) -> u32 {
    let Some(runner) = (unsafe { handle.as_mut() }) else {
        return 0;
    };
    if out_argb.is_null() || out_len == 0 {
        return 0;
    }
    let mut pcm = [0.0_f32; 2048];
    let drained = audio_out::drain_vis_pcm(&mut pcm);
    let pixels = runner.render_stereo(&pcm[..drained]);
    let copy_len = pixels.len().min(out_len as usize);
    let dst = unsafe { std::slice::from_raw_parts_mut(out_argb, copy_len) };
    dst.copy_from_slice(&pixels[..copy_len]);
    copy_len as u32
}

/// Live playback & audio-device snapshot returned with each [`AlpacaSkinSession::step`].
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiNowPlaying {
    /// Active track location (file path or `<source>:<id>`), if any.
    pub location: Option<String>,
    /// Display title of the active track.
    pub title: String,
    /// Artist of the active track.
    pub artist: String,
    /// Elapsed position in milliseconds.
    pub position_ms: i32,
    /// Track duration in milliseconds.
    pub length_ms: i32,
    /// Playback status (`0` stopped, `1` playing, `2` paused).
    pub status: u8,
    /// Whether `alpaca-player` currently has an active audio device running.
    pub audio_running: bool,
    /// Sample rate (Hz) requested for the audio device.
    pub audio_sample_rate: u32,
}

/// Embedded surface rectangle in frame pixels.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiSkinVisArea {
    /// Left coordinate in frame pixels.
    pub x: i32,
    /// Top coordinate in frame pixels.
    pub y: i32,
    /// Width in frame pixels.
    pub width: i32,
    /// Height in frame pixels.
    pub height: i32,
}

impl From<alpaca_mobile::skin_host::SkinVisArea> for FfiSkinVisArea {
    fn from(v: alpaca_mobile::skin_host::SkinVisArea) -> Self {
        Self {
            x: v.x,
            y: v.y,
            width: v.width,
            height: v.height,
        }
    }
}

/// Frame snapshot returned by [`AlpacaSkinSession::step`].
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiSkinStep {
    /// Visible windows in bottom-to-top paint order.
    pub windows: Vec<FfiSkinWindow>,
    /// Milliseconds until the skin next needs a tick (`-1` when idle).
    pub next_due_ms: i64,
    /// Actions emitted since the last step.
    pub actions: Vec<FfiSkinAction>,
    /// Live playback and audio-output state from `alpaca-player`.
    pub now_playing: FfiNowPlaying,
    /// Embedded visualizer surface rectangle when the skin's visualizer window is open.
    pub vis_area: Option<FfiSkinVisArea>,
    /// Visible inline Media Library slot in frame pixels.
    pub library_area: Option<FfiSkinVisArea>,
    /// Visible effects rack in frame pixels.
    pub rack_area: Option<FfiSkinVisArea>,
    /// Rack accent in 0xRRGGBB, or -1 for the host default.
    pub rack_accent: i32,
}

/// Dedicated `walkit` skin engine session shared by iOS and Android shells.
#[derive(uniffi::Object)]
pub struct AlpacaSkinSession {
    data_dir: PathBuf,
    host: SkinHost,
    milkdrop: Mutex<alpaca_mobile::milkdrop::MilkdropStore>,
    avs: Mutex<alpaca_mobile::avs::AvsStore>,
}

#[uniffi::export]
impl AlpacaSkinSession {
    /// Starts a skin session using `data_dir` for bundled fallback fonts and installed skins.
    #[uniffi::constructor]
    pub fn open(data_dir: &str) -> Self {
        let dir = PathBuf::from(data_dir);
        let milkdrop = Mutex::new(alpaca_mobile::milkdrop::MilkdropStore::open(&dir));
        let avs = Mutex::new(alpaca_mobile::avs::AvsStore::open(&dir));
        Self {
            host: SkinHost::start(&dir),
            milkdrop,
            avs,
            data_dir: dir,
        }
    }

    /// Returns the persisted active skin selector ID (`"classic"`, `"modern"`, or `"installed:<md5>"`).
    pub fn active_skin_id(&self) -> String {
        skin_museum::load_active_skin_id(&self.data_dir)
    }

    /// Returns locally installed museum skins as a JSON array of `InstalledSkinVm`.
    pub fn installed_skins_json(&self) -> String {
        serde_json::to_string(&skin_museum::list_installed_skins(&self.data_dir))
            .unwrap_or_else(|_| "[]".to_string())
    }

    /// Queries the Winamp Skin Museum (browse when `query` is empty/None, search otherwise) as JSON.
    ///
    /// # Errors
    /// Returns [`FfiError::Source`] if the museum request fails.
    #[allow(clippy::needless_pass_by_value)]
    pub fn museum_page_json(
        &self,
        query: Option<String>,
        offset: u32,
        count: u32,
        shuffle_seed: Option<u32>,
    ) -> Result<String, FfiError> {
        let page = skin_museum::fetch_museum_page(query.as_deref(), offset, count, shuffle_seed)
            .map_err(|detail| FfiError::Source { detail })?;
        serde_json::to_string(&page).map_err(|e| FfiError::Serialization {
            detail: e.to_string(),
        })
    }

    /// Fetches (or returns cached) PNG screenshot bytes for a museum skin.
    ///
    /// # Errors
    /// Returns [`FfiError::Source`] if the thumbnail download fails.
    pub fn museum_thumbnail(&self, md5: &str, url: &str) -> Result<Vec<u8>, FfiError> {
        skin_museum::fetch_thumbnail(&self.data_dir, md5, url)
            .map_err(|detail| FfiError::Source { detail })
    }

    /// Downloads a museum skin archive, saves it locally, activates it, and returns its JSON record.
    ///
    /// # Errors
    /// Returns [`FfiError::Source`] if download fails or [`FfiError::Storage`] if loading fails.
    pub fn install_museum_skin(
        &self,
        md5: &str,
        filename: &str,
        download_url: &str,
    ) -> Result<String, FfiError> {
        let installed = skin_museum::install_skin(&self.data_dir, md5, filename, download_url)
            .map_err(|detail| FfiError::Source { detail })?;
        self.host
            .select_skin(&installed.id)
            .map_err(|detail| FfiError::Storage { detail })?;
        serde_json::to_string(&installed).map_err(|e| FfiError::Serialization {
            detail: e.to_string(),
        })
    }

    /// Updates the skin viewport in layout pixels.
    pub fn set_viewport(&self, width: i32, height: i32) {
        self.host.set_viewport(width, height);
    }

    /// Switches between `"classic"` and `"modern"` bundled skins.
    ///
    /// # Errors
    /// Returns [`FfiError::Storage`] if the skin archive fails to load.
    pub fn select_skin(&self, name: &str) -> Result<(), FfiError> {
        self.host
            .select_skin(name)
            .map_err(|detail| FfiError::Storage { detail })
    }

    /// Sends a primary pointer press at frame coordinates `(x, y)`.
    pub fn pointer_down(&self, x: i32, y: i32) {
        self.host.pointer_down(x, y);
    }

    /// Sends a pointer move at frame coordinates `(x, y)`.
    pub fn pointer_move(&self, x: i32, y: i32) {
        self.host.pointer_move(x, y);
    }

    /// Sends a pointer release at frame coordinates `(x, y)`.
    pub fn pointer_up(&self, x: i32, y: i32) {
        self.host.pointer_up(x, y);
    }

    /// Attaches all configured music sources from `mobile` to `alpaca-player` for streaming.
    pub fn attach_mobile_sources(&self, mobile: &AlpacaMobileSession) {
        if let Ok(guard) = mobile.inner.lock() {
            self.host.set_sources(guard.music_sources());
        }
    }

    /// Replaces the playlist from a JSON array of `SkinQueueTrack` and starts playing at `start_index`.
    pub fn play_tracks_json(&self, tracks_json: &str, start_index: u32) {
        if let Ok(tracks) = serde_json::from_str::<Vec<SkinQueueTrack>>(tracks_json) {
            self.host.play_tracks(tracks, start_index as usize);
        }
    }

    /// Appends tracks from a JSON array of `SkinQueueTrack` to the playlist.
    pub fn enqueue_tracks_json(&self, tracks_json: &str) {
        if let Ok(tracks) = serde_json::from_str::<Vec<SkinQueueTrack>>(tracks_json) {
            self.host.enqueue_tracks(tracks);
        }
    }

    /// Toggles play/pause on `alpaca-player`.
    pub fn toggle_play_pause(&self) {
        self.host.toggle_play_pause();
    }

    /// Stops playback on `alpaca-player`.
    pub fn stop(&self) {
        self.host.stop();
    }

    /// Advances to the next track.
    pub fn next_track(&self) {
        self.host.next_track();
    }

    /// Goes to the previous track.
    pub fn previous_track(&self) {
        self.host.previous_track();
    }

    /// Returns the Effects Rack view model (all 11 Lua DSP effects) as JSON.
    pub fn rack_vm_json(&self) -> String {
        serde_json::to_string(&self.host.rack_vm()).unwrap_or_else(|_| "[]".to_string())
    }

    /// Enables or disables an effect in the DSP rack.
    pub fn set_effect_on(&self, index: u32, on: bool) {
        self.host.set_effect_on(index as usize, on);
    }

    /// Updates one parameter on an effect in the DSP rack.
    pub fn set_effect_param(&self, effect_index: u32, param_index: u32, value: f32) {
        self.host
            .set_effect_param(effect_index as usize, param_index as usize, value);
    }

    /// Resets one effect in the DSP rack back to its defaults.
    pub fn reset_effect(&self, effect_index: u32) {
        self.host.reset_effect(effect_index as usize);
    }

    /// Applies a plugin preset to an effect in the DSP rack.
    pub fn apply_effect_preset(&self, effect_index: u32, preset_index: u32) {
        self.host
            .apply_effect_preset(effect_index as usize, preset_index as usize);
    }

    /// Moves an effect in the audio signal chain.
    pub fn move_effect(&self, from_index: u32, to_index: u32) {
        self.host
            .move_effect(from_index as usize, to_index as usize);
    }

    /// Saves the current settings of an effect so they can be restored later.
    pub fn remember_effect(&self, effect_index: u32) {
        self.host.remember_effect(effect_index as usize);
    }

    /// Restores previously saved settings of an effect.
    pub fn restore_effect(&self, effect_index: u32) {
        self.host.restore_effect(effect_index as usize);
    }

    /// Applies a JSON list of `[param_index, value]` updates to an effect (used for Undo).
    pub fn apply_effect_values_json(&self, effect_index: u32, values_json: &str) {
        if let Ok(values) = serde_json::from_str::<Vec<(usize, f32)>>(values_json) {
            self.host.apply_effect_values(effect_index as usize, values);
        }
    }

    /// Enables or disables the output peak limiter (-1 dBFS ceiling).
    pub fn set_limiter_on(&self, on: bool) {
        self.host.set_limiter_on(on);
    }

    /// Returns the live output peak-limiter state and gain-reduction reading as JSON.
    pub fn peak_reading_json(&self) -> String {
        serde_json::to_string(&SkinHost::peak_reading()).unwrap_or_else(|_| "{}".to_string())
    }

    /// Returns the built-in 10-band Winamp EQ presets as JSON.
    pub fn eq_presets_json(&self) -> String {
        serde_json::to_string(&SkinHost::eq_presets()).unwrap_or_else(|_| "[]".to_string())
    }

    /// Applies one of the built-in 10-band Winamp EQ presets (`None` resets to Flat).
    pub fn apply_eq_preset(&self, index: Option<u32>) {
        self.host.apply_eq_preset(index.map(|i| i as usize));
    }

    /// Returns the full EQ Presets menu state (factory, saved user, default, and auto-load) as JSON.
    pub fn eq_preset_menu_state_json(&self) -> String {
        serde_json::to_string(&self.host.eq_preset_menu_state())
            .unwrap_or_else(|_| "{}".to_string())
    }

    /// Executes an EQ preset operation (`load_user`, `load_default`, `load_auto`, `save_user`,
    /// `save_auto`, `save_default`, `delete_users`, `delete_autos`).
    pub fn eq_preset_action(&self, action: &str, payload: &str) {
        self.host.eq_preset_action(action, payload);
    }

    /// Plays an HTTP/HTTPS internet radio URL or local path immediately.
    #[allow(clippy::needless_pass_by_value)]
    pub fn play_url(&self, url: &str, title: Option<String>) {
        self.host.play_url(url, title.as_deref());
    }

    /// Executes a playlist operation (`"clear"`, `"reverse"`, `"randomize"`, `"sort_title"`,
    /// `"remove_duplicates"`, `"stop_after_current"`).
    pub fn playlist_action(&self, op: &str) {
        self.host.playlist_action(op);
    }

    /// Returns detailed metadata for the currently active track as JSON, if any.
    pub fn current_track_info_json(&self) -> Option<String> {
        let info = self.host.current_track_info()?;
        serde_json::to_string(&info).ok()
    }

    /// Enables or disables crossfade.
    pub fn set_crossfade(&self, on: bool) {
        self.host.set_crossfade(on);
    }

    /// Returns whether crossfade is enabled.
    pub fn crossfade(&self) -> bool {
        self.host.playback_flags().0
    }

    /// Returns whether "stop after current track" is enabled.
    pub fn stop_after_current(&self) -> bool {
        self.host.playback_flags().1
    }

    /// Imports a local `.wsz`/`.wal` skin file, activates it, and returns its JSON record.
    ///
    /// # Errors
    /// Returns [`FfiError::Storage`] if reading or loading the archive fails.
    pub fn import_skin_file(&self, path: &str) -> Result<String, FfiError> {
        let installed = skin_museum::import_skin_file(&self.data_dir, Path::new(path))
            .map_err(|detail| FfiError::Storage { detail })?;
        self.host
            .select_skin(&installed.id)
            .map_err(|detail| FfiError::Storage { detail })?;
        serde_json::to_string(&installed).map_err(|e| FfiError::Serialization {
            detail: e.to_string(),
        })
    }

    /// Deletes a locally installed skin by its MD5/hex ID.
    ///
    /// # Errors
    /// Returns [`FfiError::Storage`] if the ID is invalid.
    pub fn delete_installed_skin(&self, md5: &str) -> Result<(), FfiError> {
        skin_museum::delete_installed_skin(&self.data_dir, md5)
            .map_err(|detail| FfiError::Storage { detail })
    }

    /// Imports a `.lua` DSP effect plugin file into the live rack and persists it.
    ///
    /// # Errors
    /// Returns [`FfiError::Storage`] if reading or validating the Lua plugin fails.
    pub fn import_lua_plugin_file(&self, path: &str) -> Result<String, FfiError> {
        let source = std::fs::read_to_string(path).map_err(|e| FfiError::Storage {
            detail: e.to_string(),
        })?;
        self.host
            .import_lua_plugin(&source)
            .map_err(|detail| FfiError::Storage { detail })
    }

    /// Returns user-installed `.lua` DSP plugins as a JSON array of `UserPluginVm`.
    pub fn user_plugins_json(&self) -> String {
        serde_json::to_string(&self.host.user_plugins()).unwrap_or_else(|_| "[]".to_string())
    }

    /// Removes a user-installed `.lua` DSP plugin by plugin ID.
    pub fn remove_user_plugin(&self, id: &str) -> bool {
        self.host.remove_user_plugin(id)
    }

    /// Returns persisted Player display preferences as JSON (`PlayerPrefsVm`).
    pub fn player_prefs_json(&self) -> String {
        serde_json::to_string(&self.host.player_prefs()).unwrap_or_else(|_| "{}".to_string())
    }

    /// Updates and persists Player display preferences (`skin_list_font`, `row_height`, `tap_assist`).
    pub fn set_player_prefs(&self, skin_list_font: bool, row_height: &str, tap_assist: bool) {
        self.host
            .set_player_prefs(alpaca_mobile::skin_host::PlayerPrefsVm {
                skin_list_font,
                row_height: row_height.to_string(),
                tap_assist,
            });
    }

    /// Returns saved bookmarks as a JSON array of `BookmarkVm`.
    pub fn bookmarks_json(&self) -> String {
        serde_json::to_string(&skin_museum::list_bookmarks(&self.data_dir))
            .unwrap_or_else(|_| "[]".to_string())
    }

    /// Adds or updates a bookmark and returns the updated JSON array.
    pub fn add_bookmark(&self, title: &str, location: &str) -> String {
        serde_json::to_string(&skin_museum::add_bookmark(&self.data_dir, title, location))
            .unwrap_or_else(|_| "[]".to_string())
    }

    /// Removes a bookmark by location and returns the updated JSON array.
    pub fn remove_bookmark(&self, location: &str) -> String {
        serde_json::to_string(&skin_museum::remove_bookmark(&self.data_dir, location))
            .unwrap_or_else(|_| "[]".to_string())
    }

    /// Returns the live Winamp menu & window state as JSON (`SkinMenuStateVm`).
    pub fn menu_state_json(&self) -> String {
        serde_json::to_string(&self.host.menu_state()).unwrap_or_else(|_| "{}".to_string())
    }

    /// Toggles a classic skin window (`"pledit"` or `"equalizer"`).
    pub fn toggle_window(&self, container: &str) {
        self.host.toggle_window(container);
    }

    /// Selects a color theme on the active modern skin.
    pub fn select_color_theme(&self, name: &str) {
        self.host.select_color_theme(name);
    }

    /// Sets whether the main clock displays remaining time (`true`) or elapsed time (`false`).
    pub fn set_time_remaining(&self, on: bool) {
        self.host.set_time_remaining(on);
    }

    /// Sets the classic visualizer mode (`"analyzer"`, `"scope"`, `"off"`).
    pub fn set_vis_mode(&self, mode: &str) {
        self.host.set_vis_mode(mode);
    }

    /// Sets repeat mode.
    pub fn set_repeat(&self, on: bool) {
        self.host.set_repeat(on);
    }

    /// Sets shuffle mode.
    pub fn set_shuffle(&self, on: bool) {
        self.host.set_shuffle(on);
    }

    /// Starts playback.
    pub fn play(&self) {
        self.host.play();
    }

    /// Pauses playback.
    pub fn pause(&self) {
        self.host.pause();
    }

    /// Seeks relative to the current position by `delta_s` seconds.
    pub fn seek_by_seconds(&self, delta_s: i32) {
        self.host.seek_by_seconds(delta_s);
    }

    /// Seeks directly to an absolute position in milliseconds.
    pub fn seek_to_ms(&self, position_ms: i32) {
        self.host.seek_to_ms(position_ms);
    }

    /// Jumps to and plays playlist index `index`.
    pub fn play_index(&self, index: u32) {
        self.host.play_index(index as usize);
    }

    /// Returns currently discovered LAN Alpaca peers as JSON (`Vec<ConnectPeerVm>`).
    pub fn connect_peers_json(&self) -> String {
        serde_json::to_string(&self.host.connect_peers()).unwrap_or_else(|_| "[]".to_string())
    }

    /// Hands off active playback (queue, position, EQ) to LAN peer `peer_id`.
    /// Returns an empty string on success or an error message on failure.
    pub fn handoff_to_peer(&self, peer_id: &str) -> String {
        self.host.handoff_to_peer(peer_id).err().unwrap_or_default()
    }

    /// Sends a remote transport/volume command (`"play"`, `"pause"`, `"toggle_play_pause"`,
    /// `"next"`, `"previous"`, `"seek_to"`, `"set_volume"`, etc.) to LAN peer `peer_id`.
    /// Returns an empty string on success or an error message on failure.
    pub fn send_remote_command(&self, peer_id: &str, command: &str, value: i32) -> String {
        self.host
            .send_remote_command(peer_id, command, value)
            .err()
            .unwrap_or_default()
    }

    /// Returns the current Milkdrop preset catalog, active preset, favorites, and settings as JSON.
    pub fn milkdrop_state_json(&self) -> String {
        let guard = self
            .milkdrop
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        serde_json::to_string(&guard.vm()).unwrap_or_else(|_| "{}".to_string())
    }

    /// Selects a `.milk` preset by filesystem path and returns the updated Milkdrop state JSON.
    pub fn milkdrop_select_preset(&self, path: &str) -> String {
        let mut guard = self
            .milkdrop
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        serde_json::to_string(&guard.select_preset(path)).unwrap_or_else(|_| "{}".to_string())
    }

    /// Advances to the next Milkdrop preset and returns the updated state JSON.
    pub fn milkdrop_next_preset(&self) -> String {
        let mut guard = self
            .milkdrop
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        serde_json::to_string(&guard.next_preset()).unwrap_or_else(|_| "{}".to_string())
    }

    /// Steps back to the previous Milkdrop preset and returns the updated state JSON.
    pub fn milkdrop_previous_preset(&self) -> String {
        let mut guard = self
            .milkdrop
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        serde_json::to_string(&guard.previous_preset()).unwrap_or_else(|_| "{}".to_string())
    }

    /// Selects a Milkdrop pack by name (`None` for Built-in Idle) and returns updated state JSON.
    #[allow(clippy::needless_pass_by_value)]
    pub fn milkdrop_select_pack(&self, pack_name: Option<String>) -> String {
        let mut guard = self
            .milkdrop
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        serde_json::to_string(&guard.select_pack(pack_name)).unwrap_or_else(|_| "{}".to_string())
    }

    /// Selects the starred Favorites Milkdrop source and returns updated state JSON.
    pub fn milkdrop_select_favorites(&self) -> String {
        let mut guard = self
            .milkdrop
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        serde_json::to_string(&guard.select_favorites()).unwrap_or_else(|_| "{}".to_string())
    }

    /// Stars or unstars a Milkdrop preset by path and returns updated state JSON.
    pub fn milkdrop_toggle_favorite(&self, path: &str) -> String {
        let mut guard = self
            .milkdrop
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        serde_json::to_string(&guard.toggle_favorite(path)).unwrap_or_else(|_| "{}".to_string())
    }

    /// Enables or disables Milkdrop preset shuffle and returns updated state JSON.
    pub fn milkdrop_set_shuffle(&self, on: bool) -> String {
        let mut guard = self
            .milkdrop
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        serde_json::to_string(&guard.set_shuffle(on)).unwrap_or_else(|_| "{}".to_string())
    }

    /// Locks or unlocks Milkdrop automatic preset cycling and returns updated state JSON.
    pub fn milkdrop_set_locked(&self, locked: bool) -> String {
        let mut guard = self
            .milkdrop
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        serde_json::to_string(&guard.set_locked(locked)).unwrap_or_else(|_| "{}".to_string())
    }

    /// Updates Milkdrop auto-cycle interval in seconds and returns updated state JSON.
    pub fn milkdrop_set_auto_cycle_seconds(&self, seconds: u32) -> String {
        let mut guard = self
            .milkdrop
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        serde_json::to_string(&guard.set_auto_cycle_seconds(seconds))
            .unwrap_or_else(|_| "{}".to_string())
    }

    /// Imports a local `.zip` preset pack or `.milk` file and returns updated Milkdrop state JSON.
    ///
    /// # Errors
    /// Returns [`FfiError::Storage`] if reading or extracting the file fails.
    pub fn milkdrop_import_file(&self, path: &str) -> Result<String, FfiError> {
        let src = Path::new(path);
        let bytes = std::fs::read(src).map_err(|e| FfiError::Storage {
            detail: e.to_string(),
        })?;
        let file_name = src
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("presets");
        let mut guard = self
            .milkdrop
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let vm = if src
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("milk"))
        {
            guard.import_milk_file(file_name, &bytes)
        } else {
            guard.import_zip(file_name, &bytes)
        }
        .map_err(|detail| FfiError::Storage { detail })?;
        serde_json::to_string(&vm).map_err(|e| FfiError::Serialization {
            detail: e.to_string(),
        })
    }

    /// Deletes an installed Milkdrop preset pack by name and returns updated state JSON.
    pub fn milkdrop_delete_pack(&self, name: &str) -> String {
        let mut guard = self
            .milkdrop
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        serde_json::to_string(&guard.delete_pack(name)).unwrap_or_else(|_| "{}".to_string())
    }

    /// Returns the current AVS preset catalog, active preset, favorites, and settings as JSON.
    pub fn avs_state_json(&self) -> String {
        self.avs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .state_json()
    }

    /// Sets the classic skin's embedded visualizer window title bar text (`"AVS"` or `"Milkdrop"`).
    pub fn set_vis_title(&self, title: &str) {
        self.host.set_vis_title(title);
    }

    /// Selects a `.avs` preset by filesystem path and returns the updated AVS state JSON.
    pub fn avs_select_preset(&self, path: &str) -> String {
        let mut guard = self
            .avs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        serde_json::to_string(&guard.select_preset(path)).unwrap_or_else(|_| "{}".to_string())
    }

    /// Advances to the next AVS preset and returns the updated AVS state JSON.
    pub fn avs_next_preset(&self) -> String {
        let mut guard = self
            .avs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        serde_json::to_string(&guard.next_preset()).unwrap_or_else(|_| "{}".to_string())
    }

    /// Steps back to the previous AVS preset and returns the updated AVS state JSON.
    pub fn avs_previous_preset(&self) -> String {
        let mut guard = self
            .avs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        serde_json::to_string(&guard.previous_preset()).unwrap_or_else(|_| "{}".to_string())
    }

    /// Selects an AVS pack by name (`None` for Built-in Idle) and returns updated state JSON.
    pub fn avs_select_pack(&self, pack_name: Option<String>) -> String {
        let mut guard = self
            .avs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        serde_json::to_string(&guard.select_pack(pack_name)).unwrap_or_else(|_| "{}".to_string())
    }

    /// Selects the starred Favorites AVS source and returns updated state JSON.
    pub fn avs_select_favorites(&self) -> String {
        let mut guard = self
            .avs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        serde_json::to_string(&guard.select_favorites()).unwrap_or_else(|_| "{}".to_string())
    }

    /// Stars or unstars an AVS preset by path and returns updated state JSON.
    pub fn avs_toggle_favorite(&self, path: &str) -> String {
        let mut guard = self
            .avs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        serde_json::to_string(&guard.toggle_favorite(path)).unwrap_or_else(|_| "{}".to_string())
    }

    /// Enables or disables AVS preset shuffle and returns updated state JSON.
    pub fn avs_set_shuffle(&self, on: bool) -> String {
        let mut guard = self
            .avs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        serde_json::to_string(&guard.set_shuffle(on)).unwrap_or_else(|_| "{}".to_string())
    }

    /// Locks or unlocks AVS automatic preset cycling and returns updated state JSON.
    pub fn avs_set_locked(&self, locked: bool) -> String {
        let mut guard = self
            .avs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        serde_json::to_string(&guard.set_locked(locked)).unwrap_or_else(|_| "{}".to_string())
    }

    /// Updates AVS auto-cycle interval in seconds and returns updated state JSON.
    pub fn avs_set_auto_cycle_seconds(&self, seconds: u32) -> String {
        let mut guard = self
            .avs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        serde_json::to_string(&guard.set_auto_cycle_seconds(seconds))
            .unwrap_or_else(|_| "{}".to_string())
    }

    /// Imports a local `.zip` AVS preset pack or `.avs` file and returns updated AVS state JSON.
    ///
    /// # Errors
    /// Returns [`FfiError::Storage`] when reading or extracting the file fails.
    pub fn avs_import_file(&self, path: &str) -> Result<String, FfiError> {
        let src = Path::new(path);
        let bytes = std::fs::read(src).map_err(|e| FfiError::Storage {
            detail: format!("Failed to read preset file: {e}"),
        })?;
        let file_name = src
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("presets.avs");
        let mut guard = self
            .avs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let vm = guard
            .import_bytes(file_name, &bytes)
            .map_err(|detail| FfiError::Storage { detail })?;
        serde_json::to_string(&vm).map_err(|e| FfiError::Serialization {
            detail: e.to_string(),
        })
    }

    /// Deletes an installed AVS preset pack by name and returns updated state JSON.
    pub fn avs_delete_pack(&self, name: &str) -> String {
        let mut guard = self
            .avs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        serde_json::to_string(&guard.delete_pack(name)).unwrap_or_else(|_| "{}".to_string())
    }

    /// Steps the skin engine and returns visible windows (only sending BGRA bytes when generation changed).
    pub fn step(&self, known_ids: Vec<u32>, known_generations: Vec<u64>) -> FfiSkinStep {
        let known: HashMap<u32, u64> = known_ids.into_iter().zip(known_generations).collect();
        let res = self.host.step(known);
        FfiSkinStep {
            windows: res
                .windows
                .into_iter()
                .map(|w| FfiSkinWindow {
                    id: w.id,
                    x: w.x,
                    y: w.y,
                    width: w.width,
                    height: w.height,
                    generation: w.generation,
                    bgra: w.bgra,
                })
                .collect(),
            next_due_ms: res.next_due_ms,
            actions: res
                .actions
                .into_iter()
                .map(|a| FfiSkinAction {
                    name: a.name,
                    param: a.param,
                })
                .collect(),
            now_playing: FfiNowPlaying {
                location: res.now_playing.location,
                title: res.now_playing.title,
                artist: res.now_playing.artist,
                position_ms: res.now_playing.position_ms,
                length_ms: res.now_playing.length_ms,
                status: res.now_playing.status,
                audio_running: res.now_playing.audio_running,
                audio_sample_rate: res.now_playing.audio_sample_rate,
            },
            library_area: res.library_area.map(Into::into),
            rack_area: res.rack_area.map(Into::into),
            rack_accent: res.rack_accent,
            vis_area: res.vis_area.map(Into::into),
        }
    }

    /// Polls playback and audio-engine state without stepping the skin or allocating BGRA buffers.
    pub fn poll_now_playing(&self) -> FfiNowPlaying {
        let np = self.host.poll_now_playing();
        FfiNowPlaying {
            location: np.location,
            title: np.title,
            artist: np.artist,
            position_ms: np.position_ms,
            length_ms: np.length_ms,
            status: np.status,
            audio_running: np.audio_running,
            audio_sample_rate: np.audio_sample_rate,
        }
    }

    /// Loads an `.m3u`, `.m3u8`, or `.pls` playlist file and starts playing from track 0.
    ///
    /// # Errors
    /// Returns [`FfiError::Source`] if the playlist file cannot be read.
    pub fn load_playlist_file(&self, path: &str) -> Result<u32, FfiError> {
        let added = self
            .host
            .load_playlist_file(Path::new(path))
            .map_err(|detail| FfiError::Source { detail })?;
        Ok(u32::try_from(added).unwrap_or(u32::MAX))
    }

    /// Saves the active playlist as an `.m3u8` file at `path`.
    ///
    /// # Errors
    /// Returns [`FfiError::Storage`] if writing the file fails.
    pub fn save_playlist_file(&self, path: &str) -> Result<(), FfiError> {
        self.host
            .save_playlist_file(Path::new(path))
            .map_err(|detail| FfiError::Storage { detail })
    }

    /// Returns the active playlist entries serialized as JSON (`Vec<PlaylistEntryVm>`).
    pub fn playlist_entries_json(&self) -> String {
        serde_json::to_string(&self.host.playlist_entries()).unwrap_or_else(|_| "[]".to_string())
    }
}

fn to_json<T: serde::Serialize>(value: &T) -> Result<String, FfiError> {
    serde_json::to_string(value).map_err(|e| FfiError::Serialization {
        detail: e.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use alpaca_library::scan::{self, Job};
    use alpaca_library::{Catalog, Index, Read};
    use alpaca_mobile::vm::{AlbumRowVm, LibraryVm, TrackRowVm};
    use alpaca_mobile::{Action, Effect};
    use std::sync::atomic::AtomicBool;

    #[test]
    fn ffi_session_dispatches_and_pages() {
        let dir = alpaca_scratch::folder("mobile-ffi-session");
        let db = dir.join("music-index.db");
        let index = Index::open(&db).expect("open index");
        let stop = AtomicBool::new(false);
        let catalogs = vec![Catalog {
            key: "phone".into(),
            name: "phone".into(),
            place: "content://media/".into(),
            stamp: "1".into(),
        }];
        let page = |catalog: &Catalog, page: u32| {
            if page == 0 && catalog.key == "phone" {
                Some((
                    vec![(
                        "1".into(),
                        Read {
                            title: "Opening".into(),
                            artist: "Boards".into(),
                            album: "Campfire".into(),
                            genre: "Electronic".into(),
                            year: 2005,
                            track: 1,
                            disc: 1,
                            length_ms: 180_000,
                            ..Read::default()
                        },
                    )],
                    false,
                ))
            } else {
                Some((Vec::new(), false))
            }
        };
        let job = Job {
            folders: &[],
            list: &|_| None,
            read: &|_| None,
            stop: &stop,
            catalogs: &catalogs,
            page: &page,
            artists: &scan::no_artists,
        };
        scan::scan(&index, &job, &mut |_| {}).expect("scan");
        drop(index);

        let session = AlpacaMobileSession::open(
            dir.to_str().expect("dir utf8"),
            db.to_str().expect("db utf8"),
        )
        .expect("open ffi session");

        let albums: Vec<AlbumRowVm> =
            serde_json::from_str(&session.albums_page_json(0, 20).expect("albums page"))
                .expect("decode albums");
        assert_eq!(albums.len(), 1);
        assert_eq!(albums[0].title, "Campfire");

        let open_action = serde_json::to_string(&Action::OpenAlbum {
            id: albums[0].id,
            title: albums[0].title.clone(),
            subtitle: albums[0].subtitle.clone(),
        })
        .expect("encode action");
        let res = session.dispatch(&open_action).expect("dispatch open album");
        let vm: LibraryVm = serde_json::from_str(&res.library_json).expect("decode library vm");
        assert!(!vm.at_root);
        assert_eq!(vm.item_count, 1);

        let tracks: Vec<TrackRowVm> =
            serde_json::from_str(&session.tracks_page_json(0, 20).expect("tracks page"))
                .expect("decode tracks");
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].title, "Opening");

        let play_action = serde_json::to_string(&Action::PlayTrack { index: 0 }).expect("encode");
        let play_res = session.dispatch(&play_action).expect("dispatch play");
        let effects: Vec<Effect> =
            serde_json::from_str(&play_res.effects_json).expect("decode effects");
        assert!(matches!(
            effects.as_slice(),
            [Effect::PlayTracks { from: 0, .. }]
        ));
    }

    #[test]
    fn file_info_local_roundtrip_over_ffi() {
        let dir = alpaca_scratch::folder("mobile-ffi-file-info");
        let wav = dir.join("03 - Boards - Skyliner.wav");
        // Write a tiny valid 16-bit mono PCM WAV (44100 Hz, 100 samples)
        let num_samples: u32 = 100;
        let data_size = num_samples * 2;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_size).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&44_100u32.to_le_bytes());
        bytes.extend_from_slice(&88_200u32.to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_size.to_le_bytes());
        bytes.resize(bytes.len() + data_size as usize, 0);
        std::fs::write(&wav, bytes).expect("write wav");

        let path_str = wav.to_str().expect("utf8 path");
        let guessed: serde_json::Value =
            serde_json::from_str(&guess_local_filename_tags_json(path_str).expect("guess json"))
                .expect("decode guess json");
        assert_eq!(guessed["track"], "3");
        assert_eq!(guessed["artist"], "Boards");
        assert_eq!(guessed["title"], "Skyliner");

        let formats: serde_json::Value =
            serde_json::from_str(&supported_local_tag_formats_json().expect("formats json"))
                .expect("decode formats json");
        assert!(formats.as_array().expect("formats array").len() >= 10);

        let inspected: serde_json::Value =
            serde_json::from_str(&inspect_local_file_json(path_str).expect("inspect"))
                .expect("decode FileInfo");
        assert!(!inspected["capabilities"]["editable_fields"]
            .as_array()
            .expect("editable_fields array")
            .is_empty());

        let png: Vec<u8> = vec![
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00,
            0x00, 0x90, 0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08,
            0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D,
            0xB0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        let edit_json = serde_json::json!({
            "fields": {
                "title": "Skyliner",
                "artist": "Boards"
            },
            "lyrics": "[00:01.00]Hello mobile",
            "artwork_ops": [{
                "op": "add",
                "role": "front_cover",
                "mime": "image/png",
                "description": "Front",
                "bytes": png
            }]
        })
        .to_string();
        let saved_json = save_local_file_edit_json(path_str, &edit_json).expect("save edit");
        let saved: serde_json::Value = serde_json::from_str(&saved_json).expect("decode saved");
        assert_eq!(saved["tags"]["title"], "Skyliner");
        assert_eq!(saved["lyrics"]["synced"].as_array().map(Vec::len), Some(1));
        let artworks = saved["artworks"].as_array().expect("artworks array");
        assert_eq!(artworks.len(), 1);

        let art_id = artworks[0]["id"].as_str().expect("art id");
        let art_bytes = local_file_artwork_bytes(path_str, art_id).expect("art");
        assert_eq!(art_bytes, png);
    }

    #[test]
    fn avs_ffi_store_and_c_abi_render_roundtrip() {
        let dir = alpaca_scratch::folder("mobile-ffi-avs");
        let skin = AlpacaSkinSession::open(dir.to_str().expect("utf-8 path"));
        let state: serde_json::Value =
            serde_json::from_str(&skin.avs_state_json()).expect("decode avs state");
        assert_eq!(state["presets"].as_array().map(Vec::len), Some(12));
        let preset_path = state["current_path"].as_str().expect("first preset path");
        let c_path = std::ffi::CString::new(preset_path).expect("c string");

        let handle = alpaca_avs_create(64, 48);
        assert!(!handle.is_null());
        let mut pixels = vec![0_u32; 64 * 48];
        let pcm = vec![0.4_f32; 1024];
        unsafe {
            assert_eq!(alpaca_avs_load_file(handle, c_path.as_ptr()), 1);
            let mut lit = 0usize;
            for _ in 0..8 {
                let written = alpaca_avs_render_frame(
                    handle,
                    pcm.as_ptr(),
                    pcm.len() as u32,
                    pixels.as_mut_ptr(),
                    pixels.len() as u32,
                );
                assert_eq!(written, 64 * 48);
                lit = lit.max(pixels.iter().filter(|&&p| p != 0xFF00_0000).count());
            }
            assert!(lit > 20, "expected AVS C-ABI render to draw pixels");
            alpaca_avs_destroy(handle);
        }
    }
}
