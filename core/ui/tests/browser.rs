// SPDX-License-Identifier: GPL-3.0-or-later

//! A list of any length, and the browser window made of four of them: what the mouse and
//! the keys do. Nothing is drawn here; `golden.rs` has the pictures.

use std::time::{Duration, Instant};

use alpaca_ui::browser::{
    Browser, Narrow, Outcome, Pane, Spot, BY_BOTTOM, BY_LEFT, BY_RIGHT, BY_TOP,
};
use alpaca_ui::list::{Column, Hit, List, HEAD_H, PICTURED_H, ROW_H, TILE};
use alpaca_ui::panel::Palette;
use alpaca_ui::text::UiFonts;
use alpaca_ui::Rect;

/// A list with a line of titles and room for ten rows, at 100, 50.
fn list(count: usize) -> (List, Rect) {
    let columns = vec![Column::new("Name", 0), Column::new("Size", 60).right()];
    let mut list = List::new(columns, true);
    list.reset(count);
    (list, Rect::new(100, 50, 300, HEAD_H + 10 * ROW_H))
}

#[test]
fn a_list_shows_the_rows_that_fit_and_follows_the_row_chosen() {
    let (mut list, at) = list(1000);
    assert_eq!(list.fit(at.height), 10);
    assert_eq!(list.shown(at.height), (0, 10));
    assert_eq!(list.chosen(), None);
    list.choose(Some(500), at.height);
    assert_eq!(list.shown(at.height), (491, 10));
    list.choose(Some(100), at.height);
    assert_eq!(list.shown(at.height), (100, 10));
    list.choose(Some(5000), at.height);
    assert_eq!(list.chosen(), Some(999), "the last there is");
    // fewer rows than fit, and none
    let (small, _) = self::list(3);
    assert_eq!(small.shown(at.height), (0, 3));
    let (mut empty, _) = self::list(0);
    empty.choose(Some(0), at.height);
    assert_eq!((empty.chosen(), empty.shown(at.height)), (None, (0, 0)));
}

#[test]
fn the_keys_and_the_wheel_move_through_a_list() {
    let (mut list, at) = list(100);
    let h = at.height;
    assert!(list.key("down", h));
    assert_eq!(list.chosen(), Some(0), "down from none is the first");
    for key in ["down", "down", "pagedown"] {
        list.key(key, h);
    }
    assert_eq!(list.chosen(), Some(11));
    assert_eq!(list.shown(h), (2, 10));
    list.key("end", h);
    assert_eq!((list.chosen(), list.shown(h)), (Some(99), (90, 10)));
    list.key("down", h);
    assert_eq!(list.chosen(), Some(99), "not past the last");
    list.key("pageup", h);
    assert_eq!(list.chosen(), Some(90));
    list.key("home", h);
    assert_eq!((list.chosen(), list.shown(h)), (Some(0), (0, 10)));
    assert!(!list.key("left", h), "not a key of the list");

    assert!(list.wheel(3, h));
    assert_eq!(list.shown(h), (3, 10));
    assert!(list.wheel(1000, h));
    assert_eq!(list.shown(h), (90, 10));
    assert!(!list.wheel(1, h), "it is at its end");
    assert!(list.wheel(-1000, h));
    assert_eq!(list.shown(h), (0, 10));
    // the wheel does not choose
    assert_eq!(list.chosen(), Some(0));
}

#[test]
fn the_mouse_finds_rows_titles_and_the_handle() {
    let (mut list, at) = list(100);
    let row = |n: i32| at.top + HEAD_H + n * ROW_H + ROW_H / 2;
    assert_eq!(list.hit(at, 110, at.top + 5), Some(Hit::Head(0)));
    assert_eq!(
        list.hit(at, at.right() - 40, at.top + 5),
        Some(Hit::Head(1))
    );
    assert_eq!(list.hit(at, 110, row(0)), Some(Hit::Row(0)));
    assert_eq!(list.hit(at, 110, row(9)), Some(Hit::Row(9)));
    assert_eq!(list.hit(at, at.right() - 3, row(4)), Some(Hit::Bar));
    assert_eq!(list.hit(at, 99, row(0)), None);
    assert_eq!(list.hit(at, 110, at.bottom()), None);

    assert_eq!(list.press(at, 110, row(4)), Some(Hit::Row(4)));
    assert_eq!(list.chosen(), Some(4));
    list.release();
    // the handle dragged to the bottom shows the last rows, and back up the first
    list.press(at, at.right() - 3, row(0) - 6);
    assert!(list.drag(at, at.bottom() + 50));
    assert_eq!(list.shown(at.height), (90, 10));
    assert_eq!(list.hit(at, 110, row(9)), Some(Hit::Row(99)));
    assert!(list.drag(at, at.top - 50));
    assert_eq!(list.shown(at.height), (0, 10));
    list.release();
    assert!(!list.drag(at, at.bottom()), "let go");
    // a press on the strip under the handle takes the list there
    list.press(at, at.right() - 3, row(9));
    assert!(list.shown(at.height).0 > 80);
    list.release();

    // a short list has no handle: the strip is the rows'
    let (short, at) = self::list(3);
    assert_eq!(short.hit(at, at.right() - 3, row(1)), Some(Hit::Row(1)));
    assert_eq!(short.hit(at, 110, row(5)), None, "no row there");
}

#[test]
fn a_list_that_changes_length_keeps_its_place_as_far_as_it_reaches() {
    let (mut list, at) = list(100);
    list.choose(Some(50), at.height);
    list.set_count(200);
    assert_eq!((list.chosen(), list.count()), (Some(50), 200));
    list.set_count(20);
    assert_eq!(list.chosen(), None);
    assert_eq!(list.shown(at.height), (10, 10));
    list.reset(20);
    assert_eq!(list.shown(at.height), (0, 10));
}

/// A browser with rows in every list.
fn browser() -> Browser {
    let columns = vec![Column::new("Title", 0), Column::new("Length", 60).right()];
    let mut browser = Browser::new("Library", columns, Palette::default());
    browser.set_close_left(false);
    for (pane, count) in [
        (Pane::Side, 4),
        (Pane::Artists, 50),
        (Pane::Albums, 5),
        (Pane::Tracks, 500),
    ] {
        browser.list_mut(pane).reset(count);
    }
    browser
}

/// The middle of row `row` of a list of `browser`, counted from the first that shows.
fn row_at(browser: &Browser, pane: Pane, row: i32) -> (i32, i32) {
    let at = browser.rect(pane);
    let head = if pane == Pane::Side { 0 } else { HEAD_H };
    (at.left + 20, at.top + head + row * ROW_H + ROW_H / 2)
}

fn click(browser: &mut Browser, at: (i32, i32), again: bool) -> (Outcome, Outcome) {
    let mut fonts = UiFonts::new(None, None);
    let pressed = browser.press(&mut fonts, at.0, at.1, 1.0);
    (pressed, browser.release(at.0, at.1, again))
}

#[test]
fn a_press_in_a_list_chooses_a_row_and_takes_the_keys_there() {
    let mut browser = browser();
    assert_eq!(browser.focus(), Pane::Tracks);
    let at = row_at(&browser, Pane::Artists, 2);
    assert_eq!(
        browser.spot(at.0, at.1),
        Some(Spot::In(Pane::Artists, Hit::Row(2)))
    );
    assert_eq!(
        click(&mut browser, at, false),
        (Outcome::Picked(Pane::Artists), Outcome::Changed)
    );
    assert_eq!(browser.list(Pane::Artists).chosen(), Some(2));
    assert_eq!(browser.focus(), Pane::Artists);
    // the same row again picks nothing new
    assert_eq!(click(&mut browser, at, false).0, Outcome::Changed);
    // the keys are that list's now
    assert_eq!(browser.key("down"), Outcome::Picked(Pane::Artists));
    assert_eq!(browser.list(Pane::Artists).chosen(), Some(3));
    assert_eq!(browser.key("home"), Outcome::Picked(Pane::Artists));
    assert_eq!(browser.key("home"), Outcome::Nothing);

    let side = row_at(&browser, Pane::Side, 1);
    assert_eq!(
        click(&mut browser, side, false).0,
        Outcome::Picked(Pane::Side)
    );
    // a track pressed twice plays; once it is only chosen
    let track = row_at(&browser, Pane::Tracks, 3);
    assert_eq!(
        click(&mut browser, track, false),
        (Outcome::Picked(Pane::Tracks), Outcome::Changed)
    );
    assert_eq!(click(&mut browser, track, true).1, Outcome::Start);
    // a row of another list pressed twice plays all the tracks it leads to
    assert_eq!(click(&mut browser, at, true).1, Outcome::PlayAll);
    assert_eq!(click(&mut browser, side, true).1, Outcome::PlayAll);
    // not when the mouse comes up somewhere else
    let mut fonts = UiFonts::new(None, None);
    browser.press(&mut fonts, at.0, at.1, 1.0);
    assert_eq!(browser.release(track.0, track.1, true), Outcome::Changed);
}

