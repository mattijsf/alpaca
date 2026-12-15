// SPDX-License-Identifier: GPL-3.0-or-later

//! The windows of controls the app draws itself, as it shows them to a shell that shows such
//! windows: the Preferences and the Effects. No test opens a window.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use alpaca_app::{
    command, App, Ask, Options, Request, EFFECTS_WINDOW, PREFERENCES_WINDOW, TOOLTIP_WINDOW,
};
use alpaca_player::Player;
use alpaca_ui::panel::{Kind, Palette, Panel};

/// The middle of row `index` of `panel`, and the middle of its right half, where its control
/// is.
fn places_in(panel: &Panel, index: usize) -> ((i32, i32), (i32, i32)) {
    let r = panel.row_rect(index);
    let y = r.top + r.height / 2;
    ((r.left + 5, y), (r.left + r.width * 3 / 4, y))
}

fn resources() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../resources")
}

fn scratch(name: &str) -> PathBuf {
    alpaca_scratch::folder(name)
}

/// The app started in a folder of its own.
fn start(name: &str) -> App {
    let mut app = App::with(
        Options::default(),
        &resources(),
        (1728, 1000),
        Some(scratch(name)),
        Player::silent(),
    );
    app.start();
    app.step();
    app.step();
    app.take_requests();
    app
}

/// The place `x`, `y` of the Preferences, in its units, as the pointer calls take places: the
/// layout pixel of the viewport it is in. A unit is a point until the shell says otherwise.
fn on_panel(app: &App, (x, y): (i32, i32)) -> (i32, i32) {
    let view = app.windows().into_iter().last().unwrap();
    assert_eq!(view.id, PREFERENCES_WINDOW);
    app.layout_point(view.frame.x + x, view.frame.y + y)
}

/// Where the row with `id` of the Preferences' page `page` is on the viewport: its control.
fn row_at(app: &App, page: usize, id: &str) -> (i32, i32) {
    let mut panel = Panel::new("", app.preference_pages(), Palette::default());
    panel.show_page(page);
    let index = panel.pages()[page]
        .rows
        .iter()
        .position(|r| r.id == id)
        .unwrap();
    on_panel(app, places_in(&panel, index).1)
}

fn press(app: &mut App, at: (i32, i32)) {
    app.pointer_down(at.0, at.1, 1);
    app.pointer_up(at.0, at.1);
    app.step();
}

#[test]
fn the_app_shows_its_preferences_and_a_press_sets_one() {
    let mut app = start("shown");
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
    // its corners are round: clear at the very corner, drawn inside
    let at = |x: i32, y: i32| pixels[(y * w + x) as usize] >> 24;
    assert_eq!((at(0, 0), at(w - 1, h - 1)), (0, 0));
    assert_eq!((at(w / 2, h / 2), at(20, 20)), (0xff, 0xff));
    // nothing changed: no drawing
    assert_eq!(app.step(), 0);
    assert_eq!(app.windows()[3].generation, generation);

    // the mouse over a row lights it: a part of the window is drawn again, not all of it
    let at = row_at(&app, 0, "double");
    app.hover(at.0, at.1);
    assert_ne!(app.step(), 0);
    let changed = app.windows()[3].changed;
    assert!(changed.height < h && changed.height > 0, "{changed:?}");

    // a press on "Double size" sets it: the skin is twice as large, the panel is as it was
    press(&mut app, at);
    assert_eq!(app.zoom(), 2);
    app.step();
    let view = app.windows().into_iter().last().unwrap();
    assert_eq!((view.frame.w, view.frame.h), (w, h));
    assert_eq!((view.w, view.h), (w, h));
    let corner = (view.frame.x, view.frame.y);
    assert_eq!(corner, (frame.x, frame.y), "and where it was");
    let double = app.preference_pages()[0]
        .rows
        .iter()
        .find(|r| r.id == "double")
        .map(|r| r.value());
    assert_eq!(double.as_deref(), Some("1"));

    // the skin does not get what goes to the panel: its windows stay where they are
    let before: Vec<_> = app.frames();
    let title = on_panel(&app, (100, 6));
    app.pointer_down(title.0, title.1, 2);
    app.pointer_move(title.0 + 30, title.1 + 20);
    app.pointer_up(title.0 + 30, title.1 + 20);
    assert_ne!(app.step(), 0);
    assert_eq!(app.frames(), before);
    let moved = app.windows().into_iter().last().unwrap().frame;
    assert_eq!(
        (moved.x, moved.y),
        (corner.0 + 60, corner.1 + 40),
        "dragged by its top"
    );
}

