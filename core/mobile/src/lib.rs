// SPDX-License-Identifier: GPL-3.0-or-later

//! Unidirectional cross-platform mobile core for Alpaca (Android and iOS).
//!
//! Follows the Brioso hexagonal pattern: all Media Library navigation, filter chips,
//! source switcher deduplication, built-in music source lifecycle, and persisted settings
//! live here in Rust as a pure `Action -> (ViewModel, Vec<Effect>)` state machine.
//! Native Android (Kotlin/Compose) and iOS (Swift/Compose Multiplatform) shells stay
//! ultra-thin GPU renderers and OS-effect executors.

#![warn(missing_docs)]
#![forbid(unsafe_code)]

pub mod audio_out;
pub mod avs;
pub mod connect;
pub mod eq_presets;
pub mod file_info;
mod library;
pub mod milkdrop;
pub mod skin_host;
pub mod skin_museum;
mod sources;
mod store;
pub mod vm;

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use alpaca_library::Index;
use alpaca_shelves::Asks;
use alpaca_sources::Step;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::library::{normalize_location, Drill, LibraryState};
use crate::sources::SourceManager;
use crate::store::MobileStore;
use crate::vm::{
    AlbumRowVm, ArtistRowVm, GroupRowVm, LibraryVm, PlayTrackVm, SettingsVm, SourceAuthFlowVm,
    SourceStreamVm, SourcesVm, TrackRowVm,
};

const PATIENCE: Duration = Duration::from_millis(100);

/// Errors returned by [`AlpacaMobile`].
#[derive(Debug, Error)]
pub enum MobileError {
    /// Failed to open, read, or write local SQLite storage.
    #[error("storage error: {0}")]
    Storage(String),
    /// Built-in music source operation failed.
    #[error("source error: {0}")]
    Source(String),
}

/// Every user interaction dispatched from the thin Android or iOS shell into [`AlpacaMobile`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    /// Switch to filter chip at `index`.
    SelectChip {
        /// Chip index in [`LibraryVm::chips`].
        index: usize,
    },
    /// Filter library to a specific source key (`""` for All Sources).
    SelectSource {
        /// Source key (`""`, `"phone"`, or a source id).
        key: String,
    },
    /// Drill into an artist's albums.
    OpenArtist {
        /// Artist row id.
        id: i64,
        /// Artist display name.
        name: String,
    },
    /// Drill into an album's tracks.
    OpenAlbum {
        /// Album row id.
        id: i64,
        /// Album title.
        title: String,
        /// Album subtitle (artist · year).
        subtitle: String,
    },
    /// Drill into a genre's tracks.
    OpenGenre {
        /// Genre row id.
        id: i64,
        /// Genre name.
        name: String,
    },
    /// Drill into a folder's tracks.
    OpenFolder {
        /// Folder row id.
        id: i64,
        /// Folder name.
        name: String,
    },
    /// Drill into a remote music source playlist.
    OpenPlaylist {
        /// Music source id.
        source_key: String,
        /// Remote playlist id.
        id: String,
        /// Playlist display name.
        name: String,
    },
    /// Drill into a live-searched remote artist's albums.
    OpenRemoteArtist {
        /// Music source id.
        source_key: String,
        /// Remote artist id.
        id: String,
        /// Artist display name.
        name: String,
    },
    /// Drill into a live-searched remote album's tracks.
    OpenRemoteAlbum {
        /// Music source id.
        source_key: String,
        /// Remote album id.
        id: String,
        /// Album title.
        title: String,
        /// Album subtitle.
        subtitle: String,
    },
    /// Poll pending asynchronous `alpaca-shelves` responses (playlists and remote search).
    PollShelves,
    /// Navigate one level back; emits [`Effect::CloseLibrary`] when already at root.
    Back,
    /// Jump straight back to the root view (long-press Back).
    ToRoot,
    /// Expand or collapse the inline search bar.
    SetSearchOpen {
        /// Whether the search bar should be open.
        open: bool,
    },
    /// Update the search query string.
    SetSearchQuery {
        /// Query text.
        query: String,
    },
    /// Play all tracks in the active view starting at `index`.
    PlayTrack {
        /// Track row index in the active view.
        index: usize,
    },
    /// Play all tracks in the active view from the beginning.
    PlayAll,
    /// Enqueue the single track at `index` in the active view.
    EnqueueTrack {
        /// Track row index in the active view.
        index: usize,
    },
    /// Enqueue all tracks in the active view.
    EnqueueAll,
    /// Play all tracks of a specific album without changing navigation.
    PlayAlbum {
        /// Indexed album row id.
        id: i64,
        /// Optional remote source key for a live-searched remote album.
        #[serde(default)]
        source_key: Option<String>,
        /// Optional remote album id within `source_key`.
        #[serde(default)]
        remote_id: Option<String>,
    },
    /// Enqueue all tracks of a specific album without changing navigation.
    EnqueueAlbum {
        /// Indexed album row id.
        id: i64,
        /// Optional remote source key for a live-searched remote album.
        #[serde(default)]
        source_key: Option<String>,
        /// Optional remote album id within `source_key`.
        #[serde(default)]
        remote_id: Option<String>,
    },
    /// Play all tracks by a specific artist without changing navigation.
    PlayArtist {
        /// Indexed artist row id.
        id: i64,
        /// Optional remote source key for a live-searched remote artist.
        #[serde(default)]
        source_key: Option<String>,
        /// Optional remote artist id within `source_key`.
        #[serde(default)]
        remote_id: Option<String>,
    },
    /// Enqueue all tracks by a specific artist without changing navigation.
    EnqueueArtist {
        /// Indexed artist row id.
        id: i64,
        /// Optional remote source key for a live-searched remote artist.
        #[serde(default)]
        source_key: Option<String>,
        /// Optional remote artist id within `source_key`.
        #[serde(default)]
        remote_id: Option<String>,
    },
    /// Add a built-in music source by id.
    AddSource {
        /// Built-in source id.
        id: String,
    },
    /// Remove an added built-in music source by id.
    RemoveSource {
        /// Built-in source id.
        id: String,
    },
    /// Sign into an added built-in source with form field `(id, value)` pairs.
    SignInForm {
        /// Built-in source id.
        id: String,
        /// Form field values.
        fields: Vec<(String, String)>,
    },
    /// Sign out of an added built-in source.
    SignOut {
        /// Built-in source id.
        id: String,
    },
    /// Update a configurable setting on an added built-in source.
    SetSourceSetting {
        /// Built-in source id.
        id: String,
        /// Setting id.
        setting_id: String,
        /// New setting value.
        value: String,
    },
    /// Update a persisted app setting.
    SetSetting {
        /// Setting key (`"core_library"`, `"album_order"`, `"shuffle"`, `"repeat"`).
        key: String,
        /// Setting value.
        value: String,
    },
}

