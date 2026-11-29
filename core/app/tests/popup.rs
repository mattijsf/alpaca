// SPDX-License-Identifier: GPL-3.0-or-later

//! A menu the app draws for a shell with no menus: its rows are the menu's items.

mod common;

use alpaca_app::{command, menu_items, Menu, MenuPainter, MenuPick};

use common::*;

#[test]
fn a_drawn_menu_has_a_row_for_each_item() {
    let app = start("", &scratch("popup"));
    let items = app.menu_items(Menu::Popup);
    let mut painter = MenuPainter::new(&resources(), true, 1.0);
    let menu = painter.lay_out(&items, str::to_uppercase);
    let (w, h) = menu.size();
    assert!(w > 100 && h > 26 * 5, "{w} by {h}");

    // every row of the menu picks what the item at its place is
    let first = menu.next(None, false).expect("a row to pick");
    let at = menu.row_frame(first);
    assert_eq!(menu.row_at(at.x + at.w / 2, at.y + at.h / 2), Some(first));
    let commands = (0..items.len())
        .filter_map(|row| match menu.pick(row) {
            Some(MenuPick::Command(id)) => Some(id),
            _ => None,
        })
        .collect::<Vec<i32>>();
    assert!(commands.contains(&command::ABOUT), "{commands:?}");
    assert!(
        (0..items.len())
            .any(|row| matches!(menu.pick(row), Some(MenuPick::Sub(sub)) if !sub.is_empty())),
        "a row that opens another menu"
    );
    assert_eq!(menu.pick(items.len()), None, "past the last row");

    // drawn: solid in the middle, clear at the round corner, and the lit row differs
    let plain = painter.pixels(&menu, None);
    assert_eq!(plain.len(), (w * h) as usize);
    assert_eq!(plain[(h / 2 * w + w / 2) as usize] >> 24, 0xff);
    assert_eq!(plain[0] >> 24, 0, "the corner");
    assert_ne!(plain, painter.pixels(&menu, Some(first)));
}

#[test]
fn a_line_and_a_gray_item_cannot_be_picked() {
    let items = menu_items("C\t7\t0\t0\tOne\tctrl+o\nS\nC\t8\t0\t1\tGray\t\n>\tEmpty\n<\n");
    let mut painter = MenuPainter::new(&resources(), false, 2.0);
    let menu = painter.lay_out(&items, |key| key.to_string());
    assert_eq!(menu.pick(0), Some(MenuPick::Command(7)));
    assert_eq!(menu.pick(1), None, "a line");
    assert_eq!(menu.pick(2), None, "a gray command");
    assert_eq!(menu.pick(3), None, "a menu with nothing in it");
    assert_eq!(menu.next(Some(0), false), Some(0), "the one row there is");
}
