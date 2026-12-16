// SPDX-License-Identifier: GPL-3.0-or-later

//! The app's menus and what a pick does: the menu bar, the main menu, the skin's buttons, what
//! the listener picks, and the preferences. No test opens a window or makes a sound.

mod common;

use alpaca_app::{command, menu_items, App, Ask, Menu, MenuItem, Picker, Request};

use common::*;

#[test]
fn the_menu_shows_the_skins_and_the_switches() {
    let mut app = start("", &scratch("menu"));
    let bar = app.menu(Menu::Bar);
    for line in [
        ">\tFile",
        "C\t1\t0\t0\tOpen Files…\to",
        "C\t4\t0\t0\tOpen Skin…\tshift+o",
        "C\t26\t0\t0\tQuit Alpaca\tq",
        "C\t200\t1\t0\twalkit-classic\t",
        "C\t201\t0\t0\twalkit-modern\t",
        "C\t20\t0\t0\tDouble Size\td",
        "C\t21\t0\t0\tAlways on Top\tt",
        "C\t28\t0\t0\tPreferences…\t,",
        ">\tPlaylist",
        "C\t45\t0\t0\tSelect All\ta",
        "C\t100\t1\t0\t100 %\t",
        "C\t23\t0\t0\tVisualizer\tshift+k",
    ] {
        assert!(
            bar.lines().any(|l| l == line),
            "the bar has {line:?}:\n{bar}"
        );
    }
    // every submenu that starts also ends
    assert_eq!(
        bar.lines().filter(|l| l.starts_with('>')).count(),
        bar.lines().filter(|l| *l == "<").count()
    );

    app.command(command::ON_TOP);
    app.command(command::OPACITY + 3);
    app.command(command::SKIN + 1);
    assert_eq!((app.on_top(), app.opacity()), (true, 70));
    assert_eq!(app.skin_name(), "walkit-modern.wal");
    let popup = app.menu(Menu::Popup);
    for line in [
        "C\t21\t1\t0\tAlways On Top\tctrl+a",
        "C\t103\t1\t0\t70 %\t",
        "C\t201\t1\t0\twalkit-modern\t",
    ] {
        assert!(
            popup.lines().any(|l| l == line),
            "the popup has {line:?}:\n{popup}"
        );
    }
    let requests = app.take_requests();
    assert!(requests.contains(&Request::Look) && requests.contains(&Request::Skin));

    let presets = app.menu(Menu::Equalizer);
    assert!(presets.starts_with("C\t300\t0\t0\tFlat\t\nS\n"));
    assert!(
        presets.ends_with(&format!(
            "S\nC\t{}\t0\t0\tMore effects…\t\n",
            command::EFFECTS
        )),
        "equalizer presets menu ends with More effects…: {presets}"
    );
    assert_eq!(presets.lines().count(), 4 + alpaca_player::EQ_PRESETS.len());
}

