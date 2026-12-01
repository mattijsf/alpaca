// SPDX-License-Identifier: GPL-3.0-or-later

//! What a row of a list says in a column that leads somewhere: the mouse on the name, a
//! press and a release on it.

use alpaca_ui::browser::{Browser, Outcome, Pane, Spot};
use alpaca_ui::list::{Column, Hit, HEAD_H, ROW_H};
use alpaca_ui::panel::Palette;
use alpaca_ui::text::UiFonts;

fn click(browser: &mut Browser, at: (i32, i32), again: bool) -> (Outcome, Outcome) {
    let mut fonts = UiFonts::new(None, None);
    let pressed = browser.press(&mut fonts, at.0, at.1, 1.0);
    (pressed, browser.release(at.0, at.1, again))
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