/// Side effects requested of the thin Android or iOS OS shell.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Effect {
    /// Replace the playback queue with `tracks` and start from `from`.
    PlayTracks {
        /// Tracks to queue.
        tracks: Vec<PlayTrackVm>,
        /// Zero-based starting track index.
        from: usize,
    },
    /// Append `tracks` to the playback queue.
    EnqueueTracks {
        /// Tracks to append.
        tracks: Vec<PlayTrackVm>,
    },
    /// Ask the OS shell to sync local device media (`MediaStore` / `MPMediaLibrary`) into `music-index.db`.
    SyncPhoneMedia,
    /// Close the Media Library overlay.
    CloseLibrary,
}

/// Shared state of an in-flight asynchronous browser/PIN source sign-in.
struct AuthFlowState {
    vm: SourceAuthFlowVm,
    stop: Arc<AtomicBool>,
}

impl Default for AuthFlowState {
    fn default() -> Self {
        Self {
            vm: SourceAuthFlowVm::default(),
            stop: Arc::new(AtomicBool::new(false)),
        }
    }
}

/// Unidirectional mobile core session owning library state, source lifecycle, and settings.
pub struct AlpacaMobile {
    index: Index,
    store: MobileStore,
    sources: SourceManager,
    library: LibraryState,
    asks: Asks,
    settings: SettingsVm,
    auth_flow: Arc<Mutex<AuthFlowState>>,
    last_counted_location: Option<String>,
}

impl AlpacaMobile {
    /// Opens a persistent mobile core backed by `data_dir` and `music_db_path`.
    ///
    /// # Errors
    /// Returns [`MobileError::Storage`] if SQLite initialization fails.
    pub fn open(data_dir: &Path, music_db_path: &Path) -> Result<Self, MobileError> {
        let index = Index::open(music_db_path).map_err(MobileError::Storage)?;
        let _ = index.set_patience(PATIENCE);
        let store = MobileStore::open(Some(&data_dir.join("mobile-state.db")))?;
        #[cfg(feature = "dev-music")]
        let mut sources = SourceManager::open(data_dir, &store)?;
        #[cfg(not(feature = "dev-music"))]
        let sources = SourceManager::open(data_dir, &store)?;
        #[cfg(feature = "dev-music")]
        if store.get("dev_music_seeded")?.is_none() {
            let _ = sources.add(alpaca_dev_synth::ID, &store);
            let _ = store.set("dev_music_seeded", "1");
        }
        let settings = store.load_settings()?;
        let mut mobile = Self {
            index,
            store,
            sources,
            library: LibraryState::default(),
            asks: Asks::default(),
            settings,
            auth_flow: Arc::new(Mutex::new(AuthFlowState::default())),
            last_counted_location: None,
        };
        mobile.refresh_shelves();
        Ok(mobile)
    }

    /// Opens an in-memory mobile core for fast unit tests.
    ///
    /// # Errors
    /// Returns [`MobileError::Storage`] if in-memory SQLite initialization fails.
    pub fn in_memory(data_dir: &Path, index: Index) -> Result<Self, MobileError> {
        let store = MobileStore::open(None)?;
        let sources = SourceManager::open(data_dir, &store)?;
        let settings = store.load_settings()?;
        let mut mobile = Self {
            index,
            store,
            sources,
            library: LibraryState::default(),
            asks: Asks::default(),
            settings,
            auth_flow: Arc::new(Mutex::new(AuthFlowState::default())),
            last_counted_location: None,
        };
        mobile.refresh_shelves();
        Ok(mobile)
    }

    fn refresh_shelves(&mut self) {
        let signed_in = self.sources.signed_in_entries();
        let signed_out = self.sources.signed_out_ids();
        self.library
            .refresh_shelves(&self.index, &mut self.asks, &signed_in, &signed_out);
    }

    /// Dispatches `action`, updates state/persistence, and returns any OS [`Effect`]s to execute.
    ///
    /// # Errors
    /// Returns [`MobileError`] if persistence or a built-in source call fails.
    pub fn dispatch(&mut self, action: Action) -> Result<Vec<Effect>, MobileError> {
        let mut effects = Vec::new();
        match action {
            Action::AddSource { id } => {
                self.asks.forget();
                if self.sources.add(&id, &self.store)? {
                    effects.push(Effect::SyncPhoneMedia);
                }
            }
            Action::RemoveSource { id } => {
                self.asks.forget();
                self.sources.remove(&id, &self.store)?;
                effects.push(Effect::SyncPhoneMedia);
            }
            Action::SignInForm { id, fields } => {
                self.asks.forget();
                self.sources.sign_in_form(&id, &fields)?;
                effects.push(Effect::SyncPhoneMedia);
            }
            Action::SignOut { id } => {
                self.asks.forget();
                self.sources.sign_out(&id)?;
                effects.push(Effect::SyncPhoneMedia);
            }
            Action::SetSourceSetting {
                id,
                setting_id,
                value,
            } => {
                self.sources.set_setting(&id, &setting_id, &value)?;
            }
            Action::SetSetting { key, value } => {
                self.store.set(&key, &value)?;
                self.settings = self.store.load_settings()?;
            }
            other => self.dispatch_library(other, &mut effects),
        }
        self.refresh_shelves();
        Ok(effects)
    }