#[test]
fn the_main_menu_is_winamps() {
    let dir = scratch("winamp-menu");
    let a = song(&dir, "a.wav");
    let mut app = start(&format!("{a} --volume 0"), &dir);
    // Winamp 5.666's main menu, less what the app has not: its order and its words
    assert_eq!(
        top_level(&app, Menu::Popup),
        [
            "Alpaca...",
            "-",
            "Play",
            "View file info...",
            "-",
            "Playlist Editor",
            "Media Library",
            "Equalizer",
            "Effects",
            "-",
            "Options",
            "Playback",
            "Visualization",
            "Skins",
            "-",
            "Exit",
        ]
    );
    let popup = app.menu(Menu::Popup);
    for line in [
        "C\t1\t0\t0\tFile...\tl",
        "C\t3\t0\t0\tURL...\tctrl+l",
        "C\t5\t0\t0\tFolder...\tshift+l",
        "C\t53\t0\t0\tView file info...\talt+3",
        "C\t78\t1\t0\tPlaylist Editor\talt+e",
        "C\t79\t1\t0\tEqualizer\talt+g",
        "C\t28\t0\t0\tPreferences...\tctrl+p",
        "C\t33\t1\t0\tTime elapsed\t",
        "C\t20\t0\t0\tDouble Size\tctrl+d",
        "C\t77\t0\t0\tStop w/ fadeout\tshift+v",
        "C\t76\t0\t0\tStop after current\tctrl+v",
        "C\t70\t0\t0\tBack 5 seconds\tleft",
        "C\t75\t0\t0\t10 tracks fwd\tnum3",
        "C\t23\t0\t0\tStart/Stop plug-in\tctrl+shift+k",
        "C\t4\t0\t0\tLoad skin...\t",
        "C\t26\t0\t0\tExit\talt+f4",
    ] {
        assert!(popup.lines().any(|l| l == line), "{line:?} in:\n{popup}");
    }
    // the playlist's row menu, in Winamp's words
    assert_eq!(
        top_level(&app, Menu::PlaylistRow),
        [
            "Play item(s)",
            "-",
            "Remove item(s)",
            "Crop files",
            "-",
            "View file info...",
            "-",
            "Explore item(s) folder",
        ]
    );
    // the menu bar keeps its own keys, which go with the command key: none of Winamp's
    assert!(!app.menu(Menu::Bar).contains("ctrl+"));

    // the keys the menu shows do what their items do, in any window but the playlist's
    let main = app.main_window().unwrap();
    assert!(app.key_in(main, "ctrl+d"));
    assert_eq!(app.zoom(), 2);
    assert!(app.key_in(main, "ctrl+d"));
    assert!(app.key_in(main, "s") && app.player.borrow().shuffle());
    assert!(app.key_in(main, "r") && app.player.borrow().repeat());
    assert!(app.key_in(main, "ctrl+t") && app.time_remaining());
    app.take_requests();
    assert!(app.key_in(main, "ctrl+p") && app.preferences_shown());
    assert!(app.take_requests().is_empty());
    assert!(app.key_in(main, "shift+l"));
    assert_eq!(app.take_requests(), [Request::Ask(Ask::AddFolders)]);
    assert!(!app.key_in(main, "ctrl+q"), "a key no item has");

    // the playlist's and the equalizer's windows close and come back
    app.step();
    assert_eq!(app.frames().len(), 3);
    assert!(app.key_in(main, "alt+g"));
    app.step();
    assert_eq!(app.frames().len(), 2, "the equalizer went");
    assert!(app
        .menu(Menu::Popup)
        .lines()
        .any(|l| l == "C\t79\t0\t0\tEqualizer\talt+g"));
    app.command(command::EQUALIZER);
    app.step();
    assert_eq!(app.frames().len(), 3);
}

#[test]
fn a_right_click_on_what_has_no_menu_shows_the_main_menu() {
    let dir = scratch("right-click");
    let a = song(&dir, "a.wav");
    let mut app = start(&format!("{a} --volume 0"), &dir);
    app.player.borrow_mut().set_volume(100);
    app.take_requests();
    let (x, y) = main_corner(&mut app);
    // on the main window's body, by the stereo lights: nothing there has a menu of its own
    app.right_click(x + 230, y + 45, 1);
    app.step();
    assert_eq!(
        app.take_requests(),
        [Request::Popup {
            menu: Menu::Popup,
            at: None
        }]
    );
    // on the volume slider the same, and the volume stays where it was
    app.right_click(x + 150, y + 62, 2);
    app.step();
    assert_eq!(app.player.borrow().volume(), 100);
    assert!(matches!(
        app.take_requests().as_slice(),
        [Request::Popup {
            menu: Menu::Popup,
            ..
        }]
    ));
}

#[test]
fn every_ask_says_how_it_is_picked() {
    // songs: files and folders, many, by the endings the player reads
    let Picker::Open {
        files,
        folders,
        many,
        endings,
        ..
    } = Ask::AddSongs.picker()
    else {
        panic!("songs are picked from what is there");
    };
    assert!(files && folders && many);
    assert!(endings.contains(&"mp3") && endings.contains(&"flac") && !endings.contains(&"wsz"));
    assert!(matches!(
        Ask::Skin.picker(),
        Picker::Open { files: true, folders: false, many: false, endings, .. } if endings.contains(&"wal")
    ));
    assert!(matches!(
        Ask::AddFolders.picker(),
        Picker::Open {
            files: false,
            folders: true,
            many: true,
            ..
        }
    ));
    assert!(matches!(
        Ask::Presets.picker(),
        Picker::Open {
            files: false,
            folders: true,
            many: false,
            ..
        }
    ));
    assert!(matches!(
        Ask::SaveList.picker(),
        Picker::Save {
            ending: "m3u8",
            name: "Playlist.m3u8",
            ..
        }
    ));
    assert!(matches!(
        Ask::SaveHtml.picker(),
        Picker::Save { ending: "html", .. }
    ));
}

