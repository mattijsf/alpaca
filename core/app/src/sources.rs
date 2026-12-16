// SPDX-License-Identifier: GPL-3.0-or-later

//! The music sources the listener has: found in the app's folder, named in the Play menu, and
//! their tracks kept in the playlist between runs.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::playlist::kept_lines;
use super::{App, Request};
use alpaca_player::Entry;
use alpaca_sources::{self as sources, MusicSource, Question};

/// The most tracks taken from a source at once.
const MOST_TRACKS: usize = 5000;
/// Settings key listing the built-in source ids the listener has added.
const ADDED_KEY: &str = "sources.added";

/// One entry listed in the "Add Source…" dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SourceChoice {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) aside: String,
    /// True when picking this entry adds a built-in source not yet enabled.
    pub(super) addable: bool,
}

enum BuiltinEntry {
    Builtin(alpaca_sources_builtin::Builtin),
    #[cfg(feature = "dev-music")]
    DevSynth,
}

impl BuiltinEntry {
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

fn available_builtins() -> Vec<BuiltinEntry> {
    #[allow(unused_mut)]
    let mut entries: Vec<BuiltinEntry> = alpaca_sources_builtin::available()
        .into_iter()
        .map(BuiltinEntry::Builtin)
        .collect();
    #[cfg(feature = "dev-music")]
    entries.push(BuiltinEntry::DevSynth);
    entries
}

impl App {
    /// Where the listener's music sources are kept: in the app's folder, a folder for each.
    pub fn sources_folder(&self) -> Option<PathBuf> {
        self.config.as_ref().map(|config| config.join("Sources"))
    }

    /// Where each source keeps its own data, under `Source Data/<id>`.
    pub(super) fn source_data_folder(&self, id: &str) -> PathBuf {
        match &self.config {
            Some(config) => config.join("Source Data").join(id),
            None => std::env::temp_dir().join("alpaca-source-data").join(id),
        }
    }

    /// Ids of the built-in sources the listener added.
    fn added_builtins(&self) -> Vec<String> {
        self.settings
            .get(ADDED_KEY)
            .unwrap_or("")
            .split(['\n', ','])
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(str::to_string)
            .collect()
    }

    fn save_added_builtins(&mut self, ids: &[String]) {
        if ids.is_empty() {
            self.settings.set(ADDED_KEY, None);
        } else {
            self.settings.set(ADDED_KEY, Some(&ids.join("\n")));
        }
    }

    /// Whether `id` is a built-in source in this build.
    pub(super) fn is_builtin_source(id: &str) -> bool {
        available_builtins().iter().any(|b| b.id() == id)
    }

    /// Finds the music sources in the listener's folder, any bundled alongside the app's
    /// resources, and any built-in sources the listener added, once: the player can then
    /// play their tracks.
    pub(super) fn find_sources(&mut self) {
        if std::mem::replace(&mut self.sources_found, true) {
            return;
        }
        let kept = self
            .config
            .as_ref()
            .map(|config| config.join("Source Data"));
        let mut found: Vec<Arc<dyn MusicSource>> = match self.sources_folder() {
            Some(folder) => sources::find(&folder, kept.as_deref()),
            None => Vec::new(),
        };
        let bundled = self.resources.join("sources");
        for source in sources::find(&bundled, kept.as_deref()) {
            if !found.iter().any(|existing| existing.id() == source.id()) {
                found.push(source);
            }
        }
        let added = self.added_builtins();
        for builtin in available_builtins() {
            let wanted = added.iter().any(|id| id == builtin.id());
            let exists = found.iter().any(|s| s.id() == builtin.id());
            if wanted && !exists {
                let data = self.source_data_folder(builtin.id());
                found.push(builtin.open(&data));
            }
        }
        if !found.is_empty() {
            self.player.borrow_mut().set_sources(found);
        }
    }

    /// Adds the built-in source `id` to the active sources and remembers it in settings.
    /// Returns true if the source was added.
    pub fn add_builtin_source(&mut self, id: &str) -> bool {
        let Some(builtin) = available_builtins().into_iter().find(|b| b.id() == id) else {
            return false;
        };
        let mut added = self.added_builtins();
        if !added.iter().any(|known| known == id) {
            added.push(id.to_string());
            self.save_added_builtins(&added);
        }
        let already = self
            .player
            .borrow()
            .sources()
            .iter()
            .any(|s| s.id() == builtin.id());
        if !already {
            let data = self.source_data_folder(builtin.id());
            let opened = builtin.open(&data);
            let mut sources = self.player.borrow().sources().to_vec();
            sources.push(opened);
            self.player.borrow_mut().set_sources(sources);
        }
        self.panels_stale = true;
        self.request(Request::Menu);
        self.ask_source_account(id);
        true
    }