    fn dispatch_library(&mut self, action: Action, effects: &mut Vec<Effect>) {
        match action {
            Action::SelectChip { index } => self.library.select_chip_index(index),
            Action::SelectSource { key } => {
                self.library.source_key = key;
                self.library.stack.clear();
            }
            Action::OpenArtist { id, name } => {
                self.library.stack.push(Drill::Artist { id, name });
            }
            Action::OpenAlbum {
                id,
                title,
                subtitle,
            } => {
                self.library.open_album(&self.index, id, title, subtitle);
            }
            Action::OpenGenre { id, name } => {
                self.library.stack.push(Drill::Genre { id, name });
            }
            Action::OpenFolder { id, name } => {
                self.library.stack.push(Drill::Folder { id, name });
            }
            Action::OpenPlaylist {
                source_key,
                id,
                name,
            } => {
                self.library.stack.push(Drill::Playlist {
                    source_key,
                    id,
                    name,
                });
            }
            Action::OpenRemoteArtist {
                source_key,
                id,
                name,
            } => {
                self.library.stack.push(Drill::RemoteArtist {
                    source_key,
                    id,
                    name,
                });
            }
            Action::OpenRemoteAlbum {
                source_key,
                id,
                title,
                subtitle,
            } => {
                self.library.stack.push(Drill::RemoteAlbum {
                    source_key,
                    id,
                    title,
                    subtitle,
                });
            }
            Action::Back => {
                if self.library.stack.pop().is_none() {
                    effects.push(Effect::CloseLibrary);
                }
            }
            Action::ToRoot => self.library.stack.clear(),
            Action::SetSearchOpen { open } => {
                self.library.search_open = open;
                if !open {
                    self.library.search_query.clear();
                }
            }
            Action::SetSearchQuery { query } => {
                if !query.is_empty() {
                    self.library.search_open = true;
                }
                self.library.search_query = query;
            }
            other => self.dispatch_playback(other, effects),
        }
    }

    fn dispatch_playback(&self, action: Action, effects: &mut Vec<Effect>) {
        match action {
            Action::PlayTrack { index } => {
                let tracks = self.library.play_tracks(&self.index, &self.sources);
                if !tracks.is_empty() {
                    let from = index.min(tracks.len() - 1);
                    effects.push(Effect::PlayTracks { tracks, from });
                }
            }
            Action::PlayAll => {
                let tracks = self.library.play_tracks(&self.index, &self.sources);
                if !tracks.is_empty() {
                    effects.push(Effect::PlayTracks { tracks, from: 0 });
                }
            }
            Action::EnqueueTrack { index } => {
                if let Some(track) = self.library.single_track(&self.index, index) {
                    effects.push(Effect::EnqueueTracks {
                        tracks: vec![track],
                    });
                }
            }
            Action::EnqueueAll => {
                let tracks = self.library.play_tracks(&self.index, &self.sources);
                if !tracks.is_empty() {
                    effects.push(Effect::EnqueueTracks { tracks });
                }
            }
            Action::PlayAlbum {
                id,
                source_key,
                remote_id,
            } => {
                self.push_scope_effect(
                    alpaca_library::Scope::Album(id),
                    source_key.as_deref(),
                    remote_id.as_deref(),
                    true,
                    effects,
                );
            }
            Action::EnqueueAlbum {
                id,
                source_key,
                remote_id,
            } => {
                self.push_scope_effect(
                    alpaca_library::Scope::Album(id),
                    source_key.as_deref(),
                    remote_id.as_deref(),
                    false,
                    effects,
                );
            }
            Action::PlayArtist {
                id,
                source_key,
                remote_id,
            } => {
                self.push_scope_effect(
                    alpaca_library::Scope::Artist(id),
                    source_key.as_deref(),
                    remote_id.as_deref(),
                    true,
                    effects,
                );
            }
            Action::EnqueueArtist {
                id,
                source_key,
                remote_id,
            } => {
                self.push_scope_effect(
                    alpaca_library::Scope::Artist(id),
                    source_key.as_deref(),
                    remote_id.as_deref(),
                    false,
                    effects,
                );
            }
            Action::PollShelves
            | Action::SelectChip { .. }
            | Action::SelectSource { .. }
            | Action::OpenArtist { .. }
            | Action::OpenAlbum { .. }
            | Action::OpenGenre { .. }
            | Action::OpenFolder { .. }
            | Action::OpenPlaylist { .. }
            | Action::OpenRemoteArtist { .. }
            | Action::OpenRemoteAlbum { .. }
            | Action::Back
            | Action::ToRoot
            | Action::SetSearchOpen { .. }
            | Action::SetSearchQuery { .. }
            | Action::AddSource { .. }
            | Action::RemoveSource { .. }
            | Action::SignInForm { .. }
            | Action::SignOut { .. }
            | Action::SetSourceSetting { .. }
            | Action::SetSetting { .. } => {}
        }
    }

    fn push_scope_effect(
        &self,
        scope: alpaca_library::Scope,
        source_key: Option<&str>,
        remote_id: Option<&str>,
        play: bool,
        effects: &mut Vec<Effect>,
    ) {
        let tracks = match (source_key, remote_id) {
            (Some(sk), Some(rid)) if !sk.is_empty() && !rid.is_empty() => {
                self.sources.group_tracks(sk, rid)
            }
            _ => self.library.scope_tracks(&self.index, scope),
        };
        if !tracks.is_empty() {
            if play {
                effects.push(Effect::PlayTracks { tracks, from: 0 });
            } else {
                effects.push(Effect::EnqueueTracks { tracks });
            }
        }
    }

    /// Updates the currently playing track highlight and equalizer animation state, and records
    /// a play in SQLite (`Most Played`, `History`, `Unplayed`) when a new track starts playing.
    pub fn set_playing(&mut self, location: Option<String>, active: bool) {
        let raw = location.filter(|s| !s.is_empty());
        let normalized = raw.as_deref().map(normalize_location);
        if active {
            if let Some(ref norm) = normalized {
                if self.last_counted_location.as_deref() != Some(norm.as_str()) {
                    let recorded = self.record_play_raw(raw.as_deref().unwrap_or(norm), norm);
                    if recorded {
                        self.last_counted_location = Some(norm.clone());
                    }
                }
            }
        } else if normalized.is_none() {
            self.last_counted_location = None;
        }
        self.library.playing_location = normalized;
        self.library.playing_active = active;
    }

