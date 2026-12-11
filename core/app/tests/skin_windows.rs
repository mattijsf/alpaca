// SPDX-License-Identifier: GPL-3.0-or-later

//! The skin's windows as the app shows them: sizes and places, the listener's own skins,
//! cursors, the mouse and the keys. No test opens a window or makes a sound.

mod common;

use alpaca_app::{command, App, Area, Cursor, Menu, Options, Request};
use alpaca_player::Player;

use common::*;

#[test]
fn double_size_keeps_the_main_window_where_it_is() {
    let mut app = start("", &scratch("zoom"));
    app.skin().unwrap().move_windows(200, 100);
    app.step();
    let before = main_corner(&mut app);
    assert_eq!(before, (320, 180));
    // the engine has a window's new place after its next step
    app.command(command::DOUBLE_SIZE);
    app.step();
    assert_eq!(app.zoom(), 2);
    assert_eq!(main_corner(&mut app), before);
    app.command(command::DOUBLE_SIZE);
    app.step();
    assert_eq!(app.zoom(), 1);
    assert_eq!(main_corner(&mut app), before);
}

#[test]
fn a_shell_puts_its_windows_and_reads_the_mouse_in_points() {
    // a screen off the desktop's corner, at double size: the origin is on a whole layout pixel
    let mut app = App::with(
        Options::parse(&args("--zoom 2")),
        &resources(),
        (1728, 1000),
        Some(scratch("frames")),
        Player::silent(),
    );
    app.set_screens(&[Area::new(101, 50, 1600, 900)]);
    app.start();
    app.step();
    assert_eq!(app.origin(), (102, 50));
    let frames = app.frames();
    assert_eq!(frames.len(), 3, "main, equalizer and playlist");
    let windows: Vec<_> = app
        .skin()
        .unwrap()
        .windows()
        .iter()
        .map(|w| (w.id, w.rect))
        .collect();
    for ((id, area), (wid, rect)) in frames.iter().zip(&windows) {
        assert_eq!(id, wid, "bottom to top, as the skin has them");
        assert_eq!(
            *area,
            Area::new(
                102 + rect.left * 2,
                50 + rect.top * 2,
                rect.width * 2,
                rect.height * 2
            )
        );
        // the window's first point is its first layout pixel, the one before it the pixel before
        assert_eq!(app.layout_point(area.x, area.y), (rect.left, rect.top));
        assert_eq!(
            app.layout_point(area.x + 1, area.y + 1),
            (rect.left, rect.top)
        );
        assert_eq!(
            app.layout_point(area.x - 1, area.y - 1),
            (rect.left - 1, rect.top - 1)
        );
    }
    // left of the origin is a layout pixel less than zero, not zero
    assert_eq!(app.layout_point(101, 49), (-1, -1));
}