#[test]
fn a_menu_reads_as_items() {
    let text = "C\t1\t0\t0\tOpen\tl\nS\n>\tSkins\nC\t200\t1\t0\twalkit-classic.wsz\t\n<\nC\t9\t0\t1\tFrom a skin\n?\tunknown\n";
    assert_eq!(
        menu_items(text),
        [
            MenuItem::Command {
                id: 1,
                text: "Open".into(),
                key: "l".into(),
                checked: false,
                enabled: true
            },
            MenuItem::Separator,
            MenuItem::Sub {
                text: "Skins".into(),
                items: vec![MenuItem::Command {
                    id: 200,
                    text: "walkit-classic.wsz".into(),
                    key: String::new(),
                    checked: true,
                    enabled: true
                }]
            },
            // a skin's menu has no keys; a grayed item
            MenuItem::Command {
                id: 9,
                text: "From a skin".into(),
                key: String::new(),
                checked: false,
                enabled: false
            },
        ]
    );
    // a submenu the text leaves open still comes back
    assert_eq!(
        menu_items(">\tA\nS\n"),
        [MenuItem::Sub {
            text: "A".into(),
            items: vec![MenuItem::Separator]
        }]
    );
    // the app's own menus: as many commands as the text has lines for them
    let app = start("", &scratch("menu-items"));
    for menu in Menu::ALL {
        fn commands(items: &[MenuItem]) -> usize {
            items
                .iter()
                .map(|item| match item {
                    MenuItem::Command { .. } => 1,
                    MenuItem::Sub { items, .. } => commands(items),
                    MenuItem::Separator => 0,
                })
                .sum()
        }
        let lines = app
            .menu(menu)
            .lines()
            .filter(|l| l.starts_with("C\t"))
            .count();
        assert_eq!(commands(&app.menu_items(menu)), lines, "{menu:?}");
    }
    let bar = app.menu_items(Menu::Bar);
    let Some(MenuItem::Sub { text, items }) = bar.first() else {
        panic!("the bar starts with a submenu: {bar:?}");
    };
    assert_eq!(text, "Alpaca");
    assert!(matches!(items.first(), Some(MenuItem::Command { id, .. }) if *id == command::ABOUT));
}

#[test]
fn the_skins_buttons_ask_the_shell() {
    let mut app = start("walkit-classic.wsz", &scratch("buttons"));
    // no file by that name: the default skin is not replaced, and the shell says why
    assert!(matches!(
        app.take_requests().first(),
        Some(Request::Error(_))
    ));

    let skin = resources().join("skins/walkit-classic.wsz");
    assert!(app.wear(&skin));
    app.step();
    app.take_requests();
    let (x, y) = main_corner(&mut app);
    let click = |app: &mut App, dx: i32, dy: i32| {
        let skin = app.skin().unwrap();
        skin.runtime.pointer_down(x + dx, y + dy, 1);
        skin.runtime.pointer_up(x + dx, y + dy);
        app.step();
        app.take_requests()
    };
    // a classic main window: close at its top right, minimize two buttons before it
    assert_eq!(click(&mut app, 268, 7), [Request::Quit]);
    assert_eq!(click(&mut app, 248, 7), [Request::Hide]);
    // the eject button asks for files to play
    assert_eq!(click(&mut app, 146, 96), [Request::Ask(Ask::OpenSongs)]);
    // the menu button at the top left asks for the app's menu, with a place under it
    let asked = click(&mut app, 10, 7);
    assert!(
        matches!(
            asked.as_slice(),
            [Request::Popup {
                menu: Menu::Popup,
                ..
            }]
        ),
        "the menu button asked {asked:?}"
    );
    // the clutter bar's D is double size
    let asked = click(&mut app, 14, 51);
    assert_eq!(app.zoom(), 2, "the D button asked {asked:?}");
    assert!(asked.contains(&Request::Look));
}