#[test]
fn a_panel_has_the_screens_pixels_and_the_systems_colors() {
    let mut app = start("sharp");
    app.command(command::PREFERENCES);
    app.step();
    let (frame, w, h, dark) = {
        let view = app.windows().into_iter().last().unwrap();
        (view.frame, view.w, view.h, view.pixels.to_vec())
    };
    assert!(app.windows()[3].shadow && !app.windows()[0].shadow);
    // the listener's opacity is the skin's: the app's own window stays whole
    app.set_preference("opacity", "60");
    app.step();
    assert_eq!(
        (app.windows()[0].opacity, app.windows()[3].opacity),
        (60, 100)
    );
    app.set_preference("opacity", "100");
    app.step();
    // a screen twice as sharp whose points are two pixels, as a Mac's: the same frame, four
    // times the pixels
    app.set_panel_scale(2.0, 2.0);
    assert_ne!(app.step(), 0);
    {
        let view = app.windows().into_iter().last().unwrap();
        assert_eq!((view.frame.w, view.frame.h), (frame.w, frame.h));
        assert_eq!((view.w, view.h), (w * 2, h * 2));
    }
    // a screen that shows everything half as large again and counts in pixels, as Windows
    // does at 150%: the frame grows with the pixels
    app.set_panel_scale(1.5, 1.0);
    app.step();
    {
        let view = app.windows().into_iter().last().unwrap();
        assert_eq!((view.w, view.h), (w * 3 / 2, h * 3 / 2));
        assert_eq!((view.frame.w, view.frame.h), (view.w, view.h));
    }
    // a press lands on the row under the point the shell names, at any scale
    let panel = Panel::new("", app.preference_pages(), Palette::default());
    let index = panel.pages()[0]
        .rows
        .iter()
        .position(|r| r.id == "ontop")
        .unwrap();
    let (x, y) = places_in(&panel, index).0;
    let point = {
        let view = app.windows().into_iter().last().unwrap();
        (view.frame.x + x * 3 / 2, view.frame.y + y * 3 / 2)
    };
    let at = app.layout_point(point.0, point.1);
    app.set_pointer_point(point.0, point.1);
    app.pointer_down(at.0, at.1, 1);
    app.set_pointer_point(point.0, point.1);
    app.pointer_up(at.0, at.1);
    assert!(app.on_top());

    // a system that shows its windows light: the panel is light
    app.set_panel_scale(1.0, 1.0);
    app.step();
    app.set_dark(false);
    assert_ne!(app.step(), 0);
    let view = app.windows().into_iter().last().unwrap();
    let middle = (h / 2 * w + w * 3 / 4) as usize;
    let lightness = |p: u32| (p >> 16 & 0xff) + (p >> 8 & 0xff) + (p & 0xff);
    assert!(lightness(dark[middle]) < 200 && lightness(view.pixels[middle]) > 600);
}