    /// Explicitly records a play for `location` in the SQLite library index.
    pub fn record_play(&mut self, location: &str) -> bool {
        let norm = normalize_location(location);
        self.record_play_raw(location, &norm)
    }

    fn record_play_raw(&self, raw: &str, normalized: &str) -> bool {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(1, |d| d.as_secs() as i64);
        if self
            .index
            .played(Path::new(normalized), now)
            .unwrap_or(false)
        {
            return true;
        }
        raw != normalized && self.index.played(Path::new(raw), now).unwrap_or(false)
    }

    /// Returns the current [`LibraryVm`].
    pub fn library_vm(&self) -> LibraryVm {
        self.library.vm(&self.index)
    }

    /// Returns the current [`SourcesVm`].
    pub fn sources_vm(&self) -> SourcesVm {
        self.sources.vm()
    }

    /// Returns the current [`SettingsVm`].
    pub fn settings_vm(&self) -> SettingsVm {
        self.settings.clone()
    }

    /// Virtualized page of albums for the active library view.
    pub fn albums_page(&self, offset: usize, limit: usize) -> Vec<AlbumRowVm> {
        self.library.albums_page(&self.index, offset, limit)
    }

    /// Virtualized page of artists for the active library view.
    pub fn artists_page(&self, offset: usize, limit: usize) -> Vec<ArtistRowVm> {
        self.library.artists_page(&self.index, offset, limit)
    }

    /// Virtualized page of genres or folders for the active library view.
    pub fn groups_page(&self, offset: usize, limit: usize) -> Vec<GroupRowVm> {
        self.library.groups_page(&self.index, offset, limit)
    }

    /// Virtualized page of tracks for the active library view.
    pub fn tracks_page(&self, offset: usize, limit: usize) -> Vec<TrackRowVm> {
        self.library.tracks_page(&self.index, offset, limit)
    }

    /// Fetches raw cover image bytes for a remote `<scheme>:<id>` address.
    /// Returns cover art bytes for a track location (remote source or local audio file).
    pub fn cover_bytes(&self, location: &str) -> Option<Vec<u8>> {
        if let Some(bytes) = self.sources.cover_bytes(location) {
            return Some(bytes);
        }
        let path = Path::new(location);
        if path.is_file() {
            if let Some(pic) = alpaca_tags::picture(path) {
                if !pic.bytes.is_empty() {
                    return Some(pic.bytes);
                }
            }
            if let Some(parent) = path.parent() {
                for name in ["cover.jpg", "cover.png", "folder.jpg", "folder.png"] {
                    let candidate = parent.join(name);
                    if let Ok(bytes) = std::fs::read(candidate) {
                        if !bytes.is_empty() {
                            return Some(bytes);
                        }
                    }
                }
            }
        }
        None
    }

    /// Resolves a remote `<scheme>:<id>` track address into an HTTP stream URL and headers.
    pub fn resolve_stream(&self, location: &str) -> Option<SourceStreamVm> {
        self.sources.resolve_stream(location)
    }

    /// Returns cloned handles to all configured built-in music sources for `alpaca-player`.
    pub fn music_sources(&self) -> Vec<std::sync::Arc<dyn alpaca_sources::MusicSource>> {
        self.sources.handles()
    }

    /// Registers or updates an externally hosted music source (e.g. Android companion APK pack)
    /// so it appears in the shared library, search, shelves, and cover loader.
    pub fn register_external_source(
        &mut self,
        source: std::sync::Arc<dyn alpaca_sources::MusicSource>,
    ) -> bool {
        self.asks.forget();
        let ready = self.sources.register_external(source);
        self.refresh_shelves();
        ready
    }

    /// Unregisters an externally hosted music source by `id`.
    pub fn unregister_external_source(&mut self, id: &str) -> bool {
        self.asks.forget();
        let removed = self.sources.unregister_external(id);
        self.refresh_shelves();
        removed
    }

    /// Inspects rich metadata, artwork slots, lyrics, technical specs, and edit capabilities
    /// for `location` (local audio file, remote music source track, or radio stream).
    ///
    /// # Errors
    /// Returns [`MobileError::Source`] if inspection fails.
    pub fn inspect_file_info(&self, location: &str) -> Result<alpaca_tags::FileInfo, MobileError> {
        file_info::inspect_location(location, &self.sources.handles()).map_err(MobileError::Source)
    }

    /// Fetches raw image bytes for artwork slot `art_id` of `location`.
    pub fn file_info_artwork_bytes(&self, location: &str, art_id: &str) -> Option<Vec<u8>> {
        file_info::artwork_bytes(location, art_id, &self.sources.handles()).ok()
    }

    /// Applies `edit` to `location` (local file or editable source track) and returns the
    /// refreshed [`alpaca_tags::FileInfo`].
    ///
    /// # Errors
    /// Returns [`MobileError::Source`] if editing is unsupported or saving fails.
    pub fn save_file_info_edit(
        &self,
        location: &str,
        edit: &alpaca_tags::TagEdit,
    ) -> Result<alpaca_tags::FileInfo, MobileError> {
        file_info::save_edit(location, edit, &self.sources.handles()).map_err(MobileError::Source)
    }

    /// Syncs signed-in built-in music sources into the shared `music-index.db`.
    ///
    /// # Errors
    /// Returns [`MobileError::Storage`] if writing to the index fails.
    pub fn sync_sources(&self) -> Result<bool, MobileError> {
        self.sources.sync_into_index(&self.index, &[])
    }

    /// Syncs local audio folders (reusing `alpaca-tags` + `alpaca-library`) together with
    /// signed-in built-in music sources into the shared `music.db` index.
    ///
    /// # Errors
    /// Returns [`MobileError::Storage`] if writing to the index fails.
    pub fn sync_library(&self, local_folders: &[std::path::PathBuf]) -> Result<bool, MobileError> {
        self.sources.sync_into_index(&self.index, local_folders)
    }