#[test]
fn what_the_listener_picks_is_done() {
    let dir = scratch("picked");
    let mut app = start("", &dir);
    let (a, b) = (song(&dir, "a.wav"), song(&dir, "b.wav"));
    app.picked(Ask::AddSongs, std::slice::from_ref(&a));
    assert_eq!(app.player.borrow().entries().len(), 1);
    assert_eq!(
        app.player.borrow().status(),
        alpaca_player::Status::Stopped,
        "adding does not play"
    );
    app.picked(Ask::OpenSongs, &[b.clone(), a.clone()]);
    assert_eq!(
        app.player.borrow().entries().len(),
        2,
        "opening takes the playlist's place"
    );
    assert_eq!(app.player.borrow().status(), alpaca_player::Status::Playing);
    app.command(command::STOP);
    assert_eq!(app.player.borrow().status(), alpaca_player::Status::Stopped);

    app.picked(Ask::OpenSongs, &[]);
    assert_eq!(
        app.player.borrow().entries().len(),
        2,
        "nothing picked changes nothing"
    );

    let list = dir.join("list.m3u8").to_string_lossy().into_owned();
    app.picked(Ask::SaveList, std::slice::from_ref(&list));
    app.picked(Ask::LoadList, &[list]);
    assert_eq!(app.player.borrow().entries().len(), 2);
    app.command(command::STOP);

    let modern = resources()
        .join("skins/walkit-modern.wal")
        .to_string_lossy()
        .into_owned();
    app.picked(Ask::Skin, std::slice::from_ref(&modern));
    assert_eq!(app.skin_name(), "walkit-modern.wal");
    // what the system opens: the skin is worn and the songs play
    app.open(&[
        a,
        resources()
            .join("skins/walkit-classic.wsz")
            .to_string_lossy()
            .into_owned(),
    ]);
    assert_eq!(app.skin_name(), "walkit-classic.wsz");
    assert_eq!(app.player.borrow().entries().len(), 1);
    app.command(command::STOP);

    app.command(command::EQ_PRESET + 1);
    let state = app.player.borrow().state();
    app.command(command::EQ_PRESET);
    assert_ne!(app.player.borrow().state(), state, "a preset is not flat");
}

#[test]
fn a_skins_other_buttons_reach_their_menus() {
    let (mut app, _) = with_songs("others", &["a.wav"]);
    let popup = |app: &mut App, name: &str, param: Option<&str>| {
        app.asked(&asks(name, param));
        match app.take_requests().as_slice() {
            [Request::Popup { menu, .. }] => Some(*menu),
            _ => None,
        }
    };
    assert_eq!(
        popup(&mut app, "MENU", Some("wa5:options")),
        Some(Menu::Options)
    );
    assert_eq!(popup(&mut app, "MENU", None), Some(Menu::Popup));
    assert_eq!(popup(&mut app, "VIS_MENU", None), Some(Menu::Visualization));
    assert_eq!(popup(&mut app, "PE_ADD", None), Some(Menu::PlaylistAdd));
    assert_eq!(popup(&mut app, "PE_REM", None), Some(Menu::PlaylistRemove));
    assert_eq!(popup(&mut app, "PE_SEL", None), Some(Menu::PlaylistSelect));
    assert_eq!(popup(&mut app, "PE_MISC", None), Some(Menu::PlaylistMisc));
    assert_eq!(popup(&mut app, "PE_LIST", None), Some(Menu::PlaylistList));
    // a double click on the visualizer: a classic skin opens its visualizer window, and not
    // the Milkdrop window
    app.asked(&asks("VIS_FS", None));
    app.step();
    assert!(!app.take_requests().contains(&Request::Vis(true)));
    assert!(app.vis_running());
    // every menu spells itself out, each submenu closed, each command with a number
    for menu in Menu::ALL {
        let text = app.menu(menu);
        assert!(!text.is_empty(), "{menu:?}");
        let (open, close) = (
            text.lines().filter(|l| l.starts_with('>')).count(),
            text.lines().filter(|l| *l == "<").count(),
        );
        assert_eq!(open, close, "{menu:?}");
        for line in text.lines().filter(|l| l.starts_with('C')) {
            let parts: Vec<&str> = line.split('\t').collect();
            assert_eq!(parts.len(), 6, "{menu:?}: {line:?}");
            assert!(
                parts[1].parse::<i32>().is_ok_and(|id| id > 0),
                "{menu:?}: {line:?}"
            );
        }
    }
    // with nothing selected, what needs a selection is grayed
    let remove = app.menu(Menu::PlaylistRemove);
    assert!(
        remove
            .lines()
            .any(|l| l == "C\t40\t0\t1\tRemove selected\tdelete"),
        "{remove}"
    );
    app.select(&[0]);
    let remove = app.menu(Menu::PlaylistRemove);
    assert!(
        remove
            .lines()
            .any(|l| l == "C\t40\t0\t0\tRemove selected\tdelete"),
        "{remove}"
    );
    // shuffle and repeat show in the options, and turn with their commands
    app.command(command::SHUFFLE);
    assert!(app.player.borrow().shuffle());
    let options = app.menu(Menu::Options);
    assert!(
        options.lines().any(|l| l == "C\t30\t1\t0\tShuffle\ts"),
        "{options}"
    );
    assert!(
        options.lines().any(|l| l == "C\t31\t0\t0\tRepeat\tr"),
        "{options}"
    );
}