#[test]
fn a_choice_is_picked_from_the_shells_menu() {
    let mut app = start("choice");
    app.command(command::PREFERENCES);
    app.step();
    // the Playback page: the second in the list
    let tab = {
        let r = Panel::new("", app.preference_pages(), Palette::default()).tab_rect(1);
        on_panel(&app, (r.left + r.width / 2, r.top + r.height / 2))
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
    let mut app = start("close");
    app.command(command::PREFERENCES);
    app.step();
    let close = {
        let r = Panel::new("", app.preference_pages(), Palette::default()).close_rect();
        on_panel(&app, (r.left + 4, r.top + 4))
    };
    app.pointer_down(close.0, close.1, 1);
    app.pointer_up(close.0, close.1);
    assert!(!app.preferences_shown());
    // Escape closes it too, in its own window only
    app.command(command::PREFERENCES);
    let main = app.main_window().unwrap();
    assert!(!app.key_in(main, "escape") && app.preferences_shown());
    assert!(app.key_in(PREFERENCES_WINDOW, "escape"));
    assert!(!app.preferences_shown());
    assert_ne!(app.step(), 0, "a window went");
    assert_eq!(app.windows().len(), 3);
}

#[test]
fn every_window_is_written_as_a_picture() {
    let mut app = start("dump");
    app.command(command::PREFERENCES);
    app.step();
    let folder = scratch("dump-out");
    let lines = app.dump(&folder, None).unwrap();
    assert_eq!(
        lines.len(),
        5,
        "the skin, its three windows and the Preferences"
    );
    assert_eq!(lines[0], "skin walkit-classic.wsz zoom 1 origin 0,0");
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

/// A plug-in with a switch, a slider, a choice and two presets.
const PLUGIN: &str = r#"
plugin {
  id = "test.gain", name = "Test Gain", version = "1.0", author = "A tester",
  about = "For the tests.",
}

local gain = param.number {
  id = "gain", name = "Gain", min = -12, max = 12, default = 0, unit = "db",
}
local flip = param.toggle { id = "flip", name = "Flip", default = false }

presets {
  { name = "Loud", values = { gain = 6 } },
  { name = "Soft", values = { gain = -6 } },
}

function build(g, ctx)
  local out = {}
  for ch = 0, ctx.channels - 1 do
    out[ch] = g.mul(g.input(ch), gain)
  end
  return out
end
"#;

#[expect(
    clippy::cognitive_complexity,
    reason = "one walk through the rack, start to end"
)]
#[test]
fn the_effects_are_pages_of_the_rack() {
    let config = scratch("effects");
    let plugins = config.join("Plugins");
    std::fs::create_dir_all(&plugins).unwrap();
    let mut app = App::with(
        Options::default(),
        &resources(),
        (1728, 1000),
        Some(config.clone()),
        Player::silent(),
    );
    app.start();
    app.step();
    app.step();
    app.take_requests();
    app.command(command::EFFECTS);
    assert!(
        app.take_requests().is_empty(),
        "nothing is asked of the shell"
    );
    assert!(app.effects_shown());
    app.step();
    let pages = app.effect_pages();
    assert!(
        pages.len() >= 6,
        "the effects that come with the app: {}",
        pages.len()
    );
    assert!(pages.iter().all(|p| !p.lit), "none is on at first");
    assert_eq!(pages[0].rows[0].id, "on");
    assert_eq!(pages[0].rows.last().map(|r| r.id.as_str()), Some("add"));
    {
        let views = app.windows();
        let view = views.last().unwrap();
        assert_eq!(view.id, EFFECTS_WINDOW);
        let middle = (view.h / 2 * view.w + view.w / 2) as usize;
        assert_eq!(view.pixels[middle] >> 24, 0xff);
    }

    // switching the first effect on lights its page
    app.set_effect_row(0, "on", "1");
    assert!(app.effect_pages()[0].lit);
    assert!(app.player.borrow().rack.effects()[0].on);

    // every slider goes from its least to its most over the same steps
    let (slider_page, slider) = pages
        .iter()
        .enumerate()
        .find_map(|(i, p)| {
            p.rows
                .iter()
                .find(|r| matches!(r.kind, Kind::Slider { .. }))
                .map(|r| (i, r))
        })
        .expect("an effect has a slider");
    let param: usize = slider.id.strip_prefix("p.").unwrap().parse().unwrap();
    let (min, max) = {
        let player = app.player.borrow();
        let spec = &player.rack.effects()[slider_page].plugin.params[param];
        (spec.min, spec.max)
    };
    app.set_effect_row(slider_page, &slider.id, "200");
    assert_eq!(
        app.player.borrow().rack.effects()[slider_page].values[param],
        max
    );
    app.set_effect_row(slider_page, &slider.id, "0");
    assert_eq!(
        app.player.borrow().rack.effects()[slider_page].values[param],
        min
    );

    // the add button asks for a plug-in file; a picked one is added, shown, and can go again
    app.set_effect_row(0, "add", "");
    assert_eq!(app.take_requests(), [Request::Ask(Ask::Plugin)]);
    let file = config.join("gain.lua");
    std::fs::write(&file, PLUGIN).unwrap();
    app.picked(Ask::Plugin, &[file.to_string_lossy().into_owned()]);
    let requests = app.take_requests();
    assert!(requests.is_empty(), "the plug-in is taken: {requests:?}");
    let pages = app.effect_pages();
    assert_eq!(pages.last().map(|p| p.title.as_str()), Some("Output"));
    let added = pages.len() - 2;
    assert_eq!(pages[added].title, "Test Gain");
    let ids: Vec<&str> = pages[added].rows.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "on",
            "preset",
            "p.0",
            "p.1",
            "",
            "move.up",
            "move.down",
            "remove",
            "add"
        ]
    );
    assert!(
        matches!(&pages[added].rows[1].kind, Kind::Choice { value, options }
        if value == "Custom" && options.len() == 2)
    );
    assert!(
        matches!(&pages[added].rows[2].kind, Kind::Slider { value: 100, text, .. }
        if text.contains("dB"))
    );
    // a preset puts the controls where it says, and is then the one shown
    app.set_effect_row(added, "preset", "0");
    assert_eq!(app.player.borrow().rack.effects()[added].values[0], 6.0);
    assert!(
        matches!(&app.effect_pages()[added].rows[1].kind, Kind::Choice { value, .. } if value == "0")
    );
    app.set_effect_row(added, "p.1", "1");
    assert_eq!(app.player.borrow().rack.effects()[added].values[1], 1.0);
    app.set_effect_row(added, "remove", "");
    assert_eq!(app.effect_pages().len(), added + 1);

    // what is not a plug-in is said so
    std::fs::write(&file, "return 5").unwrap();
    app.picked(Ask::Plugin, &[file.to_string_lossy().into_owned()]);
    assert!(matches!(
        app.take_requests().as_slice(),
        [Request::Error(_)]
    ));
}

