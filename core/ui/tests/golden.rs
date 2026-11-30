// SPDX-License-Identifier: GPL-3.0-or-later

//! A panel drawn, held against the pictures in `tests/golden`: one of every kind of row, in
//! the font the app brings, dark and light, for a screen of the usual sharpness and a sharp
//! one. A popup menu with every kind of row likewise, and a dialog with and without a list. `ALPACA_GOLDEN=write cargo test -p alpaca-ui --test golden` keeps what is drawn now;
//! look at the pictures before committing them.

use std::path::{Path, PathBuf};

use alpaca_ui::dialog::{Dialog, Entry};
use alpaca_ui::menu::{self, Sheet};
use alpaca_ui::paint::draw;
use alpaca_ui::panel::{Kind, Page, Palette, Panel, Row};
use alpaca_ui::text::UiFonts;
use alpaca_ui::Canvas;

/// How far a color of a pixel may be from the picture's: arithmetic differs by a hair from
/// one machine to the next.
const CLOSE: i32 = 3;

fn row(id: &str, label: &str, kind: Kind) -> Row {
    Row {
        id: id.into(),
        label: label.into(),
        kind,
        off: false,
        help: String::new(),
    }
}

fn panel(palette: Palette) -> Panel {
    let sound = vec![
        row("", "Sound", Kind::Heading),
        row("loud", "Loud", Kind::Toggle(true)),
        row("soft", "Soft", Kind::Toggle(false)),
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
                value: 70,
                min: 40,
                max: 100,
                step: 10,
                unit: "%".into(),
                text: String::new(),
            },
        ),
        row("", "Files", Kind::Heading),
        row(
            "",
            "Folder",
            Kind::Text("/a/folder/far/down/the/disk/with/a/long/name/to/cut".into()),
        ),
        row("go", "Open Folder…", Kind::Action),
    ];
    let pages = vec![
        Page {
            title: "Sound".into(),
            lit: true,
            rows: sound,
        },
        Page {
            title: "Other".into(),
            lit: false,
            rows: vec![row("", "Nothing here", Kind::Text(String::new()))],
        },
    ];
    let mut panel = Panel::new("Golden", pages, palette);
    // the same picture on every system
    panel.set_close_left(true);
    panel
}

fn fonts() -> UiFonts {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../resources/fonts");
    let read = |name: &str| std::fs::read(folder.join(name)).ok();
    UiFonts::new(read("LiberationSans.ttf"), read("LiberationSans-Bold.ttf"))
}

fn golden(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(format!("{name}.png"))
}

/// Draws the panel at `scale` and holds it against the picture `name`, or keeps it as that.
fn check(name: &str, palette: Palette, scale: f32) {
    let panel = panel(palette);
    let (w, h) = panel.pixels(scale);
    let mut canvas = Canvas::new(w, h);
    let mut fonts = fonts();
    let shapes = panel.draw(&mut fonts, true, scale);
    draw(&mut canvas, &mut fonts, &shapes, None);
    held(name, &canvas);
}

/// A menu with a command of every kind, the second one lit.
fn check_menu(name: &str, palette: Palette, scale: f32) {
    let command = |text: &str, key: &str, checked, enabled, opens| menu::Row::Command {
        text: text.into(),
        key: key.into(),
        checked,
        enabled,
        opens,
    };
    let rows = vec![
        command("Play File…", "L", false, true, false),
        command("Play Folder…", "Shift+L", false, true, false),
        menu::Row::Line,
        command("Repeat", "R", true, true, false),
        command("Remove Dead Files", "", false, false, false),
        command("Skins", "", false, true, true),
    ];
    let mut fonts = fonts();
    let sheet = Sheet::new(&mut fonts, rows, scale);
    let (w, h) = sheet.size();
    let mut canvas = Canvas::new(w, h);
    let shapes = sheet.draw(&mut fonts, &palette, Some(1));
    draw(&mut canvas, &mut fonts, &shapes, None);
    held(name, &canvas);
}

/// A dialog with text typed and a part of it selected; with `list`, a list longer than shows.
fn check_dialog(name: &str, palette: Palette, scale: f32, list: bool) {
    let mut dialog = Dialog::new(
        "Jump to file",
        "Type a part of its name",
        "Jump",
        list,
        palette,
    );
    dialog.set_close_left(false);
    dialog.placeholder = "Search".into();
    dialog.set_rows(14);
    if list {
        dialog.typed("blue mon");
        dialog.key("shift+left");
        dialog.key("shift+left");
        dialog.key("down");
    }
    let row = |row: usize| Entry {
        text: format!("{}. A Band - A Song with the Number {row}", row + 1),
        aside: format!("{}:0{}", 3 + row % 3, row % 10),
    };
    let mut fonts = fonts();
    let (w, h) = dialog.pixels(scale);
    let mut canvas = Canvas::new(w, h);
    let shapes = dialog.draw(&mut fonts, true, scale, &row);
    draw(&mut canvas, &mut fonts, &shapes, None);
    held(name, &canvas);
}

/// Holds what was drawn against the picture `name`, or keeps it as that.
fn held(name: &str, canvas: &Canvas) {
    let (w, h) = (canvas.w, canvas.h);
    // as a PNG has them: red, green, blue, alpha, the color multiplied by the alpha as drawn
    let drawn: Vec<u8> = canvas
        .pixels
        .iter()
        .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, (p >> 24) as u8])
        .collect();
    let file = golden(name);
    if std::env::var("ALPACA_GOLDEN").as_deref() == Ok("write") {
        image::save_buffer(&file, &drawn, w as u32, h as u32, image::ColorType::Rgba8).unwrap();
        return;
    }
    let kept = image::open(&file)
        .unwrap_or_else(|e| panic!("{}: {e}", file.display()))
        .to_rgba8();
    assert_eq!(
        (kept.width(), kept.height()),
        (w as u32, h as u32),
        "{name}: its size"
    );
    let off = drawn
        .iter()
        .zip(kept.as_raw())
        .filter(|(a, b)| (i32::from(**a) - i32::from(**b)).abs() > CLOSE)
        .count();
    assert_eq!(
        off, 0,
        "{name}: {off} color values differ from the picture kept"
    );
}

#[test]
fn a_dark_panel_is_drawn_as_kept() {
    check("dark-1x", Palette::dark(), 1.0);
    check("dark-2x", Palette::dark(), 2.0);
}

#[test]
fn a_light_panel_is_drawn_as_kept() {
    check("light-1x", Palette::light(), 1.0);
    check("light-150", Palette::light(), 1.5);
}

#[test]
fn a_menu_is_drawn_as_kept() {
    check_menu("menu-dark-1x", Palette::dark(), 1.0);
    check_menu("menu-light-2x", Palette::light(), 2.0);
}

#[test]
fn a_dialog_is_drawn_as_kept() {
    check_dialog("dialog-list-dark-1x", Palette::dark(), 1.0, true);
    check_dialog("dialog-plain-light-2x", Palette::light(), 2.0, false);
}