#[test]
fn the_preferences_spell_themselves_out_and_take_changes() {
    use walkit::classic::vis::VisMode;
    let dir = scratch("prefs");
    let mut app = start("--modern", &dir);
    app.take_requests();
    let prefs = preferences(&app);
    for part in [
        "\"id\":\"double\"",
        "\"title\":\"Double size\"",
        "\"on\":false",
        "\"id\":\"opacity\"",
        "\"value\":100,\"min\":40,\"max\":100,\"step\":10,\"unit\":\"%\",\"readout\":\"100%\"",
        "\"title\":\"walkit-classic\",\"summary\":\"Classic\"",
        "\"id\":\"skin.pick.walkit-modern.wal\"",
        "\"id\":\"vis.mode\"",
        "\"value\":\"analyzer\"",
        "\"id\":\"milk.mesh\"",
        "\"value\":\"fine\"",
        "\"id\":\"milk.stay\"",
        "\"value\":30,\"min\":5,\"max\":120,\"step\":5,\"unit\":\"s\",\"readout\":\"30 s\"",
        "\"title\":\"About Alpaca\"",
    ] {
        assert!(
            prefs.contains(part),
            "the preferences have {part}:\n{prefs}"
        );
    }
    // braces and brackets pair up
    assert_eq!(prefs.matches('{').count(), prefs.matches('}').count());
    assert_eq!(prefs.matches('[').count(), prefs.matches(']').count());

    app.set_preference("double", "1");
    app.set_preference("ontop", "1");
    app.set_preference("opacity", "70");
    app.set_preference("shuffle", "1");
    app.set_preference("repeat", "1");
    app.set_preference("time", "remaining");
    app.set_preference("vis.mode", "scope");
    app.set_preference("vis.peaks", "0");
    app.set_preference("milk.stay", "45");
    app.set_preference("milk.fps", "60");
    assert_eq!(app.vis_mesh(), (48, 32));
    app.set_preference("milk.mesh", "coarse");
    app.set_preference("skin", "walkit-classic.wsz");
    app.set_preference("skin", "../../somewhere/else.wsz");
    app.set_preference("no such preference", "1");
    assert_eq!((app.zoom(), app.on_top(), app.opacity()), (2, true, 70));
    assert!(app.player.borrow().shuffle() && app.player.borrow().repeat());
    assert_eq!((app.vis_stay(), app.vis_fps()), (45, 60));
    assert_eq!(app.vis_mesh(), (24, 16));
    assert_eq!(
        app.skin_name(),
        "walkit-classic.wsz",
        "only a skin that comes with the app is worn by name"
    );
    // the skin just worn is set as the one before it was
    assert_eq!(
        app.skin().unwrap().runtime.classic_vis_mode(),
        VisMode::Scope
    );
    assert!(app.skin().unwrap().runtime.classic_time_remaining());
    let prefs = preferences(&app);
    assert!(prefs.contains("\"id\":\"vis.peaks\",\"title\":\"Analyzer peaks\""));
    assert!(prefs.contains("\"value\":\"remaining\""));

    // an action asks the shell
    app.take_requests();
    app.set_preference("settings.reveal", "");
    assert_eq!(app.take_requests(), [Request::Reveal(dir.clone())]);
    app.set_preference("plugins.reveal", "");
    assert_eq!(app.take_requests(), [Request::Reveal(dir.join("Plugins"))]);
    assert!(dir.join("Plugins").is_dir());
    app.set_preference("skin.open", "");
    assert_eq!(app.take_requests(), [Request::Ask(Ask::Skin)]);
    app.command(command::PREFERENCES);
    assert!(app.preferences_shown() && app.take_requests().is_empty());

    // what the listener sets on the skin itself is kept too: a click on the visualizer
    // goes to its next mode
    app.skin()
        .unwrap()
        .runtime
        .set_classic_vis_mode(VisMode::Off);
    app.save();
    drop(app);
    let mut again = start("", &dir);
    assert_eq!(again.vis_mode(), VisMode::Off);
    assert_eq!(
        again.skin().unwrap().runtime.classic_vis_mode(),
        VisMode::Off
    );
    assert!(again.time_remaining());
    assert!(again.player.borrow().shuffle() && again.player.borrow().repeat());
    assert_eq!((again.vis_stay(), again.vis_fps()), (45, 60));
    assert_eq!(again.vis_mesh(), (24, 16), "kept for the next run");
    assert!(preferences(&again).contains("\"id\":\"vis.mode\""));
    assert!(preferences(&again).contains("\"value\":\"off\""));
}

