// SPDX-License-Identifier: GPL-3.0-or-later

//! A music source's playlists down the side of the library's window, each a row under
//! its source.

mod common;

use alpaca_app::{command, App, LIBRARY_WINDOW};
use alpaca_ui::browser::{Narrow, Pane};

use std::sync::Arc;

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

/// A press on the mark at the end of the shop's row, which shows or hides its playlists.
fn fold(app: &mut App) {
    let (_, y) = library_row(Pane::Side, Narrow::Two, SHOP);
    // the list down the side ends at 194; the mark is before the strip it scrolls by
    library_click(app, (194 - 12 - 11, y), false);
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
    // the shop's playlists are out of sight until the mark at the end of its row is
    // pressed: under the shop there is no row to press
    side(&mut app, MIX);
    assert_eq!(app.library_place(), "Music");
    // the mark shows them, and picks nothing
    fold(&mut app);
    assert_eq!(app.library_place(), "Music");
    // the shop's one playlist, under the shop: picked, the place of its tracks says
    // that the shop is asked for them
    library_click(&mut app, library_row(Pane::Side, Narrow::Two, MIX), false);
    app.step();
    assert_eq!(app.library_note(), "Asking The Shop…");
    // then it shows what is on it, under its name and what the shop says of it
    answered(&mut app);
    assert_eq!(app.library_note(), "");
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
    // a search that finds nothing in it says so where the tracks would be
    app.type_text(LIBRARY_WINDOW, "zz");
    answered(&mut app);
    assert_eq!(app.library_note(), "Nothing found");
    for _ in 0..2 {
        app.key_in(LIBRARY_WINDOW, "delete");
    }
    answered(&mut app);
    assert_eq!(app.library_note(), "");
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
}

#[test]
fn a_sources_playlists_fold_away_and_which_show_is_kept() {
    let mut app = with_shop("library-folds");
    app.command(command::LIBRARY);
    answered(&mut app);
    fold(&mut app);
    side(&mut app, MIX);
    assert_eq!(app.library_place(), "A Mix");
    // hidden again while one of them is picked, the shop itself is picked
    fold(&mut app);
    assert_eq!(
        (app.library_place().as_str(), tracks(&app).as_str()),
        ("The Shop", "3 tracks")
    );
    side(&mut app, MIX);
    assert_eq!(app.library_place(), "The Shop", "no row under the shop");
    // with the keys on the shop's row, the arrow right shows them and the arrow left
    // hides them
    side(&mut app, SHOP);
    app.key_in(LIBRARY_WINDOW, "right");
    app.key_in(LIBRARY_WINDOW, "end");
    answered(&mut app);
    assert_eq!(app.library_place(), "A Mix");
    side(&mut app, SHOP);
    app.key_in(LIBRARY_WINDOW, "left");
    app.key_in(LIBRARY_WINDOW, "end");
    answered(&mut app);
    assert_eq!(
        app.library_place(),
        "The Shop",
        "the shop is the last row again"
    );
    fold(&mut app);
    // a right click on the mark is one on the shop's row: the shop is picked, and
    // the menu is about it
    side(&mut app, 1);
    app.take_requests();
    let (_, y) = library_row(Pane::Side, Narrow::Two, SHOP);
    library_right_click(&mut app, (194 - 12 - 11, y));
    assert_eq!(app.take_requests().len(), 1, "the row's menu");
    assert_eq!(app.library_place(), "The Shop");
    // and the keys go to the list down the side, as after a press on the row
    app.key_in(LIBRARY_WINDOW, "up");
    answered(&mut app);
    assert_eq!(app.library_place(), "Files");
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
    // and the playlist is under it again: what showed under a source is kept
    side(&mut app, MIX);
    assert_eq!(app.library_place(), "A Mix");
}

#[test]
fn a_playlist_is_asked_for_again_with_the_button_before_play() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let (mixed, lists) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let shop = Shop {
        mixed: mixed.clone(),
        lists: lists.clone(),
        ..Shop::default()
    };
    let mut app = with("library-refresh", shop);
    let asked = || mixed.load(Ordering::Relaxed);
    let listed = || lists.load(Ordering::Relaxed);
    app.command(command::LIBRARY);
    answered(&mut app);
    fold(&mut app);
    side(&mut app, MIX);
    assert_eq!((tracks(&app).as_str(), asked()), ("2 tracks", 1));
    // looked at again it is as the shop said it: the shop is not asked twice
    side(&mut app, SHOP);
    side(&mut app, MIX);
    assert_eq!(asked(), 1);
    // the button left of Play asks the shop again, and the tracks are what it says now
    let press = |app: &mut App| {
        let frame = {
            let windows = app.windows();
            let window = windows.iter().find(|v| v.id == LIBRARY_WINDOW);
            window.expect("the library's window").frame
        };
        library_click(app, (frame.w - 290, frame.h - 23), false);
    };
    app.take_requests();
    assert_eq!(listed(), 1);
    press(&mut app);
    answered(&mut app);
    assert_eq!((tracks(&app).as_str(), asked()), ("2 tracks", 2));
    // its playlists are asked for again as well: the playlist may be another by now
    assert_eq!(listed(), 2);
    assert_eq!(app.take_requests(), [], "no folder is asked for here");
    // among all the music the place of the button is empty: nothing is asked again
    side(&mut app, 1);
    press(&mut app);
    answered(&mut app);
    assert_eq!((asked(), listed(), app.take_requests()), (2, 2, vec![]));
}
