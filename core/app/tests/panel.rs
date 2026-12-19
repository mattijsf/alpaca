// SPDX-License-Identifier: GPL-3.0-or-later

//! Unified Settings & Effects window tests against the headless [`App`] host.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use alpaca_app::{command, App, Ask, Options, Request, PREFERENCES_WINDOW, TOOLTIP_WINDOW};
use alpaca_player::Player;
use alpaca_prefs::{PageContent, RackParamKind, RackUiNode, Route};
use alpaca_ui::panel::Palette;
use alpaca_ui::settings::{RackEvent, SettingsView};

fn resources() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../resources")
}

fn scratch(name: &str) -> PathBuf {
    alpaca_scratch::folder(name)
}

/// The app started in a folder of its own.
fn start(name: &str) -> App {
    start_with("", name)
}

fn start_with(flag: &str, name: &str) -> App {
    let args: Vec<String> = flag.split_whitespace().map(str::to_string).collect();
    let mut app = App::with(
        Options::parse(&args),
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

fn on_panel_scaled(app: &App, (x, y): (i32, i32), scale: f32) -> (i32, i32) {
    let view = app.windows().into_iter().last().unwrap();
    assert_eq!(view.id, PREFERENCES_WINDOW);
    app.layout_point(
        view.frame.x + (x as f32 * scale).round() as i32,
        view.frame.y + (y as f32 * scale).round() as i32,
    )
}

fn on_panel(app: &App, pt: (i32, i32)) -> (i32, i32) {
    on_panel_scaled(app, pt, 1.0)
}

fn press(app: &mut App, at: (i32, i32)) {
    app.pointer_down(at.0, at.1, 1);
    app.pointer_up(at.0, at.1);
    app.step();
}

fn click_sidebar(app: &mut App, route: &Route) {
    click_sidebar_scaled(app, route, 1.0);
}

fn click_sidebar_scaled(app: &mut App, route: &Route, scale: f32) {
    let mut sv = SettingsView::new(app.settings_model(), Palette::default());
    let pt = sv
        .sidebar_item_center(route)
        .unwrap_or_else(|| panic!("sidebar item missing for {route:?}"));
    let at = on_panel_scaled(app, pt, scale);
    press(app, at);
}

fn item_pt(app: &App, id: &str) -> (i32, i32) {
    let mut sv = SettingsView::new(app.settings_model(), Palette::default());
    let pt = sv
        .item_center(id)
        .unwrap_or_else(|| panic!("item missing: {id}"));
    on_panel(app, pt)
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
    let at_px = |x: i32, y: i32| pixels[(y * w + x) as usize] >> 24;
    assert_eq!((at_px(0, 0), at_px(w - 1, h - 1)), (0, 0));
    assert_eq!((at_px(w / 2, h / 2), at_px(20, 20)), (0xff, 0xff));
    // nothing changed: no drawing
    assert_eq!(app.step(), 0);
    assert_eq!(app.windows()[3].generation, generation);

    // Navigate sidebar to Skins & player and toggle "Double size"
    click_sidebar(&mut app, &Route::Skins);
    let gen_before_hover = app.windows()[3].generation;
    let at = item_pt(&app, "double");
    app.hover(at.0, at.1);
    assert_ne!(app.step(), 0);
    assert!(app.windows()[3].generation > gen_before_hover);

    press(&mut app, at);
    assert_eq!(app.zoom(), 2);
    app.step();
    let view = app.windows().into_iter().last().unwrap();
    assert_eq!((view.frame.w, view.frame.h), (w, h));
    assert_eq!((view.w, view.h), (w, h));
    let corner = (view.frame.x, view.frame.y);
    assert_eq!(corner, (frame.x, frame.y), "and where it was");

    // Dragging the Preferences header moves only Preferences, leaving skin windows intact
    let before: Vec<_> = app.frames();
    let title = on_panel(&app, (120, 14));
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
    // Skin opacity does not dim the app's Settings window.
    app.set_preference("opacity", "60");
    app.step();
    assert_eq!(
        (app.windows()[0].opacity, app.windows()[3].opacity),
        (60, 100)
    );
    app.set_preference("opacity", "100");
    app.step();

    // 2x Retina / 200% display doubles pixel dimensions while keeping point frame.
    app.set_panel_scale(2.0, 2.0);
    assert_ne!(app.step(), 0);
    {
        let view = app.windows().into_iter().last().unwrap();
        assert_eq!((view.frame.w, view.frame.h), (frame.w, frame.h));
        assert_eq!((view.w, view.h), (w * 2, h * 2));
    }

    // 150% physical-pixel screen (Windows/Linux: density 1.0) grows frame with pixels.
    app.set_panel_scale(1.5, 1.0);
    app.step();
    {
        let view = app.windows().into_iter().last().unwrap();
        assert_eq!((view.w, view.h), (w * 3 / 2, h * 3 / 2));
        assert_eq!((view.frame.w, view.frame.h), (view.w, view.h));
    }

    // Click lands accurately under the scaled coordinates.
    click_sidebar_scaled(&mut app, &Route::Skins, 1.5);
    let mut sv = SettingsView::new(app.settings_model(), Palette::default());
    let (ux, uy) = sv.item_center("ontop").unwrap();
    let point = {
        let view = app.windows().into_iter().last().unwrap();
        (
            view.frame.x + (ux as f32 * 1.5).round() as i32,
            view.frame.y + (uy as f32 * 1.5).round() as i32,
        )
    };
    let at = app.layout_point(point.0, point.1);
    app.set_pointer_point(point.0, point.1);
    app.pointer_down(at.0, at.1, 1);
    app.set_pointer_point(point.0, point.1);
    app.pointer_up(at.0, at.1);
    assert!(app.on_top());

    // Compare the same surface in both themes. The Skins page grows with the list of skins.
    app.set_panel_scale(1.0, 1.0);
    app.step();
    click_sidebar(&mut app, &Route::LocalMusic);
    app.set_dark(false);
    assert_ne!(app.step(), 0);
    let view = app.windows().into_iter().last().unwrap();
    let middle = (h / 2 * w + w * 3 / 4) as usize;
    let lightness = |p: u32| (p >> 16 & 0xff) + (p >> 8 & 0xff) + (p & 0xff);
    assert!(lightness(dark[middle]) < 200 && lightness(view.pixels[middle]) > 600);
}

#[test]
fn a_choice_is_picked_from_the_shells_menu() {
    let config = scratch("choice");
    std::fs::create_dir_all(config.join("Plugins")).unwrap();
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
    app.step();

    // Import a plugin with a 4-option Choice parameter (renders as Choice dropdown),
    // auto-expanded via picked(), and move it to the top of chain_effects.
    let choice_lua = r#"
plugin {
    id = "example.choice",
    name = "Choice Plug",
    version = "1.0.0",
    author = "Test",
    about = "Choice test.",
}
local mode = param.choice {
    id = "mode",
    name = "Mode",
    options = { ["Clean"] = 0, ["Warm"] = 1, ["Hot"] = 2, ["Crisp"] = 3 },
    default = "Clean",
}
function build(g, ctx)
    local out = {}
    local trim = g.clip { input = g.sub(mode, mode), min = 0, max = 0 }
    for ch = 0, ctx.channels - 1 do
        out[ch] = g.gain { input = g.input(ch), db = trim }
    end
    return out
end
"#;
    let file = config.join("choice.lua");
    std::fs::write(&file, choice_lua).unwrap();
    app.picked(Ask::Plugin, &[file.to_string_lossy().into_owned()]);
    let reqs = app.take_requests();
    assert!(reqs.is_empty(), "unexpected requests: {reqs:?}");

    let PageContent::Effects(rack) = app.settings_model().page else {
        panic!("expected Route::Effects");
    };
    let top_idx = rack.chain_effects[0].index;
    let choice_idx = rack
        .chain_effects
        .iter()
        .find(|e| e.id == "example.choice")
        .expect("Choice Plug in rack")
        .index;
    if choice_idx != top_idx {
        app.apply_rack_event(&RackEvent::MoveEffect {
            from_index: choice_idx,
            to_index: top_idx,
        });
    }
    app.step();

    let mut sv = SettingsView::new(app.settings_model(), Palette::default());
    sv.set_effect_expanded("example.choice", true);
    let choice_pt = sv
        .effect_param_center(top_idx, 0)
        .expect("4-option Choice parameter visible");
    let at = on_panel(&app, choice_pt);

    let shown = Rc::new(std::cell::RefCell::new(String::new()));
    let seen = shown.clone();
    app.set_menu_handler(Some(Rc::new(move |menu: &str| {
        *seen.borrow_mut() = menu.to_string();
        2
    })));
    assert_eq!(app.player.borrow().rack.effects()[top_idx].values[0], 0.0);
    press(&mut app, at);
    assert!(
        shown.borrow().contains("Clean") && shown.borrow().contains("Warm"),
        "menu handler received choice options: {}",
        *shown.borrow()
    );
    let picked = app.player.borrow().rack.effects()[top_idx].values[0];
    assert_ne!(picked, 0.0, "the second menu option was picked");

    // Without a menu handler, clicking cycles to the next option.
    app.set_menu_handler(None);
    press(&mut app, at);
    let cycled = app.player.borrow().rack.effects()[top_idx].values[0];
    assert_ne!(cycled, picked);
}

#[test]
fn the_close_box_closes_the_preferences() {
    let mut app = start("close");
    app.command(command::PREFERENCES);
    app.step();
    let r = SettingsView::new(app.settings_model(), Palette::default()).close_rect();
    let close = on_panel(&app, (r.left + r.width / 2, r.top + r.height / 2));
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
    let file = folder.join(format!("window-3-{PREFERENCES_WINDOW}.png"));
    let bytes = std::fs::read(file).unwrap();
    assert_eq!(&bytes[1..4], b"PNG");
}

/// A minimal gain plug-in with two parameters and a preset, written for tests.
const PLUGIN: &str = r#"
plugin {
    id = "example.gain",
    name = "Test Gain",
    version = "1.0.0",
    author = "Test",
    about = "Gain test plug-in.",
}

local gain = param.number { id = "gain", name = "Gain", min = -12, max = 12, default = 0, unit = "db" }
local mute = param.toggle { id = "mute", name = "Mute", default = false }

presets {
    { name = "Boost", values = { gain = 6, mute = false } },
}

function build(g, ctx)
    local out = {}
    for ch = 0, ctx.channels - 1 do
        local dry = g.input(ch)
        local boosted = g.gain { input = dry, db = gain }
        local silenced = g.gain { input = dry, db = -96 }
        out[ch] = g.crossfade(boosted, silenced, mute)
    end
    return out
end
"#;

fn verify_save_restore_reset(app: &mut App, rack: &alpaca_prefs::RackModel) {
    let (eff_idx, param_idx, min, max, default) = rack
        .chain_effects
        .iter()
        .find_map(|eff| {
            eff.params.iter().find_map(|p| {
                if let RackParamKind::Number {
                    min, max, default, ..
                } = p.kind
                {
                    Some((eff.index, p.index, min, max, default))
                } else {
                    None
                }
            })
        })
        .expect("an effect has a continuous parameter");
    app.apply_rack_event(&RackEvent::SetParam {
        effect_index: eff_idx,
        param_index: param_idx,
        value: max,
    });
    assert_eq!(
        app.player.borrow().rack.effects()[eff_idx].values[param_idx],
        max
    );
    app.apply_rack_event(&RackEvent::SaveEffect {
        effect_index: eff_idx,
    });
    app.apply_rack_event(&RackEvent::SetParam {
        effect_index: eff_idx,
        param_index: param_idx,
        value: min,
    });
    assert_eq!(
        app.player.borrow().rack.effects()[eff_idx].values[param_idx],
        min
    );
    app.apply_rack_event(&RackEvent::RestoreEffect {
        effect_index: eff_idx,
    });
    assert_eq!(
        app.player.borrow().rack.effects()[eff_idx].values[param_idx],
        max
    );
    app.apply_rack_event(&RackEvent::ResetEffect {
        effect_index: eff_idx,
    });
    assert!((app.player.borrow().rack.effects()[eff_idx].values[param_idx] - default).abs() < 1e-4);
    assert!(app.settings_model().toast.is_some());
}

#[test]
fn the_effects_window_adds_turns_moves_and_removes_plug_ins() {
    let config = scratch("effects");
    std::fs::create_dir_all(config.join("Plugins")).unwrap();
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

    // Unified Effects opens inside PREFERENCES_WINDOW on Route::Effects.
    app.command(command::EFFECTS);
    assert!(
        app.take_requests().is_empty(),
        "nothing is asked of the shell"
    );
    assert!(app.preferences_shown());
    assert!(app.effects_shown());
    app.step();

    let PageContent::Effects(rack) = app.settings_model().page else {
        panic!("expected Route::Effects");
    };
    assert_eq!(rack.input_effects.len(), 1);
    assert!(rack.input_effects[0].pinned);
    assert!(rack.chain_effects.len() >= 5);
    assert!(rack
        .input_effects
        .iter()
        .chain(&rack.chain_effects)
        .all(|e| !e.on));
    {
        let views = app.windows();
        let view = views.last().unwrap();
        assert_eq!(view.id, PREFERENCES_WINDOW);
        let middle = (view.h / 2 * view.w + view.w / 2) as usize;
        assert_eq!(view.pixels[middle] >> 24, 0xff);
    }

    // Switching the first chain effect on updates live state and model.
    let first_idx = rack.chain_effects[0].index;
    app.apply_rack_event(&RackEvent::ToggleEffect {
        index: first_idx,
        on: true,
    });
    assert!(app.player.borrow().rack.effects()[first_idx].on);

    verify_save_restore_reset(&mut app, &rack);

    // Importing a custom .lua plug-in asks for a file, adds it, applies preset, and removes it.
    app.set_preference("plugins.add", "1");
    assert_eq!(app.take_requests(), [Request::Ask(Ask::Plugin)]);
    let file = config.join("gain.lua");
    std::fs::write(&file, PLUGIN).unwrap();
    app.picked(Ask::Plugin, &[file.to_string_lossy().into_owned()]);
    assert!(app.take_requests().is_empty());

    let PageContent::Effects(rack) = app.settings_model().page else {
        panic!("expected Route::Effects");
    };
    let added = rack
        .chain_effects
        .iter()
        .find(|e| e.name == "Test Gain")
        .expect("custom plugin appears in rack")
        .index;
    app.apply_rack_event(&RackEvent::ApplyPreset {
        effect_index: added,
        preset_index: 0,
    });
    assert_eq!(app.player.borrow().rack.effects()[added].values[0], 6.0);
    app.apply_rack_event(&RackEvent::RemovePlugin {
        effect_index: added,
    });
    let PageContent::Effects(rack_after) = app.settings_model().page else {
        panic!("expected Route::Effects");
    };
    assert!(!rack_after
        .chain_effects
        .iter()
        .any(|e| e.name == "Test Gain"));

    // Invalid lua file reports an error request.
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

    let PageContent::Effects(rack) = app.settings_model().page else {
        panic!("expected Route::Effects");
    };
    let input_idx = rack.input_effects[0].index;
    let first_idx = rack.chain_effects[0].index;
    let second_idx = rack.chain_effects[1].index;
    let first_id = rack.chain_effects[0].id.clone();
    let second_id = rack.chain_effects[1].id.clone();

    // Pinned input effect cannot be moved into chain slots.
    app.apply_rack_event(&RackEvent::MoveEffect {
        from_index: input_idx,
        to_index: first_idx,
    });
    let PageContent::Effects(rack_pin) = app.settings_model().page else {
        panic!("expected Effects");
    };
    assert_eq!(rack_pin.input_effects[0].index, input_idx);

    // Reordering chain effects swaps their order cleanly.
    app.apply_rack_event(&RackEvent::MoveEffect {
        from_index: second_idx,
        to_index: first_idx,
    });
    let PageContent::Effects(rack_moved) = app.settings_model().page else {
        panic!("expected Effects");
    };
    assert_eq!(rack_moved.chain_effects[0].id, second_id);
    assert_eq!(rack_moved.chain_effects[1].id, first_id);

    assert!(!rack_moved.limiter.on);
    app.apply_rack_event(&RackEvent::ToggleLimiter { on: true });
    assert!(app.player.borrow().rack.limiter_on());
    let PageContent::Effects(rack_lim) = app.settings_model().page else {
        panic!("expected Effects");
    };
    assert!(rack_lim.limiter.on);
}

#[test]
fn the_keys_go_through_the_windows_from_the_top_down_and_round() {
    let mut app = start("cycle");
    let main = app.main_window().unwrap();
    let frames = app.frames();
    let mut down: Vec<(i32, u32)> = frames.iter().map(|(id, area)| (area.y, *id)).collect();
    down.sort_unstable();
    let order: Vec<u32> = down.iter().map(|(_, id)| *id).collect();
    assert_eq!(order[0], main);
    assert_eq!(app.window_after(order[0], false), Some(order[1]));
    assert_eq!(app.window_after(order[1], false), Some(order[2]));
    assert_eq!(app.window_after(order[2], false), Some(order[0]), "round");
    assert_eq!(app.window_after(order[0], true), Some(order[2]), "and back");

    app.command(command::PREFERENCES);
    app.step();
    assert_eq!(app.window_after(order[2], false), Some(PREFERENCES_WINDOW));
    assert_eq!(app.window_after(PREFERENCES_WINDOW, false), Some(order[0]));
    assert_eq!(app.window_after(order[0], true), Some(PREFERENCES_WINDOW));
    assert_eq!(app.window_after(77, false), Some(order[0]));
    assert_eq!(app.window_after(77, true), Some(PREFERENCES_WINDOW));
}

#[test]
fn the_keys_set_a_preference() {
    let mut app = start("panel-keys");
    app.command(command::PREFERENCES);
    app.step();
    click_sidebar(&mut app, &Route::Playback);
    assert!(!app.player.borrow().shuffle());

    // Tab skips the 8 sidebar items and lands directly on the Shuffle switch (9th Tab).
    for _ in 0..9 {
        assert!(app.key_in(PREFERENCES_WINDOW, "tab"));
    }
    assert!(app.key_in(PREFERENCES_WINDOW, "space"));
    assert!(app.player.borrow().shuffle(), "Space toggled Shuffle ON");
    app.step();
    assert!(app.key_in(PREFERENCES_WINDOW, "space"));
    assert!(
        !app.player.borrow().shuffle(),
        "Space toggled Shuffle back off"
    );
    assert_ne!(app.step(), 0);
}

#[test]
fn a_plug_ins_layout_decides_its_ui_tree() {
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

    let shaped = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/plugins/shaped.lua");
    app.picked(Ask::Plugin, &[shaped.to_string_lossy().into_owned()]);

    let PageContent::Effects(rack) = app.settings_model().page else {
        panic!("expected Route::Effects");
    };
    let eff = rack
        .chain_effects
        .iter()
        .find(|e| e.name == "Shaped")
        .expect("shaped.lua added");
    assert_eq!(eff.ui.len(), 2);
    assert!(matches!(
        &eff.ui[0],
        RackUiNode::Group { name: Some(n), enabled_by: None, .. } if n == "Tone"
    ));
    assert!(matches!(
        &eff.ui[1],
        RackUiNode::Group { name: Some(n), enabled_by: Some(2), .. } if n == "Resonance"
    ));

    // Toggle param 2 on updates value cleanly.
    app.apply_rack_event(&RackEvent::SetParam {
        effect_index: eff.index,
        param_index: 2,
        value: 1.0,
    });
    assert_eq!(app.player.borrow().rack.effects()[eff.index].values[2], 1.0);
}

#[test]
fn a_control_says_what_it_is_for_once_the_mouse_rests_on_it() {
    let mut app = start("effects-help");
    app.command(command::EFFECTS);
    app.step();
    let view = app.windows().into_iter().last().unwrap();
    assert_eq!(view.id, PREFERENCES_WINDOW);
    let corner = (view.frame.x, view.frame.y);

    let mut sv = SettingsView::new(app.settings_model(), Palette::default());
    let mut found = None;
    for y in (60..620).step_by(8) {
        for x in (260..820).step_by(12) {
            if let Some((_, text)) = sv.help_at(x, y) {
                found = Some(((x, y), text));
                break;
            }
        }
        if found.is_some() {
            break;
        }
    }
    let (pt, help) = found.expect("Effects view exposes a control with help text");
    assert!(!help.is_empty());
    let at = app.layout_point(corner.0 + pt.0, corner.1 + pt.1);

    app.hover(at.0, at.1);
    app.step();
    assert_eq!(app.tooltip(), "", "not at once");
    let due = app.next_due_ms();
    assert!((1..=501).contains(&due), "{due}");
    std::thread::sleep(std::time::Duration::from_millis(520));
    app.step();
    assert_eq!(app.tooltip(), help);
    assert!(app.windows().iter().any(|view| view.id == TOOLTIP_WINDOW));

    app.hover(at.0 + 2, at.1);
    app.step();
    assert_eq!(app.tooltip(), help);
    app.pointer_down(at.0, at.1, 1);
    app.pointer_up(at.0, at.1);
    app.step();
    assert_eq!(app.tooltip(), "");
    assert!(app.windows().iter().all(|view| view.id != TOOLTIP_WINDOW));
    app.pointer_leave();
    assert_eq!(app.tooltip(), "");
}

#[test]
fn about_page_offers_check_for_updates() {
    let app = start("about-updates");
    let model = app.settings_model_for(&Route::About);
    let PageContent::Items { sections, .. } = model.page else {
        panic!("expected Items");
    };
    let ids: Vec<&str> = sections
        .iter()
        .flat_map(|s| &s.items)
        .map(|i| i.id.as_str())
        .collect();
    assert!(ids.contains(&"update.check"));
    assert!(ids.contains(&"settings.reveal"));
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
    assert_eq!(frame15_w, w15);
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

    let eq24 = Path::new(env!("CARGO_MANIFEST_DIR")).join("../resources/plugins/eq_24.lua");
    app.picked(Ask::Plugin, &[eq24.to_string_lossy().into_owned()]);
    assert!(app.take_requests().is_empty());
    app.step();

    let PageContent::Effects(rack) = app.settings_model().page else {
        panic!("expected Route::Effects");
    };
    let eq_eff = rack
        .chain_effects
        .iter()
        .find(|e| e.name == "24-Band EQ")
        .expect("eq_24 loaded");
    let added = eq_eff.index;

    assert!(matches!(
        &eq_eff.ui[0],
        RackUiNode::Group { items, .. } if matches!(&items[0], RackUiNode::Row { items, .. } if items.len() == 24)
    ));
    assert!(matches!(&eq_eff.ui[1], RackUiNode::Row { items, .. } if items.len() == 2));

    let b01_idx = eq_eff
        .params
        .iter()
        .find(|p| p.id == "b01" || p.name == "25")
        .unwrap()
        .index;
    app.apply_rack_event(&RackEvent::SetParam {
        effect_index: added,
        param_index: b01_idx,
        value: 6.0,
    });
    assert!((app.player.borrow().rack.effects()[added].values[b01_idx] - 6.0).abs() < 0.05);
    app.apply_rack_event(&RackEvent::ResetParam {
        effect_index: added,
        param_index: b01_idx,
    });
    assert!(app.player.borrow().rack.effects()[added].values[b01_idx].abs() < 0.01);

    // Preset Mastering Polish adjusts EQ & Low-Cut
    app.apply_rack_event(&RackEvent::ApplyPreset {
        effect_index: added,
        preset_index: 1,
    });
    let PageContent::Effects(rack_after) = app.settings_model().page else {
        panic!("expected Route::Effects");
    };
    let after_eq = rack_after
        .chain_effects
        .iter()
        .find(|e| e.index == added)
        .unwrap();
    assert_eq!(after_eq.active_preset, Some(1));

    app.set_panel_scale(2.0, 2.0);
    app.step();
    let view = app
        .windows()
        .into_iter()
        .find(|v| v.id == PREFERENCES_WINDOW)
        .expect("unified settings window drawn");
    assert!(
        view.frame.w <= 1000 && view.frame.h <= 700,
        "fits desktop cleanly: {:?}",
        view.frame
    );
    let dump_dir = scratch("eq24-dump");
    app.dump(&dump_dir, None).unwrap();
    assert!(dump_dir
        .join(format!("window-3-{PREFERENCES_WINDOW}.png"))
        .is_file());
}

#[test]
fn winamp_eq_is_wired_two_way_to_builtin_10_band_eq_dsp() {
    let mut app = start("eq-10-wired");
    app.command(command::EFFECTS);
    app.step();

    let PageContent::Effects(rack) = app.settings_model().page else {
        panic!("expected Route::Effects");
    };
    let eq = rack
        .chain_effects
        .iter()
        .find(|e| e.name == "10-Band EQ")
        .expect("10-Band EQ ships built-in");
    let eq_idx = eq.index;

    assert!(matches!(
        &eq.ui[0],
        RackUiNode::Group { name: Some(n), items, .. }
            if n == "Preamp" && matches!(&items[0], RackUiNode::Control { param: 0, .. })
    ));
    assert!(matches!(
        &eq.ui[1],
        RackUiNode::Group { items, .. } if matches!(&items[0], RackUiNode::Row { items, .. } if items.len() == 10)
    ));

    // 1. Applying a Winamp EQ preset updates the 10-Band EQ DSP.
    app.command(command::EQ_PRESET + 1); // Classical
    assert!(app.player.borrow().eq_enabled());
    assert!(app.player.borrow().rack.effects()[eq_idx].on);
    let PageContent::Effects(rack2) = app.settings_model().page else {
        panic!("expected Route::Effects");
    };
    let eq2 = rack2
        .chain_effects
        .iter()
        .find(|e| e.index == eq_idx)
        .unwrap();
    assert!(eq2.on);
    assert_eq!(eq2.active_preset, Some(1));

    // 2. Editing Preamp, band fader, and toggling off updates Player's Winamp EQ.
    app.apply_rack_event(&RackEvent::SetParam {
        effect_index: eq_idx,
        param_index: 0,
        value: 12.0,
    });
    assert_eq!(app.player.borrow().eq_preamp(), 255);
    app.apply_rack_event(&RackEvent::SetParam {
        effect_index: eq_idx,
        param_index: 5,
        value: -12.0,
    });
    assert_eq!(app.player.borrow().eq_bands()[4], 0);
    app.apply_rack_event(&RackEvent::ToggleEffect {
        index: eq_idx,
        on: false,
    });
    assert!(!app.player.borrow().eq_enabled());

    // 3. Selecting Flat preset updates Player's Winamp EQ bands.
    app.apply_rack_event(&RackEvent::ApplyPreset {
        effect_index: eq_idx,
        preset_index: 0,
    });
    assert_eq!(app.player.borrow().eq_preamp(), 128);
    assert_eq!(app.player.borrow().eq_bands(), [128; 10]);
}