#[test]
fn the_listeners_own_skins_are_offered_after_the_apps() {
    let dir = scratch("own-skins");
    // before the folder is there, and with what is no skin in it
    let mut app = start("", &dir);
    assert!(app.own_skins().is_empty());
    let folder = app.skins_folder().expect("a folder for skins");
    assert_eq!(folder, dir.join("Skins"));
    std::fs::create_dir_all(&folder).unwrap();
    let classic = resources().join("skins/walkit-classic.wsz");
    for name in [
        "Mine 10.wsz",
        "mine 9.wsz",
        "walkit-classic.wsz",
        ".hidden.wsz",
    ] {
        std::fs::copy(&classic, folder.join(name)).unwrap();
    }
    std::fs::write(folder.join("notes.txt"), "not a skin").unwrap();
    // by name as a file browser has them; one named as a skin of the app's is the app's
    assert_eq!(app.own_skins(), ["mine 9.wsz", "Mine 10.wsz"]);
    let builtin = app.builtin_skins().len() as i32;
    let bar = app.menu(Menu::Bar);
    let lines: Vec<&str> = bar.lines().collect();
    let first = format!("C\t{}\t0\t0\tmine 9\t", command::SKIN + builtin);
    let at = lines
        .iter()
        .position(|l| *l == first)
        .unwrap_or_else(|| panic!("the bar has {first:?}:\n{bar}"));
    assert_eq!(lines[at - 1], "S", "under a line of their own");
    assert_eq!(
        lines[at + 1],
        format!("C\t{}\t0\t0\tMine 10\t", command::SKIN + builtin + 1)
    );

    // picked from the menu it is worn and checked, and the next run wears it again
    app.command(command::SKIN + builtin + 1);
    assert_eq!(app.skin_name(), "Mine 10.wsz");
    assert!(app.menu(Menu::Popup).contains(&format!(
        "C\t{}\t1\t0\tMine 10\t",
        command::SKIN + builtin + 1
    )));
    app.save();
    let mut next = start("", &dir);
    assert_eq!(next.skin_name(), "Mine 10.wsz");

    // the Preferences window offers it too, and shows the folder
    assert!(preferences(&next).contains("mine 9.wsz"));
    next.set_preference("skin", "mine 9.wsz");
    assert_eq!(next.skin_name(), "mine 9.wsz");
    next.set_preference("skin", "notes.txt");
    assert_eq!(next.skin_name(), "mine 9.wsz");
    next.take_requests();
    next.set_preference("skins.reveal", "");
    assert_eq!(next.take_requests(), [Request::Reveal(folder)]);
}

#[test]
fn the_cursor_says_what_a_press_would_size() {
    let dir = scratch("cursor");
    let mut app = start("", &dir);
    app.wear(&resources().join("skins/walkit-classic.wsz"));
    app.step();
    let (list, main) = {
        let skin = app.skin().unwrap();
        let list = skin.runtime.window_of("pledit").expect("a playlist window");
        let main = skin.runtime.main_window().unwrap();
        (
            skin.runtime.window_rect(list),
            skin.runtime.window_rect(main),
        )
    };
    // a classic playlist is sized by its bottom right corner; the rest is the arrow's
    assert_eq!(
        app.cursor_at(list.left + list.width - 4, list.top + list.height - 4),
        Cursor::Diagonal
    );
    assert_eq!(app.cursor_at(list.left + 60, list.top + 40), Cursor::Arrow);
    assert_eq!(app.cursor_at(main.left + 60, main.top + 40), Cursor::Arrow);
    assert_eq!(app.cursor_at(5, 5), Cursor::Arrow, "off the skin");
    // a mouse means the pixel it is on: nothing beside a control or a divider is the
    // control's
    assert_eq!(app.skin().unwrap().runtime.presentation().touch_slop, 0);
}

#[test]
fn a_skins_windows_stay_together_when_the_size_changed_while_another_was_worn() {
    let dir = scratch("places-zoom");
    let mut app = start("", &dir);
    let classic = resources().join("skins/walkit-classic.wsz");
    let modern = resources().join("skins/walkit-modern.wal");
    // how far under the main window the others sit, in layout pixels
    let under_main = |app: &mut App| -> Vec<(i32, i32)> {
        app.step();
        app.step();
        let zoom = app.zoom();
        let main = app.main_window().unwrap();
        let places = app.places();
        let (_, at) = *places.iter().find(|(id, _)| *id == main).unwrap();
        let mut offsets: Vec<(i32, i32)> = places
            .iter()
            .filter(|(id, _)| *id != main)
            .map(|(_, (x, y))| ((x - at.0) / zoom, (y - at.1) / zoom))
            .collect();
        offsets.sort_unstable();
        offsets
    };
    app.wear(&classic);
    let docked = under_main(&mut app);
    assert_eq!(docked, [(0, 116), (0, 232)]);
    // double size, another skin, back to the plain size there, and the first skin again: its
    // windows are as far apart in its own pixels as they were, not in points of the screen
    app.set_zoom(2);
    assert_eq!(under_main(&mut app), docked);
    let corner = app.places().last().copied();
    app.wear(&modern);
    app.set_zoom(1);
    app.wear(&classic);
    assert_eq!(under_main(&mut app), docked, "docked as it was left");
    assert_eq!(
        app.places().last().copied(),
        corner,
        "the main window's corner is where it was on the screen"
    );
    // and the other way: kept at the plain size, worn again at double size
    app.wear(&modern);
    app.set_zoom(2);
    app.wear(&classic);
    assert_eq!(under_main(&mut app), docked);
    // the next run finds them the same way
    app.wear(&modern);
    app.set_zoom(1);
    app.save();
    let mut next = start("", &dir);
    next.wear(&classic);
    assert_eq!(under_main(&mut next), docked);
}

