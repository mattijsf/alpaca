// SPDX-License-Identifier: GPL-3.0-or-later

//! Windows: the System Media Transport Controls, which the media overlay and the keyboard's
//! keys go through, by way of souvlaki. The controls belong to a window: the skin's main
//! one. A skin that is put on brings another, and the controls are made again for it. They
//! are first made when a song shows: the system loads a good deal for them.

use std::cell::RefCell;
use std::ffi::c_void;
use std::time::Duration;

use alpaca_app::{MediaKey, NowPlaying};
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
    SeekDirection,
};

use super::Pressed;
use crate::present::Handle;

/// How far the controls' keys for on and back go in a song, in milliseconds.
const STEP_MS: i32 = 5000;

/// The controls, and what they were last told.
#[derive(Default)]
struct State {
    pressed: Option<Pressed>,
    /// The window the controls belong to; 0 before the first.
    window: Handle,
    controls: Option<MediaControls>,
    /// The song the system shows, for controls made again.
    song: Option<NowPlaying>,
}

thread_local! {
    /// The shell's one thread makes the controls and tells them the song.
    static STATE: RefCell<State> = RefCell::default();
}

/// Takes the system's keys for a player. `pressed` is called for each, on whichever thread
/// the system uses. The controls come with the main window ([`media_window`]).
pub(crate) fn take_media_keys(pressed: Pressed) {
    STATE.with_borrow_mut(|state| state.pressed = Some(pressed));
}

/// Says which window is the main one: the controls belong to it. Controls made for another
/// window go, and come again for this one when a song shows.
pub(crate) fn media_window(window: Handle) {
    STATE.with_borrow_mut(|state| {
        if window == state.window || window == 0 {
            return;
        }
        state.window = window;
        state.controls = None;
        state.show();
    });
}

/// Tells the system the song that plays, or that none does.
pub(crate) fn tell_now_playing(song: Option<&NowPlaying>) {
    STATE.with_borrow_mut(|state| {
        state.song = song.cloned();
        state.show();
    });
}

impl State {
    /// Hands the controls the song. They are made with the first song there is: a player
    /// with nothing to play has none, and does not load what the system needs for them.
    fn show(&mut self) {
        if self.controls.is_none() && self.song.is_some() && self.window != 0 {
            self.controls = made(self.window, self.pressed.clone());
        }
        if let Some(controls) = self.controls.as_mut() {
            tell(controls, self.song.as_ref());
        }
    }
}

/// The controls of the window `window`, with their keys going to `pressed`. `None` on a
/// Windows that has none, with the reason said once.
fn made(window: Handle, pressed: Option<Pressed>) -> Option<MediaControls> {
    let config = PlatformConfig {
        display_name: "Alpaca",
        dbus_name: "alpaca",
        hwnd: Some(window as *mut c_void),
    };
    let attached = MediaControls::new(config).and_then(|mut controls| {
        controls.attach(move |event| {
            if let (Some(key), Some(pressed)) = (key(&event), pressed.as_ref()) {
                pressed(key);
            }
        })?;
        Ok(controls)
    });
    attached
        .map_err(|error| eprintln!("alpaca: the system's media controls: {error}"))
        .ok()
}

/// The player's key for what the controls sent; `None` for what the player has no key for.
fn key(event: &MediaControlEvent) -> Option<MediaKey> {
    let ms = |time: &Duration| i32::try_from(time.as_millis()).unwrap_or(i32::MAX);
    Some(match event {
        MediaControlEvent::Play => MediaKey::Play,
        MediaControlEvent::Pause => MediaKey::Pause,
        MediaControlEvent::Toggle => MediaKey::PlayPause,
        MediaControlEvent::Next => MediaKey::Next,
        MediaControlEvent::Previous => MediaKey::Previous,
        MediaControlEvent::Stop => MediaKey::Stop,
        MediaControlEvent::Seek(SeekDirection::Forward) => MediaKey::SeekBy(STEP_MS),
        MediaControlEvent::Seek(SeekDirection::Backward) => MediaKey::SeekBy(-STEP_MS),
        MediaControlEvent::SeekBy(SeekDirection::Forward, by) => MediaKey::SeekBy(ms(by)),
        MediaControlEvent::SeekBy(SeekDirection::Backward, by) => MediaKey::SeekBy(-ms(by)),
        MediaControlEvent::SetPosition(MediaPosition(to)) => MediaKey::Seek(ms(to)),
        MediaControlEvent::Quit => MediaKey::Quit,
        _ => return None,
    })
}

/// `text`, or `None` for a song that has none of it.
fn named(text: &str) -> Option<&str> {
    (!text.is_empty()).then_some(text)
}

/// Hands `controls` the song, or that none plays.
fn tell(controls: &mut MediaControls, song: Option<&NowPlaying>) {
    let Some(song) = song else {
        let _ = controls.set_playback(MediaPlayback::Stopped);
        return;
    };
    let length = u64::try_from(song.length_ms).unwrap_or(0);
    let _ = controls.set_metadata(MediaMetadata {
        title: Some(&song.title),
        artist: named(&song.artist),
        album: named(&song.album),
        cover_url: None,
        duration: (length > 0).then(|| Duration::from_millis(length)),
    });
    let at = Duration::from_millis(u64::try_from(song.position_ms).unwrap_or(0));
    let progress = Some(MediaPosition(at));
    let _ = controls.set_playback(if song.playing {
        MediaPlayback::Playing { progress }
    } else {
        MediaPlayback::Paused { progress }
    });
}