    /// Removes the built-in source `id` from active sources and clears its tracks from the
    /// library. Returns true if it was removed.
    pub fn remove_builtin_source(&mut self, id: &str) -> bool {
        if !App::is_builtin_source(id) {
            return false;
        }
        let mut added = self.added_builtins();
        added.retain(|known| known != id);
        self.save_added_builtins(&added);
        let removed = {
            let mut player = self.player.borrow_mut();
            let mut sources = player.sources().to_vec();
            let before = sources.len();
            sources.retain(|s| s.id() != id);
            let gone = sources.len() != before;
            player.set_sources(sources);
            gone
        };
        if removed {
            self.accounts.forget(id);
            self.panels_stale = true;
            self.request(Request::Menu);
            self.signed(Some(id.to_string()));
        }
        removed
    }

    /// Removes either a built-in source or an installed plugin folder under `Sources/<id>/`.
    pub(super) fn remove_source(&mut self, id: &str) -> bool {
        if App::is_builtin_source(id) {
            return self.remove_builtin_source(id);
        }
        if let Some(folder) = self.sources_folder().map(|dir| dir.join(id)) {
            if folder.exists() {
                if let Err(err) = std::fs::remove_dir_all(&folder) {
                    self.accounts
                        .set_install_note(Some(format!("Could not remove {id}: {err}")));
                    self.panels_stale = true;
                    return false;
                }
            }
        }
        let removed = {
            let mut player = self.player.borrow_mut();
            let mut sources = player.sources().to_vec();
            let before = sources.len();
            sources.retain(|s| s.id() != id);
            let gone = sources.len() != before;
            player.set_sources(sources);
            gone
        };
        if removed {
            self.accounts.forget(id);
            self.panels_stale = true;
            self.request(Request::Menu);
            self.signed(Some(id.to_string()));
        }
        removed
    }

    /// Re-reads the `Sources/` folder and re-attaches active built-in sources, after a
    /// plugin is installed or updated.
    pub(super) fn reload_sources(&mut self) {
        let mut found: Vec<Arc<dyn MusicSource>> = Vec::new();
        if let Some(folder) = self.sources_folder() {
            let kept = self
                .config
                .as_ref()
                .map(|config| config.join("Source Data"));
            found = sources::find(&folder, kept.as_deref());
        }
        let added = self.added_builtins();
        for builtin in available_builtins() {
            let wanted = added.iter().any(|id| id == builtin.id());
            let exists = found.iter().any(|s| s.id() == builtin.id());
            if wanted && !exists {
                let data = self.source_data_folder(builtin.id());
                found.push(builtin.open(&data));
            }
        }
        let ids: Vec<String> = found.iter().map(|s| s.id().to_string()).collect();
        self.player.borrow_mut().set_sources(found);
        self.panels_stale = true;
        self.request(Request::Menu);
        for id in ids {
            self.ask_source_account(&id);
        }
    }

    /// Recorded GitHub origin of an installed plugin, if any.
    pub(super) fn plugin_origin(&self, id: &str) -> Option<super::install::Origin> {
        let dir = self.sources_folder()?.join(id);
        super::install::read_origin(&dir)
    }

    /// Installs a plugin from a local `.zip` archive after the listener confirmed.
    pub(super) fn install_source_from_file(&mut self, archive: &Path) {
        let Some(sources_dir) = self.sources_folder() else {
            self.accounts
                .set_install_note(Some("No Sources folder on this system.".into()));
            self.panels_stale = true;
            return;
        };
        match super::install::install_file(archive, &sources_dir) {
            Ok(installed) => {
                self.accounts
                    .set_install_note(Some(format!("Installed {}", installed.name)));
                self.reload_sources();
                self.signed(None);
            }
            Err(why) => {
                self.accounts.set_install_note(Some(why));
                self.panels_stale = true;
            }
        }
    }

    /// Downloads, verifies SHA-256, and installs a plugin from a GitHub address on a
    /// background thread.
    pub(super) fn start_install_source_github(&mut self, raw: &str) {
        if let Err(why) = super::install::parse_address(raw) {
            self.accounts.set_install_note(Some(why));
            self.panels_stale = true;
            return;
        }
        let Some(sources_dir) = self.sources_folder() else {
            self.accounts
                .set_install_note(Some("No Sources folder on this system.".into()));
            self.panels_stale = true;
            return;
        };
        let address = raw.trim().to_string();
        let target = super::install::Target::current();
        self.accounts
            .set_install_note(Some(format!("Installing from {address}…")));
        self.panels_stale = true;
        self.accounts.start("", move || {
            let http = super::install::UreqHttp::new();
            let done = super::install::install_github(&address, &sources_dir, target, &http);
            super::accounts::News::Installed(done)
        });
    }

