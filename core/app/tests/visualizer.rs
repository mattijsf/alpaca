// SPDX-License-Identifier: GPL-3.0-or-later

//! The visualizer: its presets, and where it shows under each kind of skin. No test opens a
//! window or makes a sound.

mod common;

use alpaca_app::vis::{by_name, Key, Presets};
use alpaca_app::{command, App, Area, Ask, Menu, Picture, Request};

use common::*;

#[expect(
    clippy::cognitive_complexity,
    reason = "one walk through the presets, start to end"
)]
#[test]
fn presets_go_round_by_name() {
    assert_eq!(
        by_name("preset 9.milk", "preset 10.milk"),
        std::cmp::Ordering::Less
    );
    assert_eq!(by_name("Alpha", "beta"), std::cmp::Ordering::Less);
    assert_eq!(
        by_name("a007", "a7"),
        std::cmp::Ordering::Less,
        "the same number: by its spelling"
    );

    let dir = scratch("presets");
    std::fs::create_dir_all(dir.join("more")).unwrap();
    for name in [
        "b 10.milk",
        "b 9.milk",
        "more/c.MILK",
        "not a preset.txt",
        "A.milk",
    ] {
        std::fs::write(dir.join(name), "").unwrap();
    }
    let mut presets = Presets::default();
    assert_eq!(
        presets.key("right"),
        Key::Taken,
        "no presets: the key is the window's, nothing changes"
    );
    assert_eq!(presets.title(), "Visualizer");
    presets.read(&dir);
    assert_eq!(presets.len(), 4);
    assert_eq!(presets.title(), "Visualizer: A");
    assert_eq!(presets.key("right"), Key::Changed);
    assert_eq!(presets.title(), "Visualizer: b 9");
    assert_eq!(presets.key("left"), Key::Changed);
    assert_eq!(presets.key("left"), Key::Changed);
    assert_eq!(
        presets.title(),
        "Visualizer: c",
        "round the start to the last"
    );
    assert_eq!(presets.key("q"), Key::Other);
    assert_eq!(presets.key("r"), Key::Changed);
    assert!(presets.index() < 4);

    presets.go(0);
    assert!(presets.pass());
    assert_eq!(presets.index(), 1);
    assert_eq!(presets.key("space"), Key::Taken);
    assert!(!presets.pass(), "held: time passing does not change it");
    assert_eq!(presets.index(), 1);

    // the app: the skin's visualizer window opens, the first preset is asked for, and the
    // folder is kept
    let config = scratch("presets-app");
    let mut app = start("", &config);
    app.take_requests();
    app.command(command::CHOOSE_PRESETS);
    assert_eq!(app.take_requests(), [Request::Ask(Ask::Presets)]);
    app.picked(Ask::Presets, &[dir.to_string_lossy().into_owned()]);
    assert_eq!(app.take_requests(), []);
    app.step();
    let requests = app.take_requests();
    let first = Request::Preset {
        file: dir.join("A.milk"),
        title: "MilkDrop: A".into(),
        blend: false,
    };
    assert_eq!(requests, [Request::Menu, first, Request::VisArea]);
    assert_eq!(Request::Vis(true).line(), "vis\t1");
    assert!(app.vis_key("right"));
    assert_eq!(
        app.take_requests()[0].line(),
        format!(
            "preset\t1\tMilkDrop: b 9\t{}",
            dir.join("b 9.milk").display()
        )
    );
    assert!(!app.vis_key("x"));
    app.vis_tick();
    assert_eq!(app.take_requests().len(), 1);
    app.command(command::VISUALIZER);
    app.step();
    assert!(!app.vis_running());
    assert_eq!(app.take_requests(), [Request::Menu, Request::VisArea]);
}