#[test]
fn a_row_that_is_marked_stands_out_by_what_names_it() {
    use alpaca_ui::browser::Rows;
    use alpaca_ui::paint::Shape;
    let mut browser = browser();
    let palette = Palette::default();
    let mut fonts = UiFonts::new(None, None);
    // how the title of track `row` is written: whether in bold, and its color
    let mut written = |browser: &mut Browser, row: usize| {
        let cells = |row: usize| vec![format!("track {row}"), "3:07".to_string()];
        let none = |_: usize| Vec::new();
        let rows = Rows {
            side: &none,
            artists: &none,
            albums: &none,
            tracks: &cells,
            covers: &|_| None,
            thumbs: &|_| None,
            cover: None,
        };
        let shapes = browser.draw(&mut fonts, true, 1.0, &rows);
        let (count, title) = (shapes.len(), format!("track {row}"));
        let found = shapes.into_iter().find_map(|shape| match shape {
            Shape::Text {
                text, bold, color, ..
            } if text == title => Some((bold, color)),
            _ => None,
        });
        (count, found.expect("the row shows"))
    };
    let (plain, unmarked) = written(&mut browser, 2);
    assert_eq!(unmarked, (false, palette.text));
    browser.list_mut(Pane::Tracks).mark(&[2, 7]);
    assert_eq!(browser.list(Pane::Tracks).marked(), [2, 7]);
    // as many shapes as before: only what changed is drawn again
    assert_eq!(written(&mut browser, 2), (plain, (true, palette.accent)));
    assert_eq!(written(&mut browser, 7).1, (true, palette.accent));
    assert_eq!(written(&mut browser, 3).1, (false, palette.text));
    // chosen in the list the keys go to it has a chosen row's ink, and stays bold
    browser.choose(Pane::Tracks, Some(2));
    assert_eq!(written(&mut browser, 2).1, (true, palette.knob));
    // the list keeps its marks when it is counted again
    browser.list_mut(Pane::Tracks).reset(400);
    assert_eq!(written(&mut browser, 7).1, (true, palette.accent));
    browser.list_mut(Pane::Tracks).mark(&[]);
    assert_eq!(written(&mut browser, 7).1, (false, palette.text));
}

#[test]
fn the_keys_play_enqueue_go_round_the_lists_and_leave() {
    let mut browser = browser();
    assert_eq!(browser.key("return"), Outcome::Start);
    assert_eq!(browser.key("shift+return"), Outcome::Enqueue);
    let mut round = Vec::new();
    for _ in 0..4 {
        assert_eq!(browser.key("tab"), Outcome::Changed);
        round.push(browser.focus());
    }
    assert_eq!(
        round,
        [Pane::Side, Pane::Artists, Pane::Albums, Pane::Tracks]
    );
    browser.key("shift+tab");
    assert_eq!(browser.focus(), Pane::Albums);

    // what is typed goes into the field whichever list has the keys; Escape empties it
    // first and closes the window after
    assert_eq!(browser.typed("blu"), Outcome::Typed);
    assert_eq!(browser.key("delete"), Outcome::Typed);
    assert_eq!(browser.field.text(), "bl");
    assert_eq!(browser.key("left"), Outcome::Changed);
    assert_eq!(browser.key("f5"), Outcome::Nothing);
    assert_eq!(browser.key("escape"), Outcome::Typed);
    assert_eq!(browser.field.text(), "");
    assert_eq!(browser.key("escape"), Outcome::Close);
}

#[test]
fn a_title_of_the_tracks_sorts_and_turns_the_order() {
    let mut browser = browser();
    let at = browser.rect(Pane::Tracks);
    let title = (at.left + 20, at.top + 8);
    assert_eq!(
        click(&mut browser, title, false).1,
        Outcome::Sorted(Pane::Tracks)
    );
    assert_eq!(browser.list(Pane::Tracks).sorted, Some((0, false)));
    assert_eq!(
        click(&mut browser, title, false).1,
        Outcome::Sorted(Pane::Tracks)
    );
    assert_eq!(browser.list(Pane::Tracks).sorted, Some((0, true)));
    let length = (at.right() - 40, at.top + 8);
    click(&mut browser, length, false);
    assert_eq!(browser.list(Pane::Tracks).sorted, Some((1, false)));
    // a title of the artists sorts that list
    let artists = browser.rect(Pane::Artists);
    let outcome = click(&mut browser, (artists.left + 20, artists.top + 8), false).1;
    assert_eq!(outcome, Outcome::Sorted(Pane::Artists));
    assert_eq!(browser.list(Pane::Artists).sorted, Some((0, false)));
    assert_eq!(browser.list(Pane::Tracks).sorted, Some((1, false)));
    // the key that selects everything picks every track while nothing is typed
    browser.list_mut(Pane::Tracks).reset(5);
    assert_eq!(browser.key("ctrl+a"), Outcome::Picked(Pane::Tracks));
    assert_eq!(browser.list(Pane::Tracks).picked(), [(0, 4)]);
    browser.typed("x");
    assert_eq!(browser.key("ctrl+a"), Outcome::Changed, "the field's text");
    assert_eq!(browser.list(Pane::Tracks).picked(), [(0, 4)]);
}

#[test]
fn the_buttons_the_wheel_and_the_corner_do_their_work() {
    let mut browser = browser();
    let mut fonts = UiFonts::new(None, None);
    let (w, h) = browser.size();
    // the buttons, found from the bottom right
    let play = (w - 180, h - 23);
    assert_eq!(browser.spot(play.0, play.1), Some(Spot::Play));
    assert_eq!(click(&mut browser, play, false).1, Outcome::Play);
    let enqueue = (w - 80, h - 23);
    assert_eq!(click(&mut browser, enqueue, false).1, Outcome::Enqueue);
    // a third button only while the place picked brings one, before the two
    let extra = (w - 290, h - 23);
    assert_eq!(browser.spot(extra.0, extra.1), None);
    browser.extra = Some("Add Folder…".into());
    assert_eq!(browser.spot(extra.0, extra.1), Some(Spot::Extra));
    assert_eq!(click(&mut browser, extra, false).1, Outcome::Extra);
    assert_eq!(browser.spot(play.0, play.1), Some(Spot::Play));
    browser.extra = None;
    // pressed and let go elsewhere: nothing is done
    browser.press(&mut fonts, play.0, play.1, 1.0);
    assert_eq!(
        browser.release(play.0, play.1 - 200, false),
        Outcome::Changed
    );
    assert_eq!(click(&mut browser, (w - 20, 20), false).1, Outcome::Close);
    assert_eq!(browser.spot(300, 10), Some(Spot::Title));

    // the wheel turns the list under it
    let track = row_at(&browser, Pane::Tracks, 2);
    assert!(browser.wheel(track.0, track.1, 5));
    assert_eq!(browser.shown(Pane::Tracks).0, 5);
    assert_eq!(browser.shown(Pane::Artists).0, 0);
    assert!(!browser.wheel(300, 10, 5), "no list there");

    // the corner sizes the window, down to its least
    assert_eq!(browser.spot(w - 4, h - 4), Some(Spot::Grip));
    browser.press(&mut fonts, w - 4, h - 4, 1.0);
    assert_eq!(
        browser.drag(&mut fonts, w + 96, h + 46, 1.0),
        Outcome::Resized
    );
    assert_eq!(browser.size(), (w + 100, h + 50));
    assert_eq!(browser.drag(&mut fonts, 10, 10, 1.0), Outcome::Resized);
    let least = browser.size();
    assert!(least.0 >= 560 && least.1 >= 340, "{least:?}");
    assert_eq!(browser.drag(&mut fonts, 0, 0, 1.0), Outcome::Nothing);
    browser.release(0, 0, false);

    // without the two lists to narrow by the tracks have their room
    let with = browser.rect(Pane::Tracks);
    browser.panes = Narrow::None;
    let without = browser.rect(Pane::Tracks);
    assert!(without.height > with.height && without.top < with.top);
    let artists = row_at(&browser, Pane::Tracks, 0);
    assert_eq!(
        browser.spot(artists.0, artists.1),
        Some(Spot::In(Pane::Tracks, Hit::Row(5)))
    );
    browser.key("tab");
    assert_eq!(
        browser.focus(),
        Pane::Side,
        "the keys go round the lists that show"
    );

    // with one of them it has the width of both, and the keys pass the other by
    browser.panes = Narrow::One;
    assert_eq!(browser.rect(Pane::Tracks), with);
    assert_eq!(browser.rect(Pane::Artists).width, with.width);
    let albums = browser.rect(Pane::Albums);
    assert_eq!((albums.width, albums.height), (0, 0));
    let one = row_at(&browser, Pane::Artists, 1);
    let far = (one.0 + with.width / 2, one.1);
    assert_eq!(
        browser.spot(far.0, far.1),
        Some(Spot::In(Pane::Artists, Hit::Row(1)))
    );
    browser.key("tab");
    browser.key("tab");
    assert_eq!(browser.focus(), Pane::Tracks);
}

