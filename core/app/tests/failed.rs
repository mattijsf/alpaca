// SPDX-License-Identifier: GPL-3.0-or-later

//! A song that cannot be played, in the app: the windows say why for a moment, and the
//! listener is told when the player stopped because of several in a row.

mod common;

use std::io::Read;
use std::sync::Arc;
use std::time::{Duration, Instant};

use alpaca_app::{command, App, Options, Request};
use alpaca_player::{Player, Status};
use alpaca_sources::{Answer, MusicSource, Question, Track};

use common::*;

/// A source whose tracks are all away.
struct Away;

impl MusicSource for Away {
    fn id(&self) -> &'static str {
        "away"
    }

    fn name(&self) -> &'static str {
        "Away"
    }

    fn ask(&self, _: &Question, _: u32) -> Result<Answer, String> {
        Ok(Answer::default())
    }

    fn audio(&self, _: &str, _: i32) -> Result<Box<dyn Read + Send>, String> {
        Err("Away: the shop is closed".into())
    }
}

#[test]
fn the_windows_say_why_a_song_could_not_be_played_and_that_the_player_stopped() {
    let config = scratch("failed");
    let mut app = App::with(
        Options::default(),
        &resources(),
        (1728, 1000),
        Some(config),
        Player::silent(),
    );
    app.start();
    app.step();
    app.step();
    app.take_requests();
    app.command(command::LIBRARY);
    {
        let mut player = app.player.borrow_mut();
        player.set_sources(vec![Arc::new(Away)]);
        for id in ["a", "b", "c", "d"] {
            let track = Track {
                id: id.into(),
                title: format!("Song {id}"),
                ..Track::default()
            };
            player.add_track("away", &track);
        }
        player.play_index(0);
    }
    let over = Instant::now() + Duration::from_secs(10);
    let mut requests = Vec::new();
    while app.player.borrow().status() != Status::Stopped {
        assert!(Instant::now() < over, "the player never stopped");
        app.step();
        requests.extend(app.take_requests());
        std::thread::sleep(Duration::from_millis(5));
    }
    app.step();
    requests.extend(app.take_requests());
    // three could not be played: the player stopped at the third and the listener is told
    let told = "Stopped: 3 songs in a row could not be played.\n\n\
                Could not play Song c: Away: the shop is closed";
    assert_eq!(app.player.borrow().index(), 2);
    assert!(
        requests.contains(&Request::Error(told.into())),
        "{requests:?}"
    );
    // and the library's bottom line says which song and why, for a moment
    let says = app.library_says();
    assert!(
        says.starts_with("Could not play Song c: Away: the shop is closed  ·  "),
        "{says}"
    );
    assert!(app.next_due_ms() >= 0);
}
