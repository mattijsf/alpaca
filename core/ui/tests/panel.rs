// SPDX-License-Identifier: GPL-3.0-or-later

//! A panel by itself: where its rows are and what a press on one asks for.

use alpaca_ui::panel::{Change, Kind, Outcome, Page, Palette, Panel, Row, Spot};

fn row(id: &str, label: &str, kind: Kind) -> Row {
    Row {
        id: id.into(),
        label: label.into(),
        kind,
        off: false,
        help: String::new(),
    }
}

/// A panel of two pages: a heading, a toggle, a choice, a slider and an action; then a text.
fn panel() -> Panel {
    let first = vec![
        row("", "Sound", Kind::Heading),
        row("loud", "Loud", Kind::Toggle(false)),
        row(
            "mode",
            "Mode",
            Kind::Choice {
                value: "b".into(),
                options: vec![("First".into(), "a".into()), ("Second".into(), "b".into())],
            },
        ),
        row(
            "level",
            "Level",
            Kind::Slider {
                value: 40,
                min: 40,
                max: 100,
                step: 10,
                unit: "%".into(),
                text: String::new(),
            },
        ),
        row("go", "Go", Kind::Action),
    ];
    let second = vec![row("", "Where", Kind::Text("/a/folder".into()))];
    let pages = vec![
        Page {
            title: "One".into(),
            lit: false,
            rows: first,
        },
        Page {
            title: "Two".into(),
            lit: true,
            rows: second,
        },
    ];
    Panel::new("Things", pages, Palette::default())
}

/// The middle of row `index` of `panel`, and the middle of its right half, where its control
/// is.
fn places_in(panel: &Panel, index: usize) -> ((i32, i32), (i32, i32)) {
    let r = panel.row_rect(index);
    let y = r.top + r.height / 2;
    ((r.left + 5, y), (r.left + r.width * 3 / 4, y))
}

/// The same in the panel of [`panel`].
fn places(index: usize) -> ((i32, i32), (i32, i32)) {
    places_in(&panel(), index)
}

fn click(panel: &mut Panel, at: (i32, i32)) -> Outcome {
    panel.press(at.0, at.1);
    panel.release(at.0, at.1)
}

#[test]
fn a_press_on_a_row_says_what_it_sets() {
    let mut panel = panel();
    let changed = |id: &str, value: &str| {
        Outcome::Changed(Change {
            id: id.into(),
            value: value.into(),
        })
    };
    // a heading answers nothing
    assert_eq!(panel.spot(places(0).0 .0, places(0).0 .1), None);
    assert_eq!(click(&mut panel, places(0).0), Outcome::Nothing);
    // a toggle turns, wherever in its row it is pressed
    assert_eq!(click(&mut panel, places(1).0), changed("loud", "1"));
    assert_eq!(click(&mut panel, places(1).1), changed("loud", "1"));
    // a choice asks for its options to be shown, by its control
    assert_eq!(click(&mut panel, places(2).0), Outcome::Nothing);
    assert_eq!(click(&mut panel, places(2).1), Outcome::Choose(2));
    assert_eq!(panel.row(2).map(|row| row.value()).as_deref(), Some("b"));
    // an action is pressed
    assert_eq!(click(&mut panel, places(4).0), changed("go", ""));
    // a press let go of somewhere else does nothing
    panel.press(places(1).0 .0, places(1).0 .1);
    assert_eq!(
        panel.release(places(4).0 .0, places(4).0 .1),
        Outcome::Nothing
    );
}

