// SPDX-License-Identifier: GPL-3.0-or-later

//! What the command line asks the shell to do by itself, for checking the app with nobody
//! at the screen: clicks, the windows written as pictures, a stretch measured, a quit.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use alpaca_app::{command, milkdrop_line, App, Cost, Picture, Run};
use winit::event_loop::ActiveEventLoop;

use super::Shell;
use crate::present;

/// The seconds a run has before `--bench` starts to measure: the launch is not counted.
const SETTLE: f64 = 1.0;

/// Something the command line asked the shell to do by itself.
#[derive(Debug, Clone)]
pub(super) enum Check {
    /// `--click x,y`: a click at a place on the viewport, in layout pixels.
    Click(i32, i32),
    /// `--hover x,y`: the mouse moved to a place on the viewport, no button down.
    Hover(i32, i32),
    /// `--cycle <times>`: the keys given to the app's next window, that many times.
    Cycle(u32),
    /// `--key <name>`: a key pressed in the window that has the keys.
    Key(String),
    /// `--type <text>`: text typed into the window that has the keys.
    Type(String),
    /// `--press-pref <id>`: the row of the Preferences with that id pressed, or switched on.
    Pref(String),
    /// `--key-window <id>`: the keys given to the skin's window with that id.
    Keys(u32),
    /// `--then-skin <file>`: a skin worn in place of the first.
    Skin(String),
    /// `--hidden`: the app's windows taken out of sight.
    Hide,
    /// `--dump <folder>`: every window written as a picture, and the run ended.
    Dump(PathBuf),
    /// `--bench <seconds>`: the stretch to measure starts.
    BenchFrom,
    /// `--bench <seconds>`: the stretch is over, its cost printed and the run ended.
    BenchTo,
    /// `--quit-after <seconds>`: quit, as the menu's Quit does.
    Quit,
}

/// What `--bench` keeps between its two moments, and what the shell saw of the start.
#[derive(Debug, Default)]
pub(super) struct Bench {
    from: Option<(Instant, Cost)>,
    /// Milkdrop's frames and the seconds they took, when the stretch started.
    milkdrop: (u64, f64),
    run: Run,
}

impl Bench {
    /// The first window shows: `began` is when the shell started on the app. The time
    /// since the process started is the system's where it says, else counted from `began`.
    pub(super) fn started(&mut self, began: Instant) {
        let start = began.elapsed().as_secs_f64();
        let age = present::usage().age.unwrap_or(start);
        self.run.start_ms = start * 1000.0;
        self.run.first_window_ms = age * 1000.0;
    }
}

/// What the command line asks the shell to do by itself, with the moment for each, counted
/// from `start`: a second in, the clicks, a fifth of a second apart, the mouse moved, the
/// rows of the Preferences pressed, keys pressed and text typed a little later, the clicks and
/// the move that come after those, the keys given to a window, a second skin worn and the
/// app hidden; the pictures after two seconds, or when `--dump-after` says; the stretch to measure after one; the quit
/// when it says.
pub(super) fn planned(app: &App, start: Instant) -> Vec<(Instant, Check)> {
    let after = |seconds: f64| start + Duration::from_secs_f64(seconds.max(0.0));
    let mut checks = Vec::new();
    let place = |text: &str| -> Option<(i32, i32)> {
        let (x, y) = text.split_once(',')?;
        Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
    };
    for (n, click) in app.options.clicks.iter().enumerate() {
        if let Some((x, y)) = place(click) {
            checks.push((after(1.0 + n as f64 * 0.2), Check::Click(x, y)));
        }
    }
    if let Some((x, y)) = app.options.hover.as_deref().and_then(place) {
        checks.push((after(1.0), Check::Hover(x, y)));
    }
    if let Some(times) = app.options.cycle.as_deref().and_then(|n| n.parse().ok()) {
        checks.push((after(1.0), Check::Cycle(times)));
    }
    // the keys a little after the clicks, and the text after the keys: a key that opens
    // a window with a field has it open by then
    for (n, key) in app.options.keys.iter().enumerate() {
        checks.push((after(1.2 + n as f64 * 0.1), Check::Key(key.clone())));
    }
    if let Some(text) = &app.options.typed {
        checks.push((after(1.6), Check::Type(text.clone())));
    }
    // what is clicked and moved over in a window a key opened: after the last key and
    // the text
    let keys = app.options.keys.len() as f64;
    let late_from = (1.2 + keys * 0.1 + 0.2).max(1.8);
    let late = app.options.late_clicks.iter().enumerate();
    for (n, click) in late {
        if let Some((x, y)) = place(click) {
            checks.push((after(late_from + n as f64 * 0.2), Check::Click(x, y)));
        }
    }
    if let Some((x, y)) = app.options.late_hover.as_deref().and_then(place) {
        let clicks = app.options.late_clicks.len() as f64;
        checks.push((after(late_from + clicks * 0.2), Check::Hover(x, y)));
    }
    for id in &app.options.pref_presses {
        checks.push((after(1.0), Check::Pref(id.clone())));
    }
    if let Some(id) = app
        .options
        .key_window
        .as_deref()
        .and_then(|n| n.parse().ok())
    {
        checks.push((after(1.0), Check::Keys(id)));
    }
    if let Some(skin) = &app.options.then_skin {
        checks.push((after(1.0), Check::Skin(skin.clone())));
    }
    if app.options.hidden {
        checks.push((after(1.0), Check::Hide));
    }
    let seconds = |text: &Option<String>| text.as_deref().and_then(|s| s.parse::<f64>().ok());
    if let Some(folder) = &app.options.dump {
        // no sooner than the keys and the text, and not never
        let wait = seconds(&app.options.dump_after).unwrap_or(2.0);
        let wait = if wait.is_finite() {
            wait.clamp(2.0, 600.0)
        } else {
            2.0
        };
        checks.push((after(wait), Check::Dump(PathBuf::from(folder))));
    }
    if let Some(seconds) = seconds(&app.options.bench) {
        checks.push((after(SETTLE), Check::BenchFrom));
        checks.push((after(SETTLE + seconds), Check::BenchTo));
    }
    if let Some(seconds) = seconds(&app.options.quit_after) {
        checks.push((after(seconds), Check::Quit));
    }
    checks
}