#[test]
fn peak_limiter_and_effect_reordering_work_from_the_effects_window() {
    let mut app = start("effects-order-limiter");
    app.command(command::EFFECTS);
    app.step();
    let pages = app.effect_pages();
    assert_eq!(pages.last().map(|p| p.title.as_str()), Some("Output"));
    let second_title = pages[1].title.clone();
    let first_title = pages[0].title.clone();

    app.set_effect_row(1, "move.up", "");
    assert_eq!(app.effect_pages()[0].title, second_title);
    assert_eq!(app.effect_pages()[1].title, first_title);

    app.set_effect_row(0, "move.down", "");
    assert_eq!(app.effect_pages()[0].title, first_title);
    assert_eq!(app.effect_pages()[1].title, second_title);

    let output_idx = app.effect_pages().len() - 1;
    assert!(!app.effect_pages()[output_idx].lit);
    app.set_effect_row(output_idx, "limiter", "1");
    assert!(app.player.borrow().rack.limiter_on());
    assert!(app.effect_pages()[output_idx].lit);
}

#[test]
fn the_keys_go_through_the_windows_from_the_top_down_and_round() {
    let mut app = start("cycle");
    let main = app.main_window().unwrap();
    let frames = app.frames();
    // the skin's three, one under the other: the main one, the equalizer, the playlist
    let mut down: Vec<(i32, u32)> = frames.iter().map(|(id, area)| (area.y, *id)).collect();
    down.sort_unstable();
    let order: Vec<u32> = down.iter().map(|(_, id)| *id).collect();
    assert_eq!(order[0], main);
    assert_eq!(app.window_after(order[0], false), Some(order[1]));
    assert_eq!(app.window_after(order[1], false), Some(order[2]));
    assert_eq!(app.window_after(order[2], false), Some(order[0]), "round");
    assert_eq!(app.window_after(order[0], true), Some(order[2]), "and back");

    // the Preferences come after the skin's windows
    app.command(command::PREFERENCES);
    app.step();
    assert_eq!(app.window_after(order[2], false), Some(PREFERENCES_WINDOW));
    assert_eq!(app.window_after(PREFERENCES_WINDOW, false), Some(order[0]));
    assert_eq!(app.window_after(order[0], true), Some(PREFERENCES_WINDOW));
    // from a window that is none of them: the first, or the last going back
    assert_eq!(app.window_after(77, false), Some(order[0]));
    assert_eq!(app.window_after(77, true), Some(PREFERENCES_WINDOW));
}

