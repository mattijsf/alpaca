// SPDX-License-Identifier: GPL-3.0-or-later

//! `UniFFI` foreign-function interface for Alpaca's cross-platform mobile core.
//!
//! Generates typed Kotlin (Android) and Swift (iOS) bindings from one Rust API,
//! mirroring Brioso's `brioso-ffi` pattern so thin 120 Hz GPU shells never write
//! manual JNI or C-FFI boilerplate.

#![warn(missing_docs)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use alpaca_mobile::skin_host::{SkinHost, SkinPlaybackSnapshot, SkinPlaylistTrack};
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

/// Thread-safe mobile core session held by Android (Kotlin) and iOS (Swift) shells.
#[derive(uniffi::Object)]
pub struct AlpacaMobileSession {
    inner: Mutex<AlpacaMobile>,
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
        })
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
}

/// One rendered skin window returned by [`AlpacaSkinSession::step`].
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiSkinWindow {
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

/// Action emitted by a button or menu inside the Winamp skin.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiSkinAction {
    /// Action name (e.g. `"play"`, `"pause"`, `"open_library"`, `"MAINMENU"`).
    pub name: String,
    /// Optional parameter string.
    pub param: Option<String>,
}

/// One track entry displayed in the Winamp skin's Playlist window.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiSkinTrack {
    /// Display title shown in the Playlist Editor.
    pub title: String,
    /// Duration in milliseconds (`<= 0` when unknown).
    pub length_ms: i32,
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
}

/// Dedicated `walkit` skin engine session shared by iOS and Android shells.
#[derive(uniffi::Object)]
pub struct AlpacaSkinSession {
    data_dir: PathBuf,
    host: SkinHost,
}

#[uniffi::export]
impl AlpacaSkinSession {
    /// Starts a skin session using `data_dir` for bundled fallback fonts and installed skins.
    #[uniffi::constructor]
    pub fn open(data_dir: &str) -> Self {
        let dir = PathBuf::from(data_dir);
        Self {
            host: SkinHost::start(&dir),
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
    ) -> Result<String, FfiError> {
        let page = skin_museum::fetch_museum_page(query.as_deref(), offset, count)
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

    /// Sends a primary pointer press at layout coordinates `(x, y)`.
    pub fn pointer_down(&self, x: i32, y: i32) {
        self.host.pointer_down(x, y);
    }

    /// Sends a pointer move at layout coordinates `(x, y)`.
    pub fn pointer_move(&self, x: i32, y: i32) {
        self.host.pointer_move(x, y);
    }

    /// Sends a pointer release at layout coordinates `(x, y)`.
    pub fn pointer_up(&self, x: i32, y: i32) {
        self.host.pointer_up(x, y);
    }

    /// Updates playback info reflected on the skin (`status`: 0 stopped, 1 playing, 2 paused).
    pub fn sync_playback(&self, title: String, position_ms: i32, length_ms: i32, status: u8) {
        self.host.sync_playback(SkinPlaybackSnapshot {
            title,
            position_ms,
            length_ms,
            status,
        });
    }

    /// Updates the playlist queue and highlighted current track index in the Playlist window.
    pub fn sync_playlist(&self, tracks: Vec<FfiSkinTrack>, current_index: i32) {
        let mapped = tracks
            .into_iter()
            .map(|t| SkinPlaylistTrack {
                title: t.title,
                length_ms: t.length_ms,
            })
            .collect();
        self.host.sync_playlist(mapped, current_index);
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
        }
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
}