/// A modern skin with a frame of two panes, each with a button, and two color themes.
const PANES_XML: &str = r#"<WinampAbstractionLayer version="0.8">
<elements>
<gammaset id="Plain"><gammagroup id="Things" value="0,0,0"/></gammaset>
<gammaset id="Blue"><gammagroup id="Things" value="-2000,0,2000"/></gammaset>
</elements>
<groupdef id="pane.a"><button id="a.btn" x="0" y="0" w="10" h="10"/></groupdef>
<groupdef id="pane.b"><button id="b.btn" x="0" y="0" w="10" h="10"/></groupdef>
<container id="main" name="Panes" default_visible="1"><layout id="normal" w="300" h="100">
<Wasabi:Frame id="side" x="0" y="0" w="300" h="100" orientation="v" from="right" width="100"
  minwidth="40" maxwidth="-60" left="pane.a" right="pane.b"/>
</layout></container>
</WinampAbstractionLayer>"#;

#[test]
fn a_skin_is_found_as_it_was_left() {
    use std::io::Write;
    let dir = scratch("skin-kept");
    let panes = dir.join("Panes.wal");
    {
        let mut to = zip::ZipWriter::new(std::fs::File::create(&panes).unwrap());
        to.start_file("skin.xml", zip::write::SimpleFileOptions::default())
            .unwrap();
        to.write_all(PANES_XML.as_bytes()).unwrap();
        to.finish().unwrap();
    }
    // where the right pane starts in its window, and the color theme worn
    let state = |app: &mut App| -> (i32, Option<String>) {
        app.step();
        let skin = app.skin().unwrap();
        let pane = skin.runtime.object_info("b.btn").expect("the right pane");
        (
            pane.rect.left,
            skin.runtime.color_theme().map(str::to_string),
        )
    };
    let mut app = start("", &dir);
    app.take_requests();
    let worn = app.wear(&panes);
    assert!(worn, "{:?}", app.take_requests());
    let (pane, theme) = state(&mut app);
    assert_eq!(pane, 200);
    let window = {
        let skin = app.skin().unwrap();
        let id = skin.runtime.main_window().unwrap();
        skin.runtime.window_rect(id)
    };
    // the divider dragged 50 to the left, and the other color theme
    app.pointer_down(window.left + 195, window.top + 50, 1);
    std::thread::sleep(std::time::Duration::from_millis(100));
    app.pointer_move(window.left + 150, window.top + 50);
    app.pointer_up(window.left + 150, window.top + 50);
    app.skin().unwrap().runtime.select_color_theme("Blue");
    assert_ne!(theme.as_deref(), Some("Blue"));
    assert_eq!(state(&mut app), (150, Some("Blue".to_string())));

    // another skin and back: as it was left
    app.wear(&resources().join("skins/walkit-modern.wal"));
    app.step();
    assert!(app.wear(&panes));
    assert_eq!(state(&mut app), (150, Some("Blue".to_string())));

    // and the next run finds it so too
    app.save();
    let mut next = start("", &dir);
    assert_eq!(next.skin_name(), "Panes.wal");
    assert_eq!(state(&mut next), (150, Some("Blue".to_string())));
}

