// SPDX-License-Identifier: GPL-3.0-or-later

//! A popup menu: as wide as its widest row, and which row a point or a key lands on.

use alpaca_ui::menu::{Row, Sheet};
use alpaca_ui::text::UiFonts;

fn fonts() -> UiFonts {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../resources/fonts/LiberationSans.ttf"
    );
    UiFonts::new(std::fs::read(file).ok(), None)
}

fn command(text: &str, key: &str, enabled: bool, opens: bool) -> Row {
    Row::Command {
        text: text.into(),
        key: key.into(),
        checked: false,
        enabled,
        opens,
    }
}

fn rows() -> Vec<Row> {
    vec![
        command("Play", "X", true, false),
        Row::Line,
        command("Gray", "", false, false),
        command("Skins", "", true, true),
    ]
}

#[test]
fn a_menu_is_as_wide_as_its_widest_row() {
    let mut fonts = fonts();
    let short = Sheet::new(&mut fonts, rows(), 1.0);
    let mut longer = rows();
    longer.push(command(
        "A command with a long name and a key",
        "Ctrl+Shift+K",
        true,
        false,
    ));
    let long = Sheet::new(&mut fonts, longer, 1.0);
    assert!(long.size().0 > short.size().0);
    assert!(long.size().1 > short.size().1, "a row more is higher");
    // twice as sharp: twice the pixels, a few for rounding
    let sharp = Sheet::new(&mut fonts, rows(), 2.0);
    assert!((sharp.size().0 - 2 * short.size().0).abs() <= 2);
    assert!((sharp.size().1 - 2 * short.size().1).abs() <= 4);
}

#[test]
fn a_point_is_on_a_command_that_can_be_picked_or_on_none() {
    let mut fonts = fonts();
    let sheet = Sheet::new(&mut fonts, rows(), 1.0);
    let middle = |row: usize| {
        let at = sheet.row_rect(row);
        (at.left + at.width / 2, at.top + at.height / 2)
    };
    let on = |row: usize| sheet.row_at(middle(row).0, middle(row).1);
    assert_eq!(on(0), Some(0));
    assert_eq!(on(1), None, "a line");
    assert_eq!(on(2), None, "a gray command");
    assert_eq!(on(3), Some(3));
    assert_eq!(sheet.row_at(-1, middle(0).1), None, "left of the menu");
    assert_eq!(sheet.row_at(sheet.size().0, middle(0).1), None);
    assert_eq!(sheet.row_at(5, 0), None, "the room over the first row");
    assert!(sheet.picks(0) && !sheet.picks(1) && !sheet.picks(2) && !sheet.picks(9));
}

#[test]
fn the_keys_go_round_the_commands_that_can_be_picked() {
    let mut fonts = fonts();
    let sheet = Sheet::new(&mut fonts, rows(), 1.0);
    assert_eq!(sheet.next(None, false), Some(0));
    assert_eq!(
        sheet.next(Some(0), false),
        Some(3),
        "past the line and the gray one"
    );
    assert_eq!(sheet.next(Some(3), false), Some(0), "round to the first");
    assert_eq!(sheet.next(None, true), Some(3));
    assert_eq!(sheet.next(Some(0), true), Some(3), "round to the last");
    assert_eq!(sheet.next(Some(3), true), Some(0));

    let none = Sheet::new(
        &mut fonts,
        vec![Row::Line, command("Gray", "", false, false)],
        1.0,
    );
    assert_eq!(none.next(None, false), None);
    assert_eq!(
        Sheet::new(&mut fonts, Vec::new(), 1.0).next(None, true),
        None
    );
}
