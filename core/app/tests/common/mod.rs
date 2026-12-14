// SPDX-License-Identifier: GPL-3.0-or-later

//! What the app's tests share: an app started in a folder of its own, songs made for it,
//! and what reads its menus and its playlist.

#![allow(dead_code)]

pub(crate) mod shop;

use std::path::{Path, PathBuf};

use alpaca_app::{App, Ask, Menu, MenuItem, Options};
use alpaca_player::Player;
use alpaca_skin::host::HostAction;
use alpaca_ui::panel::{Kind, Page, Row};

pub(crate) fn resources() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../resources")
}

pub(crate) fn scratch(name: &str) -> PathBuf {
    alpaca_scratch::folder(name)
}

pub(crate) fn args(line: &str) -> Vec<String> {
    line.split_whitespace().map(str::to_string).collect()
}

/// The app as `line` on the command line makes it, with its own folder at `config`, started.
pub(crate) fn start(line: &str, config: &Path) -> App {
    let mut app = App::with(
        Options::parse(&args(line)),
        &resources(),
        (1728, 1000),
        Some(config.to_path_buf()),
        Player::silent(),
    );
    app.start();
    // the skin shows at the first step, the playlist comes back at the second
    app.step();
    app.step();
    app
}

/// A second of silence as a WAV file.
pub(crate) fn song(dir: &Path, name: &str) -> String {
    let frames = 44100u32;
    let mut bytes = Vec::new();
    bytes.extend(b"RIFF");
    bytes.extend((36 + frames * 4).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(2u16.to_le_bytes());
    bytes.extend(44100u32.to_le_bytes());
    bytes.extend((44100u32 * 4).to_le_bytes());
    bytes.extend(4u16.to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend((frames * 4).to_le_bytes());
    bytes.resize(bytes.len() + (frames * 4) as usize, 0);
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path.to_string_lossy().into_owned()
}

pub(crate) fn main_corner(app: &mut App) -> (i32, i32) {
    let zoom = app.zoom();
    let skin = app.skin().expect("a skin is worn");
    let main = skin.runtime.main_window().expect("a main window");
    let rect = skin.runtime.window_rect(main);
    (rect.left * zoom, rect.top * zoom)
}

/// The texts of a menu's top level, a line for a separator.
pub(crate) fn top_level(app: &App, menu: Menu) -> Vec<String> {
    app.menu_items(menu)
        .iter()
        .map(|item| match item {
            MenuItem::Command { text, .. } | MenuItem::Sub { text, .. } => text.clone(),
            MenuItem::Separator => "-".into(),
        })
        .collect()
}

/// Something a button of the skin asks, as the engine hands it over.
pub(crate) fn asks(name: &str, param: Option<&str>) -> HostAction {
    HostAction {
        name: name.into(),
        param: param.map(str::to_string),
        at: Some((10, 20)),
    }
}

/// Steps `app` until its background playlist tag reader finishes.
pub(crate) fn wait_read(app: &mut App) {
    let over = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while app.player.borrow().reading() && std::time::Instant::now() < over {
        app.step();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    app.step();
}

/// The app with the songs `names` in its playlist, in a folder of their own.
pub(crate) fn with_songs(scratch_name: &str, names: &[&str]) -> (App, PathBuf) {
    let dir = scratch(scratch_name);
    let mut app = start("", &dir);
    let songs: Vec<String> = names.iter().map(|name| song(&dir, name)).collect();
    app.picked(Ask::AddSongs, &songs);
    wait_read(&mut app);
    app.take_requests();
    (app, dir)
}

pub(crate) fn titles(app: &App) -> Vec<String> {
    app.player
        .borrow()
        .entries()
        .iter()
        .map(|e| e.title.clone())
        .collect()
}

/// A cursor file of 2 by 2 pixels: red and green over blue and one the mask turns black, its
/// tip at `tip`.
pub(crate) fn cursor_file(tip: (u16, u16)) -> Vec<u8> {
    let mut picture = Vec::new();
    picture.extend(40u32.to_le_bytes());
    picture.extend(2i32.to_le_bytes());
    picture.extend(4i32.to_le_bytes());
    picture.extend(1u16.to_le_bytes());
    picture.extend(24u16.to_le_bytes());
    picture.extend([0u8; 24]);
    // rows from the bottom, three bytes a pixel, filled up to four bytes
    picture.extend([0xff, 0, 0, 0xff, 0xff, 0xff, 0, 0]);
    picture.extend([0, 0, 0xff, 0, 0xff, 0, 0, 0]);
    // the mask, a bit a pixel: set for the bottom right one
    picture.extend([0x40, 0, 0, 0]);
    picture.extend([0, 0, 0, 0]);
    let mut file = vec![0, 0, 2, 0, 1, 0, 2, 2, 0, 0];
    file.extend(tip.0.to_le_bytes());
    file.extend(tip.1.to_le_bytes());
    file.extend((picture.len() as u32).to_le_bytes());
    file.extend(22u32.to_le_bytes());
    file.extend(picture);
    file
}

/// A folder of two presets, for the visualizer's tests.
pub(crate) fn presets_folder(name: &str) -> PathBuf {
    let dir = scratch(name).join("presets");
    std::fs::create_dir_all(&dir).unwrap();
    for file in ["A.milk", "B.milk"] {
        std::fs::write(dir.join(file), "[preset00]\n").unwrap();
    }
    dir
}

/// Writes a modern skin of `skin.xml` alone into `folder`, as `name`.
pub(crate) fn modern_skin(folder: &Path, name: &str, xml: &str) -> PathBuf {
    use std::io::Write;
    let file = folder.join(name);
    let mut to = zip::ZipWriter::new(std::fs::File::create(&file).unwrap());
    to.start_file("skin.xml", zip::write::SimpleFileOptions::default())
        .unwrap();
    to.write_all(xml.as_bytes()).unwrap();
    to.finish().unwrap();
    file
}

/// The preferences as JSON, for a test to look a row up in: `{"pages": [...]}`, each page
/// a `title` and its `rows`. A row has an `id`, a `kind`, a `label` and a `value` as text;
/// a choice also its `options`, a slider its `min`, `max`, `step` and `unit`.
pub(crate) fn preferences(app: &App) -> String {
    let pages: Vec<String> = app.preference_pages().iter().map(page_json).collect();
    format!("{{\"pages\":[{}]}}", pages.join(","))
}

/// `text` as a JSON string.
fn json_text(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// A row as JSON.
fn row_json(row: &Row) -> String {
    let (kind, more) = match &row.kind {
        Kind::Heading => ("heading", String::new()),
        Kind::Toggle(_) => ("toggle", String::new()),
        Kind::Choice { options, .. } => {
            let options: Vec<String> = options
                .iter()
                .map(|(name, value)| {
                    format!(
                        "{{\"name\":{},\"value\":{}}}",
                        json_text(name),
                        json_text(value)
                    )
                })
                .collect();
            ("choice", format!(",\"options\":[{}]", options.join(",")))
        }
        Kind::Slider {
            min,
            max,
            step,
            unit,
            ..
        } => (
            "slider",
            format!(
                ",\"min\":{min},\"max\":{max},\"step\":{step},\"unit\":{}",
                json_text(unit)
            ),
        ),
        Kind::Action => ("action", String::new()),
        Kind::Text(_) => ("text", String::new()),
        Kind::GroupHeader { collapsed, toggle } => (
            "group_header",
            format!(
                ",\"collapsed\":{collapsed},\"toggle\":{}",
                toggle.as_ref().map_or_else(
                    || "null".to_string(),
                    |(id, on)| format!("{{\"id\":{},\"on\":{on}}}", json_text(id))
                )
            ),
        ),
        Kind::FaderBank { faders, .. } => {
            let items: Vec<String> = faders
                .iter()
                .map(|f| {
                    format!(
                        "{{\"id\":{},\"label\":{},\"value\":{},\"readout\":{}}}",
                        json_text(&f.id),
                        json_text(&f.label),
                        f.value,
                        json_text(&f.text),
                    )
                })
                .collect();
            ("fader_bank", format!(",\"faders\":[{}]", items.join(",")))
        }
        Kind::Columns(cols) => {
            let rendered: Vec<String> = cols
                .iter()
                .map(|col| {
                    let rows: Vec<String> = col.iter().map(row_json).collect();
                    format!("[{}]", rows.join(","))
                })
                .collect();
            ("columns", format!(",\"columns\":[{}]", rendered.join(",")))
        }
    };
    format!(
        "{{\"id\":{},\"kind\":\"{kind}\",\"label\":{},\"value\":{}{more}}}",
        json_text(&row.id),
        json_text(&row.label),
        json_text(&row.value())
    )
}

/// A page as JSON.
fn page_json(page: &Page) -> String {
    let rows: Vec<String> = page.rows.iter().map(row_json).collect();
    format!(
        "{{\"title\":{},\"rows\":[{}]}}",
        json_text(&page.title),
        rows.join(",")
    )
}

/// A music file `path` under `root`, with its artist, album, track number and title as an
/// ID3 tag before a second of silence.
pub(crate) fn tagged(root: &Path, path: &str, tags: (&str, &str, u32, &str)) -> PathBuf {
    let frame = |id: &str, value: &str| {
        let mut bytes = id.as_bytes().to_vec();
        bytes.extend((value.len() as u32 + 1).to_be_bytes());
        bytes.extend([0, 0, 0]);
        bytes.extend(value.as_bytes());
        bytes
    };
    let (artist, album, number, title) = tags;
    let frames = [
        frame("TPE1", artist),
        frame("TALB", album),
        frame("TRCK", &number.to_string()),
        frame("TIT2", title),
    ]
    .concat();
    let size = frames.len() as u32;
    let mut bytes = b"ID3\x03\x00\x00".to_vec();
    bytes.extend([21, 14, 7, 0].map(|shift| ((size >> shift) & 0x7f) as u8));
    bytes.extend(frames);
    std::fs::create_dir_all(root).unwrap();
    let silence = std::fs::read(song(root, "silence.wav")).unwrap();
    bytes.extend(silence);
    let file = root.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, bytes).unwrap();
    file
}

/// Steps the app until the scan of its library is over.
pub(crate) fn scanned(app: &mut App) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while app.library_scanning() {
        assert!(std::time::Instant::now() < until, "the scan does not end");
        std::thread::sleep(std::time::Duration::from_millis(10));
        app.step();
    }
    app.step();
}

/// The middle of row `row` of the list `pane` in the library's window, from the window's
/// corner: of a window as large as it first opens, with as many lists over the tracks as
/// `panes` says.
pub(crate) fn library_row(
    pane: alpaca_ui::browser::Pane,
    panes: alpaca_ui::browser::Narrow,
    row: i32,
) -> (i32, i32) {
    use alpaca_ui::browser::{Browser, Pane};
    use alpaca_ui::list::{HEAD_H, ICON_H, PICTURED_H, THUMB_H};
    let mut browser = Browser::new("", Vec::new(), alpaca_ui::panel::Palette::default());
    browser.set_panes(panes);
    let at = browser.rect(pane);
    let (head, high) = match pane {
        Pane::Side => (0, ICON_H),
        Pane::Albums => (HEAD_H, PICTURED_H),
        Pane::Tracks => (HEAD_H, THUMB_H),
        Pane::Artists => (HEAD_H, alpaca_ui::list::ROW_H),
    };
    (at.left + 20, at.top + head + row * high + high / 2)
}

/// A press and a release at `at` of the library's window, counted from its corner; twice
/// in a row, as a double click is, with `twice`.
pub(crate) fn library_click(app: &mut App, at: (i32, i32), twice: bool) {
    let frame = {
        let windows = app.windows();
        let window = windows.iter().find(|v| v.id == alpaca_app::LIBRARY_WINDOW);
        window.expect("the library's window").frame
    };
    let zoom = app.zoom();
    let point = (frame.x + at.0, frame.y + at.1);
    for _ in 0..=usize::from(twice) {
        app.set_pointer_point(point.0, point.1);
        app.pointer_down(point.0 / zoom, point.1 / zoom, 1);
        app.set_pointer_point(point.0, point.1);
        app.pointer_up(point.0 / zoom, point.1 / zoom);
    }
}

/// A click of the other mouse button at `at` of the library's window, counted from its
/// corner.
pub(crate) fn library_right_click(app: &mut App, at: (i32, i32)) {
    let frame = {
        let windows = app.windows();
        let window = windows.iter().find(|v| v.id == alpaca_app::LIBRARY_WINDOW);
        window.expect("the library's window").frame
    };
    let zoom = app.zoom();
    let point = (frame.x + at.0, frame.y + at.1);
    app.set_pointer_point(point.0, point.1);
    app.right_click(point.0 / zoom, point.1 / zoom, 2);
}

/// The names that lead somewhere in the row of the library's window at the height `y`,
/// counted from the window's corner: the middle of each, left to right, as the window was
/// last drawn. The mouse shows a hand over them.
pub(crate) fn library_links(app: &mut App, y: i32) -> Vec<(i32, i32)> {
    let frame = {
        let windows = app.windows();
        let window = windows.iter().find(|v| v.id == alpaca_app::LIBRARY_WINDOW);
        window.expect("the library's window").frame
    };
    let zoom = app.zoom();
    let mut runs: Vec<(i32, i32)> = Vec::new();
    for x in 0..frame.w {
        let point = (frame.x + x, frame.y + y);
        app.set_pointer_point(point.0, point.1);
        if app.cursor_at(point.0 / zoom, point.1 / zoom) != alpaca_app::Cursor::Hand {
            continue;
        }
        match runs.last_mut() {
            Some((_, last)) if *last + 1 == x => *last = x,
            _ => runs.push((x, x)),
        }
    }
    let middles = runs
        .into_iter()
        .map(|(first, last)| (i32::midpoint(first, last), y));
    middles.collect()
}
