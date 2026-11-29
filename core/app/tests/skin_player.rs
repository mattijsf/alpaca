// SPDX-License-Identifier: GPL-3.0-or-later

//! The player as a skin sees it: what the skin's buttons set reaches the app's player, and
//! what a run leaves comes back through it. No test makes a sound.

use std::f32::consts::PI;
use std::path::PathBuf;

use alpaca_core::player::Player;

/// Writes `seconds` of a `hz` tone as a 16-bit stereo WAV file and gives its path.
fn tone_file(name: &str, hz: f32, seconds: f32, sample_rate: u32) -> PathBuf {
    let frames = (seconds * sample_rate as f32) as u32;
    let mut bytes = Vec::new();
    let data_len = frames * 4;
    bytes.extend(b"RIFF");
    bytes.extend((36 + data_len).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes()); // PCM
    bytes.extend(2u16.to_le_bytes()); // stereo
    bytes.extend(sample_rate.to_le_bytes());
    bytes.extend((sample_rate * 4).to_le_bytes());
    bytes.extend(4u16.to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(data_len.to_le_bytes());
    for i in 0..frames {
        let v = (2.0 * PI * hz * i as f32 / sample_rate as f32).sin() * 0.5;
        let s = (v * 32767.0) as i16;
        bytes.extend(s.to_le_bytes());
        bytes.extend(s.to_le_bytes());
    }
    let dir = std::env::temp_dir().join(format!("alpaca-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn a_factory_preset_sets_the_bands_and_switches_the_equalizer_on() {
    use walkit::player::Player as _;
    let player = std::rc::Rc::new(std::cell::RefCell::new(Player::silent()));
    let skin = alpaca_core::app::SkinPlayer(player.clone(), std::rc::Rc::default());
    assert!(!skin.eq_enabled());
    // Full Bass: the low bands up, the high ones down
    let full_bass = alpaca_core::player::EQ_PRESETS
        .iter()
        .position(|p| p.0 == "Full Bass")
        .unwrap();
    player.borrow_mut().apply_eq_preset(Some(full_bass));
    let bands = skin.eq_bands();
    assert!(skin.eq_enabled());
    assert!(bands[0] > 170 && bands[9] < 70, "{bands:?}");
    assert!(
        (skin.eq_preamp() - 128).abs() <= 2,
        "the preamp in the middle: {}",
        skin.eq_preamp()
    );
    player.borrow_mut().apply_eq_preset(None);
    assert_eq!(skin.eq_bands(), vec![128; 10]);
}

#[test]
fn what_a_run_leaves_is_put_back_in_the_next() {
    use walkit::player::Player as _;
    let first = std::rc::Rc::new(std::cell::RefCell::new(Player::silent()));
    let mut skin = alpaca_core::app::SkinPlayer(first.clone(), std::rc::Rc::default());
    skin.set_eq_enabled(true);
    skin.set_eq_band(3, 200);
    skin.set_eq_preamp(90);
    skin.set_pan(-40);
    skin.set_shuffle(true);
    let left = first.borrow().state();
    let second = std::rc::Rc::new(std::cell::RefCell::new(Player::silent()));
    second.borrow_mut().restore(&left);
    let skin = alpaca_core::app::SkinPlayer(second.clone(), std::rc::Rc::default());
    assert!(skin.eq_enabled() && skin.shuffle() && !skin.repeat());
    assert_eq!(
        (skin.eq_bands()[3], skin.eq_preamp(), skin.pan()),
        (200, 90, -40)
    );
    // text from somewhere else changes nothing it does not name, and breaks nothing
    second
        .borrow_mut()
        .restore("nonsense;eq=x;bands=1,2,three;pan=900");
    assert_eq!(skin.pan(), 127);
}

#[test]
fn a_skin_hears_silence_while_milkdrop_shows() {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use walkit::player::Player as _;

    let song = tone_file("quiet.wav", 1000.0, 3.0, 44100);
    let player = Rc::new(RefCell::new(Player::silent()));
    player.borrow_mut().add(&song).unwrap();
    let quiet = Rc::new(Cell::new(true));
    let skin = alpaca_core::app::SkinPlayer(player.clone(), quiet.clone());
    // stopped, there is nothing to show either way
    assert!(skin.spectrum().is_empty() && skin.waveform().is_empty());
    player.borrow_mut().play();
    assert_eq!(skin.status(), walkit::player::Status::Playing);
    // Milkdrop shows: the skin's visualizers get silence while the song plays on, as
    // Winamp's analyzer falls flat while a visualizer plug-in runs
    let spectrum = skin.spectrum();
    assert_eq!(spectrum.len(), 75);
    assert!(spectrum.iter().all(|&b| b == 0.0));
    let wave = skin.waveform();
    assert_eq!(wave.len(), 576);
    assert!(wave.iter().all(|&s| s == 0.0));
    // and once it is gone, what plays
    quiet.set(false);
    assert_eq!(skin.waveform(), player.borrow().waveform());
    assert_eq!(skin.spectrum(), player.borrow().spectrum());
}
