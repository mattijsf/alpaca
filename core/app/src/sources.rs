// SPDX-License-Identifier: GPL-3.0-or-later

//! The music sources the listener has: found in the app's folder, named in the Play menu, and
//! their tracks kept in the playlist between runs.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::playlist::kept_lines;
use super::{App, Request};
use alpaca_player::Entry;
use alpaca_sources::{self as sources, Question};

/// The most tracks taken from a source at once.
const MOST_TRACKS: usize = 5000;

impl App {
    /// Where the listener's music sources are kept: in the app's folder, a folder for each.
    pub fn sources_folder(&self) -> Option<PathBuf> {
        self.config.as_ref().map(|config| config.join("Sources"))
    }

    /// Finds the music sources in the listener's folder and any bundled alongside the app's
    /// resources, once: the player can then play their tracks.
    pub(super) fn find_sources(&mut self) {
        if std::mem::replace(&mut self.sources_found, true) {
            return;
        }
        let kept = self
            .config
            .as_ref()
            .map(|config| config.join("Source Data"));
        let mut found = match self.sources_folder() {
            Some(folder) => sources::find(&folder, kept.as_deref()),
            None => Vec::new(),
        };
        let bundled = self.resources.join("sources");
        for source in sources::find(&bundled, kept.as_deref()) {
            if !found.iter().any(|existing| existing.id() == source.id()) {
                found.push(source);
            }
        }
        if !found.is_empty() {
            self.player.borrow_mut().set_sources(found);
        }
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
