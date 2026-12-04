// SPDX-License-Identifier: GPL-3.0-or-later

//! The app's player as a skin sees it. The skin reads and drives the player through
//! [`SkinPlayer`], which is the engine's `Player` over the app's one player, so the app's
//! menus and the skin's buttons act on the same player, and a skin can be changed while a
//! song plays.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use walkit::player::Track;

use alpaca_player::{Player, Status, REQUEST_OPEN_FILES, SPECTRUM_BANDS, WAVE_SAMPLES};

/// The player as a skin sees it: walkit's `Player` over the app's one [`Player`]. While the
/// second field is set, the skin's visualizers get silence, as Winamp's do while a visualizer
/// plug-in runs.
pub struct SkinPlayer(pub Rc<RefCell<Player>>, pub Rc<Cell<bool>>);

impl SkinPlayer {
    /// Whether the skin's visualizers get silence in place of what plays.
    fn quiet(&self) -> bool {
        self.1.get() && self.0.borrow().status() == Status::Playing
    }
}

impl walkit::player::Player for SkinPlayer {
    fn status(&self) -> walkit::player::Status {
        match self.0.borrow().status() {
            Status::Stopped => walkit::player::Status::Stopped,
            Status::Playing => walkit::player::Status::Playing,
            Status::Paused => walkit::player::Status::Paused,
        }
    }
    fn position_ms(&self) -> i32 {
        self.0.borrow().position_ms()
    }
    fn length_ms(&self) -> i32 {
        self.0.borrow().length_ms()
    }
    /// The song's title; for a moment after a song could not be played, that and why.
    fn title(&self) -> String {
        let player = self.0.borrow();
        if let Some(trouble) = player.trouble(crate::TROUBLE_SHOWS) {
            return trouble;
        }
        player.entry().map(|e| e.title.clone()).unwrap_or_default()
    }
    fn bitrate_kbps(&self) -> i32 {
        self.0.borrow().entry().map_or(0, |e| e.info.bitrate_kbps)
    }
    fn sample_rate_khz(&self) -> i32 {
        self.0
            .borrow()
            .entry()
            .map_or(0, |e| (e.info.sample_rate / 1000) as i32)
    }
    fn channels(&self) -> i32 {
        self.0
            .borrow()
            .entry()
            .map_or(0, |e| e.info.channels as i32)
    }
    fn tags(&self) -> BTreeMap<String, String> {
        self.0
            .borrow()
            .entry()
            .map(|e| e.info.tags.clone())
            .unwrap_or_default()
    }
    fn decoder_name(&self) -> String {
        self.0
            .borrow()
            .entry()
            .map(|e| e.info.codec.clone())
            .unwrap_or_default()
    }
    fn volume(&self) -> i32 {
        self.0.borrow().volume()
    }
    fn set_volume(&mut self, v: i32) {
        self.0.borrow_mut().set_volume(v);
    }
    fn shuffle(&self) -> bool {
        self.0.borrow().shuffle()
    }
    fn set_shuffle(&mut self, on: bool) {
        self.0.borrow_mut().set_shuffle(on);
    }
    fn repeat(&self) -> bool {
        self.0.borrow().repeat()
    }
    fn set_repeat(&mut self, on: bool) {
        self.0.borrow_mut().set_repeat(on);
    }
    fn crossfade(&self) -> bool {
        self.0.borrow().crossfade()
    }
    fn set_crossfade(&mut self, on: bool) {
        self.0.borrow_mut().set_crossfade(on);
    }
    fn eq_enabled(&self) -> bool {
        self.0.borrow().eq_enabled()
    }
    fn set_eq_enabled(&mut self, on: bool) {
        self.0.borrow_mut().set_eq_enabled(on);
    }
    fn eq_bands(&self) -> Vec<i32> {
        self.0.borrow().eq_bands().to_vec()
    }
    fn eq_preamp(&self) -> i32 {
        self.0.borrow().eq_preamp()
    }
    fn set_eq_preamp(&mut self, v: i32) {
        self.0.borrow_mut().set_eq_preamp(v);
    }
    fn pan(&self) -> i32 {
        self.0.borrow().pan()
    }
    fn set_pan(&mut self, v: i32) {
        self.0.borrow_mut().set_pan(v);
    }
    fn play(&mut self) {
        self.0.borrow_mut().play();
    }
    fn pause(&mut self) {
        self.0.borrow_mut().pause();
    }
    fn stop(&mut self) {
        self.0.borrow_mut().stop();
    }
    fn next(&mut self) {
        self.0.borrow_mut().next();
    }
    fn previous(&mut self) {
        self.0.borrow_mut().previous();
    }
    fn eject(&mut self) {
        self.0.borrow_mut().request(REQUEST_OPEN_FILES);
    }
    fn seek_to(&mut self, ms: i32) {
        self.0.borrow_mut().seek_to(ms);
    }
    fn set_eq_band(&mut self, band: i32, value: i32) {
        if let Ok(band) = usize::try_from(band) {
            self.0.borrow_mut().set_eq_band(band, value);
        }
    }
    fn tracks(&self) -> Vec<Track> {
        self.0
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
        Some(self.0.borrow().playlist_version())
    }
    fn track_index(&self) -> i32 {
        self.0.borrow().index() as i32
    }
    fn play_track(&mut self, index: i32) {
        if let Ok(index) = usize::try_from(index) {
            self.0.borrow_mut().play_index(index);
        }
    }
    fn spectrum(&self) -> Vec<f32> {
        if self.quiet() {
            return vec![0.0; SPECTRUM_BANDS];
        }
        self.0.borrow().spectrum()
    }
    fn waveform(&self) -> Vec<f32> {
        if self.quiet() {
            return vec![0.0; WAVE_SAMPLES];
        }
        self.0.borrow().waveform()
    }
    fn vu(&self) -> (i32, i32) {
        self.0.borrow().vu()
    }
}