#[test]
fn the_keys_set_a_preference() {
    let mut app = start("panel-keys");
    app.command(command::PREFERENCES);
    app.step();
    // without Tab the arrows stay the player's: they are not the panel's
    assert!(!app.on_top());
    // Tab to the list of pages, then on through the rows to "Always on top"
    let pages = app.preference_pages();
    let row = pages[0]
        .rows
        .iter()
        .filter(|row| !matches!(row.kind, Kind::Heading | Kind::Text(_)))
        .position(|row| row.id == "ontop")
        .expect("the row on the first page");
    for _ in 0..=row + 1 {
        assert!(app.key_in(PREFERENCES_WINDOW, "tab"));
    }
    assert!(app.key_in(PREFERENCES_WINDOW, "space"));
    assert!(app.on_top(), "Space flipped the switch the keys were on");
    // the panel reads its rows again at the next step
    app.step();
    assert!(app.key_in(PREFERENCES_WINDOW, "left"));
    assert!(!app.on_top(), "the left arrow switched it off");
    assert_ne!(app.step(), 0, "the panel shows it");
}

#[test]
fn a_plug_ins_layout_decides_its_rows() {
    let config = scratch("effects-layout");
    std::fs::create_dir_all(config.join("Plugins")).unwrap();
    let mut app = App::with(
        Options::default(),
        &resources(),
        (1728, 1000),
        Some(config),
        Player::silent(),
    );
    app.start();
    app.step();
    app.step();
    app.command(command::EFFECTS);
    let added = app.effect_pages().len() - 1;
    // a plug-in with a layout shows as it asks: a title over each group, the switch of a
    // group first in it, and what it switches dim until it is on
    let shaped = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/plugins/shaped.lua");
    app.picked(Ask::Plugin, &[shaped.to_string_lossy().into_owned()]);
    let seen = |app: &App| -> Vec<(String, String, bool)> {
        let rows = &app.effect_pages()[added].rows;
        let seen = rows.iter().map(|r| (r.id.clone(), r.label.clone(), r.off));
        seen.collect()
    };
    let line = |id: &str, label: &str, off: bool| (id.to_string(), label.to_string(), off);
    let rows = seen(&app);
    assert_eq!(
        rows[1..9],
        [
            line("g.0", "Tone", false),
            line("p.0", "Tilt", false),
            line("p.1", "Ring", false),
            line("g.1", "Resonance", false),
            line("p.3", "Where", true),
            line("p.4", "How much", true),
            line(
                "",
                "It sits on top of the tone, so a lot of both is a lot.",
                true
            ),
            line("", "", false),
        ],
        "{rows:?}"
    );
    // the group's enabling switch sits right in its GroupHeader
    assert!(matches!(
        &app.effect_pages()[added].rows[4].kind,
        Kind::GroupHeader {
            collapsed: false,
            toggle: Some((id, false))
        } if id == "p.2"
    ));
    // collapsing the Resonance group hides its children, and switching it on re-expands it
    app.set_effect_row(added, "g.1", "1");
    assert!(
        !seen(&app).iter().any(|(id, _, _)| id == "p.3"),
        "collapsed group hides its children"
    );
    app.set_effect_row(added, "p.2", "1");
    assert!(
        seen(&app)[5..8].iter().all(|(_, _, off)| !off),
        "enabling a gated group auto-expands and un-dims its children"
    );
}

