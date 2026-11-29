// SPDX-License-Identifier: GPL-3.0-or-later

//! What the app asks in a window of its own: a stream's address, a song to jump to, a
//! time to jump to.

mod common;

use alpaca_app::{command, App, DIALOG_WINDOW};
use alpaca_player::Status;

use common::*;

/// The frame of the dialog among the app's windows.
fn dialog(app: &App) -> alpaca_app::Area {
    let windows = app.windows();
    let view = windows.iter().find(|view| view.id == DIALOG_WINDOW);
    view.expect("the dialog shows").frame
}

#[test]
fn a_streams_address_is_typed_into_the_apps_own_window() {
    let mut app = start("", &scratch("dialog-url"));
    app.take_requests();
    app.command(command::ADD_URL);
    assert_eq!(app.take_requests(), [], "nothing is asked of the shell");
    assert!(app.dialog_shown() && app.takes_text(DIALOG_WINDOW));
    assert_ne!(app.step(), 0, "a window came");
    let frame = dialog(&app);
    assert!(frame.w > 300 && frame.h > 100, "{frame:?}");
    // above every window of the skin and the app, as the last but a tooltip
    assert_eq!(
        app.windows().last().map(|view| view.id),
        Some(DIALOG_WINDOW)
    );

    // not an address: nothing is added, and the dialog is gone
    assert!(app.type_text(DIALOG_WINDOW, "ftp://not.a.stream/"));
    assert!(app.key_in(DIALOG_WINDOW, "return"));
    assert!(!app.dialog_shown());
    assert_eq!(app.player.borrow().entries().len(), 0);
    assert!(!app.type_text(DIALOG_WINDOW, "x"), "no window to type in");

    // an address is added, and Escape leaves without one
    app.command(command::ADD_URL);
    app.type_text(DIALOG_WINDOW, "http://radio.example/stream");
    assert_eq!(app.selected_text(), "");
    app.key_in(DIALOG_WINDOW, "ctrl+a");
    assert_eq!(app.selected_text(), "http://radio.example/stream");
    app.key_in(DIALOG_WINDOW, "return");
    assert_eq!(app.player.borrow().entries().len(), 1);
    app.command(command::ADD_URL);
    app.type_text(DIALOG_WINDOW, "http://other.example/");
    app.key_in(DIALOG_WINDOW, "escape");
    assert!(!app.dialog_shown());
    assert_eq!(app.player.borrow().entries().len(), 1);
}

#[test]
fn a_song_is_jumped_to_by_a_part_of_its_name() {
    let (mut app, _dir) = with_songs(
        "dialog-jump",
        &["Blue Monday.wav", "Black Dog.wav", "Monday Morning.wav"],
    );
    // J, as in Winamp
    assert!(app.key("j"));
    assert!(app.dialog_shown());
    app.step();
    // every word typed has to be in the name, in any case and any order
    app.type_text(DIALOG_WINDOW, "MON bl");
    app.step();
    app.key_in(DIALOG_WINDOW, "return");
    assert!(!app.dialog_shown());
    assert_eq!(app.player.borrow().index(), 0);
    assert_eq!(app.player.borrow().status(), Status::Playing);

    // the arrows choose among what was found
    app.command(command::JUMP_TO_FILE);
    app.type_text(DIALOG_WINDOW, "monday");
    app.key_in(DIALOG_WINDOW, "down");
    app.key_in(DIALOG_WINDOW, "return");
    assert_eq!(titles(&app)[app.player.borrow().index()], "Monday Morning");

    // nothing found: Return changes nothing
    app.command(command::JUMP_TO_FILE);
    app.type_text(DIALOG_WINDOW, "no such song");
    app.key_in(DIALOG_WINDOW, "return");
    assert_eq!(titles(&app)[app.player.borrow().index()], "Monday Morning");
}

#[test]
fn a_time_in_the_song_is_jumped_to() {
    let (mut app, _dir) = with_songs("dialog-time", &["a.wav"]);
    app.command(command::PLAY);
    app.command(command::PAUSE);
    assert!(app.key("ctrl+j"));
    app.type_text(DIALOG_WINDOW, "0:00.5");
    app.key_in(DIALOG_WINDOW, "return");
    assert_eq!(app.player.borrow().position_ms(), 0, "not a time");
    app.command(command::JUMP_TO_TIME);
    app.type_text(DIALOG_WINDOW, "1");
    app.key_in(DIALOG_WINDOW, "return");
    assert_eq!(app.player.borrow().position_ms(), 1000, "a second in");
    app.command(command::JUMP_TO_TIME);
    app.type_text(DIALOG_WINDOW, "0:00");
    app.key_in(DIALOG_WINDOW, "return");
    assert_eq!(app.player.borrow().position_ms(), 0);
}

#[test]
fn the_mouse_reaches_the_dialog_before_what_is_under_it() {
    let (mut app, _dir) = with_songs("dialog-mouse", &["a.wav", "b.wav"]);
    app.command(command::JUMP_TO_FILE);
    app.step();
    let frame = dialog(&app);
    let zoom = app.zoom();
    // a place in layout pixels for a point of the desktop
    let layout = |x: i32, y: i32| (x / zoom, y / zoom);

    // its Cancel button, bottom right beside the one that takes the answer
    let (x, y) = layout(frame.x + frame.w - 170, frame.y + frame.h - 26);
    app.set_pointer_point(frame.x + frame.w - 170, frame.y + frame.h - 26);
    app.pointer_down(x, y, 1);
    app.set_pointer_point(frame.x + frame.w - 170, frame.y + frame.h - 26);
    app.pointer_up(x, y);
    assert!(!app.dialog_shown(), "Cancel closes it");

    // dragged by its title it moves
    app.command(command::JUMP_TO_FILE);
    app.step();
    let frame = dialog(&app);
    let (px, py) = (frame.x + 150, frame.y + 20);
    app.set_pointer_point(px, py);
    app.pointer_down(px / zoom, py / zoom, 2);
    app.set_pointer_point(px + 30, py + 40);
    app.pointer_move((px + 30) / zoom, (py + 40) / zoom);
    app.set_pointer_point(px + 30, py + 40);
    app.pointer_up((px + 30) / zoom, (py + 40) / zoom);
    app.step();
    let moved = dialog(&app);
    assert_eq!((moved.x, moved.y), (frame.x + 30, frame.y + 40));
}