#[test]
fn rows_with_a_picture_are_higher() {
    let (mut list, at) = list(100);
    assert_eq!((list.row_height(), list.fit(at.height)), (ROW_H, 10));
    list.set_pictured(true);
    assert!(list.pictured());
    assert_eq!((list.row_height(), list.fit(at.height)), (PICTURED_H, 5));
    let third = at.top + HEAD_H + 2 * PICTURED_H + 5;
    assert_eq!(list.hit(at, 110, third), Some(Hit::Row(2)));
    list.key("end", at.height);
    assert_eq!(list.shown(at.height), (95, 5));
}

#[test]
fn a_picture_is_made_a_square_and_drawn_into_a_box() {
    use alpaca_ui::paint::{draw, Bounds, Picture, Shape};
    use alpaca_ui::Canvas;
    // four wide and two high: red at the left, blue at the right, a green column each side
    let (red, green, blue) = (0xffff_0000u32, 0xff00_ff00, 0xff00_00ff);
    let wide = Picture {
        w: 4,
        h: 2,
        pixels: vec![green, red, blue, green, green, red, blue, green],
    };
    // the middle square, as it is
    let middle = wide.square(2).unwrap();
    assert_eq!(middle.pixels, [red, blue, red, blue]);
    // made one pixel: the mean of the four
    assert_eq!(middle.square(1).unwrap().pixels, [0xff7f_007f]);
    // made larger: every pixel as often as it takes
    let large = middle.square(4).unwrap();
    assert_eq!(large.pixels[..4], [red, red, blue, blue]);
    let none = Picture {
        w: 0,
        h: 3,
        pixels: Vec::new(),
    };
    assert!(none.square(2).is_none());

    // drawn into a box of eight by eight at 2, 2: its pixels there, nothing outside
    let mut canvas = Canvas::new(12, 12);
    let mut fonts = UiFonts::new(None, None);
    let shape = Shape::Image {
        at: Bounds::new(2.0, 2.0, 8.0, 8.0),
        radius: 0.0,
        picture: std::sync::Arc::new(middle),
    };
    draw(&mut canvas, &mut fonts, std::slice::from_ref(&shape), None);
    let at = |x: i32, y: i32| canvas.pixels[(y * 12 + x) as usize];
    assert_eq!((at(3, 5), at(8, 5)), (red, blue));
    assert_eq!((at(1, 5), at(10, 5), at(5, 1), at(5, 10)), (0, 0, 0, 0));
    assert_eq!(
        shape.bounds().cut_to(&Rect::new(0, 0, 12, 12)),
        Rect::new(1, 1, 10, 10)
    );
}

#[test]
fn several_rows_are_picked_with_the_keys_that_add_and_reach() {
    let (mut list, at) = list(100);
    let row = |n: i32| at.top + HEAD_H + n * ROW_H + ROW_H / 2;
    let (alone, add, reach) = ((false, false), (true, false), (false, true));
    // a list that picks one row at a time takes the keys held as no keys at all
    list.press_with(at, 110, row(1), alone);
    list.press_with(at, 110, row(4), reach);
    assert_eq!(list.picked(), [(4, 4)]);

    list.set_many(true);
    list.press_with(at, 110, row(1), alone);
    list.press_with(at, 110, row(4), reach);
    assert_eq!((list.picked(), list.picked_count()), (&[(1, 4)][..], 4));
    assert_eq!(list.chosen(), Some(4));
    // back over the row it reaches from
    list.press_with(at, 110, row(0), reach);
    assert_eq!(list.picked(), [(0, 1)]);
    // one more, one fewer, and one out of the middle of a stretch
    list.press_with(at, 110, row(6), add);
    assert_eq!(list.picked(), [(0, 1), (6, 6)]);
    list.press_with(at, 110, row(6), add);
    assert_eq!(list.picked(), [(0, 1)]);
    list.press_with(at, 110, row(2), alone);
    list.press_with(at, 110, row(8), reach);
    list.press_with(at, 110, row(5), add);
    assert_eq!(list.picked(), [(2, 4), (6, 8)]);
    assert_eq!(list.picked_count(), 6);
    // a plain press picks one again
    list.press(at, 110, row(3));
    assert_eq!(list.picked(), [(3, 3)]);

    // by the keys: Shift reaches from the row picked, and the list follows
    list.key("shift+down", at.height);
    list.key("shift+down", at.height);
    assert_eq!(list.picked(), [(3, 5)]);
    list.key("shift+end", at.height);
    assert_eq!(list.picked(), [(3, 99)]);
    assert_eq!(list.shown(at.height), (90, 10));
    list.key("up", at.height);
    assert_eq!(list.picked(), [(98, 98)]);
    // a list that got shorter keeps what is left of what was picked
    list.key("shift+home", at.height);
    list.set_count(50);
    assert_eq!(list.picked(), [(0, 49)]);
    list.reset(50);
    assert!(list.picked().is_empty());
}

#[test]
fn only_the_tracks_of_a_browser_are_picked_several_at_a_time() {
    let mut browser = browser();
    let mut fonts = UiFonts::new(None, None);
    browser.held_keys = (false, true);
    for pane in [Pane::Artists, Pane::Tracks] {
        for row in [1, 4] {
            let at = row_at(&browser, pane, row);
            browser.press(&mut fonts, at.0, at.1, 1.0);
            browser.release(at.0, at.1, false);
        }
    }
    assert_eq!(browser.list(Pane::Artists).picked(), [(4, 4)]);
    assert_eq!(browser.list(Pane::Tracks).picked(), [(1, 4)]);
    // the keys reach too, and say that what is picked changed
    browser.held_keys = (false, false);
    assert_eq!(browser.key("shift+down"), Outcome::Picked(Pane::Tracks));
    assert_eq!(browser.list(Pane::Tracks).picked(), [(1, 5)]);
}

#[test]
fn a_heading_in_a_list_is_passed_over_by_the_keys_and_the_mouse() {
    let mut list = List::new(vec![Column::new("", 0)], false);
    list.reset(7);
    // two headings, each over the rows after it
    list.set_marks(vec![0, 4], vec![None; 7]);
    let at = Rect::new(0, 0, 200, 7 * list.row_height());
    let h = at.height;
    list.choose(Some(0), h);
    assert_eq!(
        list.chosen(),
        Some(1),
        "a heading stands for the row after it"
    );
    for (key, row) in [
        ("down", 2),
        ("down", 3),
        ("down", 5),
        ("up", 3),
        ("home", 1),
        ("up", 1),
        ("end", 6),
    ] {
        assert!(list.key(key, h));
        assert_eq!(list.chosen(), Some(row), "after {key}");
    }
    let high = list.row_height();
    let row = |row: i32| (10, row * high + 5);
    let (x, y) = row(4);
    assert_eq!(list.hit(at, x, y), None, "a heading is not pressed");
    list.press(at, x, y);
    assert_eq!(list.chosen(), Some(6));
    let (x, y) = row(5);
    assert_eq!(list.hit(at, x, y), Some(Hit::Row(5)));
}

#[test]
fn a_narrow_list_does_without_the_columns_it_can_spare() {
    let columns = vec![
        Column::new("Title", 0).wide(3),
        Column::new("Artist", 0).wide(2),
        Column::new("Length", 54).right(),
        Column::new("Year", 46).right().spare(2),
        Column::new("Plays", 46).right().spare(1),
    ];
    let mut list = List::new(columns, true);
    list.reset(3);
    // the title of the column at `x`, in a list as wide as `wide`
    let head = |list: &List, wide: i32, x: i32| {
        let at = Rect::new(0, 0, wide, 200);
        match list.hit(at, x, 5) {
            Some(Hit::Head(column)) => list.columns[column].title.clone(),
            _ => String::new(),
        }
    };
    // wide: all five, the title three parts of five of what the others leave
    assert_eq!(head(&list, 700, 690 - 12 - 20), "Plays");
    assert_eq!(head(&list, 700, 320), "Title");
    assert_eq!(head(&list, 700, 330), "Artist");
    // narrower: the year goes first, then the plays
    assert_eq!(head(&list, 400, 400 - 12 - 60), "Year");
    assert_eq!(head(&list, 300, 300 - 12 - 20), "Plays");
    assert_eq!(head(&list, 300, 300 - 12 - 60), "Length");
    assert_eq!(head(&list, 250, 250 - 12 - 20), "Length");
    // and however narrow, no column reaches past the list
    for wide in [40, 80, 120, 200] {
        assert_eq!(head(&list, wide, wide + 5), "");
        assert_eq!(
            head(&list, wide, wide - 5),
            "",
            "the strip it is scrolled by"
        );
    }
}