impl Shell {
    /// Does what the command line asked for whose moment has come. True when that changed
    /// the app or ended the run.
    pub(super) fn run_checks(&mut self, event_loop: &ActiveEventLoop) -> bool {
        let now = Instant::now();
        let due: Vec<Check> = self
            .checks
            .iter()
            .filter(|(at, _)| *at <= now)
            .map(|(_, check)| check.clone())
            .collect();
        self.checks.retain(|(at, _)| *at > now);
        let mut acted = false;
        for check in &due {
            let keys_window = self.keys_window();
            let Some(app) = self.app.as_mut() else {
                break;
            };
            match check {
                Check::Click(x, y) => {
                    self.touch += 1;
                    let (x, y, touch) = (*x, *y, self.touch);
                    app.guarded((), |app| {
                        app.pointer_down(x, y, touch);
                        app.pointer_up(x, y);
                    });
                    acted = true;
                }
                Check::Hover(x, y) => {
                    let (x, y) = (*x, *y);
                    app.guarded((), |app| app.hover(x, y));
                    acted = true;
                }
                Check::Cycle(times) => {
                    for _ in 0..*times {
                        self.cycle(false);
                    }
                    acted = true;
                }
                Check::Key(key) => {
                    app.guarded(false, |app| app.key_in(keys_window, key));
                    acted = true;
                }
                Check::Type(text) => {
                    app.guarded(false, |app| app.type_text(keys_window, text));
                    acted = true;
                }
                Check::Pref(id) => {
                    app.guarded((), |app| app.set_preference(id, "1"));
                    acted = true;
                }
                Check::Keys(id) => {
                    if let Some(shown) = self
                        .members
                        .get(id)
                        .and_then(|(group, _)| self.shown.get(group))
                    {
                        present::give_keys(&shown.window);
                        self.focused = Some(*id);
                        app.guarded((), |app| app.focus(*id));
                    }
                    acted = true;
                }
                Check::Skin(file) => {
                    app.guarded((), |app| app.open(std::slice::from_ref(file)));
                    acted = true;
                }
                Check::Hide => {
                    app.guarded((), |app| app.command(command::HIDE));
                    acted = true;
                }
                Check::Dump(folder) => {
                    app.guarded(0, App::step);
                    let frame = self.vis_picture();
                    let visualizer = frame.as_ref().map(|(w, h, pixels)| Picture {
                        w: *w,
                        h: *h,
                        pixels,
                    });
                    let Some(app) = self.app.as_ref() else {
                        break;
                    };
                    match app.dump(folder, visualizer) {
                        #[expect(clippy::print_stdout, reason = "--dump says what it wrote")]
                        Ok(lines) => println!("{}", lines.join("\n")),
                        Err(message) => eprintln!("alpaca: {message}"),
                    }
                    event_loop.exit();
                    return true;
                }
                Check::BenchFrom => {
                    let spent = present::usage();
                    self.bench.from = Some((now, app.cost(spent.user, spent.system)));
                    self.bench.milkdrop = self.vis.cost();
                }
                Check::BenchTo => {
                    self.print_bench();
                    event_loop.exit();
                    return true;
                }
                Check::Quit => {
                    app.guarded((), |app| app.command(command::QUIT));
                    acted = true;
                }
            }
        }
        if acted {
            self.pump(event_loop, true);
        }
        acted
    }

    /// Prints what the stretch `--bench` measured cost, and Milkdrop's frames in it.
    fn print_bench(&mut self) {
        let (Some(app), Some((at, from))) = (self.app.as_ref(), self.bench.from.take()) else {
            return;
        };
        let spent = present::usage();
        let to = app.cost(spent.user, spent.system);
        let run = Run {
            memory_bytes: spent.memory_bytes,
            ..self.bench.run
        };
        let seconds = at.elapsed().as_secs_f64();
        let line = app.bench_line(from, to, seconds, run);
        let (frames, spent) = self.vis.cost();
        let (frames, spent) = (
            frames.saturating_sub(self.bench.milkdrop.0),
            spent - self.bench.milkdrop.1,
        );
        #[expect(clippy::print_stdout, reason = "--bench says what it measured")]
        {
            println!("{line}");
            if frames > 0 {
                println!("{}", milkdrop_line(frames, spent, seconds));
            }
        }
    }
}
