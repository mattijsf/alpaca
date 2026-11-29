// SPDX-License-Identifier: GPL-3.0-or-later

//! Linux: MPRIS, the interface on the session bus through which a desktop shows the song
//! and sends its media keys. The app is `org.mpris.MediaPlayer2.alpaca` there, from the
//! first song it plays. zbus keeps the connection going on a thread of its own, which
//! sleeps until the bus has something for the app.

#![expect(
    clippy::unused_self,
    reason = "the bus asks an object: a property that never changes is a method of it too"
)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;

use alpaca_app::{MediaKey, NowPlaying};
use zbus::object_server::SignalEmitter;
use zbus::{connection, interface, Connection, ObjectPath, OwnedVariant, Variant};

use super::Pressed;
use crate::present::Handle;

/// Where the player's object is on the bus, as MPRIS has it.
const PATH: &str = "/org/mpris/MediaPlayer2";
/// The name the app takes on the bus.
const NAME: &str = "org.mpris.MediaPlayer2.alpaca";
/// The track's object while a song shows, and while none does, as MPRIS spells that.
const TRACK: &str = "/org/mpris/MediaPlayer2/alpaca/track";
const NO_TRACK: &str = "/org/mpris/MediaPlayer2/TrackList/NoTrack";

/// The app as a whole on the bus.
struct Root {
    pressed: Pressed,
}

#[interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    /// Bringing the windows forward is the desktop's here: nothing.
    fn raise(&self) {}

    fn quit(&self) {
        (self.pressed)(MediaKey::Quit);
    }

    #[zbus(property)]
    fn can_quit(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_raise(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn identity(&self) -> &'static str {
        "Alpaca"
    }

    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        Vec::new()
    }

    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        Vec::new()
    }
}

/// The player on the bus: the song as the system was last told, and when.
struct Player {
    pressed: Pressed,
    song: Option<NowPlaying>,
    told: Instant,
}

impl Player {
    /// The place in the song now, in microseconds: counted on from where it was told while
    /// the song plays.
    fn place(&self) -> i64 {
        self.song.as_ref().map_or(0, |song| {
            let since = if song.playing {
                self.told.elapsed().as_micros() as i64
            } else {
                0
            };
            let at = i64::from(song.position_ms) * 1000 + since;
            match song.length_ms {
                length if length > 0 => at.min(i64::from(length) * 1000),
                _ => at,
            }
        })
    }
}

