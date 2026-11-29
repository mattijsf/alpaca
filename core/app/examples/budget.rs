// SPDX-License-Identifier: GPL-3.0-or-later

//! The numbers the speed budgets are kept by: `cargo run --release --example budget`, read
//! by `tools/budget.sh`. A line for each, a name and a number. No window is opened and no
//! sound is made: the app is started as a shell starts it and stepped by hand.
//!
//! - `start_ms`: from nothing to the built-in skin's first drawn frame.
//! - `idle_step_us`: a step with nothing to do.
//! - `panels_first_draw_ms`: the Preferences and the Effects drawn for a sharp screen.
//! - `panels_idle_step_us`: a step with both open and nothing changed.
//! - `effect_<file>_percent`: the share of a core each effect that comes with the app takes
//!   while a song plays at 44.1 kHz in stereo.
//! - `resample_percent`: the share of a core a song at 44.1 kHz takes to convert for a device
//!   at 48 kHz, as on Windows and Linux.

#![expect(clippy::print_stdout, reason = "it prints what it measured")]

use std::path::{Path, PathBuf};
use std::time::Instant;

use alpaca_app::{command, App, Options};
use alpaca_audio::resample::Resampler;
use alpaca_dsp::graph::Engine;
use alpaca_dsp::lua::Plugin;
use alpaca_player::Player;

const STEPS: u32 = 500;

fn main() {
    let resources = std::env::args().nth(1).map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../resources"),
        PathBuf::from,
    );
    let config = std::env::temp_dir().join(format!("alpaca-budget-{}", std::process::id()));
    std::fs::create_dir_all(&config).expect("a folder for the settings");

    let began = Instant::now();
    let mut app = App::with(
        Options::default(),
        &resources,
        (1728, 1000),
        Some(config.clone()),
        Player::silent(),
    );
    app.set_panel_scale(2.0, 2.0);
    app.start();
    for _ in 0..100 {
        app.step();
        if app.windows().iter().any(|window| window.generation > 0) {
            break;
        }
    }
    println!("start_ms {:.2}", began.elapsed().as_secs_f64() * 1000.0);

    let step = |app: &mut App| {
        let began = Instant::now();
        for _ in 0..STEPS {
            app.step();
        }
        began.elapsed().as_secs_f64() * 1_000_000.0 / f64::from(STEPS)
    };
    println!("idle_step_us {:.2}", step(&mut app));

    app.command(command::PREFERENCES);
    app.command(command::EFFECTS);
    let began = Instant::now();
    app.step();
    println!(
        "panels_first_draw_ms {:.2}",
        began.elapsed().as_secs_f64() * 1000.0
    );
    println!("panels_idle_step_us {:.2}", step(&mut app));
    drop(app);
    let _ = std::fs::remove_dir_all(&config);

    effects(&resources.join("plugins"));
    resample();
}

/// Ten seconds of a song at 44.1 kHz converted for a device at 48 kHz, in the device's
/// blocks.
fn resample() {
    let mut resampler = Resampler::new(44_100, 48_000);
    let mut fill = |samples: &mut [f32]| {
        for (n, sample) in samples.iter_mut().enumerate() {
            *sample = (n % 97) as f32 / 97.0 - 0.5;
        }
    };
    let mut block = vec![0f32; 2 * 480];
    let began = Instant::now();
    for _ in 0..1000 {
        resampler.run(&mut block, &mut fill);
    }
    let took = began.elapsed().as_secs_f64();
    println!("resample_percent {:.3}", took / 10.0 * 100.0);
}

/// Ten seconds of noise through each plug-in of `folder`.
fn effects(folder: &Path) {
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .expect("the plug-ins that come with the app")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "lua"))
        .collect();
    files.sort();
    let frames = 441_000;
    let mut seed = 0x1234_5678u32;
    let input: Vec<f32> = (0..frames * 2)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1u32 << 24) as f32 * 0.5 - 0.25
        })
        .collect();
    for file in files {
        let name = file
            .file_stem()
            .map(|s| s.to_string_lossy().replace('-', "_"))
            .unwrap_or_default();
        let source = std::fs::read_to_string(&file).expect("the file");
        let plugin = Plugin::load(&source).expect("a plug-in that comes with the app loads");
        let mut engine = Engine::new(plugin.build(44_100, 2).expect("it built when it loaded"));
        let mut samples = input.clone();
        let began = Instant::now();
        engine.run(&mut samples);
        let took = began.elapsed().as_secs_f64();
        println!("effect_{name}_percent {:.3}", took / 10.0 * 100.0);
    }
}
