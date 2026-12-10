// SPDX-License-Identifier: GPL-3.0-or-later

//! Party-agnostic built-in music source lifecycle, covers, stream resolution, and catalog sync.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use alpaca_library::scan::{self, Job, Page};
use alpaca_library::{Catalog, Index, Read};
use alpaca_sources::{Account, MusicSource, Question, Setting, Value};

use crate::store::MobileStore;
use crate::vm::{
    AddedSourceVm, SettingValueVm, SignInFieldVm, SourceDescriptorVm, SourceSettingVm,
    SourceStreamVm, SourcesVm,
};
use crate::MobileError;

/// One opened built-in source managed by [`SourceManager`].
pub(crate) struct OpenSource {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) source: Arc<dyn MusicSource>,
    pub(crate) signed_in: bool,
    pub(crate) account_name: Option<String>,
}

/// Descriptor for a built-in or dev-bundled music source.
enum SourceCatalogEntry {
    Builtin(alpaca_sources_builtin::Builtin),
    #[cfg(feature = "dev-music")]
    DevSynth,
}

impl SourceCatalogEntry {
    fn id(&self) -> &'static str {
        match self {
            Self::Builtin(b) => b.id,
            #[cfg(feature = "dev-music")]
            Self::DevSynth => alpaca_dev_synth::ID,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Builtin(b) => b.name,
            #[cfg(feature = "dev-music")]
            Self::DevSynth => alpaca_dev_synth::NAME,
        }
    }

    fn open(&self, dir: &Path) -> Arc<dyn MusicSource> {
        match self {
            Self::Builtin(b) => b.open(dir),
            #[cfg(feature = "dev-music")]
            Self::DevSynth => alpaca_dev_synth::DevSynthSource::open(),
        }
    }
}

fn available_sources() -> Vec<SourceCatalogEntry> {
    #[allow(unused_mut)]
    let mut entries: Vec<SourceCatalogEntry> = alpaca_sources_builtin::available()
        .into_iter()
        .map(SourceCatalogEntry::Builtin)
        .collect();
    #[cfg(feature = "dev-music")]
    entries.push(SourceCatalogEntry::DevSynth);
    entries
}

/// Manages all built-in music sources added by the listener, backed by `data_dir/source-data/<id>`.
pub(crate) struct SourceManager {
    data_dir: PathBuf,
    added: Vec<OpenSource>,
}

impl SourceManager {
    /// Restores every previously added built-in source listed in `store`.
    pub(crate) fn open(data_dir: &Path, store: &MobileStore) -> Result<Self, MobileError> {
        let saved = store.added_sources()?;
        let available = available_sources();
        let mut added = Vec::new();
        for id in saved {
            if let Some(desc) = available.iter().find(|b| b.id() == id) {
                if let Ok(opened) = Self::open_one(data_dir, desc) {
                    added.push(opened);
                }
            }
        }
        Ok(Self {
            data_dir: data_dir.to_path_buf(),
            added,
        })
    }

    fn open_one(data_dir: &Path, desc: &SourceCatalogEntry) -> Result<OpenSource, MobileError> {
        let dir = data_dir.join("source-data").join(desc.id());
        std::fs::create_dir_all(&dir).map_err(|e| MobileError::Storage(e.to_string()))?;
        let source = desc.open(&dir);
        let (signed_in, account_name) = account_state(source.as_ref());
        Ok(OpenSource {
            id: desc.id().to_string(),
            name: desc.name().to_string(),
            source,
            signed_in,
            account_name,
        })
    }

    /// Adds a built-in source by `id` and persists the addition.
    ///
    /// Returns `true` when the newly added source is immediately signed in (e.g. accountless
    /// sources) so the caller can trigger a library sync right away.
    pub(crate) fn add(&mut self, id: &str, store: &MobileStore) -> Result<bool, MobileError> {
        if let Some(existing) = self.added.iter().find(|s| s.id == id) {
            return Ok(existing.signed_in);
        }
        let desc = available_sources()
            .into_iter()
            .find(|b| b.id() == id)
            .ok_or_else(|| MobileError::Source(format!("unknown source: {id}")))?;
        let opened = Self::open_one(&self.data_dir, &desc)?;
        let ready = opened.signed_in;
        store.add_source(id)?;
        self.added.push(opened);
        Ok(ready)
    }

    /// Removes an added built-in source, signing it out and dropping its persisted entry.
    pub(crate) fn remove(&mut self, id: &str, store: &MobileStore) -> Result<(), MobileError> {
        if let Some(pos) = self.added.iter().position(|s| s.id == id) {
            let removed = self.added.remove(pos);
            let _ = removed.source.sign_out();
        }
        store.remove_source(id)?;
        Ok(())
    }

