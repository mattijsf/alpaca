// SPDX-License-Identifier: GPL-3.0-or-later

//! A dialog: its field takes what is typed, its list is gone through by the keys and the
//! wheel, and a button or a key takes the answer.

use alpaca_ui::dialog::{Dialog, Entry, Input, Outcome, Spot};
use alpaca_ui::paint::{draw, Shape};
use alpaca_ui::panel::Palette;
use alpaca_ui::text::UiFonts;
use alpaca_ui::Canvas;

fn fonts() -> UiFonts {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../resources/fonts/LiberationSans.ttf"
    );
    UiFonts::new(std::fs::read(file).ok(), None)
}

fn entry(row: usize) -> Entry {
    Entry {
        text: format!("Song {row}"),
        aside: "3:00".into(),
    }
}

/// The first place where `spot` is, looking along a line down the middle and across.
fn find(dialog: &Dialog, spot: Spot) -> (i32, i32) {
    let (w, h) = dialog.size();
    (0..h)
        .flat_map(|y| (0..w).step_by(7).map(move |x| (x, y)))
        .find(|(x, y)| dialog.spot(*x, *y) == Some(spot))
        .unwrap_or_else(|| panic!("no {spot:?}"))
}

#[test]
fn what_is_typed_goes_into_the_field_and_return_takes_it() {
    let mut dialog = Dialog::new(
        "Add URL",
        "A stream's address",
        "Add",
        false,
        Palette::dark(),
    );
    assert_eq!(dialog.chosen(), None, "no list");
    assert_eq!(dialog.typed("http://a"), Outcome::Typed);
    assert_eq!(dialog.key("left"), Outcome::Changed, "the caret moved");
    assert_eq!(dialog.key("delete"), Outcome::Typed);
    assert_eq!(dialog.field.text(), "http://a".replace("/a", "a"));
    assert_eq!(dialog.key("f9"), Outcome::Nothing);
    assert_eq!(dialog.typed(""), Outcome::Nothing);
    assert_eq!(dialog.key("return"), Outcome::Done);
    assert_eq!(dialog.key("escape"), Outcome::Cancel);
    // without a list it is lower
    let with_list = Dialog::new("Jump", "", "Jump", true, Palette::dark());
    assert!(with_list.size().1 > dialog.size().1 + 200);
}

#[test]
fn the_keys_and_the_wheel_go_through_a_long_list() {
    let mut dialog = Dialog::new("Jump to file", "", "Jump", true, Palette::dark());
    assert_eq!(dialog.chosen(), None, "an empty list");
    dialog.set_rows(25);
    assert_eq!((dialog.chosen(), dialog.shown()), (Some(0), (0, 10)));
    assert_eq!(dialog.key("up"), Outcome::Changed);
    assert_eq!(dialog.chosen(), Some(0), "not past the first");
    for _ in 0..11 {
        dialog.key("down");
    }
    assert_eq!((dialog.chosen(), dialog.shown()), (Some(11), (2, 10)));
    dialog.key("pagedown");
    dialog.key("pagedown");
    assert_eq!((dialog.chosen(), dialog.shown()), (Some(24), (15, 10)));
    dialog.key("pageup");
    assert_eq!(dialog.chosen(), Some(15));

    // the wheel moves the rows shown, not the row chosen
    assert!(dialog.wheel(-3));
    assert_eq!((dialog.chosen(), dialog.shown()), (Some(15), (12, 10)));
    assert!(
        dialog.wheel(100) && !dialog.wheel(1),
        "to the end and no further"
    );
    assert_eq!(dialog.shown(), (15, 10));

    // another list: from its first row again
    dialog.set_rows(3);
    assert_eq!((dialog.chosen(), dialog.shown()), (Some(0), (0, 3)));
    assert!(!dialog.wheel(1), "all of a short list shows");
}