#[test]
fn a_control_says_what_it_is_for_once_the_mouse_rests_on_it() {
    let mut app = start("effects-help");
    app.command(command::EFFECTS);
    app.step();
    let view = app.windows().into_iter().last().unwrap();
    assert_eq!(view.id, EFFECTS_WINDOW);
    let corner = (view.frame.x, view.frame.y);
    // the first control of the first effect that says something of itself
    let pages = app.effect_pages();
    let (index, help) = pages[0]
        .rows
        .iter()
        .enumerate()
        .find(|(_, row)| !row.help.is_empty())
        .map(|(index, row)| (index, row.help.clone()))
        .expect("an effect that comes with the app explains a control");
    let (label, _) = places_in(&Panel::new("", pages, Palette::default()), index);
    let at = app.layout_point(corner.0 + label.0, corner.1 + label.1);

    app.hover(at.0, at.1);
    app.step();
    assert_eq!(app.tooltip(), "", "not at once");
    let due = app.next_due_ms();
    assert!((1..=501).contains(&due), "{due}");
    std::thread::sleep(std::time::Duration::from_millis(520));
    app.step();
    assert_eq!(app.tooltip(), help);
    assert!(app.windows().iter().any(|view| view.id == TOOLTIP_WINDOW));
    // moving within the row keeps it; a press takes it away until another row
    app.hover(at.0 + 3, at.1);
    app.step();
    assert_eq!(app.tooltip(), help);
    app.pointer_down(at.0, at.1, 1);
    app.pointer_up(at.0, at.1);
    app.step();
    assert_eq!(app.tooltip(), "");
    assert!(app.windows().iter().all(|view| view.id != TOOLTIP_WINDOW));
    // and off the panel there is nothing to wait for
    app.pointer_leave();
    assert_eq!(app.tooltip(), "");
}

#[test]
fn about_page_offers_check_for_updates() {
    let app = start("about-updates");
    let pages = app.preference_pages();
    let about = pages
        .iter()
        .find(|page| page.title == "About")
        .expect("About page");
    let labels: Vec<&str> = about.rows.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Alpaca",
            "Check for Updates",
            "Settings",
            "Show Settings Folder"
        ]
    );
    assert_eq!(about.rows[1].id, "update.check");
}

#[test]
fn multi_monitor_dpi_scale_switch_redraws_open_panel_at_new_resolution() {
    let mut app = start("dpi-switch");
    app.command(command::PREFERENCES);
    app.step();
    let (w1, h1, gen1) = {
        let views = app.windows();
        let prefs = views
            .iter()
            .find(|v| v.id == PREFERENCES_WINDOW)
            .expect("prefs open at 1x");
        (prefs.w, prefs.h, prefs.generation)
    };

    // Moving to a 2x Retina / 200% Windows/Linux display doubles pixel dimensions and bumps generation.
    app.set_panel_scale(2.0, 2.0);
    app.step();
    let (w2, h2, gen2) = {
        let views = app.windows();
        let prefs = views
            .iter()
            .find(|v| v.id == PREFERENCES_WINDOW)
            .expect("prefs open at 2x");
        (prefs.w, prefs.h, prefs.generation)
    };
    assert!(
        w2 > w1 && h2 > h1,
        "expected 2x pixels ({w2}x{h2} > {w1}x{h1})"
    );
    assert!(gen2 > gen1, "expected panel redraw on scale change");

    // Moving to a 150% physical-pixel monitor (Windows/Linux: density 1.0) resizes frame cleanly.
    app.set_panel_scale(1.5, 1.0);
    app.step();
    let (w15, frame15_w, gen3) = {
        let views = app.windows();
        let prefs = views
            .iter()
            .find(|v| v.id == PREFERENCES_WINDOW)
            .expect("prefs open at 1.5x");
        (prefs.w, prefs.frame.w, prefs.generation)
    };
    assert!(w15 > w1 && w15 < w2);
    assert_eq!(
        frame15_w, w15,
        "physical-pixel desktop frame matches pixel width"
    );
    assert!(gen3 > gen2);
}