    /// Starts an asynchronous browser/PIN sign-in flow for added built-in source `id`.
    ///
    /// # Errors
    /// Returns [`MobileError::Source`] if `id` is not currently added.
    pub fn start_source_sign_in(&self, id: &str) -> Result<(), MobileError> {
        let source = self
            .sources
            .source_handle(id)
            .ok_or_else(|| MobileError::Source(format!("source not added: {id}")))?;
        let stop = Arc::new(AtomicBool::new(false));
        {
            let mut guard = self
                .auth_flow
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.stop.store(true, Ordering::Relaxed);
            guard.stop = Arc::clone(&stop);
            guard.vm = SourceAuthFlowVm {
                source_id: Some(id.to_string()),
                busy: true,
                open_url: None,
                status_note: None,
                error: None,
                completed: false,
            };
        }
        let flow = Arc::clone(&self.auth_flow);
        let stop_bg = Arc::clone(&stop);
        let _ = std::thread::Builder::new()
            .name(format!("alpaca-auth-{id}"))
            .spawn(move || {
                let res = source.sign_in(&stop_bg, &mut |step| {
                    let mut guard = flow
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    if !Arc::ptr_eq(&guard.stop, &stop_bg) {
                        return;
                    }
                    match step {
                        Step::Open(url) => {
                            let lower = url.to_ascii_lowercase();
                            if lower.starts_with("https://") || lower.starts_with("http://") {
                                guard.vm.open_url = Some(url);
                            }
                        }
                        Step::Say(msg) => {
                            guard.vm.status_note = Some(msg);
                        }
                    }
                });
                let mut guard = flow
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if !Arc::ptr_eq(&guard.stop, &stop_bg) {
                    return;
                }
                guard.vm.busy = false;
                match res {
                    Ok(()) => guard.vm.completed = true,
                    Err(err) => {
                        if !stop_bg.load(Ordering::Relaxed) {
                            guard.vm.error = Some(err);
                        }
                    }
                }
            });
        Ok(())
    }

    /// Polls the current browser/PIN sign-in flow, consuming any one-shot `open_url` and
    /// refreshing cached account state when sign-in completes.
    pub fn poll_source_sign_in(&mut self) -> SourceAuthFlowVm {
        let mut snap = {
            let mut guard = self
                .auth_flow
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let out = guard.vm.clone();
            guard.vm.open_url = None;
            if guard.vm.completed {
                guard.vm.completed = false;
            }
            out
        };
        if snap.completed {
            if let Some(id) = snap.source_id.as_deref() {
                self.sources.refresh_account(id);
            }
            self.asks.forget();
            self.refresh_shelves();
            snap.error = None;
        }
        snap
    }