#[test]
fn a_classic_skins_own_cursor_shows_where_the_skin_has_one() {
    use std::io::Write;
    let dir = scratch("skin-cursor");
    // the app's classic skin with a cursor for the volume and balance sliders added
    let with_cursor = dir.join("Cursors.wsz");
    {
        let from = std::fs::File::open(resources().join("skins/walkit-classic.wsz")).unwrap();
        let mut from = zip::ZipArchive::new(from).unwrap();
        let mut to = zip::ZipWriter::new(std::fs::File::create(&with_cursor).unwrap());
        for n in 0..from.len() {
            to.raw_copy_file(from.by_index_raw(n).unwrap()).unwrap();
        }
        to.start_file("VOLBAL.CUR", zip::write::SimpleFileOptions::default())
            .unwrap();
        to.write_all(&cursor_file((1, 0))).unwrap();
        to.finish().unwrap();
    }
    let mut app = start("", &dir);
    assert!(app.wear(&with_cursor));
    app.step();
    let main = {
        let skin = app.skin().unwrap();
        let id = skin.runtime.main_window().unwrap();
        skin.runtime.window_rect(id)
    };
    // over the volume slider it is the skin's
    let over_volume = app.cursor_at(main.left + 130, main.top + 62);
    assert_eq!(over_volume, Cursor::Skin(0));
    // one step that stands still, one picture of 2 by 2 with its tip at 1, 0
    let cursor = app.skin_cursor(0).expect("the cursor's pictures");
    assert_eq!(cursor.steps, [(0, 0)]);
    let [image] = &cursor.images[..] else {
        panic!("one picture, not {}", cursor.images.len());
    };
    assert_eq!((image.width, image.height, image.tip), (2, 2, (1, 0)));
    // red, green, blue and black, as red, green, blue and alpha
    let pixels = [
        [255, 0, 0, 255],
        [0, 255, 0, 255],
        [0, 0, 255, 255],
        [0, 0, 0, 255],
    ];
    assert_eq!(image.rgba, pixels.concat());
    // where the skin brings no cursor the arrow stays, and there are no pictures to give
    assert_eq!(app.cursor_at(main.left + 60, main.top + 40), Cursor::Arrow);
    assert_eq!(app.skin_cursor(8), None);
    // another skin, without cursors: the arrow over its volume slider too
    app.wear(&resources().join("skins/walkit-classic.wsz"));
    app.step();
    assert_eq!(app.cursor_at(main.left + 130, main.top + 62), Cursor::Arrow);
    assert_eq!(app.skin_cursor(0), None);
}

#[test]
fn the_equalizer_and_the_balance_snap_to_the_middle_from_two_pixels_off() {
    let dir = scratch("eq-snap");
    let mut app = start("", &dir);
    app.wear(&resources().join("skins/walkit-classic.wsz"));
    app.step();
    let eq = {
        let skin = app.skin().unwrap();
        let id = skin.runtime.window_of("equalizer").expect("the equalizer");
        skin.runtime.window_rect(id)
    };
    // the first band's values as its thumb is dragged down through the middle, a pixel at a
    // time: flat for four pixels, where Winamp's reach gives two
    let band = |app: &App| -> i32 {
        let state = app.player.borrow().state();
        let bands = state.split(';').find_map(|f| f.strip_prefix("bands="));
        bands
            .and_then(|b| b.split(',').next()?.parse().ok())
            .unwrap()
    };
    app.pointer_down(eq.left + 85, eq.top + 45, 1);
    std::thread::sleep(std::time::Duration::from_millis(100));
    let mut flat = 0;
    for y in 50..=90 {
        app.pointer_move(eq.left + 85, eq.top + y);
        if band(&app) == 128 {
            flat += 1;
        }
    }
    app.pointer_up(eq.left + 85, eq.top + 90);
    app.step();
    assert_eq!(flat, 4);
    assert_ne!(
        band(&app),
        128,
        "let go past the middle, it is where it was dragged to"
    );

    // the balance, in the main window: its thumb's middle five places are the middle, where
    // Winamp's reach gives three
    let main = {
        let skin = app.skin().unwrap();
        let id = skin.runtime.main_window().unwrap();
        skin.runtime.window_rect(id)
    };
    let pan = |app: &App| -> i32 {
        let state = app.player.borrow().state();
        let pan = state.split(';').find_map(|f| f.strip_prefix("pan="));
        pan.and_then(|p| p.parse().ok()).unwrap()
    };
    app.pointer_down(main.left + 196, main.top + 63, 2);
    std::thread::sleep(std::time::Duration::from_millis(100));
    let mut centred = 0;
    for x in 184..=208 {
        app.pointer_move(main.left + x, main.top + 63);
        if pan(&app) == 0 {
            centred += 1;
        }
    }
    app.pointer_move(main.left + 214, main.top + 63);
    app.pointer_up(main.left + 214, main.top + 63);
    app.step();
    assert_eq!(centred, 5);
}