#[test]
fn a_third_press_on_a_columns_title_gives_the_list_its_own_order_back() {
    let columns = vec![Column::new("Title", 0), Column::new("Length", 60).right()];
    let mut browser = Browser::new("Library", columns, Palette::default());
    browser.list_mut(Pane::Tracks).reset(10);
    let at = browser.rect(Pane::Tracks);
    let mut fonts = UiFonts::new(None, None);
    let mut press = |browser: &mut Browser| {
        browser.press(&mut fonts, at.left + 20, at.top + 5, 1.0);
        browser.release(at.left + 20, at.top + 5, false)
    };
    for sorted in [Some((0, false)), Some((0, true)), None, Some((0, false))] {
        assert_eq!(press(&mut browser), Outcome::Sorted(Pane::Tracks));
        assert_eq!(browser.list(Pane::Tracks).sorted, sorted);
    }
}

#[test]
fn a_list_of_tiles_lays_them_side_by_side_and_the_arrows_go_all_four_ways() {
    let mut list = List::new(vec![Column::new("Album", 0)], true);
    list.reset(20);
    list.set_tiles(true);
    // room for three tiles and the strip the list is scrolled by, and a little more
    let wide = 3 * TILE + 12 + 5;
    list.set_wide(wide);
    assert_eq!(list.across(), 3);
    let line = list.row_height();
    let at = Rect::new(0, 0, wide, HEAD_H + 2 * line + 4);
    let h = at.height;
    assert_eq!((list.fit(h), list.shown(h)), (6, (0, 12)));
    for (key, tile, first) in [
        ("down", 0, 0),
        ("right", 1, 0),
        ("down", 4, 0),
        ("left", 3, 0),
        // a line further down than shows: the list goes on a line
        ("down", 6, 3),
        // the last line has two tiles of three; smooth reach keeps the last line flush with the bottom
        ("end", 19, 12),
        // nothing is under a tile of the last line
        ("down", 19, 12),
        ("up", 16, 12),
        ("up", 13, 12),
        ("home", 0, 0),
        ("up", 0, 0),
    ] {
        assert!(list.key(key, h), "{key}");
        assert_eq!(
            (list.chosen(), list.shown(h).0),
            (Some(tile), first),
            "after {key}"
        );
    }
    list.key("end", h);
    assert_eq!(list.shown(h), (12, 8));
    list.key("home", h);
    // the mouse: the second tile of the first line, and the first of the second
    let tile = line - 40;
    assert_eq!(list.hit(at, tile + 10, HEAD_H + 10), Some(Hit::Row(1)));
    assert_eq!(list.hit(at, 10, HEAD_H + line + 10), Some(Hit::Row(3)));
    // the wheel scrolls tiles smoothly by pixel offset rather than snapping a full line at a time
    assert!(list.wheel(1, h));
    assert_eq!(list.offset(), ROW_H as f32);
    assert_eq!(list.shown(h).0, 0);
    let rows = line / ROW_H;
    assert!(list.wheel(rows, h));
    assert_eq!(list.shown(h).0, 3);
    assert!(list.wheel_pixels(12.5, h));
    assert!(list.offset() > line as f32);
    // as rows again, left and right are not the list's keys
    list.set_tiles(false);
    assert_eq!(list.across(), 1);
    assert!(!list.key("left", h));
}

#[test]
fn a_row_that_stands_under_another_starts_further_in() {
    use alpaca_ui::browser::Rows;
    use alpaca_ui::icon::Icon;
    use alpaca_ui::list::{ICON_H, NEST};
    use alpaca_ui::paint::Shape;
    let mut browser = browser();
    let icons = vec![
        Some(Icon::Music),
        Some(Icon::Source),
        Some(Icon::Playlist),
        Some(Icon::Playlist),
    ];
    browser.set_places(Vec::new(), icons);
    let mut fonts = UiFonts::new(None, None);
    // where each of the four places down the side is written from
    let mut starts = |browser: &mut Browser| {
        let names = |row: usize| vec![format!("place {row}")];
        let none = |_: usize| Vec::new();
        let rows = Rows {
            side: &names,
            artists: &none,
            albums: &none,
            tracks: &none,
            covers: &|_| None,
            thumbs: &|_| None,
            cover: None,
        };
        let shapes = browser.draw(&mut fonts, true, 1.0, &rows);
        let count = shapes.len();
        let at = |row: usize| {
            let name = format!("place {row}");
            shapes.iter().find_map(|shape| match shape {
                Shape::Text { text, x, .. } if *text == name => Some(*x),
                _ => None,
            })
        };
        let starts: Vec<i32> = (0..4).filter_map(at).collect();
        (count, starts)
    };
    let (plain, level) = starts(&mut browser);
    assert_eq!(level.len(), 4);
    assert!(level.iter().all(|x| *x == level[0]), "{level:?}");
    // the last two under the second: as much further in, in as many shapes
    browser.set_nested(vec![3, 2]);
    let (count, nested) = starts(&mut browser);
    assert_eq!(count, plain);
    let from = level[0];
    assert_eq!(nested, [from, from, from + NEST, from + NEST]);
    // a press finds them on their rows as before: rows with icons are higher
    let side = browser.rect(Pane::Side);
    let fourth = (side.left + 20, side.top + 3 * ICON_H + ICON_H / 2);
    assert_eq!(
        browser.spot(fourth.0, fourth.1),
        Some(Spot::In(Pane::Side, Hit::Row(3)))
    );
}

#[test]
fn a_mark_at_a_rows_end_shows_and_hides_the_rows_under_it() {
    use alpaca_ui::icon::Icon;
    use alpaca_ui::list::{FOLD_W, ICON_H};
    let mut browser = browser();
    let icons = vec![
        Some(Icon::Music),
        Some(Icon::Source),
        Some(Icon::Playlist),
        None,
    ];
    browser.set_places(Vec::new(), icons);
    // the second place has rows under it, out of sight
    browser.set_folds(vec![(1, false)]);
    let side = browser.rect(Pane::Side);
    let row = |row: i32| side.top + row * ICON_H + ICON_H / 2;
    let mark = side.right() - 12 - FOLD_W / 2;
    let fold = Some(Spot::In(Pane::Side, Hit::Fold(1)));
    assert_eq!(browser.spot(mark, row(1)), fold);
    // the row before the mark is the row, and a row with no mark is a row to its end
    let place = |row: usize| Some(Spot::In(Pane::Side, Hit::Row(row)));
    assert_eq!(browser.spot(side.left + 20, row(1)), place(1));
    assert_eq!(browser.spot(mark, row(0)), place(0));
    // a press on the mark picks nothing, and the release says which row it is of
    browser.choose(Pane::Side, Some(0));
    let pressed = click(&mut browser, (mark, row(1)), false);
    assert_eq!(pressed, (Outcome::Changed, Outcome::Folded(Pane::Side, 1)));
    assert_eq!(browser.list(Pane::Side).chosen(), Some(0));
    // twice in a row it is two presses on the mark, not a row pressed twice
    let twice = click(&mut browser, (mark, row(1)), true);
    assert_eq!(twice.1, Outcome::Folded(Pane::Side, 1));
    // with the keys in that list on that row, the arrow right shows the rows under
    // it; the arrow left does once they show
    click(&mut browser, (side.left + 20, row(1)), false);
    assert_eq!(browser.key("right"), Outcome::Folded(Pane::Side, 1));
    assert_ne!(browser.key("left"), Outcome::Folded(Pane::Side, 1));
    browser.set_folds(vec![(1, true)]);
    assert_eq!(browser.key("left"), Outcome::Folded(Pane::Side, 1));
    assert_ne!(browser.key("right"), Outcome::Folded(Pane::Side, 1));
    // with something typed the arrows are the field's: they move in what is typed
    browser.typed("ab");
    assert_eq!(browser.key("left"), Outcome::Changed);
    assert_eq!(browser.field.caret(), 1);
}

/// The same browser laid out for a phone, 400 by 760 units.
fn phone() -> Browser {
    let mut browser = browser();
    browser.set_compact(true);
    browser.set_size(400, 760);
    browser
}

/// A finger down at `at`, moved to `to`, and up there.
fn finger(browser: &mut Browser, at: (i32, i32), to: (i32, i32)) -> Outcome {
    let mut fonts = UiFonts::new(None, None);
    let down = browser.press(&mut fonts, at.0, at.1, 1.0);
    assert_eq!(
        down,
        Outcome::Nothing,
        "a finger on a list picks nothing yet"
    );
    browser.drag(&mut fonts, to.0, to.1, 1.0);
    browser.release(to.0, to.1, false)
}

/// The middle of row `row` of the list in front of a phone's browser, counted from the
/// first that shows.
fn phone_row(browser: &Browser, row: i32) -> (i32, i32) {
    let pane = browser.front();
    let at = browser.rect(pane);
    let high = browser.list(pane).row_height();
    (at.left + 20, at.top + 6 + row * high + high / 2)
}