#[test]
fn a_classic_skin_shows_the_visualizer_in_its_own_window() {
    let config = scratch("vis-classic");
    let presets = presets_folder("vis-classic");
    let mut app = start(&format!("--presets {}", presets.display()), &config);
    app.take_requests();
    assert_eq!(app.vis_area(), None);
    assert!(!app.vis_running());

    // Visualizer opens the skin's visualizer window, framed by gen.bmp, and not the shell's
    app.command(command::VISUALIZER);
    app.step();
    let requests = app.take_requests();
    assert!(!requests.contains(&Request::Vis(true)), "{requests:?}");
    assert!(requests.contains(&Request::VisArea), "{requests:?}");
    assert!(
        requests.contains(&Request::Preset {
            file: presets.join("A.milk"),
            title: "MilkDrop: A".into(),
            blend: false,
        }),
        "the first preset shows: {requests:?}"
    );
    // it is put beside the main window, and made Winamp's size, which shows at the next
    // step; its area grows with it
    app.step();
    assert_eq!(app.take_requests(), [Request::VisArea]);
    let (window, area) = app.vis_area().expect("shown in the skin");
    let main = app.main_window().unwrap();
    let skin = app.skin().unwrap();
    let frame = skin.windows().iter().find(|w| w.id == window).unwrap().rect;
    let main = skin.windows().iter().find(|w| w.id == main).unwrap().rect;
    assert_eq!(
        (frame.left, frame.top),
        (main.left + main.width, main.top),
        "against the main window's right edge"
    );
    assert_eq!((frame.width, frame.height), (586, 475), "at Winamp's size");
    let avs = skin
        .runtime
        .window_of("avs")
        .expect("the visualizer window");
    assert_eq!(avs.0, window, "in the visualizer window");
    // inside the gen.bmp frame: its title bar above, its borders around
    assert_eq!((area.left, area.top), (11, 20));
    assert_eq!(
        (area.width, area.height),
        (frame.width - 19, frame.height - 34)
    );
    assert!(app.vis_running());
    assert!(app
        .menu(Menu::Bar)
        .contains("C\t23\t1\t0\tVisualizer\tshift+k"));

    // its grip, bottom right as in Winamp, sizes it, and the visualizer's area with it
    let (gx, gy) = (frame.left + frame.width - 5, frame.top + frame.height - 5);
    let skin = app.skin().unwrap();
    skin.runtime.pointer_down(gx, gy, 1);
    skin.runtime.pointer_move(gx + 40, gy + 30);
    skin.runtime.pointer_up(gx + 40, gy + 30);
    app.step();
    // in gen.bmp's steps, 25 across and 29 down, as Winamp sizes it
    let (_, bigger) = app.vis_area().expect("still shown");
    assert_eq!((bigger.width, bigger.height), (631, 488));
    let sized = app
        .skin()
        .unwrap()
        .runtime
        .window_rect(walkit::host::WindowId(window));
    assert_eq!((sized.width, sized.height), (650, 522));
    app.take_requests();

    // Start/Stop plug-in and the preference say so too: in a classic skin they are
    // the visualizer window, as in Winamp
    assert!(app.menu(Menu::Visualization).contains(&format!(
        "C\t{}\t1\t0\tStart/Stop plug-in\tctrl+shift+k",
        command::VISUALIZER
    )));
    let vis_json = preferences(&app);
    assert!(
        vis_json.contains("\"id\":\"milk.open\"") && vis_json.contains("\"on\":true"),
        "{vis_json}"
    );

    // the Milkdrop window, as a shell opens it, takes it while it is open, and gives it back
    app.vis_shown(true);
    assert_eq!(app.vis_area(), None, "it shows in the Milkdrop window");
    assert!(app.vis_running());
    app.take_requests();
    app.vis_shown(false);
    assert!(app.take_requests().contains(&Request::VisArea));
    assert_eq!(app.vis_area().map(|(w, _)| w), Some(window));

    // the window's arrow buttons
    app.asked(&asks("VIS_NEXT", None));
    let requests = app.take_requests();
    assert!(
        matches!(&requests[..], [Request::Preset { blend: true, .. }]),
        "{requests:?}"
    );

    // Milkdrop Window shuts the window, as Visualizer does, and the visualizer stops; the
    // Milkdrop window does not open
    app.command(command::MILKDROP_WINDOW);
    app.step();
    assert_eq!(app.vis_area(), None);
    assert!(!app.vis_running());
    let requests = app.take_requests();
    assert!(requests.contains(&Request::VisArea), "{requests:?}");
    assert!(!requests.contains(&Request::Vis(true)), "{requests:?}");

    // a double click on the main window's visualizer opens it again where it was, at its size
    app.asked(&asks("VIS_FS", None));
    assert!(!app.take_requests().contains(&Request::Vis(true)));
    app.step();
    app.step();
    let (again, _) = app.vis_area().expect("shown again");
    let back = app
        .skin()
        .unwrap()
        .windows()
        .iter()
        .find(|w| w.id == again)
        .unwrap()
        .rect;
    assert_eq!(back, sized, "where it was, at the size it was given");
}