#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn next(&self) {
        (self.pressed)(MediaKey::Next);
    }

    fn previous(&self) {
        (self.pressed)(MediaKey::Previous);
    }

    fn pause(&self) {
        (self.pressed)(MediaKey::Pause);
    }

    fn play_pause(&self) {
        (self.pressed)(MediaKey::PlayPause);
    }

    fn stop(&self) {
        (self.pressed)(MediaKey::Stop);
    }

    fn play(&self) {
        (self.pressed)(MediaKey::Play);
    }

    /// On or back in the song by `offset` microseconds.
    fn seek(&self, offset: i64) {
        let by = (offset / 1000).clamp(i64::from(i32::MIN), i64::from(i32::MAX));
        (self.pressed)(MediaKey::SeekBy(by as i32));
    }

    /// To `position` microseconds in the song.
    fn set_position(&self, track: ObjectPath<'_>, position: i64) {
        // one song shows at a time: whichever track is named, it is that one
        drop(track);
        let to = (position / 1000).clamp(0, i64::from(i32::MAX));
        (self.pressed)(MediaKey::Seek(to as i32));
    }

    /// Songs are opened in the app, not from the bus: nothing.
    fn open_uri(&self, uri: &str) {
        let _ = uri;
    }

    /// The place in the song changed by more than time passing.
    #[zbus(signal)]
    async fn seeked(emitter: &SignalEmitter<'_>, position: i64) -> zbus::Result<()>;

    #[zbus(property)]
    fn playback_status(&self) -> &'static str {
        match &self.song {
            Some(song) if song.playing => "Playing",
            Some(_) => "Paused",
            None => "Stopped",
        }
    }

    #[zbus(property)]
    fn rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn volume(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedVariant> {
        let mut data = HashMap::new();
        let mut put = |key: &str, value: Variant<'_>| {
            if let Ok(value) = OwnedVariant::try_from(value) {
                data.insert(key.to_string(), value);
            }
        };
        let track = if self.song.is_some() { TRACK } else { NO_TRACK };
        put(
            "mpris:trackid",
            ObjectPath::from_static_str_unchecked(track).into(),
        );
        if let Some(song) = &self.song {
            put("xesam:title", song.title.as_str().into());
            if !song.artist.is_empty() {
                put("xesam:artist", vec![song.artist.as_str()].into());
            }
            if !song.album.is_empty() {
                put("xesam:album", song.album.as_str().into());
            }
            if song.length_ms > 0 {
                put("mpris:length", (i64::from(song.length_ms) * 1000).into());
            }
        }
        data
    }

    /// Asked for when it is wanted: no signal says that time passes.
    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        self.place()
    }

    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_play(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_pause(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_seek(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_control(&self) -> bool {
        true
    }
}

/// The app's place on the bus, once it has one.
#[derive(Default)]
struct State {
    pressed: Option<Pressed>,
    connection: Option<Connection>,
    /// Set when the bus could not be reached: it is not tried again.
    unreachable: bool,
}

thread_local! {
    /// The shell's one thread connects to the bus and tells it the song.
    static STATE: RefCell<State> = RefCell::default();
}

/// Takes the system's keys for a player. `pressed` is called for each, on the thread that
/// keeps the connection to the bus going.
pub(crate) fn take_media_keys(pressed: Pressed) {
    STATE.with_borrow_mut(|state| state.pressed = Some(pressed));
}

/// The app is on the bus as a whole here, not by a window.
pub(crate) fn media_window(_window: Handle) {}

/// Tells the bus the song that plays, or that none does. The app goes on the bus with the
/// first song: a start with nothing to play connects to nothing.
pub(crate) fn tell_now_playing(song: Option<&NowPlaying>) {
    STATE.with_borrow_mut(|state| {
        if state.connection.is_none() {
            let Some(pressed) = state.pressed.clone().filter(|_| song.is_some()) else {
                return;
            };
            if state.unreachable {
                return;
            }
            match zbus::block_on(connect(&pressed)) {
                Ok(connection) => state.connection = Some(connection),
                Err(error) => {
                    eprintln!("alpaca: no media controls, the session bus says: {error}");
                    state.unreachable = true;
                    return;
                }
            }
        }
        if let Some(connection) = &state.connection {
            if let Err(error) = zbus::block_on(tell(connection, song.cloned())) {
                eprintln!("alpaca: the song did not reach the session bus: {error}");
            }
        }
    });
}

/// Puts the app on the session bus under its name, or, when another Alpaca has that one,
/// under one with this process's number after it, as MPRIS asks of a second player.
async fn connect(pressed: &Pressed) -> zbus::Result<Connection> {
    let named = |name: String| {
        let root = Root {
            pressed: pressed.clone(),
        };
        let player = Player {
            pressed: pressed.clone(),
            song: None,
            told: Instant::now(),
        };
        connection::Builder::session()
            .name(name)
            .serve_at(PATH, root)
            .serve_at(PATH, player)
            .build()
    };
    match named(NAME.to_string()).await {
        Ok(connection) => Ok(connection),
        Err(_) => named(format!("{NAME}.instance{}", std::process::id())).await,
    }
}

/// Hands the player on the bus the song, and says what changed.
async fn tell(connection: &Connection, song: Option<NowPlaying>) -> zbus::Result<()> {
    let player = connection
        .object_server()
        .interface::<_, Player>(PATH)
        .await?;
    let place = {
        let mut player = player.get_mut().await;
        player.song = song;
        player.told = Instant::now();
        player.place()
    };
    let emitter = player.signal_emitter();
    let shown = player.get().await;
    shown.playback_status_changed(emitter).await?;
    shown.metadata_changed(emitter).await?;
    Player::seeked(emitter, place).await
}
