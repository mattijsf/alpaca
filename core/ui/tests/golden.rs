// SPDX-License-Identifier: GPL-3.0-or-later

//! A panel drawn, held against the pictures in `tests/golden`: one of every kind of row, in
//! the font the app brings, dark and light, for a screen of the usual sharpness and a sharp
//! one. A popup menu with every kind of row likewise, a dialog with and without a list, and
//! a browser. `ALPACA_GOLDEN=write cargo test -p alpaca-ui --test golden` keeps what is drawn
//! now; look at the pictures before committing them.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use alpaca_ui::browser::{Browser, Chip, Head, Narrow, Pane, Rows, HEAD_PICTURE};
use alpaca_ui::dialog::{Dialog, Entry};
use alpaca_ui::icon::Icon;
use alpaca_ui::list::{Column, PICTURE, THUMB, TILE_PICTURE};
use alpaca_ui::menu::{self, Sheet};
use alpaca_ui::paint::{draw, Picture};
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

/// A square picture of two colors, `side` pixels a side.
fn two_colors(side: i32) -> Arc<Picture> {
    let pixels = (0..side * side).map(|at| {
        let (x, y) = (at % side, at / side);
        if x + y < side {
            0xffd0_6a2c
        } else {
            0xff2c_6ad0
        }
    });
    Arc::new(Picture {
        w: side,
        h: side,
        pixels: pixels.collect(),
    })
}

/// A browser with rows in every list, a search typed, a row chosen in each list, the
/// tracks sorted by their first column and scrolled a little, one of them marked. Down
/// the side every icon under three headings; over the tracks the card that says what
/// they are of, with its picture; some tracks with a small picture.
fn check_browser(name: &str, palette: Palette, scale: f32) {
    check_browser_as(name, palette, scale, (false, None));
}

/// The same with its albums as tiles across the window, with `tiles`: some with a
/// cover, some with none, one chosen, and no card over the tracks. With `compact`, laid
/// out for a phone with that list in front.
fn compact_chips() -> (Vec<Chip>, Vec<Chip>) {
    let chip = |row, label: &str| Chip {
        row,
        label: label.into(),
    };
    (
        vec![
            chip(3, "Albums"),
            chip(1, "Music"),
            chip(2, "Artists"),
            chip(5, "Folders"),
            chip(4, "Genres"),
            chip(11, "Playlists"),
        ],
        vec![chip(3, "This Phone"), chip(14, "A Music Source")],
    )
}

const GOLDEN_SIDE: [(&str, Option<Icon>); 15] = [
    ("Library", None),
    ("Music", Some(Icon::Music)),
    ("Artists", Some(Icon::Artist)),
    ("Albums", Some(Icon::Album)),
    ("Genres", Some(Icon::Genre)),
    ("Folders", Some(Icon::Folder)),
    ("Lists", None),
    ("Recently Added", Some(Icon::Added)),
    ("Most Played", Some(Icon::Most)),
    ("Recently Played", Some(Icon::Recent)),
    ("Never Played", Some(Icon::Never)),
    ("Playlists", Some(Icon::Playlist)),
    ("Sources", None),
    ("Files", Some(Icon::Files)),
    ("A Music Source", Some(Icon::Source)),
];