#[test]
fn a_slider_follows_the_mouse_in_its_steps() {
    let mut panel = panel();
    let track = panel.track(panel.row_rect(3));
    let y = track.top + track.height / 2;
    let end = track.left + track.width - 1;
    let set = |value: &str| {
        Some(Change {
            id: "level".into(),
            value: value.into(),
        })
    };
    // it is set as it is dragged: the right end is the most, and past it still the most
    panel.press(track.left + 2, y);
    assert_eq!(
        panel.drag(track.left + 2, y),
        None,
        "where it stands already"
    );
    assert_eq!(panel.drag(end + 50, y - 40), set("100"));
    assert_eq!(panel.drag(end + 60, y), None, "no further");
    // the middle is the step nearest to it: 70 of 40..100
    assert_eq!(panel.drag(track.left + track.width / 2, y), set("70"));
    // letting go sets nothing more
    assert_eq!(
        panel.release(track.left + track.width / 2, y),
        Outcome::Nothing
    );
    // a press on the track sets it there at once
    panel.press(end, y);
    assert_eq!(panel.drag(end, y), set("100"));
}

#[test]
fn the_list_shows_pages_and_the_top_has_the_close_button() {
    let mut panel = panel();
    let (w, h) = panel.size();
    assert_eq!(panel.spot(w / 2, 5), Some(Spot::Title));
    let close = panel.close_rect();
    assert_eq!(panel.spot(close.left + 4, close.top + 4), Some(Spot::Close));
    assert_eq!(
        click(&mut panel, (close.left + 4, close.top + 4)),
        Outcome::Close
    );
    let tab = panel.tab_rect(1);
    assert_eq!(panel.page(), 0);
    assert_eq!(
        click(&mut panel, (tab.left + tab.width / 2, tab.top + 5)),
        Outcome::Nothing
    );
    assert_eq!(panel.page(), 1);
    // the second page's one row is text: nothing to press, and the panel keeps its size
    assert_eq!(panel.spot(places(0).1 .0, places(0).1 .1), None);
    assert_eq!(panel.size(), (w, h));
    assert_eq!(panel.spot(w, 5), None, "past the edge is not the panel");
}

#[test]
fn pages_named_at_the_side_are_picked_there() {
    let mut pages = panel().pages().to_vec();
    pages.extend(pages.clone());
    let mut panel = Panel::new("Many", pages, Palette::default());
    let (w, h) = panel.size();
    // the rows start past the list, and both under the strip the panel is dragged by
    let row = panel.row_rect(1);
    let tab = panel.tab_rect(3);
    assert!(tab.right() <= row.left && row.right() <= w);
    assert_eq!(panel.spot(tab.left + 5, 5), Some(Spot::Title));
    assert_eq!(panel.spot(tab.left + 5, tab.top + 5), Some(Spot::Tab(3)));
    assert_eq!(
        click(&mut panel, (tab.left + 5, tab.top + 5)),
        Outcome::Nothing
    );
    assert_eq!(panel.page(), 3);
    // a toggle of the first page, pressed in its row
    panel.show_page(0);
    let at = places_in(&panel, 1).0;
    assert_eq!(panel.spot(at.0, at.1), Some(Spot::Row(1)));
    assert_eq!(panel.size(), (w, h));
}