#[test]
fn on_a_phone_one_list_shows_at_a_time_and_a_tap_goes_on_to_the_next() {
    let mut browser = phone();
    assert!(browser.compact());
    assert_eq!(
        browser.size(),
        (400, 760),
        "a phone's screen has its size, however small"
    );
    assert_eq!(browser.front(), Pane::Side);
    // every list has the room of the one in front, across the screen
    let side = browser.rect(Pane::Side);
    assert_eq!(browser.rect(Pane::Albums), side);
    assert!(side.width > 360);
    // rows a finger can hit
    assert!(browser.list(Pane::Tracks).row_height() >= 44);
    // only the list in front answers
    let (x, y) = phone_row(&browser, 1);
    assert_eq!(browser.spot(x, y), Some(Spot::In(Pane::Side, Hit::Row(1))));

    // a place, then an artist, then an album, each one list on
    assert_eq!(
        finger(&mut browser, (x, y), (x, y)),
        Outcome::Picked(Pane::Side)
    );
    assert_eq!(
        (browser.front(), browser.list(Pane::Side).chosen()),
        (Pane::Artists, Some(1))
    );
    let at = phone_row(&browser, 2);
    assert_eq!(finger(&mut browser, at, at), Outcome::Picked(Pane::Artists));
    assert_eq!(
        (browser.front(), browser.list(Pane::Artists).chosen()),
        (Pane::Albums, Some(2))
    );
    let at = phone_row(&browser, 0);
    assert_eq!(finger(&mut browser, at, at), Outcome::Picked(Pane::Albums));
    assert_eq!(browser.front(), Pane::Tracks);
    // a tap on a track starts playback from it
    let at = phone_row(&browser, 3);
    assert_eq!(finger(&mut browser, at, at), Outcome::Start);
    assert_eq!(
        (browser.front(), browser.list(Pane::Tracks).chosen()),
        (Pane::Tracks, Some(3))
    );

    // Back goes one list back, and from the places closes on key("back")
    let mut fonts = UiFonts::new(None, None);
    let back = (16 - 6 + 20, 56 / 2);
    assert_eq!(browser.spot(back.0, back.1), Some(Spot::Back));
    browser.press(&mut fonts, back.0, back.1, 1.0);
    assert_eq!(browser.release(back.0, back.1, false), Outcome::Changed);
    assert_eq!(browser.front(), Pane::Albums);
    assert_eq!(browser.key("back"), Outcome::Changed);
    assert_eq!(browser.key("back"), Outcome::Changed);
    assert_eq!(browser.front(), Pane::Side);
    assert_eq!(browser.spot(back.0, back.1), None);
    assert_eq!(browser.key("back"), Outcome::Close);
}

#[test]
fn on_a_phone_back_slides_and_close_closes_from_any_list() {
    let mut browser = phone();
    let mut fonts = UiFonts::new(None, None);
    let at = phone_row(&browser, 1);
    assert_eq!(finger(&mut browser, at, at), Outcome::Picked(Pane::Side));
    assert!(browser.moving(), "moving forward starts a slide transition");
    browser.animate(Instant::now() + Duration::from_millis(250));
    assert!(!browser.moving(), "slide transition finishes");

    assert_eq!(browser.key("back"), Outcome::Changed);
    assert_eq!(browser.front(), Pane::Side);
    assert!(browser.moving(), "back starts a slide transition");
    browser.animate(Instant::now() + Duration::from_millis(250));
    assert!(!browser.moving(), "slide transition finishes");

    // Close button in the top-right nav bar closes from any pane
    let close = (400 - 16 - 18, 56 / 2);
    assert_eq!(browser.spot(close.0, close.1), Some(Spot::Close));
    browser.press(&mut fonts, close.0, close.1, 1.0);
    assert_eq!(browser.release(close.0, close.1, false), Outcome::Close);
}

#[test]
fn on_a_phone_the_search_caret_blinks_only_while_keyboard_is_active() {
    let mut browser = phone();
    assert!(!browser.blinking(), "caret is off before keyboard opens");
    let now = Instant::now();
    assert!(!browser.animate(now + Duration::from_millis(600)));

    browser.set_searching(true);
    assert!(browser.blinking(), "caret blinks while accepting input");
    assert!(
        browser.animate(now + Duration::from_millis(600)),
        "caret toggles off after half a blink period"
    );
    assert!(
        browser.animate(now + Duration::from_millis(1200)),
        "caret toggles back on after a full blink period"
    );

    browser.set_searching(false);
    assert!(!browser.blinking(), "caret stops when keyboard closes");
    assert!(!browser.animate(now + Duration::from_millis(1800)));
}

#[test]
fn on_a_phone_each_track_has_an_overflow_menu_to_play_or_enqueue_it() {
    let mut browser = phone_tracks();
    let mut fonts = UiFonts::new(None, None);
    let rect = browser.rect(Pane::Tracks);
    let high = browser.list(Pane::Tracks).row_height();
    let more = (rect.right() - 16, rect.top + 6 + 3 * high + high / 2);
    assert_eq!(
        browser.spot(more.0, more.1),
        Some(Spot::In(Pane::Tracks, Hit::More(3)))
    );
    // Tapping the per-track overflow opens the track menu without starting playback
    assert_eq!(finger(&mut browser, more, more), Outcome::Changed);
    // Enqueue (row 1 of the track menu) picks row 3 and emits Outcome::Enqueue
    let enqueue_y = more.1 + 23;
    let menu_x = rect.right() - 90;
    assert_eq!(browser.spot(menu_x, enqueue_y), Some(Spot::MenuItem(1)));
    browser.press(&mut fonts, menu_x, enqueue_y, 1.0);
    assert_eq!(browser.release(menu_x, enqueue_y, false), Outcome::Enqueue);
    assert_eq!(browser.list(Pane::Tracks).chosen(), Some(3));
}

#[test]
fn on_a_phone_long_press_back_goes_straight_to_root_and_playing_viz_animates() {
    let mut browser = phone();
    let mut fonts = UiFonts::new(None, None);
    // Drill down to Tracks: Side -> Artists -> Albums -> Tracks
    for _ in 0..3 {
        let at = phone_row(&browser, 1);
        finger(&mut browser, at, at);
    }
    assert_eq!(browser.front(), Pane::Tracks);
    browser.animate(Instant::now() + Duration::from_millis(250));
    assert!(!browser.moving());

    // Playing viz animates only while actively playing with a marked track
    browser.list_mut(Pane::Tracks).mark(&[2]);
    browser.set_playing_active(true);
    assert!(browser.moving());
    assert!(browser.animate(Instant::now() + Duration::from_millis(50)));
    browser.set_playing_active(false);
    assert!(!browser.moving());

    // Long-press Back (450 ms) jumps straight from Tracks to root (Side)
    let back = (16 - 6 + 20, 56 / 2);
    let now = Instant::now();
    browser.touch_down(&mut fonts, (back.0 as f32, back.1 as f32), 1.0, now);
    assert!(browser.moving(), "holding Back waits for long press");
    assert!(browser.animate(now + Duration::from_millis(500)));
    assert_eq!(browser.front(), Pane::Side);
}

#[test]
fn on_a_phone_a_search_typed_at_the_places_shows_the_tracks() {
    let mut browser = phone();
    assert_eq!(browser.typed("ap"), Outcome::Typed);
    assert_eq!(browser.front(), Pane::Tracks);
    // a search typed further on leaves the list shown
    browser.show(Pane::Artists);
    assert_eq!(browser.typed("p"), Outcome::Typed);
    assert_eq!(browser.front(), Pane::Artists);
    // a field emptied at the places stays there
    while browser.back() {}
    assert_eq!(browser.front(), Pane::Side);
    browser.key("end");
    for _ in 0..2 {
        assert_eq!(browser.key("delete"), Outcome::Typed);
        assert_eq!(browser.front(), Pane::Tracks, "something is typed");
        while browser.back() {}
    }
    assert_eq!(browser.key("delete"), Outcome::Typed);
    assert_eq!(browser.front(), Pane::Side, "nothing is typed");
}

#[test]
fn on_a_phone_a_place_with_fewer_lists_goes_straight_on_to_what_it_has() {
    let mut browser = phone();
    let at = phone_row(&browser, 0);
    finger(&mut browser, at, at);
    assert_eq!(browser.front(), Pane::Artists);
    // the place picked has no lists to narrow by: the tracks are in front
    browser.set_panes(Narrow::None);
    assert_eq!(browser.front(), Pane::Tracks);
    assert!(browser.back());
    assert_eq!(browser.front(), Pane::Side);
    assert!(!browser.back(), "nothing before the places");
    // albums as tiles: the albums are what comes after the places
    browser.set_panes(Narrow::Tiles);
    let at = phone_row(&browser, 0);
    finger(&mut browser, at, at);
    assert_eq!(browser.front(), Pane::Albums);
    // a list the place has is shown when asked, one it has not is not
    browser.show(Pane::Artists);
    assert_eq!(browser.front(), Pane::Albums);
    browser.show(Pane::Tracks);
    assert_eq!(browser.front(), Pane::Tracks);
}

/// A phone's browser at its tracks, with nothing to narrow them by.
fn phone_tracks() -> Browser {
    let mut browser = phone();
    browser.set_panes(Narrow::None);
    browser.show(Pane::Tracks);
    browser
}

