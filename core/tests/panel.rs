// SPDX-License-Identifier: GPL-3.0-or-later

//! The windows of controls the core draws itself: what a press on a row asks for, and the
//! Preferences as the app shows them to a shell that shows such windows. No test opens a
//! window.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use alpaca_core::app::{command, App, Options, Request, PREFERENCES_WINDOW};
use alpaca_core::panel::{Change, Kind, Outcome, Page, Palette, Panel, Row, Spot};
use alpaca_core::player::Player;

fn row(id: &str, label: &str, kind: Kind) -> Row {
    Row {
        id: id.into(),
        label: label.into(),
        kind,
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
            },
        ),
        row("go", "Go", Kind::Action),
    ];
    let second = vec![row("", "Where", Kind::Text("/a/folder".into()))];
    let pages = vec![
        Page {
            title: "One".into(),
            rows: first,
        },
        Page {
            title: "Two".into(),
            rows: second,
        },
    ];
    Panel::new("Things", pages, Palette::default())
}

/// The middle of row `index`, and the middle of its right half, where its control is.
fn places(index: usize) -> ((i32, i32), (i32, i32)) {
    let r = Panel::row_rect(index);
    let y = r.top + r.height / 2;
    ((r.left + 5, y), (r.left + r.width * 3 / 4, y))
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
    let track = Panel::track(Panel::row_rect(3));
    let y = track.top + track.height / 2;
    let end = track.left + track.width - 1;
    let set = |value: &str| {
        Outcome::Changed(Change {
            id: "level".into(),
            value: value.into(),
        })
    };
    // the right end is the most, and past it still the most
    panel.press(track.left + 2, y);
    panel.drag(end + 50, y - 40);
    assert_eq!(panel.release(end + 50, y - 40), set("100"));
    // the middle is the step nearest to it: 70 of 40..100
    panel.press(track.left + track.width / 2, y);
    assert_eq!(panel.release(track.left + track.width / 2, y), set("70"));
    // let go of where it stands already: nothing to set
    panel.press(track.left, y);
    assert_eq!(panel.release(track.left, y), Outcome::Nothing);
}