#[test]
fn the_keys_work_a_panel_once_tab_was_pressed() {
    let mut panel = panel();
    let changed = |id: &str, value: &str| {
        Some(Outcome::Changed(Change {
            id: id.into(),
            value: value.into(),
        }))
    };
    // until Tab is pressed no key is the panel's
    assert_eq!(panel.focus(), None);
    for key in ["space", "left", "down", "return", "x"] {
        assert_eq!(panel.key(key), None, "{key}");
    }

    // Tab: the list of pages, then each row that can be set, and round again
    assert_eq!(panel.key("tab"), Some(Outcome::Nothing));
    assert_eq!(panel.focus(), Some(Spot::Tab(0)));
    let mut stops = Vec::new();
    for _ in 0..4 {
        panel.key("tab");
        stops.push(panel.focus().unwrap());
    }
    let rows = [1, 2, 3, 4].map(Spot::Row);
    assert_eq!(stops, rows, "past the heading");
    panel.key("tab");
    assert_eq!(panel.focus(), Some(Spot::Tab(0)));
    panel.key("shift+tab");
    assert_eq!(panel.focus(), Some(Spot::Row(4)));

    // on a row: Space presses, the arrows set
    assert_eq!(panel.key("space"), changed("go", ""));
    panel.key("up");
    assert_eq!(panel.focus(), Some(Spot::Row(3)));
    assert_eq!(panel.key("right"), changed("level", "50"));
    assert_eq!(
        panel.key("left"),
        Some(Outcome::Nothing),
        "at its least already"
    );
    panel.key("up");
    assert_eq!(panel.key("left"), changed("mode", "a"));
    assert_eq!(
        panel.key("right"),
        Some(Outcome::Nothing),
        "no option after the last"
    );
    assert_eq!(panel.key("return"), Some(Outcome::Choose(2)));
    panel.key("up");
    assert_eq!(panel.key("space"), changed("loud", "1"));
    assert_eq!(panel.key("right"), changed("loud", "1"));
    assert_eq!(panel.key("left"), Some(Outcome::Nothing), "off already");
    assert_eq!(panel.key("q"), None, "not a key of the panel's");

    // on the list of pages the arrows show another page; a press of the mouse takes the
    // keys away again
    panel.key("shift+tab");
    assert_eq!(panel.focus(), Some(Spot::Tab(0)));
    panel.key("down");
    assert_eq!((panel.page(), panel.focus()), (1, Some(Spot::Tab(1))));
    panel.key("tab");
    assert_eq!(
        panel.focus(),
        Some(Spot::Tab(1)),
        "a page with nothing to set"
    );
    panel.key("down");
    assert_eq!(panel.page(), 0, "round to the first");
    panel.press(300, 200);
    assert_eq!(panel.focus(), None);
}

#[test]
fn a_row_that_is_off_takes_no_press_and_no_key() {
    let mut rows = vec![
        row("on", "On", Kind::Toggle(false)),
        row("deep", "Deep", Kind::Toggle(false)),
        row("go", "Go", Kind::Action),
    ];
    rows[1].off = true;
    let page = Page {
        title: "One".into(),
        lit: false,
        rows,
    };
    let mut panel = Panel::new("Things", vec![page], Palette::default());
    let (_, control) = places_in(&panel, 1);
    assert_eq!(panel.spot(control.0, control.1), None);
    assert_eq!(click(&mut panel, control), Outcome::Nothing);
    // Tab goes from the row before it to the row after it
    for _ in 0..2 {
        panel.key("tab");
    }
    assert_eq!(panel.focus(), Some(Spot::Row(0)));
    panel.key("tab");
    assert_eq!(panel.focus(), Some(Spot::Row(2)));
}

#[test]
fn a_row_says_what_it_is_for_wherever_the_mouse_is_in_it() {
    let mut rows = vec![
        row("", "Group", Kind::Heading),
        row("on", "On", Kind::Toggle(false)),
        row("go", "Go", Kind::Action),
    ];
    rows[0].help = "What the group is for.".into();
    rows[1].help = "Turns it on.".into();
    let page = Page {
        title: "One".into(),
        lit: false,
        rows,
    };
    let panel = Panel::new("Things", vec![page], Palette::default());
    let (label, control) = places_in(&panel, 1);
    assert_eq!(panel.help_at(label.0, label.1), Some((1, "Turns it on.")));
    assert_eq!(
        panel.help_at(control.0, control.1),
        Some((1, "Turns it on."))
    );
    let (title, _) = places_in(&panel, 0);
    assert_eq!(
        panel.help_at(title.0, title.1),
        Some((0, "What the group is for."))
    );
    // a row with nothing to say, and the list of pages at the side
    let (plain, _) = places_in(&panel, 2);
    assert_eq!(panel.help_at(plain.0, plain.1), None);
    assert_eq!(panel.help_at(20, 80), None);
}