    /// Signs into source `id` with form field values.
    pub(crate) fn sign_in_form(
        &mut self,
        id: &str,
        values: &[(String, String)],
    ) -> Result<(), MobileError> {
        let entry = self
            .added
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or_else(|| MobileError::Source(format!("source not added: {id}")))?;
        entry
            .source
            .sign_in_with(values)
            .map_err(MobileError::Source)?;
        let (signed_in, account_name) = account_state(entry.source.as_ref());
        entry.signed_in = signed_in;
        entry.account_name = account_name;
        Ok(())
    }

    /// Signs out of source `id`.
    pub(crate) fn sign_out(&mut self, id: &str) -> Result<(), MobileError> {
        let entry = self
            .added
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or_else(|| MobileError::Source(format!("source not added: {id}")))?;
        entry.source.sign_out().map_err(MobileError::Source)?;
        entry.signed_in = false;
        entry.account_name = None;
        Ok(())
    }

    /// Updates a source setting value.
    pub(crate) fn set_setting(
        &mut self,
        id: &str,
        setting_id: &str,
        value: &str,
    ) -> Result<(), MobileError> {
        let entry = self
            .added
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or_else(|| MobileError::Source(format!("source not added: {id}")))?;
        entry
            .source
            .set(setting_id, value)
            .map_err(MobileError::Source)?;
        Ok(())
    }

    /// Fetches raw cover image bytes for a `<scheme>:<id>` or `source:<scheme>/<id>` address.
    pub(crate) fn cover_bytes(&self, location: &str) -> Option<Vec<u8>> {
        let (scheme, item_id) = parse_source_location(location)?;
        let entry = self
            .added
            .iter()
            .find(|s| s.id.eq_ignore_ascii_case(&scheme))?;
        entry
            .source
            .picture(&item_id)
            .ok()
            .filter(|b| !b.is_empty())
    }

    /// Resolves a `<scheme>:<id>` track location into a streamable HTTP URL and headers.
    pub(crate) fn resolve_stream(&self, location: &str) -> Option<SourceStreamVm> {
        let (scheme, item_id) = parse_source_location(location)?;
        let entry = self
            .added
            .iter()
            .find(|s| s.id.eq_ignore_ascii_case(&scheme))?;
        let sound = entry.source.sound(&item_id, 0).ok()?;
        let alpaca_sources::Sound::Stream(addr) = sound else {
            return None;
        };
        Some(SourceStreamVm {
            url: addr.url,
            extension: addr.extension,
            headers: addr.headers,
        })
    }

    /// Syncs all signed-in built-in sources into `index` alongside any existing `"phone"` catalog.
    /// Syncs local audio folders (via `alpaca-tags`) and signed-in built-in music sources
    /// into the shared `music.db` index in one pass so neither clobbers the other.
    pub(crate) fn sync_into_index(
        &self,
        index: &Index,
        local_folders: &[PathBuf],
    ) -> Result<bool, MobileError> {
        let catalogs: Vec<Catalog> = self
            .added
            .iter()
            .filter(|s| s.signed_in)
            .map(|s| {
                let stamp = s
                    .source
                    .ask(&Question::Stamp, 0)
                    .map(|a| a.stamp)
                    .unwrap_or_default();
                Catalog {
                    key: s.id.clone(),
                    name: s.name.clone(),
                    place: format!("{}:", s.id),
                    stamp,
                }
            })
            .collect();
        if catalogs.is_empty() && local_folders.is_empty() {
            return Ok(false);
        }
        let stop = AtomicBool::new(false);
        let read_page = |catalog: &Catalog, page: u32| -> Option<Page> {
            let entry = self.added.iter().find(|s| s.id == catalog.key)?;
            let answer = entry
                .source
                .ask(&Question::Tracks(String::new()), page)
                .ok()?;
            let rows = answer
                .tracks
                .into_iter()
                .map(|t| {
                    (
                        t.id,
                        Read {
                            title: t.title,
                            artist: t.artist,
                            album: t.album,
                            album_artist: t.album_artist,
                            genre: t.genre,
                            year: t.year,
                            track: t.number,
                            disc: t.disc,
                            length_ms: t.length_ms,
                            added: 0,
                            folder: String::new(),
                        },
                    )
                })
                .collect();
            Some((rows, answer.more))
        };
        let job = Job {
            folders: local_folders,
            list: &|folder| scan::listed(folder, &is_audio_file),
            read: &read_local_tags,
            stop: &stop,
            catalogs: &catalogs,
            page: &read_page,
            artists: &scan::no_artists,
        };
        let done = scan::scan(index, &job, &mut |_| {}).map_err(MobileError::Storage)?;
        Ok(done.read > 0 || done.gone > 0)
    }

    /// Returns cloned handles to all added built-in music sources for `alpaca-player`.
    pub(crate) fn handles(&self) -> Vec<Arc<dyn MusicSource>> {
        self.added.iter().map(|e| Arc::clone(&e.source)).collect()
    }