#[test]
fn tabs_show_pages_and_the_title_has_the_close_box() {
    let mut panel = panel();
    let (w, h) = panel.size();
    assert_eq!(panel.spot(w / 2, 5), Some(Spot::Title));
    let close = Panel::close_rect();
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

fn resources() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("resources")
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("alpaca-panel-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The app started for a shell that shows the app's own panels, or one that does not.
fn start(name: &str, draws: bool) -> App {
    let mut app = App::with(
        Options::default(),
        &resources(),
        (1728, 1000),
        Some(scratch(name)),
        Player::silent(),
    );
    app.set_draws_panels(draws);
    app.start();
    app.step();
    app.step();
    app.take_requests();
    app
}

/// Where the row with `id` of the Preferences' page `page` is on the viewport: its control.
fn row_at(app: &App, page: usize, id: &str) -> (i32, i32) {
    let pages = app.preference_pages();
    let index = pages[page].rows.iter().position(|r| r.id == id).unwrap();
    let view = app.windows().into_iter().last().unwrap();
    assert_eq!(view.id, PREFERENCES_WINDOW);
    let (ox, oy) = app.origin();
    let z = app.zoom();
    let (x, y) = places(index).1;
    ((view.frame.x - ox) / z + x, (view.frame.y - oy) / z + y)
}

fn press(app: &mut App, at: (i32, i32)) {
    app.pointer_down(at.0, at.1, 1);
    app.pointer_up(at.0, at.1);
    app.step();
}

#[test]
fn a_shell_that_does_not_show_panels_is_asked_for_its_own_preferences() {
    let mut app = start("asked", false);
    app.command(command::PREFERENCES);
    assert_eq!(app.take_requests(), [Request::Preferences]);
    assert!(!app.preferences_shown());
    assert_eq!(app.windows().len(), 3, "the skin's windows only");
}

#[test]
fn the_app_shows_its_preferences_and_a_press_sets_one() {
    let mut app = start("shown", true);
    app.command(command::PREFERENCES);
    assert!(
        app.take_requests().is_empty(),
        "nothing is asked of the shell"
    );
    assert_ne!(app.step(), 0, "a window came");
    let (id, frame, w, h, pixels, generation) = {
        let views = app.windows();
        assert_eq!(
            views.len(),
            4,
            "the skin's three and the Preferences on top"
        );
        let v = &views[3];
        (v.id, v.frame, v.w, v.h, v.pixels.to_vec(), v.generation)
    };
    assert_eq!(id, PREFERENCES_WINDOW);
    assert_eq!(
        (frame.w, frame.h),
        (w, h),
        "at single size a pixel is a point"
    );
    assert_eq!(pixels.len(), (w * h) as usize);
    // every pixel is drawn, none clear; the corner is the frame's line, in the skin's color
    assert!(pixels.iter().all(|p| p >> 24 == 0xff));
    // nothing changed: no drawing
    assert_eq!(app.step(), 0);
    assert_eq!(app.windows()[3].generation, generation);

    // the mouse over a row lights it: a part of the window is drawn again, not all of it
    let at = row_at(&app, 0, "double");
    app.hover(at.0, at.1);
    assert_ne!(app.step(), 0);
    let changed = app.windows()[3].changed;
    assert!(changed.height < h && changed.height > 0, "{changed:?}");

    // a press on "Double size" sets it: the skin is twice as large, and so is the panel
    press(&mut app, at);
    assert_eq!(app.zoom(), 2);
    app.step();
    let view = app.windows().into_iter().last().unwrap();
    assert_eq!((view.frame.w, view.frame.h), (w * 2, h * 2));
    assert_eq!((view.w, view.h), (w, h), "the same pixels, shown larger");
    let corner = (view.frame.x, view.frame.y);
    assert!(
        (corner.0 - frame.x).abs() < 2 && (corner.1 - frame.y).abs() < 2,
        "its corner stays where it was: {corner:?}"
    );
    let double = app.preference_pages()[0]
        .rows
        .iter()
        .find(|r| r.id == "double")
        .map(|r| r.value());
    assert_eq!(double.as_deref(), Some("1"));

    // the skin does not get what goes to the panel: its windows stay where they are
    let before: Vec<_> = app.frames();
    let title = {
        let view = app.windows().into_iter().last().unwrap();
        let (ox, oy) = app.origin();
        ((view.frame.x - ox) / 2 + 40, (view.frame.y - oy) / 2 + 6)
    };
    app.pointer_down(title.0, title.1, 2);
    app.pointer_move(title.0 + 30, title.1 + 20);
    app.pointer_up(title.0 + 30, title.1 + 20);
    assert_ne!(app.step(), 0);
    assert_eq!(app.frames(), before);
    let moved = app.windows().into_iter().last().unwrap().frame;
    assert_eq!(
        (moved.x, moved.y),
        (corner.0 + 60, corner.1 + 40),
        "dragged by its title"
    );
}

#[test]
fn a_choice_is_picked_from_the_shells_menu() {
    let mut app = start("choice", true);
    app.command(command::PREFERENCES);
    app.step();
    // the Playback page: its tab is the second of five
    let tab = {
        let view = app.windows().into_iter().last().unwrap();
        let (ox, oy) = app.origin();
        let (w, _) = (view.w, view.h);
        (view.frame.x - ox + w * 3 / 10, view.frame.y - oy + 16 + 10)
    };
    press(&mut app, tab);
    let shown = Rc::new(std::cell::RefCell::new(String::new()));
    let seen = shown.clone();
    app.set_menu_handler(Some(Rc::new(move |menu: &str| {
        *seen.borrow_mut() = menu.to_string();
        2
    })));
    assert!(!app.time_remaining());
    let at = row_at(&app, 1, "time");
    press(&mut app, at);
    assert_eq!(
        *shown.borrow(),
        "C\t1\t1\t0\tTime elapsed\nC\t2\t0\t0\tTime remaining\n",
        "the options, the one picked now checked"
    );
    assert!(app.time_remaining(), "the second was picked");
    // no menu to show: the next option is taken
    app.set_menu_handler(None);
    press(&mut app, at);
    assert!(!app.time_remaining());
}

#[test]
fn the_close_box_closes_the_preferences() {
    let mut app = start("close", true);
    app.command(command::PREFERENCES);
    app.step();
    let close = {
        let view = app.windows().into_iter().last().unwrap();
        let (ox, oy) = app.origin();
        let r = Panel::close_rect();
        (
            view.frame.x - ox + r.left + 4,
            view.frame.y - oy + r.top + 4,
        )
    };
    app.pointer_down(close.0, close.1, 1);
    app.pointer_up(close.0, close.1);
    assert!(!app.preferences_shown());
    assert_ne!(app.step(), 0, "a window went");
    assert_eq!(app.windows().len(), 3);
}

#[test]
fn every_window_is_written_as_a_picture() {
    let mut app = start("dump", true);
    app.command(command::PREFERENCES);
    app.step();
    let folder = scratch("dump-out");
    let lines = app.dump(&folder).unwrap();
    assert_eq!(
        lines.len(),
        5,
        "the skin, its three windows and the Preferences"
    );
    assert_eq!(lines[0], "skin walkit-classic.wsz zoom 1");
    assert!(lines[1].starts_with("window 0 id "), "{}", lines[1]);
    assert!(
        lines[4].starts_with(&format!("window 3 id {PREFERENCES_WINDOW} frame ")),
        "{}",
        lines[4]
    );
    assert_eq!(
        std::fs::read_to_string(folder.join("windows.txt")).unwrap(),
        lines.join("\n") + "\n"
    );
    let pngs = std::fs::read_dir(&folder)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".png"))
        .count();
    assert_eq!(pngs, 4);
    // a picture is a PNG of the window's size
    let file = folder.join(format!("window-3-{PREFERENCES_WINDOW}.png"));
    let bytes = std::fs::read(file).unwrap();
    assert_eq!(&bytes[1..4], b"PNG");
    let (w, h) = {
        let views = app.windows();
        (views[3].w as u32, views[3].h as u32)
    };
    assert_eq!(u32::from_be_bytes(bytes[16..20].try_into().unwrap()), w);
    assert_eq!(u32::from_be_bytes(bytes[20..24].try_into().unwrap()), h);
}
