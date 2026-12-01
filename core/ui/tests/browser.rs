// SPDX-License-Identifier: GPL-3.0-or-later

//! A list of any length, and the browser window made of four of them: what the mouse and
//! the keys do. Nothing is drawn here; `golden.rs` has the pictures.

use alpaca_ui::browser::{Browser, Narrow, Outcome, Pane, Spot};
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
    assert!(least.0 >= 600 && least.1 >= 380, "{least:?}");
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
    let far = (one.0 + 300, one.1);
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
    assert_eq!((list.fit(h), list.shown(h)), (6, (0, 6)));
    for (key, tile, first) in [
        ("down", 0, 0),
        ("right", 1, 0),
        ("down", 4, 0),
        ("left", 3, 0),
        // a line further down than shows: the list goes on a line
        ("down", 6, 3),
        // the last line has two tiles of three
        ("end", 19, 15),
        // nothing is under a tile of the last line
        ("down", 19, 15),
        ("up", 16, 15),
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
    assert_eq!(list.shown(h), (15, 5));
    list.key("home", h);
    // the mouse: the second tile of the first line, and the first of the second
    let tile = line - 40;
    assert_eq!(list.hit(at, tile + 10, HEAD_H + 10), Some(Hit::Row(1)));
    assert_eq!(list.hit(at, 10, HEAD_H + line + 10), Some(Hit::Row(3)));
    // the wheel moves tiles as far as it moves rows: a line once it has turned by as
    // many rows as a line is high
    assert!(!list.wheel(1, h));
    let rows = line / ROW_H;
    assert!(list.wheel(rows, h));
    assert_eq!(list.shown(h).0, 3);
    // as rows again, left and right are not the list's keys
    list.set_tiles(false);
    assert_eq!(list.across(), 1);
    assert!(!list.key("left", h));
}

#[test]
fn what_a_row_says_in_a_column_that_leads_somewhere_answers_the_mouse() {
    use alpaca_ui::browser::Rows;
    use alpaca_ui::paint::Shape;
    let columns = vec![
        Column::new("Title", 0),
        Column::new("Artist", 0).link(),
        Column::new("Length", 60).right(),
    ];
    let mut browser = Browser::new("Library", columns, Palette::default());
    browser.list_mut(Pane::Tracks).reset(500);
    let palette = Palette::default();
    // a name is as wide as its letters: with the fonts the app brings
    let font = |name: &str| {
        let fonts = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../resources/fonts");
        std::fs::read(fonts.join(name)).ok()
    };
    let mut fonts = UiFonts::new(font("LiberationSans.ttf"), font("LiberationSans-Bold.ttf"));
    // every other track names its artist; draws, and gives how many shapes and the ink
    // of the first track's artist
    let mut drawn = |browser: &mut Browser| {
        let cells = |row: usize| {
            let artist = if row.is_multiple_of(2) { "Zebra" } else { "" };
            vec![
                format!("track {row}"),
                artist.to_string(),
                "3:07".to_string(),
            ]
        };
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
        let count = shapes.len();
        let ink = shapes.into_iter().find_map(|shape| match shape {
            Shape::Text { text, color, .. } if text == "Zebra" => Some(color),
            _ => None,
        });
        (count, ink.expect("the artist shows"))
    };
    // the two columns share what the length leaves: the artist's starts at the middle
    let at = browser.rect(Pane::Tracks);
    let name = at.left + (at.width - 12 - 60) / 2 + 12;
    let row = |row: i32| at.top + HEAD_H + row * ROW_H + ROW_H / 2;
    let on = |browser: &Browser, x: i32, y: i32| browser.spot(x, y);
    let track = |row: usize| Some(Spot::In(Pane::Tracks, Hit::Row(row)));
    // a name answers where it was seen: not before the list is drawn
    assert_eq!(on(&browser, name, row(0)), track(0));
    let (plain, ink) = drawn(&mut browser);
    assert_eq!(ink, palette.dim);
    let link = Some(Spot::In(Pane::Tracks, Hit::Link(0, 1)));
    assert_eq!(on(&browser, name, row(0)), link);
    // the name alone, not the room after it, nor a row that names nobody, nor the title
    assert_eq!(on(&browser, name + 120, row(0)), track(0));
    assert_eq!(on(&browser, name, row(1)), track(1));
    assert_eq!(on(&browser, at.left + 20, row(0)), track(0));
    // under the mouse it stands out, in as many shapes
    assert!(browser.hover(name, row(0)));
    assert_eq!(drawn(&mut browser), (plain, palette.text));
    // a press picks its row, and the release on it follows it
    let follow = Outcome::Follow(Pane::Tracks, 0, 1);
    let picked = Outcome::Picked(Pane::Tracks);
    assert_eq!(click(&mut browser, (name, row(0)), false), (picked, follow));
    assert_eq!(browser.list(Pane::Tracks).chosen(), Some(0));
    // the second press of two plays the track, as anywhere on its row
    let twice = click(&mut browser, (name, row(0)), true);
    assert_eq!(twice, (Outcome::Changed, Outcome::Start));
    // also when it goes down on the name and comes up beside it
    browser.press(&mut fonts, name, row(0), 1.0);
    assert_eq!(browser.release(name + 120, row(0), true), Outcome::Start);
    // released somewhere else it leads nowhere
    browser.press(&mut fonts, name, row(0), 1.0);
    assert_eq!(browser.release(name, row(2), false), Outcome::Changed);
    // with a key held that picks more rows the press is a pick, and no more
    browser.held_keys = (true, false);
    let held = click(&mut browser, (name, row(2)), false);
    assert_eq!(held, (picked, Outcome::Changed));
    browser.held_keys = (false, false);
    // a press let go of does nothing
    browser.press(&mut fonts, name, row(0), 1.0);
    browser.let_go();
    assert_eq!(browser.release(name, row(0), false), Outcome::Nothing);
    // a list counted again may say other names: none answers until it is drawn
    assert_eq!(on(&browser, name, row(0)), link);
    browser.list_mut(Pane::Tracks).set_count(400);
    assert_eq!(on(&browser, name, row(0)), track(0));
}