#[test]
fn eq_24_renders_fader_bank_columns_and_resets_bands() {
    let config = scratch("effects-eq24");
    std::fs::create_dir_all(config.join("Plugins")).unwrap();
    let mut app = App::with(
        Options::default(),
        &resources(),
        (1728, 1000),
        Some(config),
        Player::silent(),
    );
    app.start();
    app.step();
    app.step();
    app.take_requests();
    app.command(command::EFFECTS);
    app.step();

    let pages = app.effect_pages();
    let added = pages
        .iter()
        .position(|p| p.title == "24-Band EQ")
        .expect("eq_24 ships bundled in the effects rack");
    // Re-importing the bundled eq_24 selects its page in the Effects window.
    let eq24 = Path::new(env!("CARGO_MANIFEST_DIR")).join("../resources/plugins/eq_24.lua");
    app.picked(Ask::Plugin, &[eq24.to_string_lossy().into_owned()]);
    let requests = app.take_requests();
    assert!(
        requests.is_empty(),
        "eq_24 loads cleanly without errors: {requests:?}"
    );
    app.step();

    let pages = app.effect_pages();
    let page = &pages[added];
    assert_eq!(page.title, "24-Band EQ");

    // 24-band vertical fader bank with bipolar scale ticks (+12..0..-12).
    let bank = page
        .rows
        .iter()
        .find_map(|r| match &r.kind {
            Kind::FaderBank { faders, scale } => Some((faders, scale)),
            _ => None,
        })
        .expect("eq_24 exposes a 24-fader bank");
    assert_eq!(bank.0.len(), 24);
    assert_eq!(bank.0[0].label, "25");
    assert_eq!(bank.0[23].label, "18k");
    assert_eq!(bank.0[0].zero, Some(500));
    assert_eq!(bank.1.len(), 5);
    assert_eq!(bank.1[0].1, "+12");
    assert_eq!(bank.1[2].1, "0");
    assert_eq!(bank.1[4].1, "-12");

    // Side-by-side Low-Cut and High-Cut columns, both gated off by default.
    let cols = page
        .rows
        .iter()
        .find_map(|r| match &r.kind {
            Kind::Columns(cols) => Some(cols),
            _ => None,
        })
        .expect("eq_24 lays out Low-Cut and High-Cut in side-by-side columns");
    assert_eq!(cols.len(), 2);
    assert_eq!(cols[0][0].label, "Low-Cut (24 dB/oct)");
    assert_eq!(cols[1][0].label, "High-Cut (12 dB/oct)");
    assert!(
        cols[0][1].off,
        "Low-Cut Freq starts dimmed while Low-Cut is off"
    );
    assert!(
        cols[1][1].off,
        "High-Cut Freq starts dimmed while High-Cut is off"
    );

    // Dragging band 1 (b01) via fader id updates dB value and compact readout; reset snaps to 0.
    let b01_id = bank.0[0].id.clone();
    app.set_effect_row(added, &b01_id, "750");
    let b01_param: usize = b01_id.strip_prefix("f.").unwrap().parse().unwrap();
    assert!((app.player.borrow().rack.effects()[added].values[b01_param] - 6.0).abs() < 0.05);
    app.set_effect_row(added, &format!("reset.{b01_id}"), "");
    assert!((app.player.borrow().rack.effects()[added].values[b01_param]).abs() < 0.01);

    // Applying "Mastering Polish" preset sets bands and enables Low-Cut (un-dimming Low-Cut Freq).
    app.set_effect_row(added, "preset", "1");
    let after_preset = &app.effect_pages()[added];
    let after_cols = after_preset
        .rows
        .iter()
        .find_map(|r| match &r.kind {
            Kind::Columns(cols) => Some(cols),
            _ => None,
        })
        .unwrap();
    assert!(
        !after_cols[0][1].off,
        "Low-Cut Freq is enabled by Mastering Polish"
    );

    // Panel renders cleanly at 2x into a valid window that stays within screen bounds.
    app.set_panel_scale(2.0, 2.0);
    app.step();
    let view = app
        .windows()
        .into_iter()
        .find(|v| v.id == EFFECTS_WINDOW)
        .expect("effects window drawn");
    assert!(
        view.frame.w <= 1000 && view.frame.h <= 700,
        "fits desktop cleanly: {:?}",
        view.frame
    );
    let dump_dir = scratch("eq24-dump");
    app.dump(&dump_dir, None).unwrap();
    assert!(dump_dir
        .join(format!("window-3-{EFFECTS_WINDOW}.png"))
        .is_file());
}