#[test]
fn the_window_the_keys_go_to_is_the_skins_one_in_front() {
    let dir = scratch("focus");
    let mut app = start("", &dir);
    app.wear(&resources().join("skins/walkit-classic.wsz"));
    app.step();
    let (list, main) = {
        let skin = app.skin().unwrap();
        let list = skin.runtime.window_of("pledit").expect("a playlist window");
        (list, skin.runtime.main_window().unwrap())
    };
    let in_front = |app: &mut App| app.skin().unwrap().runtime.focused_window();
    assert_eq!(in_front(&mut app), Some(main));
    // the system gave the keys to the playlist's window, with no press on it: the title
    // bars are drawn anew
    app.focus(list.0);
    assert_eq!(in_front(&mut app), Some(list));
    assert!(app.step() > 0, "the skin shows it");
    app.focus(main.0);
    assert_eq!(in_front(&mut app), Some(main));
    // a window that is none of the skin's changes nothing
    app.focus(9999);
    assert_eq!(in_front(&mut app), Some(main));
    // another app takes the keys: the main window's title bar is drawn unlit, and lit again
    // when the app has them back
    app.step();
    app.set_active(false);
    assert!(app.step() > 0, "the skin shows every window behind");
    app.set_active(true);
    assert!(app.step() > 0, "and the main window in front again");
    assert_eq!(in_front(&mut app), Some(main));
}

#[test]
fn the_mouse_over_the_skin_with_no_button_down_is_heard() {
    let dir = scratch("hover");
    let mut app = start("", &dir);
    app.step();
    // over the main window, out of it, and a press after: the press still plays its part
    let (x, y) = main_corner(&mut app);
    app.hover(x + 20, y + 20);
    app.step();
    app.pointer_leave();
    app.step();
    app.hover(x + 20, y + 20);
    assert!(app.skin().is_some());
    // a tooltip waits 350 ms after the mouse came onto an object
    assert_eq!(app.tooltip(), "");
}

