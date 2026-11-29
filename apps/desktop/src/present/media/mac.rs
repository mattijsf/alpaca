// SPDX-License-Identifier: GPL-3.0-or-later

//! The Mac: the Now Playing center, which Control Center and the lock screen show, and the
//! remote commands the keyboard's and the headphones' keys send.

use alpaca_app::{MediaKey, NowPlaying};

use super::Pressed;
use crate::present::Handle;

/// The controls belong to the app here, not to a window.
pub(crate) fn media_window(_window: Handle) {}

/// Takes the system's keys for a player. `pressed` is called for each, on whichever thread
/// the system uses.
pub(crate) fn take_media_keys(pressed: Pressed) {
    use std::ptr::NonNull;

    use block2::RcBlock;
    use objc2_media_player::{
        MPChangePlaybackPositionCommandEvent, MPRemoteCommandCenter, MPRemoteCommandEvent,
        MPRemoteCommandHandlerStatus,
    };

    // SAFETY: the commands are the shared center's, which lives as long as the app, and
    // the center keeps a copy of each handler. A handler touches nothing but `pressed`,
    // which any thread may call. The event of the command for a place in the song is of
    // that command's own kind, and lives for the call.
    unsafe {
        let center = MPRemoteCommandCenter::sharedCommandCenter();
        let keys = [
            (center.playCommand(), MediaKey::Play),
            (center.pauseCommand(), MediaKey::Pause),
            (center.togglePlayPauseCommand(), MediaKey::PlayPause),
            (center.stopCommand(), MediaKey::Stop),
            (center.nextTrackCommand(), MediaKey::Next),
            (center.previousTrackCommand(), MediaKey::Previous),
        ];
        for (command, key) in keys {
            let pressed = pressed.clone();
            let handler = RcBlock::new(move |_event: NonNull<MPRemoteCommandEvent>| {
                pressed(key);
                MPRemoteCommandHandlerStatus::Success
            });
            command.setEnabled(true);
            command.addTargetWithHandler(&handler);
        }
        let place = center.changePlaybackPositionCommand();
        let handler = RcBlock::new(move |event: NonNull<MPRemoteCommandEvent>| {
            let event: &MPChangePlaybackPositionCommandEvent = event.cast().as_ref();
            pressed(MediaKey::Seek((event.positionTime() * 1000.0) as i32));
            MPRemoteCommandHandlerStatus::Success
        });
        place.setEnabled(true);
        place.addTargetWithHandler(&handler);
    }
}

/// Tells the system the song that plays, or that none does.
pub(crate) fn tell_now_playing(song: Option<&NowPlaying>) {
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_foundation::{NSDictionary, NSNumber, NSString};
    use objc2_media_player::{
        MPMediaItemPropertyAlbumTitle, MPMediaItemPropertyArtist,
        MPMediaItemPropertyPlaybackDuration, MPMediaItemPropertyTitle, MPNowPlayingInfoCenter,
        MPNowPlayingInfoPropertyElapsedPlaybackTime, MPNowPlayingInfoPropertyPlaybackRate,
        MPNowPlayingPlaybackState,
    };

    // SAFETY: the center is the app's one, used from the main thread; the keys are the
    // framework's constant strings; every value is a string or a number, as the keys ask,
    // and any object is an `AnyObject`.
    unsafe {
        let center = MPNowPlayingInfoCenter::defaultCenter();
        let Some(song) = song else {
            center.setNowPlayingInfo(None);
            center.setPlaybackState(MPNowPlayingPlaybackState::Stopped);
            return;
        };
        let text = |text: &str| Retained::cast_unchecked::<AnyObject>(NSString::from_str(text));
        let number = |n: f64| Retained::cast_unchecked::<AnyObject>(NSNumber::new_f64(n));
        let seconds = |ms: i32| number(f64::from(ms) / 1000.0);
        let mut keys = vec![
            MPMediaItemPropertyTitle,
            MPMediaItemPropertyPlaybackDuration,
            MPNowPlayingInfoPropertyElapsedPlaybackTime,
            MPNowPlayingInfoPropertyPlaybackRate,
        ];
        let mut values = vec![
            text(&song.title),
            seconds(song.length_ms),
            seconds(song.position_ms),
            number(if song.playing { 1.0 } else { 0.0 }),
        ];
        for (key, value) in [
            (MPMediaItemPropertyArtist, &song.artist),
            (MPMediaItemPropertyAlbumTitle, &song.album),
        ] {
            if !value.is_empty() {
                keys.push(key);
                values.push(text(value));
            }
        }
        let info = NSDictionary::from_retained_objects(&keys, &values);
        center.setNowPlayingInfo(Some(&info));
        center.setPlaybackState(if song.playing {
            MPNowPlayingPlaybackState::Playing
        } else {
            MPNowPlayingPlaybackState::Paused
        });
    }
}