#[test]
fn winamp_eq_is_wired_two_way_to_builtin_10_band_eq_dsp() {
    let mut app = start("eq-10-wired");
    app.command(command::EFFECTS);
    app.step();

    let pages = app.effect_pages();
    let eq_idx = pages
        .iter()
        .position(|p| p.title == "10-Band EQ")
        .expect("10-Band EQ ships built-in in the effects rack");

    // Verify dedicated Preamp slider and 10-band vertical fader bank (60 Hz - 16 kHz).
    assert!(
        pages[eq_idx]
            .rows
            .iter()
            .any(|r| r.id == "p.0" && matches!(r.kind, Kind::Slider { .. })),
        "10-Band EQ exposes a dedicated Preamp slider"
    );
    let bank = pages[eq_idx]
        .rows
        .iter()
        .find_map(|r| match &r.kind {
            Kind::FaderBank { faders, .. } => Some(faders),
            _ => None,
        })
        .expect("10-Band EQ exposes a fader bank");
    assert_eq!(bank.len(), 10);
    assert_eq!(bank[0].label, "60");
    assert_eq!(bank[9].label, "16k");

    // 1. Applying a Winamp EQ preset updates the 10-Band EQ DSP (on, bands, preset choice).
    app.command(command::EQ_PRESET + 1); // Classical
    assert!(app.player.borrow().eq_enabled());
    assert!(app.player.borrow().rack.effects()[eq_idx].on);
    let pages = app.effect_pages();
    assert!(pages[eq_idx].lit);
    let preset_val = pages[eq_idx]
        .rows
        .iter()
        .find(|r| r.id == "preset")
        .and_then(|r| match &r.kind {
            Kind::Choice { value, .. } => Some(value.clone()),
            _ => None,
        });
    assert_eq!(preset_val.as_deref(), Some("1"));

    // 2. Editing the Preamp slider, a band fader, and toggling off updates Player's Winamp EQ.
    app.set_effect_row(eq_idx, "p.0", "200"); // Preamp -> +12 dB
    assert_eq!(app.player.borrow().eq_preamp(), 255);
    app.set_effect_row(eq_idx, "f.5", "0"); // 1 kHz -> -12 dB
    assert_eq!(app.player.borrow().eq_bands()[4], 0);
    app.set_effect_row(eq_idx, "on", "0");
    assert!(!app.player.borrow().eq_enabled());

    // 3. Selecting a preset in the Effects window updates Player's Winamp EQ bands.
    app.set_effect_row(eq_idx, "preset", "0"); // Flat
    assert_eq!(app.player.borrow().eq_preamp(), 128);
    assert_eq!(app.player.borrow().eq_bands(), [128; 10]);
}