#[test]
fn the_mouse_presses_buttons_chooses_rows_and_puts_the_caret() {
    let mut fonts = fonts();
    let mut dialog = Dialog::new(
        "Jump to file",
        "Type a part of its name",
        "Jump",
        true,
        Palette::light(),
    );
    dialog.set_rows(4);
    dialog.typed("abcdef");

    // a press on a row chooses it; a second one takes the answer
    let (x, y) = find(&dialog, Spot::Row(2));
    assert_eq!(dialog.press(&mut fonts, x, y, 1.0), Some(Spot::Row(2)));
    assert_eq!(dialog.release(x, y, false), Outcome::Changed);
    assert_eq!(dialog.chosen(), Some(2));
    dialog.press(&mut fonts, x, y, 1.0);
    assert_eq!(dialog.release(x, y, true), Outcome::Done);
    assert_eq!(
        dialog.spot(x, y + 24 * 2),
        None,
        "under the last row there is"
    );

    // a press in the field puts the caret there, a drag selects
    let (fx, fy) = find(&dialog, Spot::Field);
    dialog.press(&mut fonts, fx, fy, 1.0);
    assert_eq!(dialog.field.caret(), 0, "at its left edge");
    assert!(dialog.drag(&mut fonts, fx + 400, fy, 1.0));
    assert_eq!(dialog.field.selected(), "abcdef");
    dialog.release(fx + 400, fy, false);

    // a button does what it says when the mouse comes up on it
    let (x, y) = find(&dialog, Spot::Done);
    dialog.press(&mut fonts, x, y, 1.0);
    assert_eq!(
        dialog.release(0, 0, false),
        Outcome::Changed,
        "let go elsewhere"
    );
    dialog.press(&mut fonts, x, y, 1.0);
    assert_eq!(dialog.release(x, y, false), Outcome::Done);
    for leaves in [Spot::Cancel, Spot::Close] {
        let (x, y) = find(&dialog, leaves);
        dialog.press(&mut fonts, x, y, 1.0);
        assert_eq!(dialog.release(x, y, false), Outcome::Cancel);
    }
    assert_eq!(dialog.spot(200, 10), Some(Spot::Title));
    assert_eq!(
        dialog.release(5, 5, false),
        Outcome::Nothing,
        "nothing was pressed"
    );
}

#[test]
fn a_dialog_draws_as_many_shapes_whatever_it_shows() {
    let mut fonts = fonts();
    let mut dialog = Dialog::new(
        "Jump to file",
        "Type a part of its name",
        "Jump",
        true,
        Palette::dark(),
    );
    let empty = dialog.draw(&mut fonts, true, 1.0, &entry).len();
    dialog.set_rows(40);
    dialog.typed("a long text that does not fit in the field, so that it has to move to the left");
    dialog.key("shift+home");
    let full = dialog.draw(&mut fonts, false, 1.0, &entry);
    assert_eq!(full.len(), empty);

    // drawn: solid in the middle, clear outside its round corners
    let (w, h) = dialog.pixels(2.0);
    let mut canvas = Canvas::new(w, h);
    let shapes = dialog.draw(&mut fonts, true, 2.0, &entry);
    draw(&mut canvas, &mut fonts, &shapes, None);
    let alpha = |x: i32, y: i32| canvas.pixels[(y * w + x) as usize] >> 24;
    assert_eq!(alpha(w / 2, h / 2), 0xff);
    assert_eq!(alpha(0, 0), 0);
}

#[test]
fn a_dialog_without_cancel_has_only_its_done_button() {
    let mut fonts = fonts();
    let mut dialog = Dialog::new("Skin browser", "", "Done", true, Palette::dark());
    dialog.cancel = false;
    let (w, h) = dialog.size();
    let button_y = h - 26;
    // the done button at the right answers; where Cancel would have been is empty
    assert_eq!(dialog.spot(w - 40, button_y), Some(Spot::Done));
    assert_eq!(dialog.spot(w - 150, button_y), None);
    let shapes = dialog.draw(&mut fonts, true, 1.0, &entry);
    assert!(!shapes.is_empty());
}

#[test]
fn a_form_dialog_cycles_inputs_masks_secrets_and_blocks_submit_while_busy() {
    let mut fonts = fonts();
    let inputs = vec![
        Input::new("Server", "https://example.org", false, "music.local"),
        Input::new("Password", "", true, ""),
    ];
    let mut dialog = Dialog::form(
        "Sign in",
        "Tab moves between fields",
        "Sign In",
        inputs,
        Palette::dark(),
    );
    assert!(dialog.is_form());
    // focus starts on the first empty input (password)
    assert!(dialog.active_secret());
    assert_eq!(dialog.typed("s3cr3t"), Outcome::Typed);
    assert_eq!(dialog.values(), ["music.local", "s3cr3t"]);

    // Shift+Tab moves back to Server; Tab moves forward again
    assert_eq!(dialog.key("shift+tab"), Outcome::Changed);
    assert!(!dialog.active_secret());
    assert_eq!(dialog.typed(":4533"), Outcome::Typed);
    assert_eq!(dialog.values(), ["music.local:4533", "s3cr3t"]);
    assert_eq!(dialog.key("tab"), Outcome::Changed);
    assert!(dialog.active_secret());

    // drawn shapes mask the password with bullets and never contain the raw secret
    let shapes = dialog.draw(&mut fonts, true, 1.0, &entry);
    let texts: Vec<&str> = shapes
        .iter()
        .filter_map(|s| match s {
            Shape::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(texts.contains(&"••••••"), "{texts:?}");
    assert!(!texts.iter().any(|t| t.contains("s3cr3t")));

    // busy disables typing and Return, while Escape still cancels
    dialog.busy = true;
    assert_eq!(dialog.typed("x"), Outcome::Nothing);
    assert_eq!(dialog.key("return"), Outcome::Nothing);
    assert_eq!(dialog.key("escape"), Outcome::Cancel);
}