#[test]
fn a_press_too_short_to_see_still_shows() {
    let (mut app, _) = with_songs("tap", &["a.wav"]);
    app.wear(&resources().join("skins/walkit-classic.wsz"));
    app.step();
    app.step();
    let main = app.main_window().expect("a main window");
    let pixels = |app: &mut App| {
        let window = app
            .skin()
            .unwrap()
            .windows()
            .iter()
            .find(|w| w.id == main)
            .unwrap();
        window.canvas.pixels.clone()
    };
    let (x, y) = main_corner(&mut app);
    // Winamp's play button: 23 by 18 at 39, 88 of the main window
    let (x, y) = (x + 45, y + 96);
    let idle = pixels(&mut app);

    // down and up at once, as a tap on a trackpad
    app.pointer_down(x, y, 1);
    app.pointer_up(x, y);
    app.step();
    let pressed = pixels(&mut app);
    assert!(pressed != idle, "the button shows pressed");
    assert_eq!(
        app.player.borrow().status(),
        alpaca_player::Status::Stopped,
        "and has not acted yet"
    );
    let due = app.next_due_ms();
    assert!((0..=90).contains(&due), "the release is due in {due} ms");
    // a drag after the mouse let go moves nothing
    app.pointer_move(x + 200, y);
    std::thread::sleep(std::time::Duration::from_millis(100));
    app.step();
    assert_eq!(app.player.borrow().status(), alpaca_player::Status::Playing);
    app.step();
    assert!(pixels(&mut app) != pressed, "the button is up again");
    app.command(command::STOP);

    // a press held long enough acts when the mouse lets go
    app.pointer_down(x, y, 2);
    app.step();
    std::thread::sleep(std::time::Duration::from_millis(100));
    app.pointer_up(x, y);
    assert_eq!(app.player.borrow().status(), alpaca_player::Status::Playing);
    app.command(command::STOP);

    // a second press before the first was let go lets it go first
    app.pointer_down(x, y, 3);
    app.pointer_up(x, y);
    app.pointer_down(x, y, 4);
    assert_eq!(app.player.borrow().status(), alpaca_player::Status::Playing);
    app.pointer_up(x, y);
    app.command(command::STOP);
}

#[test]
fn double_clicking_the_main_title_bar_to_shade_and_unshade_keeps_docked_windows_attached() {
    let dir = scratch("shade-keeps-docks");
    let mut app = start("", &dir);
    app.wear(&resources().join("skins/walkit-classic.wsz"));
    app.step();

    let rects = |app: &mut App| -> (Area, Area, Area) {
        let frames = app.frames();
        let main_id = app.main_window().expect("main window");
        let main = frames.iter().find(|(id, _)| *id == main_id).unwrap().1;
        let mut others: Vec<Area> = frames
            .iter()
            .filter(|(id, _)| *id != main_id)
            .map(|(_, f)| *f)
            .collect();
        others.sort_by_key(|f| f.y);
        assert_eq!(others.len(), 2, "expected EQ and Playlist: {frames:?}");
        (main, others[0], others[1])
    };

    let (main0, eq0, pl0) = rects(&mut app);
    assert_eq!(main0.h, 116);
    assert_eq!(eq0.y, main0.y + main0.h);
    assert_eq!(pl0.y, eq0.y + eq0.h);

    // double-click main title bar to shade (exact desktop sequence: down -> double_click -> up)
    let (tx, ty) = (main0.x + 40, main0.y + 7);
    app.pointer_down(tx, ty, 1);
    app.double_click(tx, ty, 1);
    app.step();
    app.pointer_up(tx, ty);
    app.step();

    let (main1, eq1, pl1) = rects(&mut app);
    assert_eq!(main1.h, 14, "main window should be shaded");
    assert_eq!(
        eq1.y,
        main1.y + main1.h,
        "EQ must stay attached under shaded main"
    );
    assert_eq!(pl1.y, eq1.y + eq1.h, "Playlist must stay attached under EQ");

    // double-click shaded main title bar to unshade: EQ and Playlist must shift down and stay attached
    let (tx, ty) = (main1.x + 40, main1.y + 7);
    app.pointer_down(tx, ty, 2);
    app.double_click(tx, ty, 2);
    app.step();
    app.pointer_up(tx, ty);
    app.step();

    let (main2, eq2, pl2) = rects(&mut app);
    assert_eq!(main2.h, 116, "main window should be unshaded");
    assert_eq!(
        eq2.y,
        main2.y + main2.h,
        "EQ must stay attached under unshaded main"
    );
    assert_eq!(pl2.y, eq2.y + eq2.h, "Playlist must stay attached under EQ");
}