/// A modern skin that holds Winamp's visualizer in its main window.
const HOLDER_XML: &str = r#"<WinampAbstractionLayer version="0.8">
<container id="main" name="Holder" default_visible="1"><layout id="normal" w="300" h="100">
<windowholder id="vis" hold="guid:avs" x="20" y="30" w="120" h="50"/>
</layout></container>
</WinampAbstractionLayer>"#;

#[test]
fn a_modern_skin_shows_the_visualizer_where_it_holds_it() {
    let config = scratch("vis-modern");
    let presets = presets_folder("vis-modern");
    let holder = modern_skin(&config, "Holder.wal", HOLDER_XML);
    let mut app = start(&format!("--presets {}", presets.display()), &config);
    assert!(app.wear(&holder));
    app.take_requests();
    app.step();
    // it shows there from the start, with the first preset
    let (window, area) = app.vis_area().expect("the skin holds it");
    assert_eq!(app.skin().unwrap().windows()[0].id, window);
    assert_eq!(
        (area.left, area.top, area.width, area.height),
        (20, 30, 120, 50)
    );
    let requests = app.take_requests();
    assert!(requests.contains(&Request::VisArea), "{requests:?}");
    assert!(
        requests
            .iter()
            .any(|r| matches!(r, Request::Preset { blend: false, .. })),
        "{requests:?}"
    );
    // a skin with no visualizer window of its own: Visualizer opens the Milkdrop window
    app.command(command::VISUALIZER);
    assert_eq!(app.take_requests(), [Request::Vis(true)]);
}

/// A modern skin with a main window and no place for the visualizer.
const NO_VIS_XML: &str = r#"<WinampAbstractionLayer version="0.8">
<container id="main" name="Plain" default_visible="1"><layout id="normal" w="200" h="100"/></container>
</WinampAbstractionLayer>"#;

#[test]
fn a_skin_with_no_place_for_the_visualizer_opens_the_milkdrop_window() {
    let config = scratch("vis-none");
    let file = modern_skin(&config, "Plain.wal", NO_VIS_XML);
    let mut app = start("", &config);
    assert!(app.wear(&file));
    app.take_requests();
    app.step();
    assert_eq!(app.vis_area(), None);
    app.command(command::VISUALIZER);
    assert_eq!(app.take_requests(), [Request::Vis(true)]);
    app.vis_shown(true);
    assert!(app.vis_running());
    app.command(command::VISUALIZER);
    assert!(app.take_requests().contains(&Request::Vis(false)));
    app.vis_shown(false);
    app.take_requests();
    // a double click on its visualizer, the Milkdrop Window item and the preference open
    // the Milkdrop window too
    app.asked(&asks("VIS_FS", None));
    assert_eq!(app.take_requests(), [Request::Vis(true)]);
    app.command(command::MILKDROP_WINDOW);
    assert_eq!(app.take_requests(), [Request::Vis(true)]);
    app.set_preference("milk.open", "1");
    assert_eq!(app.take_requests(), [Request::Vis(true)]);
}

#[test]
fn a_classic_skin_takes_the_visualizer_from_the_milkdrop_window() {
    let config = scratch("vis-to-classic");
    let plain = modern_skin(&config, "Plain.wal", NO_VIS_XML);
    let mut app = start("", &config);
    assert!(app.wear(&plain));
    app.step();
    app.command(command::MILKDROP_WINDOW);
    app.vis_shown(true);
    app.take_requests();
    // the classic skin worn next shows it in its visualizer window, and the Milkdrop window
    // closes
    assert!(app.wear(&resources().join("skins/walkit-classic.wsz")));
    app.step();
    app.step();
    let requests = app.take_requests();
    assert!(requests.contains(&Request::Vis(false)), "{requests:?}");
    app.vis_shown(false);
    let (window, _) = app.vis_area().expect("shown in the skin");
    let skin = app.skin().unwrap();
    let avs = skin.runtime.window_of("avs").unwrap();
    assert_eq!(avs.0, window);
    // beside the main window, not over it
    let main = skin
        .runtime
        .window_rect(skin.runtime.main_window().unwrap());
    let frame = skin.runtime.window_rect(avs);
    assert_eq!((frame.left, frame.top), (main.left + main.width, main.top));
}