/// A finger down at the height `from` at `start`, up by `by` units in `steps` moves a
/// frame apart, and lifted there a frame later. Gives when it lifted.
fn throw(browser: &mut Browser, from: f32, by: f32, (start, steps): (Instant, u32)) -> Instant {
    let mut fonts = UiFonts::new(None, None);
    let frame = Duration::from_millis(16);
    browser.touch_down(&mut fonts, (40.0, from), 1.0, start);
    for step in 1..=steps {
        let y = from - by * step as f32 / steps as f32;
        browser.touch_move(&mut fonts, (40.0, y), 1.0, start + frame * step);
    }
    let up = start + frame * (steps + 1);
    browser.touch_up((40.0, from - by), up);
    up
}

#[test]
fn on_a_phone_a_finger_takes_the_rows_along_by_part_of_a_row() {
    let mut browser = phone_tracks();
    let mut fonts = UiFonts::new(None, None);
    let (high, height) = (
        browser.list(Pane::Tracks).row_height() as f32,
        browser.rect(Pane::Tracks).height,
    );
    let (x, y) = (40.0, browser.rect(Pane::Tracks).top as f32 + 5.0 * high);
    let now = Instant::now();
    browser.touch_down(&mut fonts, (x, y), 1.0, now);
    // the rows go from where the finger passed the slop: a row and a half on
    let to = y - 1.5 * high - 8.0;
    let moved = browser.touch_move(&mut fonts, (x, to), 1.0, now + Duration::from_secs(1));
    assert_eq!(moved, Outcome::Changed);
    let list = browser.list(Pane::Tracks);
    assert!(
        (list.offset() - 1.5 * high).abs() < 0.01,
        "{}",
        list.offset()
    );
    assert_eq!(
        list.shown(height).0,
        1,
        "the second row is the first in sight"
    );
    // held still, then lifted: nothing is thrown, picked or played
    let up = browser.touch_up((x, to), now + Duration::from_secs(2));
    assert_eq!(up, Outcome::Changed);
    assert!(!browser.moving());
    assert_eq!(browser.list(Pane::Tracks).chosen(), None);
    // a tap a quarter row down is on the second row, half of which went up out of sight
    let top = (browser.rect(Pane::Tracks).top + 6) as f32;
    browser.touch_down(&mut fonts, (x, top + 0.25 * high), 1.0, now);
    let tapped = browser.touch_up((x, top + 0.25 * high), now);
    assert_eq!(tapped, Outcome::Start);
    assert_eq!(browser.list(Pane::Tracks).chosen(), Some(1));
}

#[test]
fn on_a_phone_a_list_thrown_goes_on_slower_and_slower_and_stops() {
    let mut browser = phone_tracks();
    let top = browser.rect(Pane::Tracks).top as f32;
    let start = Instant::now();
    let up = throw(&mut browser, top + 400.0, 200.0, (start, 10));
    assert!(
        browser.moving(),
        "a finger that still moved throws the list"
    );
    let list = |browser: &Browser| browser.list(Pane::Tracks).offset();
    let lifted = list(&browser);
    let mut at = up;
    let mut went = Vec::new();
    while browser.moving() && went.len() < 1000 {
        at += Duration::from_millis(16);
        let before = list(&browser);
        browser.animate(at);
        went.push(list(&browser) - before);
    }
    assert!(!browser.moving(), "it stops");
    assert!(
        went.len() > 10,
        "over more than a few frames: {}",
        went.len()
    );
    assert!(went[0] > went[went.len() / 2], "slower and slower");
    assert!(
        went.iter().all(|step| *step >= 0.0),
        "on the way it was thrown"
    );
    assert!(
        list(&browser) > lifted + 100.0,
        "{} after {lifted}",
        list(&browser)
    );
    // nothing was picked or played by it
    assert_eq!(browser.list(Pane::Tracks).chosen(), None);
}

#[test]
fn on_a_phone_a_list_thrown_stops_at_its_end_and_at_a_finger() {
    let mut browser = phone_tracks();
    let top = browser.rect(Pane::Tracks).top as f32;
    let height = browser.rect(Pane::Tracks).height;
    // thrown down at the start, it stays there
    let up = throw(&mut browser, top + 100.0, -200.0, (Instant::now(), 10));
    browser.animate(up + Duration::from_millis(16));
    assert!(!browser.moving());
    assert_eq!(browser.list(Pane::Tracks).offset(), 0.0);
    // thrown hard at the end, it stops at the last row
    let reach = browser.list(Pane::Tracks).reach(height);
    browser
        .list_mut(Pane::Tracks)
        .scroll_by_offset(reach - 50.0, height);
    let up = throw(&mut browser, top + 400.0, 300.0, (Instant::now(), 4));
    browser.animate(up + Duration::from_secs(1));
    assert!(!browser.moving());
    assert_eq!(browser.list(Pane::Tracks).offset(), reach);
    // a finger on a list that moves stops it, and is no tap
    browser
        .list_mut(Pane::Tracks)
        .scroll_by_offset(1000.0, height);
    let up = throw(&mut browser, top + 400.0, 200.0, (Instant::now(), 10));
    assert!(browser.moving());
    let mut fonts = UiFonts::new(None, None);
    let at = (40.0, top + 100.0);
    assert_eq!(
        browser.touch_down(&mut fonts, at, 1.0, up),
        Outcome::Changed
    );
    assert!(!browser.moving());
    assert_eq!(browser.touch_up(at, up), Outcome::Changed);
    assert_eq!(browser.list(Pane::Tracks).chosen(), None);
}

#[test]
fn on_a_phone_a_finger_drags_a_list_along_and_a_tap_is_no_drag() {
    let mut browser = phone();
    browser.show(Pane::Side);
    let at = phone_row(&browser, 0);
    finger(&mut browser, at, at);
    browser.set_panes(Narrow::None);
    assert_eq!(browser.front(), Pane::Tracks);
    let high = browser.list(Pane::Tracks).row_height();
    let height = browser.rect(Pane::Tracks).height;
    // up by three rows and a bit: three rows on, and nothing picked or played
    let from = phone_row(&browser, 6);
    let to = (from.0, from.1 - 3 * high - high / 3);
    assert_eq!(finger(&mut browser, from, to), Outcome::Changed);
    assert_eq!(browser.list(Pane::Tracks).shown(height).0, 3);
    assert_eq!(browser.list(Pane::Tracks).chosen(), None);
    // down again past the start: it stops there
    let from = phone_row(&browser, 1);
    finger(&mut browser, from, (from.0, from.1 + 10 * high));
    assert_eq!(browser.list(Pane::Tracks).shown(height).0, 0);
    // a finger that moves less than a little taps to start playback
    let at = phone_row(&browser, 2);
    assert_eq!(
        finger(&mut browser, at, (at.0 + 3, at.1 - 4)),
        Outcome::Start
    );
    assert_eq!(browser.list(Pane::Tracks).chosen(), Some(2));
}

#[test]
fn on_a_phone_the_field_asks_for_the_keyboard_and_the_buttons_share_the_bottom() {
    let mut browser = phone();
    let mut fonts = UiFonts::new(None, None);
    // Search bar is collapsed until the top-right search button is tapped
    let search = (400 - 16 - 36 - 8 - 36 - 8 - 18, 56 / 2);
    assert_eq!(browser.spot(search.0, search.1), Some(Spot::SearchToggle));
    browser.press(&mut fonts, search.0, search.1, 1.0);
    assert_eq!(browser.release(search.0, search.1, false), Outcome::Write);
    let field = (200, 56 + 2 + 20);
    assert_eq!(browser.spot(field.0, field.1), Some(Spot::Field));
    browser.press(&mut fonts, field.0, field.1, 1.0);
    assert_eq!(browser.release(field.0, field.1, false), Outcome::Write);
    // ClearSearch button appears when text is typed and clears the query on tap
    assert_eq!(browser.typed("blue"), Outcome::Typed);
    let clear = (400 - 16 - 20, 56 + 2 + 20);
    assert_eq!(browser.spot(clear.0, clear.1), Some(Spot::ClearSearch));
    browser.press(&mut fonts, clear.0, clear.1, 1.0);
    assert_eq!(browser.release(clear.0, clear.1, false), Outcome::Typed);
    assert_eq!(browser.field.text(), "");
    // Overflow (⋮) menu in the top nav bar offers Play All, Enqueue All, and optional Extra
    let overflow = (400 - 16 - 36 - 8 - 18, 56 / 2);
    assert_eq!(browser.spot(overflow.0, overflow.1), Some(Spot::Overflow));
    browser.press(&mut fonts, overflow.0, overflow.1, 1.0);
    assert_eq!(
        browser.release(overflow.0, overflow.1, false),
        Outcome::Changed
    );
    let item0 = (400 - 16 - 90, 56 + 6 + 23);
    let item1 = (400 - 16 - 90, 56 + 6 + 46 + 23);
    assert_eq!(browser.spot(item0.0, item0.1), Some(Spot::MenuItem(0)));
    assert_eq!(browser.spot(item1.0, item1.1), Some(Spot::MenuItem(1)));
    browser.press(&mut fonts, item0.0, item0.1, 1.0);
    assert_eq!(browser.release(item0.0, item0.1, false), Outcome::Play);
    // Extra item appears in the overflow menu when offered
    browser.extra = Some("Refresh".into());
    browser.press(&mut fonts, overflow.0, overflow.1, 1.0);
    assert_eq!(
        browser.release(overflow.0, overflow.1, false),
        Outcome::Changed
    );
    let item2 = (400 - 16 - 90, 56 + 6 + 2 * 46 + 23);
    assert_eq!(browser.spot(item2.0, item2.1), Some(Spot::MenuItem(2)));
    browser.press(&mut fonts, item2.0, item2.1, 1.0);
    assert_eq!(browser.release(item2.0, item2.1, false), Outcome::Extra);
    // no title to drag it by, no corner to size it by
    assert_eq!(browser.edge(396, 750), None);
    assert_eq!(browser.spot(396, 4), None);
    // a desktop again: its least size, and the mouse picks as it presses
    browser.set_compact(false);
    assert!(!browser.compact());
    assert_eq!(browser.list(Pane::Tracks).row_height(), ROW_H);
}