    /// Checks whether a newer GitHub release exists for the installed plugin `id`.
    pub(super) fn start_check_plugin_update(&mut self, id: &str) {
        let Some(plugin_dir) = self.sources_folder().map(|dir| dir.join(id)) else {
            return;
        };
        let key = id.to_string();
        self.accounts
            .set_said(&key, "Checking for updates…".to_string());
        self.panels_stale = true;
        self.accounts.start(&key, move || {
            let http = super::install::UreqHttp::new();
            let done = super::install::check_update(&plugin_dir, &http);
            super::accounts::News::UpdateCheck(done)
        });
    }

    /// Built-in sources available in this build that have not yet been added.
    pub(super) fn addable_source_descriptors(&self) -> Vec<alpaca_prefs::SourceDescriptor> {
        let active = self.player.borrow().sources().to_vec();
        available_builtins()
            .into_iter()
            .filter(|b| !active.iter().any(|s| s.id() == b.id()))
            .map(|b| alpaca_prefs::SourceDescriptor {
                id: b.id().to_string(),
                name: b.name().to_string(),
                description: builtin_description(b.id()).to_string(),
            })
            .collect()
    }

    /// The choices listed by "Add Source…": available built-in sources and installed plugins.
    pub(super) fn source_choices(&self) -> Vec<SourceChoice> {
        let active = self.player.borrow().sources().to_vec();
        let mut choices = Vec::new();
        for builtin in available_builtins() {
            let added = active.iter().any(|s| s.id() == builtin.id());
            choices.push(SourceChoice {
                id: builtin.id().to_string(),
                name: builtin.name().to_string(),
                aside: if added { "added" } else { "built in" }.to_string(),
                addable: !added,
            });
        }
        for source in &active {
            if !App::is_builtin_source(source.id()) {
                choices.push(SourceChoice {
                    id: source.id().to_string(),
                    name: source.name().to_string(),
                    aside: "plugin".to_string(),
                    addable: false,
                });
            }
        }
        choices
    }

    /// What the music sources are called, in their order.
    pub fn source_names(&self) -> Vec<String> {
        let player = self.player.borrow();
        player
            .sources()
            .iter()
            .map(|source| source.name().to_string())
            .collect()
    }

    /// Plays everything the source at `index` has, in place of the playlist: its tracks are
    /// asked for a page at a time. A source that cannot answer is said so, and so is one
    /// that nobody is signed in to.
    pub fn play_source(&mut self, index: usize) {
        let Some(source) = self.player.borrow().sources().get(index).cloned() else {
            return;
        };
        if self.accounts.out(source.id()) {
            self.say_signed_out(source.id());
            return;
        }
        let mut tracks = Vec::new();
        for page in 0.. {
            match source.ask(&Question::Tracks(String::new()), page) {
                Ok(answer) => {
                    let more = answer.more && !answer.tracks.is_empty();
                    tracks.extend(answer.tracks);
                    if !more || tracks.len() >= MOST_TRACKS {
                        break;
                    }
                }
                Err(message) => {
                    self.request(Request::Error(message));
                    return;
                }
            }
        }
        if tracks.is_empty() {
            self.request(Request::Error(format!("{} has no tracks", source.name())));
            return;
        }
        {
            let mut player = self.player.borrow_mut();
            player.clear();
            for track in tracks.iter().take(MOST_TRACKS) {
                player.add_track(source.id(), track);
            }
            // no track of them was asked for: with shuffle on, any starts
            player.play_from_start(crate::commands::any_number());
        }
        self.refresh_skin();
    }

    /// The sources' tracks the last run left in the playlist, by their places in it: what
    /// the list showed of each.
    pub(super) fn kept_source_tracks(&self) -> BTreeMap<String, Entry> {
        let kept = self.settings.get("sources.tracks").unwrap_or("");
        kept_lines(kept)
            .filter(|(address, _, _)| sources::parts(Path::new(address)).is_some())
            .map(|(address, ms, title)| {
                let entry = Entry::of_source(Path::new(address), title, "", ms);
                (address.to_string(), entry)
            })
            .collect()
    }
}

fn builtin_description(id: &str) -> &'static str {
    match id {
        "subsonic" | "navidrome" => "Stream from a Subsonic, Navidrome, or Airsonic server",
        "jellyfin" => "Connect to your Jellyfin media server",
        "plex" => "Stream music from your Plex Media Server",
        "dev-synth" => "Built-in test synthesizer and tone generator",
        _ => "Built-in music source",
    }
}