/// A modern skin with a visualizer window that holds no visualizer.
const EMPTY_VIS_XML: &str = r#"<WinampAbstractionLayer version="0.8">
<container id="main" name="Empty" default_visible="1"><layout id="normal" w="200" h="100"/></container>
<container id="avs" name="Vis" default_visible="0"><layout id="normal" w="200" h="100"/></container>
</WinampAbstractionLayer>"#;

#[test]
fn a_visualizer_window_with_no_place_for_it_gives_way_to_the_milkdrop_window() {
    let config = scratch("vis-empty");
    let file = modern_skin(&config, "Empty.wal", EMPTY_VIS_XML);
    let mut app = start("", &config);
    assert!(app.wear(&file));
    app.step();
    app.take_requests();
    app.command(command::VISUALIZER);
    assert_eq!(app.take_requests(), []);
    for _ in 0..4 {
        app.step();
    }
    assert!(app.take_requests().contains(&Request::Vis(true)));
    assert!(
        app.skin().unwrap().runtime.window_of("avs").is_none() || app.vis_area().is_none(),
        "its window shut again"
    );
}

#[test]
fn presets_after_a_stay_can_come_at_random() {
    let dir = presets_folder("vis-random-order");
    for name in ["C.milk", "D.milk", "E.milk"] {
        std::fs::write(dir.join(name), "[preset00]\n").unwrap();
    }
    let mut presets = Presets::default();
    presets.read(&dir);
    presets.random = true;
    let mut seen = std::collections::HashSet::new();
    for _ in 0..60 {
        let before = presets.index();
        assert!(presets.pass());
        assert_ne!(presets.index(), before, "never the one shown");
        seen.insert(presets.index());
    }
    assert!(seen.len() > 2, "not only the next one: {seen:?}");
}

/// A modern skin with a Random button for the visualizer, as Winamp Modern's.
const RANDOM_XML: &str = r#"<WinampAbstractionLayer version="0.8">
<container id="main" name="Random" default_visible="1"><layout id="normal" w="100" h="50">
<togglebutton id="random" x="0" y="0" w="20" h="20" cfgattrib="{0000000A-000C-0010-FF7B-01014263450C};Random"/>
</layout></container>
</WinampAbstractionLayer>"#;

#[test]
fn a_skins_random_button_picks_presets_at_random_and_is_kept() {
    let config = scratch("vis-random");
    let file = modern_skin(&config, "Random.wal", RANDOM_XML);
    let mut app = start("", &config);
    assert!(app.wear(&file));
    app.step();
    assert!(!app.vis_random());
    let main = {
        let skin = app.skin().unwrap();
        let id = skin.runtime.main_window().unwrap();
        skin.runtime.window_rect(id)
    };
    let click = |app: &mut App| {
        app.pointer_down(main.left + 5, main.top + 5, 1);
        app.pointer_up(main.left + 5, main.top + 5);
        // a press too short to see is let go of a moment later
        std::thread::sleep(std::time::Duration::from_millis(150));
        app.step();
        app.step();
    };
    // the button shows the app's setting and turns it, both ways
    click(&mut app);
    assert!(app.vis_random());
    assert!(app.menu(Menu::Visualization).contains("Random Presets"));
    click(&mut app);
    assert!(!app.vis_random());
    // and the menu turns it too, kept for the next run
    app.command(command::RANDOM_PRESETS);
    assert!(app.vis_random());
    app.save();
    assert!(start("", &config).vis_random());
}

#[test]
fn the_visualizers_own_window_takes_its_keys() {
    let config = scratch("vis-keys");
    let presets = presets_folder("vis-keys");
    let mut app = start(&format!("--presets {}", presets.display()), &config);
    app.command(command::VISUALIZER);
    app.step();
    app.step();
    app.take_requests();
    let (window, _) = app.vis_area().expect("shown in the skin");
    // in its window the arrows change the preset; in the main window they still seek
    assert!(app.key_in(window, "right"));
    let requests = app.take_requests();
    assert!(
        matches!(&requests[..], [Request::Preset { blend: true, .. }]),
        "{requests:?}"
    );
    let main = app.main_window().unwrap();
    app.key_in(main, "right");
    assert!(
        !app.take_requests()
            .iter()
            .any(|r| matches!(r, Request::Preset { .. })),
        "the main window's arrows are Winamp's"
    );
}