#[test]
fn on_a_phone_filter_chips_and_source_switcher_drive_navigation() {
    use alpaca_ui::browser::{Chip, Head};
    let mut browser = phone();
    let mut fonts = UiFonts::new(None, None);
    browser.set_chips(
        vec![
            Chip {
                row: 0,
                label: "Albums".into(),
            },
            Chip {
                row: 1,
                label: "Music".into(),
            },
        ],
        vec![
            Chip {
                row: 0,
                label: "This Phone".into(),
            },
            Chip {
                row: 2,
                label: "Cloud".into(),
            },
        ],
    );
    browser.list_mut(Pane::Side).choose(Some(0), 600);
    browser.set_panes(Narrow::Tiles);
    // Top-left source switcher opens the sources dropdown
    let source = (50, 54 / 2);
    assert_eq!(browser.spot(source.0, source.1), Some(Spot::Source));
    browser.press(&mut fonts, source.0, source.1, 1.0);
    assert_eq!(browser.release(source.0, source.1, false), Outcome::Changed);
    let item1 = (80, 54 + 6 + 46 + 23);
    assert_eq!(browser.spot(item1.0, item1.1), Some(Spot::MenuItem(1)));
    browser.press(&mut fonts, item1.0, item1.1, 1.0);
    assert_eq!(
        browser.release(item1.0, item1.1, false),
        Outcome::Picked(Pane::Side)
    );
    assert_eq!(browser.list(Pane::Side).chosen(), Some(2));
    // Tapping a filter chip selects its side row
    let chip1_x = (16..380)
        .find(|&x| browser.spot(x, 54 + 18) == Some(Spot::Chip(1)))
        .expect("chip 1 hit rect");
    browser.press(&mut fonts, chip1_x, 54 + 18, 1.0);
    assert_eq!(
        browser.release(chip1_x, 54 + 18, false),
        Outcome::Picked(Pane::Side)
    );
    assert_eq!(browser.list(Pane::Side).chosen(), Some(1));
    // Editorial album header exposes Play and + Queue pills
    browser.show(Pane::Tracks);
    browser.head = Some(Head {
        title: "Album".into(),
        detail: "Artist · 1991".into(),
        pictured: true,
    });
    let pill_y = 54 + 12 + 54 + 15;
    let play_x = (100..300)
        .find(|&x| browser.spot(x, pill_y) == Some(Spot::Play))
        .expect("Play pill");
    let queue_x = (100..380)
        .find(|&x| browser.spot(x, pill_y) == Some(Spot::Enqueue))
        .expect("Queue pill");
    browser.press(&mut fonts, play_x, pill_y, 1.0);
    assert_eq!(browser.release(play_x, pill_y, false), Outcome::Play);
    browser.press(&mut fonts, queue_x, pill_y, 1.0);
    assert_eq!(browser.release(queue_x, pill_y, false), Outcome::Enqueue);
}

#[test]
fn every_edge_and_corner_sizes_the_window_and_the_left_and_top_move_it() {
    let mut browser = browser();
    browser.set_size(860, 600);
    let mut fonts = UiFonts::new(None, None);
    let (w, h) = browser.size();
    assert_eq!(browser.spot(1, 300), Some(Spot::Edge(BY_LEFT)));
    assert_eq!(browser.spot(w - 2, 300), Some(Spot::Edge(BY_RIGHT)));
    assert_eq!(browser.spot(400, 1), Some(Spot::Edge(BY_TOP)));
    assert_eq!(browser.spot(400, h - 1), Some(Spot::Edge(BY_BOTTOM)));
    assert_eq!(browser.spot(1, 5), Some(Spot::Edge(BY_LEFT | BY_TOP)));
    assert_eq!(
        browser.spot(5, h - 2),
        Some(Spot::Edge(BY_LEFT | BY_BOTTOM))
    );
    assert_eq!(browser.spot(w - 6, 1), Some(Spot::Edge(BY_RIGHT | BY_TOP)));
    assert_eq!(
        browser.edge(w - 4, h - 4),
        Some(BY_RIGHT | BY_BOTTOM),
        "the grip"
    );
    assert_eq!(
        browser.spot(400, 20),
        Some(Spot::Title),
        "further in, the title"
    );
    // the left edge, taken 50 to the left: wider by 50, moved 50 to the left
    browser.press(&mut fonts, 1, 300, 1.0);
    assert_eq!(browser.drag(&mut fonts, -49, 300, 1.0), Outcome::Resized);
    assert_eq!(browser.size(), (w + 50, h));
    assert_eq!(browser.take_moved(), (-50, 0));
    // the host moved the window, so the mouse is where it was in it: no further change
    assert_eq!(browser.drag(&mut fonts, 1, 300, 1.0), Outcome::Nothing);
    assert_eq!(browser.take_moved(), (0, 0));
    // back to the right, past the least it can be: it moves only as far as it shrank
    browser.drag(&mut fonts, 2000, 300, 1.0);
    let least = browser.size().0;
    assert_eq!(browser.take_moved(), (w + 50 - least, 0));
    browser.release(2000, 300, false);
    // the top left corner sizes both ways
    browser.set_size(860, 600);
    browser.press(&mut fonts, 1, 1, 1.0);
    browser.drag(&mut fonts, -9, -19, 1.0);
    assert_eq!(browser.size(), (870, 620));
    assert_eq!(browser.take_moved(), (-10, -20));
    browser.release(-9, -19, false);
}

#[test]
fn on_a_phone_the_edges_size_nothing() {
    let browser = phone();
    let (_, h) = browser.size();
    assert!(!matches!(browser.spot(1, h / 2), Some(Spot::Edge(_))));
    assert_eq!(browser.edge(1, h / 2), None);
}

#[test]
fn a_row_that_stands_in_for_another_shows_its_picture_and_colors() {
    use alpaca_ui::browser::Rows;
    use alpaca_ui::paint::Shape;
    let mut browser = browser();
    browser.set_size(860, 600);
    browser.list_mut(Pane::Albums).reset(2);
    browser.list_mut(Pane::Albums).set_pictured(true);
    let cover = std::sync::Arc::new(alpaca_ui::paint::Picture {
        w: 2,
        h: 2,
        pixels: vec![0xff00_ff00; 4],
    });
    let mut fonts = UiFonts::new(None, None);
    // the album's cover where it is read, and nothing of the row of all of them
    let mut drawn = |browser: &mut Browser, with: bool| {
        let albums = |row: usize| vec![["All (1 album)", "Lone"][row].to_string()];
        let none = |_: usize| Vec::new();
        let covers = |row: usize| (with && row == 1).then(|| cover.clone());
        let rows = Rows {
            side: &none,
            artists: &none,
            albums: &albums,
            tracks: &none,
            covers: &covers,
            thumbs: &|_| None,
            cover: None,
        };
        let shapes = browser.draw(&mut fonts, true, 1.0, &rows);
        let images = shapes
            .iter()
            .filter(|s| matches!(s, Shape::Image { .. }))
            .count();
        let tints: Vec<_> = shapes
            .into_iter()
            .filter_map(|s| match s {
                Shape::Gradient { from, .. } => Some(from),
                _ => None,
            })
            .collect();
        (images, tints)
    };
    assert_eq!(drawn(&mut browser, true).0, 1, "the album's row alone");
    browser.list_mut(Pane::Albums).set_stand_in(Some((0, 1)));
    assert_eq!(drawn(&mut browser, true).0, 2, "and the row of all of them");
    // with no cover both show the album's colors, not those of the row's own name
    let (_, tints) = drawn(&mut browser, false);
    assert_eq!(tints.len(), 2);
    assert_eq!(tints[0], tints[1]);
}