    /// Returns `(id, name, handle)` for every currently signed-in music source.
    pub(crate) fn signed_in_entries(&self) -> Vec<(String, String, Arc<dyn MusicSource>)> {
        self.added
            .iter()
            .filter(|e| e.signed_in)
            .map(|e| (e.id.clone(), e.name.clone(), Arc::clone(&e.source)))
            .collect()
    }

    /// Returns the ids of added sources that are currently signed out.
    pub(crate) fn signed_out_ids(&self) -> Vec<String> {
        self.added
            .iter()
            .filter(|e| !e.signed_in)
            .map(|e| e.id.clone())
            .collect()
    }

    /// Returns a cloned handle to added built-in source `id`, if present.
    pub(crate) fn source_handle(&self, id: &str) -> Option<Arc<dyn MusicSource>> {
        self.added
            .iter()
            .find(|e| e.id == id)
            .map(|e| Arc::clone(&e.source))
    }

    #[cfg(test)]
    pub(crate) fn add_test_source(&mut self, id: &str, name: &str, source: Arc<dyn MusicSource>) {
        self.added.push(OpenSource {
            id: id.to_string(),
            name: name.to_string(),
            source,
            signed_in: true,
            account_name: Some("Tester".to_string()),
        });
    }

    /// Refreshes cached signed-in / account name state for source `id` after an async sign-in flow.
    pub(crate) fn refresh_account(&mut self, id: &str) {
        if let Some(entry) = self.added.iter_mut().find(|e| e.id == id) {
            let (signed_in, account_name) = account_state(entry.source.as_ref());
            entry.signed_in = signed_in;
            entry.account_name = account_name;
        }
    }

    /// Builds the serializable [`SourcesVm`] for Preferences -> Music Sources.
    pub(crate) fn vm(&self) -> SourcesVm {
        let addable = available_sources()
            .into_iter()
            .filter(|desc| !self.added.iter().any(|a| a.id == desc.id()))
            .map(|desc| SourceDescriptorVm {
                id: desc.id().to_string(),
                name: desc.name().to_string(),
            })
            .collect();
        let added = self
            .added
            .iter()
            .map(|entry| {
                let sign_in_fields = entry
                    .source
                    .sign_in_fields()
                    .into_iter()
                    .map(|f| SignInFieldVm {
                        id: f.id,
                        label: f.label,
                        placeholder: f.placeholder,
                        secret: f.secret,
                        value: f.value,
                    })
                    .collect();
                let settings = entry
                    .source
                    .settings()
                    .unwrap_or_default()
                    .into_iter()
                    .map(setting_vm)
                    .collect();
                AddedSourceVm {
                    id: entry.id.clone(),
                    name: entry.name.clone(),
                    signed_in: entry.signed_in,
                    account_name: entry.account_name.clone(),
                    sign_in_fields,
                    settings,
                }
            })
            .collect();
        SourcesVm { addable, added }
    }
}

fn parse_source_location(location: &str) -> Option<(String, String)> {
    if let Some((scheme, id)) = alpaca_sources::parts(Path::new(location)) {
        return Some((scheme, id));
    }
    let (scheme, item_id) = location.split_once(':')?;
    Some((scheme.to_string(), item_id.to_string()))
}

fn account_state(source: &dyn MusicSource) -> (bool, Option<String>) {
    match source.account() {
        Account::In(who) => (true, Some(who)),
        Account::None => (true, None),
        Account::Out => (false, None),
    }
}

fn setting_vm(setting: Setting) -> SourceSettingVm {
    let value = match setting.value {
        Value::Toggle(on) => SettingValueVm::Toggle { on },
        Value::Choice { value, options } => SettingValueVm::Choice {
            picked: value,
            options,
        },
        Value::Text(text) => SettingValueVm::Text { text },
    };
    SourceSettingVm {
        id: setting.id,
        label: setting.label,
        value,
    }
}

fn is_audio_file(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "mp3" | "flac" | "m4a" | "aac" | "ogg" | "opus" | "wav" | "aiff" | "aif" | "alac" | "wv"
    )
}

fn read_local_tags(path: &Path) -> Option<Read> {
    let tags = alpaca_tags::read(path).ok()?;
    let title = tags.get("title").unwrap_or_default().to_string();
    let artist = tags.get("artist").unwrap_or_default().to_string();
    let album = tags.get("album").unwrap_or_default().to_string();
    let album_artist = tags.get("albumartist").unwrap_or_default().to_string();
    let genre = tags.get("genre").unwrap_or_default().to_string();
    let year = tags.number("year").unwrap_or(0);
    let track = tags.number("track").unwrap_or(0);
    let disc = tags.number("disc").unwrap_or(0);
    let folder = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_string();
    Some(Read {
        title,
        artist,
        album,
        album_artist,
        genre,
        year,
        track,
        disc,
        length_ms: tags.length_ms,
        added: 0,
        folder,
    })
}