    /// Cancels any active browser/PIN sign-in flow.
    pub fn cancel_source_sign_in(&self) {
        let mut guard = self
            .auth_flow
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.stop.store(true, Ordering::Relaxed);
        guard.vm.busy = false;
        guard.vm.open_url = None;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use alpaca_library::scan::{self, Job};
    use alpaca_library::{Catalog, Index, Read};

    use super::*;
    use crate::vm::LibraryViewKind;

    fn sample_index(multi_source: bool) -> Index {
        let index = Index::in_memory().expect("in-memory index");
        let mut catalogs = vec![Catalog {
            key: "phone".into(),
            name: "phone".into(),
            place: "content://media/".into(),
            stamp: "1".into(),
        }];
        if multi_source {
            catalogs.push(Catalog {
                key: "remote".into(),
                name: "Home Server".into(),
                place: "remote:".into(),
                stamp: "1".into(),
            });
        }
        let stop = AtomicBool::new(false);
        let page = |catalog: &Catalog, page: u32| {
            if page > 0 {
                return Some((Vec::new(), false));
            }
            if catalog.key == "phone" {
                Some((
                    vec![
                        (
                            "1".into(),
                            Read {
                                title: "Seed".into(),
                                artist: "Apple".into(),
                                album: "Core".into(),
                                year: 1992,
                                track: 1,
                                length_ms: 185_000,
                                ..Read::default()
                            },
                        ),
                        (
                            "2".into(),
                            Read {
                                title: "Pip".into(),
                                artist: "Apple".into(),
                                album: "Core".into(),
                                year: 1992,
                                track: 2,
                                length_ms: 210_000,
                                ..Read::default()
                            },
                        ),
                    ],
                    false,
                ))
            } else {
                Some((
                    vec![(
                        "99".into(),
                        Read {
                            title: "Cloud Song".into(),
                            artist: "Sky".into(),
                            album: "Drift".into(),
                            year: 2024,
                            track: 1,
                            length_ms: 240_000,
                            ..Read::default()
                        },
                    )],
                    false,
                ))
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
        index
    }

    #[test]
    fn opens_on_albums_grid_and_hides_source_switcher_for_single_source() {
        let dir = alpaca_scratch::folder("mobile-single-source");
        let mobile = AlpacaMobile::in_memory(&dir, sample_index(false)).expect("open");
        let vm = mobile.library_vm();
        assert_eq!(vm.title, "Library");
        assert!(vm.at_root);
        assert_eq!(vm.view, LibraryViewKind::AlbumsGrid);
        assert_eq!(vm.source_switcher, None);
        assert_eq!(vm.item_count, 1);
        let albums = mobile.albums_page(0, 10);
        assert_eq!(albums.len(), 1);
        assert_eq!(albums[0].title, "Core");
        assert_eq!(albums[0].subtitle, "Apple · 1992");
    }

    #[test]
    fn multi_source_switcher_deduplicates_phone_and_filters_library() {
        let dir = alpaca_scratch::folder("mobile-multi-source");
        let mut mobile = AlpacaMobile::in_memory(&dir, sample_index(true)).expect("open");
        let vm = mobile.library_vm();
        let switcher = vm.source_switcher.expect("switcher shown for 2+ sources");
        let labels: Vec<&str> = switcher.options.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(labels, ["All Sources", "This Phone", "Home Server"]);
        assert_eq!(vm.item_count, 2);

        mobile
            .dispatch(Action::SelectSource {
                key: "remote".into(),
            })
            .expect("select remote");
        let filtered = mobile.library_vm();
        assert_eq!(filtered.item_count, 1);
        assert_eq!(mobile.albums_page(0, 10)[0].title, "Drift");
    }

    #[test]
    fn drill_in_play_back_and_settings_persistence_work() {
        let dir = alpaca_scratch::folder("mobile-flow");
        let mut mobile = AlpacaMobile::in_memory(&dir, sample_index(false)).expect("open");
        let album = mobile.albums_page(0, 10).remove(0);
        mobile
            .dispatch(Action::OpenAlbum {
                id: album.id,
                title: album.title,
                subtitle: album.subtitle,
            })
            .expect("open album");
        let vm = mobile.library_vm();
        assert!(!vm.at_root);
        assert_eq!(vm.view, LibraryViewKind::TracksList);
        assert!(vm.album_header.is_some());
        assert_eq!(vm.item_count, 2);

        let effects = mobile
            .dispatch(Action::PlayTrack { index: 1 })
            .expect("play track");
        assert_eq!(effects.len(), 1);
        match &effects[0] {
            Effect::PlayTracks { tracks, from } => {
                assert_eq!(*from, 1);
                assert_eq!(tracks.len(), 2);
                assert_eq!(tracks[1].title, "Pip");
            }
            other => panic!("unexpected effect: {other:?}"),
        }

        // Back returns to root; Back again closes library
        assert!(mobile.dispatch(Action::Back).expect("back").is_empty());
        assert!(mobile.library_vm().at_root);
        assert_eq!(
            mobile.dispatch(Action::Back).expect("back at root"),
            vec![Effect::CloseLibrary]
        );

        // Settings persist in store
        mobile
            .dispatch(Action::SetSetting {
                key: "album_order".into(),
                value: "year".into(),
            })
            .expect("set setting");
        assert_eq!(mobile.settings_vm().album_order, "year");
    }

    #[test]
    fn source_add_and_remove_lifecycle_is_party_agnostic() {
        let dir = alpaca_scratch::folder("mobile-sources");
        let mut mobile = AlpacaMobile::in_memory(&dir, sample_index(false)).expect("open");
        let initial = mobile.sources_vm();
        assert!(!initial.addable.is_empty());
        assert!(initial.added.is_empty());

        let first_id = initial.addable[0].id.clone();
        mobile
            .dispatch(Action::AddSource {
                id: first_id.clone(),
            })
            .expect("add source");
        let after_add = mobile.sources_vm();
        assert_eq!(after_add.added.len(), 1);
        assert_eq!(after_add.added[0].id, first_id);

        let effects = mobile
            .dispatch(Action::RemoveSource { id: first_id })
            .expect("remove source");
        assert_eq!(effects, vec![Effect::SyncPhoneMedia]);
        assert!(mobile.sources_vm().added.is_empty());
    }

    #[cfg(feature = "dev-music")]
    #[test]
    fn dev_music_auto_seeds_on_open_and_stays_removed_after_removal() {
        let dir = alpaca_scratch::folder("mobile-dev-music");
        let db = dir.join("music.db");
        {
            let mut mobile = AlpacaMobile::open(&dir, &db).expect("open");
            assert!(mobile
                .sources_vm()
                .added
                .iter()
                .any(|s| s.id == alpaca_dev_synth::ID
                    && s.account == crate::vm::SourceAccountVm::NoAccount));
            // Signing out of an accountless source is a no-op and keeps it ready.
            mobile
                .dispatch(Action::SignOut {
                    id: alpaca_dev_synth::ID.into(),
                })
                .expect("sign_out on accountless source");
            assert!(mobile
                .sources_vm()
                .added
                .iter()
                .any(|s| s.id == alpaca_dev_synth::ID
                    && s.account == crate::vm::SourceAccountVm::NoAccount));
            // PCM tracks resolve to a cached local WAV file URL.
            let stream = mobile
                .resolve_stream("synth:sw-midnight-freeway")
                .expect("pcm stream resolves");
            assert!(stream.url.starts_with("file://"));
            assert_eq!(stream.extension, "wav");
            assert!(mobile.sync_sources().expect("sync"));
            let albums = mobile.albums_page(0, 20);
            assert_eq!(albums.len(), 5);
            let cover = mobile
                .cover_bytes("synth:sw-midnight-freeway")
                .expect("synth cover");
            assert_eq!(&cover[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
            let cover_uri = mobile
                .cover_bytes("source:synth/sw-midnight-freeway")
                .expect("source uri cover");
            assert_eq!(cover, cover_uri);

            mobile
                .dispatch(Action::RemoveSource {
                    id: alpaca_dev_synth::ID.into(),
                })
                .expect("remove dev source");
        }
        // Reopening must respect user removal and not re-seed.
        let reopened = AlpacaMobile::open(&dir, &db).expect("reopen");
        assert!(reopened
            .sources_vm()
            .added
            .iter()
            .all(|s| s.id != alpaca_dev_synth::ID));
    }

    struct MockShelfSource;

    impl alpaca_sources::MusicSource for MockShelfSource {
        fn id(&self) -> &'static str {
            "cloud"
        }

        fn name(&self) -> &'static str {
            "Cloud Vault"
        }

        fn account(&self) -> alpaca_sources::Account {
            alpaca_sources::Account::In("Tester".into())
        }

        fn ask(
            &self,
            question: &alpaca_sources::Question,
            page: u32,
        ) -> Result<alpaca_sources::Answer, String> {
            use alpaca_sources::{Answer, Group, Kind, Question, Track};
            if page > 0 {
                return Ok(Answer::default());
            }
            match question {
                Question::Playlists => Ok(Answer {
                    groups: vec![Group {
                        id: "pl-night".into(),
                        name: "Night Drive".into(),
                        detail: "Curated mix".into(),
                        kind: Kind::Playlist,
                    }],
                    ..Answer::default()
                }),
                Question::Search(q) if q.to_lowercase().contains("nebula") => Ok(Answer {
                    groups: vec![
                        Group {
                            id: "art-nebula".into(),
                            name: "Nebula Echo".into(),
                            kind: Kind::Artist,
                            ..Group::default()
                        },
                        Group {
                            id: "alb-nebula".into(),
                            name: "Nebula Horizon".into(),
                            detail: "Nebula Echo".into(),
                            kind: Kind::Album,
                        },
                    ],
                    tracks: vec![Track {
                        id: "tr-nebula-1".into(),
                        title: "Nebula Drift".into(),
                        artist: "Nebula Echo".into(),
                        album: "Nebula Horizon".into(),
                        length_ms: 222_000,
                        ..Track::default()
                    }],
                    ..Answer::default()
                }),
                Question::Albums(id) if id == "art-nebula" => Ok(Answer {
                    groups: vec![Group {
                        id: "alb-nebula".into(),
                        name: "Nebula Horizon".into(),
                        kind: Kind::Album,
                        ..Group::default()
                    }],
                    ..Answer::default()
                }),
                Question::Tracks(id) if id == "pl-night" || id == "alb-nebula" => Ok(Answer {
                    tracks: vec![Track {
                        id: "tr-nebula-1".into(),
                        title: "Nebula Drift".into(),
                        artist: "Nebula Echo".into(),
                        album: "Nebula Horizon".into(),
                        length_ms: 222_000,
                        ..Track::default()
                    }],
                    ..Answer::default()
                }),
                _ => Ok(Answer::default()),
            }
        }

        fn audio(&self, _: &str, _: i32) -> Result<Box<dyn std::io::Read + Send>, String> {
            Err("unused in test".into())
        }
    }

    fn settle_shelves(mobile: &mut AlpacaMobile) {
        for _ in 0..40 {
            if !mobile.library_vm().asking {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
            mobile.dispatch(Action::PollShelves).expect("poll shelves");
        }
        assert!(!mobile.library_vm().asking, "shelves should settle");
    }

    #[test]
    fn smart_shelves_track_play_counts_and_filter_unplayed() {
        let dir = alpaca_scratch::folder("mobile-smart-shelves");
        let mut mobile = AlpacaMobile::in_memory(&dir, sample_index(false)).expect("open");

        let chip_idx = |m: &AlpacaMobile, id: &str| {
            m.library_vm()
                .chips
                .iter()
                .position(|c| c.id == id)
                .expect(id)
        };

        // Initially Most Played and History are empty, Unplayed has both tracks.
        let most_played = chip_idx(&mobile, "most_played");
        let history = chip_idx(&mobile, "history");
        let unplayed = chip_idx(&mobile, "unplayed");

        mobile
            .dispatch(Action::SelectChip { index: most_played })
            .unwrap();
        assert_eq!(mobile.library_vm().item_count, 0);

        mobile
            .dispatch(Action::SelectChip { index: unplayed })
            .unwrap();
        assert_eq!(mobile.library_vm().item_count, 2);

        // Playing track "content://media/2" ("Pip") records a play count once.
        mobile.set_playing(Some("content://media/2".into()), true);
        mobile.set_playing(Some("content://media/2".into()), false);
        mobile.set_playing(Some("content://media/2".into()), true);

        mobile
            .dispatch(Action::SelectChip { index: most_played })
            .unwrap();
        let played_rows = mobile.tracks_page(0, 10);
        assert_eq!(played_rows.len(), 1);
        assert_eq!(played_rows[0].title, "Pip");

        mobile
            .dispatch(Action::SelectChip { index: history })
            .unwrap();
        assert_eq!(mobile.tracks_page(0, 10).len(), 1);

        mobile
            .dispatch(Action::SelectChip { index: unplayed })
            .unwrap();
        let unplayed_rows = mobile.tracks_page(0, 10);
        assert_eq!(unplayed_rows.len(), 1);
        assert_eq!(unplayed_rows[0].title, "Seed");
    }

    #[test]
    fn source_playlists_and_live_remote_search_flow_through_alpaca_shelves() {
        let dir = alpaca_scratch::folder("mobile-shelves-remote");
        let mut mobile = AlpacaMobile::in_memory(&dir, sample_index(false)).expect("open");
        mobile
            .sources
            .add_test_source("cloud", "Cloud Vault", Arc::new(MockShelfSource));
        mobile.dispatch(Action::PollShelves).expect("refresh");

        // Playlists chip appears when a signed-in remote source exists.
        let pl_idx = mobile
            .library_vm()
            .chips
            .iter()
            .position(|c| c.id == "playlists")
            .expect("playlists chip");
        mobile
            .dispatch(Action::SelectChip { index: pl_idx })
            .unwrap();
        settle_shelves(&mut mobile);
        assert_eq!(mobile.library_vm().view, LibraryViewKind::PlaylistsList);
        let playlists = mobile.groups_page(0, 10);
        assert_eq!(playlists.len(), 1);
        assert_eq!(playlists[0].name, "Night Drive");
        assert_eq!(playlists[0].source_key.as_deref(), Some("cloud"));

        // Drilling into a playlist loads its tracks and queues them cleanly.
        mobile
            .dispatch(Action::OpenPlaylist {
                source_key: playlists[0].source_key.clone().unwrap(),
                id: playlists[0].remote_id.clone().unwrap(),
                name: playlists[0].name.clone(),
            })
            .unwrap();
        settle_shelves(&mut mobile);
        let tracks = mobile.tracks_page(0, 10);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].title, "Nebula Drift");
        assert_eq!(tracks[0].location, "source:cloud/tr-nebula-1");

        // Live remote search on Albums / Artists finds remote items and drills into them.
        mobile.dispatch(Action::ToRoot).unwrap();
        mobile.dispatch(Action::SelectChip { index: 0 }).unwrap();
        mobile
            .dispatch(Action::SetSearchQuery {
                query: "nebula".into(),
            })
            .unwrap();
        settle_shelves(&mut mobile);
        let albums = mobile.albums_page(0, 10);
        assert_eq!(albums.len(), 1);
        assert_eq!(albums[0].title, "Nebula Horizon");
        assert_eq!(albums[0].source_key.as_deref(), Some("cloud"));

        mobile
            .dispatch(Action::OpenRemoteAlbum {
                source_key: "cloud".into(),
                id: albums[0].remote_id.clone().unwrap(),
                title: albums[0].title.clone(),
                subtitle: albums[0].subtitle.clone(),
            })
            .unwrap();
        settle_shelves(&mut mobile);
        let effects = mobile.dispatch(Action::PlayAll).unwrap();
        assert!(matches!(
            effects.as_slice(),
            [Effect::PlayTracks { tracks, from: 0 }] if tracks.len() == 1 && tracks[0].title == "Nebula Drift"
        ));
    }

    #[test]
    fn locale_preference_persists_and_normalizes_tags() {
        let dir = alpaca_scratch::folder("mobile-locale");
        let mut mobile = AlpacaMobile::in_memory(&dir, sample_index(false)).expect("open");
        assert_eq!(mobile.settings_vm().locale, "system");

        mobile
            .dispatch(Action::SetSetting {
                key: "locale".into(),
                value: "nl-NL".into(),
            })
            .expect("set nl");
        assert_eq!(mobile.settings_vm().locale, "nl");

        mobile
            .dispatch(Action::SetSetting {
                key: "locale".into(),
                value: "zh-Hans-CN".into(),
            })
            .expect("set zh-CN");
        assert_eq!(mobile.settings_vm().locale, "zh-CN");

        mobile
            .dispatch(Action::SetSetting {
                key: "locale".into(),
                value: "system".into(),
            })
            .expect("reset system");
        assert_eq!(mobile.settings_vm().locale, "system");
    }

    #[test]
    fn artist_screen_and_direct_album_or_artist_playback_work() {
        let dir = alpaca_scratch::folder("mobile-direct-play");
        let mut mobile = AlpacaMobile::in_memory(&dir, sample_index(false)).expect("open");
        mobile
            .sources
            .add_test_source("cloud", "Cloud Vault", Arc::new(MockShelfSource));

        // Switch to Artists chip ("music") and inspect artist row
        let music_chip = mobile
            .library_vm()
            .chips
            .iter()
            .position(|c| c.id == "music")
            .expect("music chip");
        mobile
            .dispatch(Action::SelectChip { index: music_chip })
            .unwrap();
        let artist = mobile.artists_page(0, 10).remove(0);
        assert_eq!(artist.name, "Apple");

        // Direct PlayArtist & EnqueueArtist without drilling in
        let play_artist = mobile
            .dispatch(Action::PlayArtist {
                id: artist.id,
                source_key: None,
                remote_id: None,
            })
            .unwrap();
        assert_eq!(mobile.library_vm().view, LibraryViewKind::ArtistsList);
        assert!(matches!(
            play_artist.as_slice(),
            [Effect::PlayTracks { tracks, from: 0 }] if tracks.len() == 2 && tracks[0].title == "Seed" && tracks[1].title == "Pip"
        ));
        let enqueue_artist = mobile
            .dispatch(Action::EnqueueArtist {
                id: artist.id,
                source_key: None,
                remote_id: None,
            })
            .unwrap();
        assert!(matches!(
            enqueue_artist.as_slice(),
            [Effect::EnqueueTracks { tracks }] if tracks.len() == 2
        ));

        // Drill into artist: exposes artist_header, PlayAll plays all artist tracks,
        // and PlayAlbum / EnqueueAlbum play a specific album from the artist's albums list.
        mobile
            .dispatch(Action::OpenArtist {
                id: artist.id,
                name: artist.name.clone(),
            })
            .unwrap();
        let artist_vm = mobile.library_vm();
        assert_eq!(artist_vm.view, LibraryViewKind::AlbumsList);
        let header = artist_vm.artist_header.expect("artist header present");
        assert_eq!(header.name, "Apple");
        assert_eq!(header.subtitle, "1 album · 2 tracks");

        let play_all = mobile.dispatch(Action::PlayAll).unwrap();
        assert!(matches!(
            play_all.as_slice(),
            [Effect::PlayTracks { tracks, from: 0 }] if tracks.len() == 2
        ));
        let enqueue_all = mobile.dispatch(Action::EnqueueAll).unwrap();
        assert!(matches!(
            enqueue_all.as_slice(),
            [Effect::EnqueueTracks { tracks }] if tracks.len() == 2
        ));

        let album = mobile.albums_page(0, 10).remove(0);
        assert!(!album.is_playing);
        let play_album = mobile
            .dispatch(Action::PlayAlbum {
                id: album.id,
                source_key: None,
                remote_id: None,
            })
            .unwrap();
        assert_eq!(mobile.library_vm().view, LibraryViewKind::AlbumsList);
        assert!(matches!(
            play_album.as_slice(),
            [Effect::PlayTracks { tracks, from: 0 }] if tracks.len() == 2 && tracks[0].title == "Seed"
        ));
        mobile.set_playing(Some("content://media/1".into()), true);
        assert!(mobile.albums_page(0, 10)[0].is_playing);
        assert!(mobile.artists_page(0, 10)[0].is_playing);
        let enqueue_album = mobile
            .dispatch(Action::EnqueueAlbum {
                id: album.id,
                source_key: None,
                remote_id: None,
            })
            .unwrap();
        assert!(matches!(
            enqueue_album.as_slice(),
            [Effect::EnqueueTracks { tracks }] if tracks.len() == 2
        ));
    }

    #[test]
    fn remote_artist_playback_falls_back_to_album_tracks() {
        let dir = alpaca_scratch::folder("mobile-remote-artist-play");
        let mut mobile = AlpacaMobile::in_memory(&dir, sample_index(false)).expect("open");
        mobile
            .sources
            .add_test_source("cloud", "Cloud Vault", Arc::new(MockShelfSource));

        // Remote artist (even when source only answers Question::Albums -> Question::Tracks(album))
        let play_remote_artist = mobile
            .dispatch(Action::PlayArtist {
                id: -1,
                source_key: Some("cloud".into()),
                remote_id: Some("art-nebula".into()),
            })
            .unwrap();
        assert!(matches!(
            play_remote_artist.as_slice(),
            [Effect::PlayTracks { tracks, from: 0 }] if tracks.len() == 1 && tracks[0].title == "Nebula Drift"
        ));
    }
}
