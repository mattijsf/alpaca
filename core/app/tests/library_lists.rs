// SPDX-License-Identifier: GPL-3.0-or-later

//! A music source's playlists down the side of the library's window, each a row under
//! its source.

mod common;

use alpaca_app::{command, App, LIBRARY_WINDOW};
use alpaca_ui::browser::{Narrow, Pane};

use common::shop::*;
use common::*;

/// The rows down the side with the shop there: the places under their headings, the
/// files, the shop, and under the shop its playlist.
const SHOP: i32 = 13;
const MIX: i32 = 14;

fn side(app: &mut App, row: i32) {
    library_click(app, library_row(Pane::Side, Narrow::Two, row), false);
    answered(app);
}

/// How many tracks the window says it shows: the end of the line at its bottom, which
/// may start by saying that a track of the shop could not be played.
fn tracks(app: &App) -> String {
    let says = app.library_says();
    says.rsplit("  ·  ").next().unwrap_or_default().to_string()
}

#[test]
fn a_sources_playlists_are_rows_under_the_source() {
    let mut app = with_shop("library-lists");
    app.command(command::LIBRARY);
    answered(&mut app);
    // the shop's one playlist, under the shop: picked, it shows what is on it, under
    // its name and what the shop says of it
    side(&mut app, MIX);
    assert_eq!(app.library_place(), "A Mix");
    assert_eq!(app.library_says(), "2 tracks");
    let head = ("A Mix".to_string(), "2 tracks".to_string());
    assert_eq!(app.library_head(), Some(head));
    // in the playlist's order, the track the library does not hold and the one it does
    app.key_in(LIBRARY_WINDOW, "return");
    let hail = ("Sky - Hail".to_string(), "source:shop/x1".to_string());
    let rain = ("Sky - Rain".to_string(), "source:shop/r1".to_string());
    assert_eq!(played(&app), [hail.clone(), rain.clone()]);
    // what is typed searches the playlist; Escape shows all of it again
    app.type_text(LIBRARY_WINDOW, "rai");
    answered(&mut app);
    assert_eq!(tracks(&app), "1 track");
    app.key_in(LIBRARY_WINDOW, "escape");
    answered(&mut app);
    assert_eq!(tracks(&app), "2 tracks");
    // the row above it is the shop with all the library holds of it
    side(&mut app, SHOP);
    assert_eq!(app.library_place(), "The Shop");
    assert_eq!(tracks(&app), "3 tracks");
    // the row pressed twice plays the playlist, though another place showed
    app.player.borrow_mut().clear();
    library_click(&mut app, library_row(Pane::Side, Narrow::Two, MIX), true);
    answered(&mut app);
    assert_eq!(played(&app), [hail, rain]);
    // the keys go down the side to it: it is the last row there
    app.key_in(LIBRARY_WINDOW, "up");
    answered(&mut app);
    assert_eq!(app.library_place(), "The Shop");
    app.key_in(LIBRARY_WINDOW, "end");
    answered(&mut app);
    assert_eq!(
        (app.library_place().as_str(), tracks(&app).as_str()),
        ("A Mix", "2 tracks")
    );
    // the place of all the playlists has it as before
    side(&mut app, 10);
    assert_eq!(tracks(&app), "1 playlist");
    // left at a playlist, the window opens again at the playlist's source: the place
    // that is there before the source has said its playlists
    side(&mut app, MIX);
    assert_eq!(app.library_place(), "A Mix");
    app.command(command::LIBRARY);
    assert!(!app.library_shown());
    app.command(command::LIBRARY);
    answered(&mut app);
    assert_eq!(app.library_place(), "The Shop");
    // and the playlist is under it again
    side(&mut app, MIX);
    assert_eq!(app.library_place(), "A Mix");
}