fn check_browser_as(
    name: &str,
    palette: Palette,
    scale: f32,
    (tiles, compact): (bool, Option<Pane>),
) {
    let columns = vec![
        Column::new("Title", 0).wide(3),
        Column::new("Artist", 0).wide(2),
        Column::new("Album", 0).wide(2),
        Column::new("Length", 56).right(),
        Column::new("Year", 46).right().spare(2),
        Column::new("Plays", 46).right().spare(1),
    ];
    let mut browser = Browser::new("Library", columns, palette);
    browser.set_close_left(false);
    browser.placeholder = "Search".into();
    browser.status = "1,204 tracks, 3 days 4 hours".into();
    browser.set_compact(compact.is_some());
    if compact.is_some() {
        browser.set_size(400, 760);
        browser.extra = Some("Refresh".into());
    } else {
        browser.set_size(860, 600);
    }
    let side = GOLDEN_SIDE;
    let albums = if tiles { 30 } else { 3 };
    for (pane, count) in [
        (Pane::Side, side.len()),
        (Pane::Artists, 40),
        (Pane::Albums, albums),
        (Pane::Tracks, 1204),
    ] {
        browser.list_mut(pane).reset(count);
    }
    let icons = side.iter().map(|(_, icon)| *icon).collect();
    browser.set_places(vec![0, 6, 12], icons);
    if compact.is_some() {
        let (chips, sources) = compact_chips();
        browser.set_chips(chips, sources);
    }
    if compact != Some(Pane::Albums) {
        browser.typed("blue");
    }
    browser.choose(
        Pane::Side,
        Some(if compact.is_some() && tiles { 3 } else { 0 }),
    );
    browser.choose(Pane::Artists, Some(2));
    browser.choose(Pane::Albums, Some(1));
    browser.choose(Pane::Tracks, Some(7));
    browser.list_mut(Pane::Tracks).sorted = Some((0, false));
    browser.list_mut(Pane::Tracks).mark(&[5]);
    browser.wheel(500, 500, 3);
    // the albums have pictures: one has a cover, a square of two colors, the other none
    browser.list_mut(Pane::Albums).set_pictured(true);
    browser.list_mut(Pane::Tracks).set_thumbs(true);
    // a track with no picture shows its album's colors
    browser.list_mut(Pane::Tracks).set_tint_by(Some(2));
    browser.head = (!tiles).then(|| Head {
        title: "An Album of Some Length 1".into(),
        detail: "Artist Number 2  ·  1991  ·  11 tracks  ·  43 minutes".into(),
        pictured: true,
    });
    if tiles {
        browser.set_panes(Narrow::Tiles);
        browser.choose(Pane::Albums, Some(4));
    }
    if let Some(front) = compact {
        browser.show(front);
    }
    let px = |units: i32| (units as f32 * scale).round() as i32;
    let cover = two_colors(px(if tiles { TILE_PICTURE } else { PICTURE }));
    let thumb = two_colors(px(THUMB));
    let rows = Rows {
        side: &|row| vec![side[row].0.to_string()],
        artists: &|row| match row {
            0 => vec!["All (39 artists)".into(), "112".into(), "1204".into()],
            _ => vec![
                format!("Artist Number {row}"),
                "3".into(),
                format!("{}", 20 + row),
            ],
        },
        albums: &|row| match row {
            0 if tiles => vec!["All Albums".into(), "29 albums".into()],
            _ if tiles => vec![
                format!("An Album of Some Length {row}"),
                format!("Artist Number {} · {}", row % 5, 1990 + row),
            ],
            0 => vec!["All (2 albums)".into(), String::new(), "23".into()],
            _ => vec![
                format!("An Album of Some Length {row}"),
                format!("{}", 1990 + row),
                "11".into(),
            ],
        },
        covers: &|row| (row % 3 == 1).then(|| cover.clone()),
        tracks: &|row| {
            vec![
                format!("A Song with the Number {row} and a Long Name"),
                "Artist Number 2".into(),
                "An Album of Some Length 1".into(),
                format!("{}:{:02}", 3 + row % 3, row % 60),
                format!("{}", 1990 + row % 30),
                format!("{}", row % 4),
            ]
        },
        thumbs: &|row| (row % 3 != 0).then(|| thumb.clone()),
        cover: Some(two_colors(px(HEAD_PICTURE))),
    };
    let mut fonts = fonts();
    let (w, h) = browser.pixels(scale);
    let mut canvas = Canvas::new(w, h);
    let shapes = browser.draw(&mut fonts, true, scale, &rows);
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

#[test]
fn a_browser_is_drawn_as_kept() {
    check_browser("browser-dark-1x", Palette::dark(), 1.0);
    check_browser("browser-light-2x", Palette::light(), 2.0);
    check_browser_as("browser-tiles-dark-1x", Palette::dark(), 1.0, (true, None));
}

#[test]
fn a_browser_laid_out_for_a_phone_is_drawn_as_kept() {
    let (dark, light) = (Palette::dark(), Palette::light());
    check_browser_as(
        "browser-compact-places-light-1x",
        light,
        1.0,
        (false, Some(Pane::Side)),
    );
    check_browser_as(
        "browser-compact-tracks-dark-1x",
        dark,
        1.0,
        (false, Some(Pane::Tracks)),
    );
    check_browser_as(
        "browser-compact-tiles-dark-2x",
        dark,
        2.0,
        (true, Some(Pane::Albums)),
    );
}
