// SPDX-License-Identifier: GPL-3.0-or-later

//! What the command line asks the shell to do by itself, for checking the app with nobody
//! at the screen: clicks, the windows written as pictures, a stretch measured, a quit.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use alpaca_app::{command, App, Cost, Run};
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
/// from `start`: the clicks a second in, a fifth of a second apart, and the mouse moved
/// then too; the pictures after two
/// seconds; the stretch to measure after one; the quit when it says.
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
    if let Some(folder) = &app.options.dump {
        checks.push((after(2.0), Check::Dump(PathBuf::from(folder))));
    }
    let seconds = |text: &Option<String>| text.as_deref().and_then(|s| s.parse::<f64>().ok());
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
                Check::Dump(folder) => {
                    let Some(app) = self.app.as_mut() else {
                        break;
                    };
                    app.guarded(0, App::step);
                    match app.dump(folder) {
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
                }
                Check::BenchTo => {
                    if let Some((at, from)) = self.bench.from.take() {
                        let spent = present::usage();
                        let to = app.cost(spent.user, spent.system);
                        let run = Run {
                            memory_bytes: spent.memory_bytes,
                            ..self.bench.run
                        };
                        let line = app.bench_line(from, to, at.elapsed().as_secs_f64(), run);
                        #[expect(clippy::print_stdout, reason = "--bench says what it measured")]
                        {
                            println!("{line}");
                        }
                    }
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
}