#[test]
fn inline_actions_and_header_buttons_play_or_enqueue_in_constant_shapes() {
    use alpaca_ui::browser::{Head, Rows};
    use alpaca_ui::list::{ACTION_INSET, ACTION_W};
    let mut browser = browser();
    browser.set_size(860, 600);
    browser.list_mut(Pane::Albums).set_pictured(true);
    browser.choose(Pane::Artists, Some(1));
    browser.choose(Pane::Albums, Some(2));
    browser.head = Some(Head {
        title: "Stripes".into(),
        detail: "Zebra · 11 tracks".into(),
        pictured: true,
    });
    let mut fonts = UiFonts::new(None, None);
    let mut draw_count = |browser: &mut Browser| {
        let artist = |r: usize| vec![format!("Artist {r}"), "2".into(), "11".into()];
        let album = |r: usize| vec![format!("Album {r}"), "1991".into(), "11".into()];
        let track = |r: usize| vec![format!("Track {r}"), "3:10".into()];
        let side = |r: usize| vec![format!("Place {r}")];
        let rows = Rows {
            side: &side,
            artists: &artist,
            albums: &album,
            tracks: &track,
            covers: &|_| None,
            thumbs: &|_| None,
            cover: None,
        };
        browser.draw(&mut fonts, true, 1.0, &rows)
    };
    let baseline = draw_count(&mut browser).len();

    // Artist row inline Play and Enqueue buttons do not change selection or shape count
    let artists_rect = browser.rect(Pane::Artists);
    let artist_y = artists_rect.top + HEAD_H + 3 * ROW_H + ROW_H / 2;
    let artist_end = artists_rect.right() - 12 - ACTION_INSET;
    let artist_play = (artist_end - ACTION_W - ACTION_W / 2, artist_y);
    let artist_queue = (artist_end - ACTION_W / 2, artist_y);
    assert_eq!(
        browser.spot(artist_play.0, artist_play.1),
        Some(Spot::In(Pane::Artists, Hit::Play(3)))
    );
    assert_eq!(
        browser.spot(artist_queue.0, artist_queue.1),
        Some(Spot::In(Pane::Artists, Hit::Enqueue(3)))
    );
    browser.hover(artist_play.0, artist_play.1);
    assert_eq!(draw_count(&mut browser).len(), baseline);
    assert_eq!(
        click(&mut browser, artist_play, false).1,
        Outcome::PlayRow(Pane::Artists, 3)
    );
    assert_eq!(
        click(&mut browser, artist_queue, false).1,
        Outcome::EnqueueRow(Pane::Artists, 3)
    );
    assert_eq!(browser.list(Pane::Artists).chosen(), Some(1));

    // Album row inline Play and Enqueue buttons
    let albums_rect = browser.rect(Pane::Albums);
    let album_y = albums_rect.top + HEAD_H + PICTURED_H + PICTURED_H / 2;
    let album_end = albums_rect.right() - 12 - ACTION_INSET;
    let album_play = (album_end - ACTION_W - ACTION_W / 2, album_y);
    let album_queue = (album_end - ACTION_W / 2, album_y);
    assert_eq!(
        click(&mut browser, album_play, false).1,
        Outcome::PlayRow(Pane::Albums, 1)
    );
    assert_eq!(
        click(&mut browser, album_queue, false).1,
        Outcome::EnqueueRow(Pane::Albums, 1)
    );
    assert_eq!(browser.list(Pane::Albums).chosen(), Some(2));

    // Desktop header card Play and + Queue buttons act on the whole card
    let tracks_rect = browser.rect(Pane::Tracks);
    let head_y = tracks_rect.top - 10 - 36;
    let head_play_x = (tracks_rect.left..tracks_rect.right())
        .find(|&x| browser.spot(x, head_y) == Some(Spot::HeadPlay))
        .expect("desktop HeadPlay button");
    let head_queue_x = (tracks_rect.left..tracks_rect.right())
        .find(|&x| browser.spot(x, head_y) == Some(Spot::HeadEnqueue))
        .expect("desktop HeadEnqueue button");
    assert_eq!(
        click(&mut browser, (head_play_x, head_y), false).1,
        Outcome::PlayAll
    );
    assert_eq!(
        click(&mut browser, (head_queue_x, head_y), false).1,
        Outcome::EnqueueAll
    );
    // Confirmation feedback stays pending and keeps shape count constant until it expires
    assert!(browser.next_due_ms(Instant::now()).is_some());
    assert_eq!(draw_count(&mut browser).len(), baseline);
    assert!(browser.animate(Instant::now() + Duration::from_secs(1)));
    assert_eq!(browser.next_due_ms(Instant::now()), None);
    assert_eq!(draw_count(&mut browser).len(), baseline);
}

#[test]
fn inline_tile_actions_and_marked_tiles_keep_constant_shapes() {
    use alpaca_ui::browser::Rows;
    use alpaca_ui::list::TILE_ACTION;
    use alpaca_ui::paint::Shape;
    let mut browser = browser();
    browser.set_size(860, 600);
    browser.set_panes(Narrow::Tiles);
    browser.list_mut(Pane::Albums).reset(12);
    let mut fonts = UiFonts::new(None, None);
    let mut draw_count = |browser: &mut Browser| {
        let album = |r: usize| vec![format!("Album {r}"), "1991".into()];
        let none = |_: usize| Vec::new();
        let rows = Rows {
            side: &none,
            artists: &none,
            albums: &album,
            tracks: &none,
            covers: &|_| None,
            thumbs: &|_| None,
            cover: None,
        };
        browser.draw(&mut fonts, true, 1.0, &rows)
    };
    let tiles_base = draw_count(&mut browser).len();
    let tiles_rect = browser.rect(Pane::Albums);
    let pic = browser.list(Pane::Albums).tile_picture();
    let tile_y = tiles_rect.top + HEAD_H + 8 + pic - 6 - TILE_ACTION / 2;
    let tile_queue_x = tiles_rect.left + 8 + pic - 6 - TILE_ACTION / 2;
    let tile_play_x = tile_queue_x - 4 - TILE_ACTION;
    assert_eq!(
        browser.spot(tile_play_x, tile_y),
        Some(Spot::In(Pane::Albums, Hit::Play(0)))
    );
    assert_eq!(
        browser.spot(tile_queue_x, tile_y),
        Some(Spot::In(Pane::Albums, Hit::Enqueue(0)))
    );
    browser.hover(tile_play_x, tile_y);
    browser.list_mut(Pane::Albums).mark(&[2]);
    let shapes = draw_count(&mut browser);
    assert_eq!(shapes.len(), tiles_base);
    let palette = Palette::default();
    let marked_tile = shapes.into_iter().find_map(|s| match s {
        Shape::Text {
            text, bold, color, ..
        } if text == "Album 2" => Some((bold, color)),
        _ => None,
    });
    assert_eq!(marked_tile, Some((true, palette.accent)));

    // Desktop equalizer bars animate while actively playing and stop when paused
    assert!(!browser.moving());
    browser.set_playing_active(true);
    assert!(browser.moving());
    assert!(browser.animate(Instant::now() + Duration::from_millis(60)));
    assert_eq!(draw_count(&mut browser).len(), tiles_base);
    browser.set_playing_active(false);
    assert!(!browser.moving());
}

#[test]
fn split_layout_puts_full_height_artists_beside_album_tiles_and_tracks() {
    let mut browser = browser();
    browser.set_size(940, 620);
    browser.set_panes(Narrow::Split);

    let side = browser.rect(Pane::Side);
    let artists = browser.rect(Pane::Artists);
    let albums = browser.rect(Pane::Albums);
    let tracks = browser.rect(Pane::Tracks);

    assert!(browser.list(Pane::Albums).tiles());
    assert!(!browser.list(Pane::Artists).tiles());
    assert!(artists.left > side.right());
    assert!(albums.left > artists.right());
    assert_eq!(tracks.left, albums.left);
    assert_eq!(tracks.width, albums.width);
    assert_eq!(artists.top, albums.top);
    assert_eq!(artists.bottom(), tracks.bottom());
    assert!(tracks.top > albums.bottom());
    assert!(artists.height > albums.height);

    // Tab cycles through Tracks -> Side -> Artists -> Albums -> Tracks
    assert_eq!(browser.focus(), Pane::Tracks);
    for expected in [Pane::Side, Pane::Artists, Pane::Albums, Pane::Tracks] {
        browser.key("tab");
        assert_eq!(browser.focus(), expected);
    }

    // Narrow::Beside keeps the full-height left column with full-height tracks beside it
    browser.set_panes(Narrow::Beside);
    let beside_artists = browser.rect(Pane::Artists);
    let beside_albums = browser.rect(Pane::Albums);
    let beside_tracks = browser.rect(Pane::Tracks);
    assert_eq!(beside_artists, artists);
    assert_eq!(beside_albums.width, 0);
    assert_eq!(beside_tracks.left, albums.left);
    assert_eq!(beside_tracks.top, beside_artists.top);
    assert_eq!(beside_tracks.height, beside_artists.height);
}