#[test]
fn the_milkdrop_window_opens_where_it_was_left() {
    let config = scratch("milkdrop-frame");
    let mut app = start("", &config);
    assert_eq!(
        app.milkdrop_frame(),
        Area::new(544, 300, 640, 400),
        "the first time: the middle of the main screen"
    );
    app.set_milkdrop_frame(Area::new(100, 80, 800, 500));
    assert_eq!(app.milkdrop_frame(), Area::new(100, 80, 800, 500));
    app.save();
    let again = start("", &config);
    assert_eq!(
        again.milkdrop_frame(),
        Area::new(100, 80, 800, 500),
        "kept for the next run"
    );

    // left on a screen that is gone, or sized to nothing: the middle again, and no smaller
    // than it can be taken by
    app.set_milkdrop_frame(Area::new(5000, 80, 800, 500));
    assert_eq!(app.milkdrop_frame(), Area::new(544, 300, 640, 400));
    app.set_milkdrop_frame(Area::new(100, 80, 10, 10));
    assert_eq!(app.milkdrop_frame(), Area::new(100, 80, 200, 120));
}

#[test]
fn a_dump_shows_the_visualizer_where_the_skin_has_it() {
    let config = scratch("vis-dump");
    let presets = presets_folder("vis-dump");
    let mut app = start(&format!("--presets {}", presets.display()), &config);
    app.command(command::VISUALIZER);
    app.step();
    app.step();
    let (window, area) = app.vis_area().expect("shown in the skin");
    // a frame of two by two, red, as a shell would have drawn it
    let red = [0xFFFF_0000; 4];
    let picture = Picture {
        w: 2,
        h: 2,
        pixels: &red,
    };
    let folder = scratch("vis-dump-out");
    let lines = app.dump(&folder, Some(picture)).unwrap();
    let said = format!(
        "visualizer in window {window} at {},{} {}x{}",
        area.left, area.top, area.width, area.height
    );
    assert!(lines.contains(&said), "{lines:?}");
    assert!(folder.join("visualizer.png").is_file());

    // without a frame nothing is said of it
    let lines = app.dump(&scratch("vis-dump-plain"), None).unwrap();
    assert!(!lines.iter().any(|line| line.starts_with("visualizer")));
}

#[test]
fn starter_presets_load_automatically_and_support_favorites_and_pack_import() {
    let config = scratch("vis-starter-packs");
    let mut app = start("", &config);
    app.take_requests();

    // Opening the visualizer with no custom folder automatically seeds and loads Alpaca Starter.
    app.command(command::VISUALIZER);
    app.step();
    let requests = app.take_requests();
    assert!(
        requests.iter().any(|r| matches!(r, Request::Preset { .. })),
        "starter presets load automatically: {requests:?}"
    );
    assert_eq!(app.presets.len(), 6);

    // Pressing 'f' stars the current preset; Favorites source then holds that preset.
    let starred_path = app.presets.current().unwrap().to_path_buf();
    assert!(app.vis_key("f"));
    app.set_preference("milk.source", "favorites");
    assert_eq!(app.presets.len(), 1);
    assert_eq!(app.presets.current(), Some(starred_path.as_path()));
    app.take_requests();

    // Importing a standalone .milk file adds it to the Imported pack and selects it.
    let custom = config.join("aurora.milk");
    std::fs::write(&custom, "[preset00]\nzoom=1.02\n").unwrap();
    app.command(command::IMPORT_PRESET_PACK);
    assert_eq!(app.take_requests(), [Request::Ask(Ask::PresetPack)]);
    app.picked(Ask::PresetPack, &[custom.to_string_lossy().into_owned()]);
    assert_eq!(app.presets.len(), 1);
    assert!(app.presets.title().to_lowercase().contains("aurora"));

    // Preset browser dialog opens and closes cleanly.
    app.command(command::MILKDROP_PRESETS);
    assert!(app.dialog_shown());
    app.close_dialog();
}