/// Every menu as text, held against the files in `tests/snapshots`: a menu that changes
/// shows there, line for line. `INSTA_UPDATE=always cargo test -p alpaca-app --test menus`
/// keeps the new text.
#[test]
fn the_menus_are_as_kept() {
    let app = start("", &scratch("kept-menus"));
    for (name, menu) in [
        ("bar", Menu::Bar),
        ("main", Menu::Popup),
        ("options", Menu::Options),
        ("visualization", Menu::Visualization),
        ("equalizer", Menu::Equalizer),
        ("playlist_add", Menu::PlaylistAdd),
        ("playlist_remove", Menu::PlaylistRemove),
        ("playlist_select", Menu::PlaylistSelect),
        ("playlist_misc", Menu::PlaylistMisc),
        ("playlist_list", Menu::PlaylistList),
        ("playlist_row", Menu::PlaylistRow),
    ] {
        insta::assert_snapshot!(name, app.menu(menu));
    }
}

#[test]
fn locales_translate_menus_preferences_and_effects_across_all_five_languages() {
    use alpaca_prefs::{PageContent, Route};
    let mut app = start("", &scratch("locales-desktop"));
    let sidebar_titles = |app: &App| -> Vec<String> {
        app.settings_model()
            .sidebar
            .into_iter()
            .flat_map(|s| s.items)
            .map(|i| i.title)
            .collect()
    };
    app.set_system_locale("nl-NL");
    assert!(app.menu(Menu::Bar).contains("Voorkeuren…"));
    assert!(sidebar_titles(&app).iter().any(|t| t == "Speler en skins"));

    app.set_preference("locale", "de");
    assert!(app.menu(Menu::Bar).contains("Einstellungen…"));
    assert!(sidebar_titles(&app).iter().any(|t| t == "Wiedergabe"));
    let PageContent::Effects(rack) = app.settings_model_for(&Route::Effects).page else {
        panic!("expected Effects page");
    };
    assert!(rack.labels.output_section.contains("Ausgang"));

    app.set_preference("locale", "fr");
    assert!(app.menu(Menu::Bar).contains("Préférences…"));
    assert!(sidebar_titles(&app).iter().any(|t| t == "Lecture"));

    app.set_preference("locale", "zh-CN");
    assert!(app.menu(Menu::Bar).contains("首选项…"));
    assert!(sidebar_titles(&app).iter().any(|t| t == "播放器与面板"));

    // Returning to system default follows the OS tag again.
    app.set_preference("locale", "system");
    assert!(app.menu(Menu::Bar).contains("Voorkeuren…"));
}
