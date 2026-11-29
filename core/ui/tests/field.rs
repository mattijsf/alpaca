// SPDX-License-Identifier: GPL-3.0-or-later

//! A line being typed: letters go in at the caret, keys move it and select.

use alpaca_ui::field::Field;

#[test]
fn typing_goes_in_at_the_caret_and_replaces_what_is_selected() {
    let mut field = Field::default();
    field.insert("124");
    assert_eq!((field.text(), field.caret()), ("124", 3));
    assert!(field.key("left"));
    field.insert("3");
    assert_eq!((field.text(), field.caret()), ("1234", 3));

    // a field made with a text has all of it selected: typing takes its place
    let mut field = Field::new("http://old");
    assert_eq!(field.selected(), "http://old");
    field.insert("new");
    assert_eq!((field.text(), field.selected()), ("new", ""));

    // what a line cannot hold: a line's end is a space, a control code goes
    field.insert(" a\nb\u{7}c\t");
    assert_eq!(field.text(), "new a bc ");
}

#[test]
fn keys_move_the_caret_select_and_delete() {
    let mut field = Field::default();
    field.insert("abcd");
    assert!(field.key("home") && field.caret() == 0);
    assert!(field.key("shift+right") && field.key("shift+right"));
    assert_eq!(field.selected(), "ab");
    // an arrow without Shift goes to that end of the selection
    assert!(field.key("right"));
    assert_eq!((field.caret(), field.selected()), (2, ""));
    assert!(field.key("shift+end"));
    assert_eq!(field.selected(), "cd");
    assert!(field.key("delete"));
    assert_eq!(field.text(), "ab");
    assert!(field.key("delete"));
    assert_eq!((field.text(), field.caret()), ("a", 1));
    assert!(field.key("home") && field.key("forwarddelete"));
    assert_eq!(field.text(), "");
    assert!(
        field.key("delete"),
        "nothing left to delete is still the field's key"
    );
    assert!(!field.key("up") && !field.key("q") && !field.key("shift+ctrl+a"));

    field.insert("all of it");
    assert!(field.key("ctrl+a"));
    assert_eq!(field.selected(), "all of it");
}

#[test]
fn the_caret_stands_between_letters_of_any_width() {
    let mut field = Field::default();
    field.insert("aé日");
    assert_eq!(field.caret(), 6);
    assert!(field.key("left"));
    assert_eq!(
        field.caret(),
        3,
        "before the three bytes of the last letter"
    );
    assert!(field.key("left"));
    assert_eq!(field.caret(), 1);
    // a place inside a letter is the one before it
    field.place(2, false);
    assert_eq!(field.caret(), 1);
    field.place(99, true);
    assert_eq!(field.selected(), "é日");
    assert!(field.key("delete"));
    assert_eq!(field.text(), "a");
}
