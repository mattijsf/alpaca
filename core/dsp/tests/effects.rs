// SPDX-License-Identifier: GPL-3.0-or-later

//! Effect plug-ins: the ones that come with the app and Alpaca's examples load and build,
//! the ones made to be refused are refused with a reason, and the engine does to a signal
//! what the primitives say.

use std::f32::consts::PI;
use std::path::{Path, PathBuf};

use alpaca_dsp::graph::Engine;
use alpaca_dsp::lua::{Kind, Plugin};

fn folder(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(name)
}

/// Adds every `.lua` file of the folder `dir` to `rack`, by name. Gives each file's name with
/// its place in the rack, or why it was refused.
fn add_folder(
    rack: &mut alpaca_dsp::rack::Rack,
    dir: &Path,
) -> Vec<(String, Result<usize, String>)> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|entries| entries.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    files.retain(|path| {
        path.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("lua"))
    });
    files.sort();
    files
        .iter()
        .map(|file| {
            let name = file
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let added = std::fs::read_to_string(file)
                .map_err(|e| e.to_string())
                .and_then(|source| rack.add(&source));
            (name, added)
        })
        .collect()
}

fn load(path: &Path) -> Result<Plugin, String> {
    Plugin::load(&std::fs::read_to_string(path).expect("the plug-in's file"))
}

/// A plug-in from source, and its engine for stereo at 44.1 kHz.
fn engine(source: &str) -> Engine {
    let plugin = Plugin::load(source).expect("the plug-in loads");
    Engine::new(plugin.build(44_100, 2).expect("the plug-in builds"))
}

/// Runs `seconds` of a `hz` tone at half scale through `engine` and gives how loud the last
/// half of what comes out of the left side is against what went in, in dB.
fn gain_db(engine: &mut Engine, hz: f32, seconds: f32) -> f32 {
    let frames = (seconds * 44_100.0) as usize;
    let mut out = Vec::with_capacity(frames);
    for i in 0..frames {
        let v = (2.0 * PI * hz * i as f32 / 44_100.0).sin() * 0.5;
        let mut frame = [v, v];
        engine.process(&mut frame);
        out.push(frame[0]);
    }
    let rms = |s: &[f32]| (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt();
    20.0 * (rms(&out[frames / 2..]) / (0.5 / 2f32.sqrt())).log10()
}

#[test]
fn the_plug_ins_that_come_with_the_app_load_and_build() {
    let mut found = 0;
    for dir in [folder("../resources/plugins"), folder("tests/plugins")] {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "lua") {
                let plugin = load(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                assert!(!plugin.info.id.is_empty() && !plugin.info.name.is_empty());
                // mono too, and a rate the load did not try
                for (rate, channels) in [(96_000, 2), (44_100, 1)] {
                    let program = plugin.build(rate, channels).unwrap_or_else(|e| {
                        panic!("{} at {rate} Hz, {channels} channels: {e}", path.display())
                    });
                    assert_eq!(program.channels(), channels);
                    assert_eq!(program.params(), plugin.params.len());
                }
                found += 1;
            }
        }
    }
    assert!(
        found >= 11,
        "six that come with the app and five examples: {found}"
    );
}

#[test]
fn what_is_made_to_be_refused_is_refused_with_a_reason() {
    let broken = load(&folder("tests/plugins/refused/broken.lua")).unwrap_err();
    assert!(broken.contains("plugin"), "{broken}");
    let began = std::time::Instant::now();
    let runaway = load(&folder("tests/plugins/refused/runaway.lua")).unwrap_err();
    assert!(runaway.contains("too long"), "{runaway}");
    assert!(
        began.elapsed().as_secs() < 10,
        "the loader gives up on a script that never ends"
    );

    let head = r#"plugin { id = "t.t", name = "T", version = "1" }"#;
    let refuse = |body: &str| Plugin::load(&format!("{head}\n{body}")).unwrap_err();
    let two = "function build(g, ctx) local o = {} for ch = 0, ctx.channels - 1 do o[ch] = BODY end return o end";
    let with = |node: &str| refuse(&two.replace("BODY", node));
    assert!(with("g.reverb { input = g.input(ch) }").contains("not a primitive"));
    assert!(
        with("g.biquad { input = g.input(ch), kind = \"lowpass\", freq = 100 }")
            .contains("\"q\" is missing")
    );
    assert!(
        with("g.biquad { input = g.input(ch), kind = \"brickwall\", freq = 100, q = 1 }")
            .contains("brickwall")
    );
    assert!(with("g.gain { input = g.input(ch), db = 0, colour = 3 }")
        .contains("unknown option \"colour\""));
    assert!(with("g.input(7)").contains("channel 7"));
    assert!(refuse("function build(g, ctx) return { [0] = g.input(0) } end").contains("channel 1"));
    assert!(refuse("io.open('/etc/passwd')\nfunction build(g, ctx) end").contains("io"));
    assert!(refuse(
        "local p = param.number { id = \"p\", min = 0, max = 1 }\nfunction build() end"
    )
    .contains("no default"));
    assert!(refuse(
        "local p = param.number { id = \"p\", default = 0, unit = \"Hz\" }\nfunction build() end"
    )
    .contains("not a unit"));
    // a loop with nothing in it to wait a frame
    let cycle = refuse(
        "function build(g, ctx) local o = {} for ch = 0, 1 do \
         g.tapIn('a' .. ch, g.input(ch)) local x = g.tapOut('b' .. ch) o[ch] = x end return o end",
    );
    assert!(
        cycle.contains("tapIn") && cycle.contains("tapOut"),
        "{cycle}"
    );
}

#[test]
fn a_control_reaches_the_graph_smoothed_and_in_its_own_units() {
    let plugin = load(&folder("tests/plugins/gain.lua")).unwrap();
    assert_eq!(plugin.params.len(), 1);
    let level = &plugin.params[0];
    assert_eq!(
        (level.id.as_str(), level.min, level.max, level.default),
        ("level", 0.0, 2.0, 1.0)
    );
    assert_eq!(level.kind, Kind::Number);
    let mut engine = Engine::new(plugin.build(44_100, 2).unwrap());
    assert!(
        gain_db(&mut engine, 440.0, 0.2).abs() < 0.01,
        "at its default the gain leaves the signal alone"
    );
    engine.set_parameter(0, 2.0);
    // 20 ms of smoothing: the first frames are not at the new level yet
    let mut frame = [0.5, 0.5];
    engine.process(&mut frame);
    assert!(frame[0] < 0.9, "the change is smoothed: {}", frame[0]);
    assert!(
        (gain_db(&mut engine, 440.0, 0.5) - 6.02).abs() < 0.05,
        "twice as loud is 6 dB"
    );
    engine.set_parameter(0, 0.0);
    engine.settle();
    let mut frame = [0.5, 0.5];
    engine.process(&mut frame);
    assert_eq!(
        frame,
        [0.0, 0.0],
        "settled, a parameter is where it is going at once"
    );
}

#[test]
fn filters_delays_and_feedback_do_what_the_primitives_say() {
    let head = r#"plugin { id = "t.t", name = "T", version = "1" }
        function build(g, ctx) local o = {} for ch = 0, ctx.channels - 1 do o[ch] = NODE end return o end"#;
    let make = |node: &str| engine(&head.replace("NODE", node));

    let mut lowpass =
        make("g.biquad { input = g.input(ch), kind = 'lowpass', freq = 1000, q = 0.707 }");
    assert!(gain_db(&mut lowpass, 100.0, 0.3).abs() < 0.2);
    let high = gain_db(&mut lowpass, 8000.0, 0.3);
    assert!(
        (-40.0..-34.0).contains(&high),
        "three octaves above a 12 dB an octave filter: {high}"
    );

    let mut shelf = make(
        "g.biquad { input = g.input(ch), kind = 'lowshelf', freq = 200, q = 0.707, gainDb = 6 }",
    );
    assert!((gain_db(&mut shelf, 40.0, 0.5) - 6.0).abs() < 0.3);
    assert!(gain_db(&mut shelf, 5000.0, 0.3).abs() < 0.2);

    assert!(
        (gain_db(
            &mut make("g.gain { input = g.input(ch), db = -12 }"),
            440.0,
            0.2
        ) + 12.0)
            .abs()
            < 0.01
    );

    // a delay of ten frames: an impulse comes out ten frames later, and nothing before
    let mut delay =
        make("g.delay { input = g.input(ch), time = 10, maxTime = 64, interp = 'none' }");
    let mut out = Vec::new();
    for i in 0..16 {
        let mut frame = [if i == 0 { 1.0 } else { 0.0 }; 2];
        delay.process(&mut frame);
        out.push(frame[0]);
    }
    assert_eq!(out.iter().position(|v| *v != 0.0), Some(10), "{out:?}");
    assert_eq!(out[10], 1.0);

    // a feedback pair with a gain above one: what goes round is held, and never runs away
    let mut runaway = make("(function() local n = 'f' .. ch local x = g.add(g.input(ch), g.mul(g.tapOut(n), 1.5)) g.tapIn(n, x) return x end)()");
    let mut loudest = 0f32;
    for _ in 0..5000 {
        let mut frame = [0.5, 0.5];
        runaway.process(&mut frame);
        assert!(frame[0].is_finite());
        loudest = loudest.max(frame[0].abs());
    }
    assert!(
        loudest > 10.0 && loudest <= 0.5 + 16.0 * 1.5,
        "held at the ceiling: {loudest}"
    );

    // the same noise for the same seed, every run
    let noise = |seed: u32| {
        let mut e = make(&format!("g.noise {{ seed = {seed} }}"));
        (0..8)
            .map(|_| {
                let mut f = [0.0, 0.0];
                e.process(&mut f);
                f[0]
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(noise(3), noise(3));
    assert_ne!(noise(3), noise(4));
    assert!(noise(3).iter().all(|v| (-1.0..1.0).contains(v)));
}

#[test]
fn the_rack_runs_what_is_on_and_fades_what_is_switched() {
    use alpaca_dsp::rack::Rack;
    let gain = std::fs::read_to_string(folder("tests/plugins/gain.lua")).unwrap();
    let mut rack = Rack::default();
    assert_eq!(rack.add(&gain), Ok(0));
    assert!(rack.add("not lua at all {").is_err());
    assert_eq!(rack.effects().len(), 1);
    rack.set_value(0, 0, 5.0);
    assert_eq!(
        rack.effects()[0].values,
        [2.0],
        "a value is held to its control's range"
    );
    let mut voice = rack.connect(44_100);
    // off: the audio passes untouched
    let mut samples = vec![0.25f32; 2 * 4410];
    voice.run(&mut samples);
    assert!(samples.iter().all(|s| *s == 0.25));
    // on: it fades in over 20 ms, to twice as loud
    rack.set_on(0, true);
    voice.run(&mut samples);
    assert!(
        samples[0] < 0.26,
        "the first frame is nearly dry: {}",
        samples[0]
    );
    assert!(
        (samples[2 * 4409] - 0.5).abs() < 1e-3,
        "then the effect is all there: {}",
        samples[2 * 4409]
    );
    // a move of the control reaches the engine; off again fades back to dry
    rack.set_value(0, 0, 1.0);
    rack.set_on(0, false);
    let mut samples = vec![0.25f32; 2 * 4410];
    voice.run(&mut samples);
    assert!((samples[2 * 4409] - 0.25).abs() < 1e-6);
    // the same plug-in again takes the first one's place and keeps its settings
    assert_eq!(rack.add(&gain), Ok(0));
    assert_eq!(rack.effects().len(), 1);
    assert_eq!(rack.effects()[0].values, [1.0]);
}

#[test]
fn the_rack_is_left_and_put_back_and_a_control_reads_as_the_reference_says() {
    use alpaca_dsp::rack::Rack;
    let mut rack = Rack::default();
    let loaded = add_folder(&mut rack, &folder("../resources/plugins"));
    assert_eq!(loaded.len(), 11);
    assert!(
        loaded.iter().all(|(_, result)| result.is_ok()),
        "{loaded:?}"
    );
    let tone = rack
        .effects()
        .iter()
        .position(|e| e.plugin.info.id == "nl.mattix.andamp.tone")
        .unwrap();
    rack.set_on(tone, true);
    rack.set_value(tone, 0, 4.0);
    let left = rack.state();

    let mut next = Rack::default();
    add_folder(&mut next, &folder("../resources/plugins"));
    next.restore(&left);
    next.restore("an.effect.that.is.gone\t1\tx=1\nrubbish");
    let effect = &next.effects()[tone];
    assert!(effect.on);
    assert_eq!(effect.values, [4.0, 0.0]);
    assert_eq!(next.effects().iter().filter(|e| e.on).count(), 1);

    // readouts: decibels with a decimal, a share of one as hundredths, the text for the minimum
    assert_eq!(effect.plugin.params[0].readout(4.0), "4.0 dB");
    let leveler = next
        .effects()
        .iter()
        .find(|e| e.plugin.info.id == "nl.mattix.andamp.leveler")
        .unwrap();
    assert_eq!(leveler.plugin.params[0].readout(0.5), "50 %");
    assert_eq!(leveler.plugin.params[0].readout(0.0), "OFF");
}

#[test]
fn peak_limiter_holds_loud_peaks_and_state_keeps_chain_order() {
    use alpaca_dsp::rack::Rack;
    let mut rack = Rack::default();
    add_folder(&mut rack, &folder("../resources/plugins"));
    let mut voice = rack.connect(44_100);

    // Off: hot samples pass through untouched but trigger the clip indicator.
    let mut loud = vec![1.8f32; 2 * 512];
    voice.run(&mut loud);
    assert_eq!(loud[0], 1.8);
    let (on, holding_db, clipped) = rack.peak_reading();
    assert!(!on);
    assert_eq!(holding_db, 0.0);
    assert!(clipped);

    // On: stereo-linked limiter holds peaks under -1 dBFS (~0.8913) and reports attenuation.
    rack.set_limiter_on(true);
    let mut hot = vec![2.0f32; 2 * 512];
    voice.run(&mut hot);
    assert!(
        hot.iter().all(|s| s.abs() <= 0.892),
        "peaks held under -1 dBFS: max={}",
        hot.iter().copied().fold(0.0f32, f32::max)
    );
    let (on, holding_db, _) = rack.peak_reading();
    assert!(on);
    assert!(holding_db < -6.0, "expected >6 dB reduction: {holding_db}");

    // Reordering effects and peak limiter switch round-trip through state()/restore().
    let second_id = rack.effects()[1].plugin.info.id.clone();
    let first_id = rack.effects()[0].plugin.info.id.clone();
    rack.move_effect(1, 0);
    assert_eq!(rack.effects()[0].plugin.info.id, second_id);
    assert_eq!(rack.effects()[1].plugin.info.id, first_id);
    let saved = rack.state();

    let mut restored = Rack::default();
    add_folder(&mut restored, &folder("../resources/plugins"));
    restored.restore(&saved);
    assert!(restored.limiter_on());
    assert_eq!(restored.effects()[0].plugin.info.id, second_id);
    assert_eq!(restored.effects()[1].plugin.info.id, first_id);
}

/// A plug-in that uses every primitive but the feedback pair, with a filter that follows an
/// oscillator and a delay line read 20 and 25.5 frames back; `BODY` is one channel's output.
const EVERY_PRIMITIVE: &str = r#"plugin { id = "t.every", name = "Every", version = "1" }
    local speed = param.number { id = "speed", name = "Speed", min = 0, max = 10, default = 3 }
    local level = param.number { id = "level", name = "Level", min = -24, max = 12, default = 0, smooth = 40 }
    function build(g, ctx)
      local out = {}
      for ch = 0, ctx.channels - 1 do
        local x = g.input(ch)
        local sweep = g.lfo { rate = speed, shape = ch == 0 and "sine" or "triangle", phase = 0.25 * ch }
        local freq = g.add(1200, g.mul(sweep, 800))
        local swept = g.biquad { input = x, kind = "peaking", freq = freq, q = 2, gainDb = level }
        local shelf = g.biquad { input = swept, kind = "highshelf", freq = 4000, q = 0.7, gainDb = g.mul(level, 0.5) }
        local line = g.delay { input = shelf, time = 20, maxTime = 40, interp = "none" }
        local late = g.tap { line = line, time = 25.5, interp = "linear" }
        local smooth = g.onepole { input = late, coeff = 0.9 }
        local phased = g.allpass1 { input = smooth, coeff = 0.4, ceiling = 4 }
        local loud = g.envelope { input = phased, attack = 5, release = 80, kind = ch == 0 and "rms" or "peak" }
        local hiss = g.mul(g.noise { seed = 7 + ch }, 0.01)
        local bent = g.softclip { input = g.add(phased, hiss), drive = g.gain { input = 1, db = level }, knee = 0.6 }
        local mixed = g.crossfade(bent, line, g.clip { input = loud, min = 0, max = 1 })
        local shaped = g.math { input = g.max(g.min(mixed, 2), -2), fn = "tanh" }
        out[ch] = g.sanitise(g.sub(g.div(shaped, 1.5), g.mul(g.input(1 - ch), 0.1)))
      end
      return out
    end"#;

#[test]
fn a_buffer_run_a_block_at_a_time_sounds_as_it_does_a_frame_at_a_time() {
    let mut sources = vec![("every primitive".to_string(), EVERY_PRIMITIVE.to_string())];
    for dir in ["../resources/plugins", "tests/plugins"] {
        let mut files: Vec<_> = std::fs::read_dir(folder(dir))
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "lua"))
            .collect();
        files.sort();
        for file in files {
            let source = std::fs::read_to_string(&file).unwrap();
            sources.push((file.display().to_string(), source));
        }
    }
    let mut seed = 0x2468_ace1u32;
    let input: Vec<f32> = (0..44_100 * 2)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5
        })
        .collect();
    let mut blocked_any = false;
    for (name, source) in sources {
        let plugin = Plugin::load(&source).unwrap();
        let program = plugin.build(44_100, 2).unwrap();
        blocked_any |= program.block() > 1;
        let (mut framed, mut blocked) = (Engine::new(program.clone()), Engine::new(program));
        let (mut by_frame, mut by_block) = (input.clone(), input.clone());
        // buffers of every sort of length, and a control moved now and then
        let sizes = [1, 7, 31, 32, 33, 100, 257, 13, 512];
        let (mut at, mut turn) = (0, 0);
        while at < input.len() / 2 {
            let frames = sizes[turn % sizes.len()].min(input.len() / 2 - at);
            if turn % 5 == 4 && program_params(&framed) > 0 {
                let value = (turn % 7) as f32;
                framed.set_parameter(turn % program_params(&framed), value);
                blocked.set_parameter(turn % program_params(&framed), value);
            }
            for frame in by_frame[at * 2..(at + frames) * 2].chunks_exact_mut(2) {
                framed.process(frame);
            }
            blocked.run(&mut by_block[at * 2..(at + frames) * 2]);
            at += frames;
            turn += 1;
        }
        let first = by_frame
            .iter()
            .zip(&by_block)
            .position(|(a, b)| a.to_bits() != b.to_bits());
        assert_eq!(first, None, "{name}: the two ways part at sample {first:?}");
    }
    assert!(blocked_any, "some plug-in runs in blocks");
}

fn program_params(engine: &Engine) -> usize {
    engine.program().params()
}

#[test]
fn a_block_is_as_long_as_the_shortest_delay_and_a_frame_with_feedback() {
    let block = |node: &str| {
        let head = r#"plugin { id = "t.t", name = "T", version = "1" }
            local p = param.number { id = "p", name = "P", min = 1, max = 100, default = 50 }
            function build(g, ctx) local o = {} for ch = 0, ctx.channels - 1 do o[ch] = NODE end return o end"#;
        let plugin = Plugin::load(&head.replace("NODE", node)).unwrap();
        plugin.build(44_100, 2).unwrap().block()
    };
    assert_eq!(block("g.mul(g.input(ch), 0.5)"), 32);
    assert_eq!(
        block("g.delay { input = g.input(ch), time = 10, maxTime = 64 }"),
        10
    );
    assert_eq!(
        block("g.delay { input = g.input(ch), time = 12.7, maxTime = 64 }"),
        12
    );
    assert_eq!(
        block("g.delay { input = g.input(ch), time = 500, maxTime = 600 }"),
        32
    );
    // a time past the line's end is read at the end
    assert_eq!(
        block("g.delay { input = g.input(ch), time = 500, maxTime = 6 }"),
        6
    );
    assert_eq!(
        block("g.delay { input = g.input(ch), time = p, maxTime = 128 }"),
        1
    );
    assert_eq!(
        block("(function() local n = 'f' .. ch local x = g.add(g.input(ch), g.mul(g.tapOut(n), 0.5)) g.tapIn(n, x) return x end)()"),
        1
    );
    // a line whose length is not a number is refused, not built
    let nan = r#"plugin { id = "t.t", name = "T", version = "1" }
        function build(g, ctx) local o = {} for ch = 0, ctx.channels - 1 do
        o[ch] = g.delay { input = g.input(ch), time = 2, maxTime = 0/0 } end return o end"#;
    let refused = Plugin::load(nan).and_then(|p| p.build(44_100, 2).map(|_| ()));
    assert!(
        refused.as_ref().is_err_and(|e| e.contains("maxTime")),
        "{refused:?}"
    );
}

/// The plug-in `name` of those that come with the app, with its engine for stereo at 44.1 kHz
/// and the place of its control `param`.
fn shipped(name: &str, param: &str) -> (Engine, usize) {
    let plugin = load(&folder(&format!("../resources/plugins/{name}.lua"))).unwrap();
    let at = plugin.params.iter().position(|p| p.id == param).unwrap();
    (Engine::new(plugin.build(44_100, 2).unwrap()), at)
}

/// How loud `samples` are, as the root of their mean square.
fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|v| v * v).sum::<f32>() / samples.len().max(1) as f32).sqrt()
}

#[test]
fn the_reverb_rings_and_fades_in_the_time_it_says() {
    let (mut engine, level) = shipped("reverb", "level");
    let (_, decay) = shipped("reverb", "decay");
    // all room, and a decay of a second
    engine.set_parameter(level, 1.0);
    engine.set_parameter(decay, 1.0);
    engine.settle();
    // a click, then silence: what comes out is the room alone
    let mut heard = Vec::new();
    for i in 0..(3 * 44_100) {
        let v = if i < 32 { 0.5 } else { 0.0 };
        let mut frame = [v, v];
        engine.process(&mut frame);
        assert!(
            frame[0].is_finite() && frame[0].abs() <= 1.3,
            "at {i}: {}",
            frame[0]
        );
        heard.push(frame[0]);
    }
    let window =
        |from: f32, to: f32| rms(&heard[(from * 44_100.0) as usize..(to * 44_100.0) as usize]);
    let early = window(0.1, 0.3);
    assert!(early > 1e-4, "the room rings after the click: {early}");
    // a second later the tail is 60 dB down by its own word: between 40 and 80 here
    let later = window(1.1, 1.3);
    let fall = 20.0 * (early / later.max(1e-12)).log10();
    assert!(
        (40.0..80.0).contains(&fall),
        "a second on it fell {fall} dB"
    );
    assert!(window(2.7, 3.0) < early / 10_000.0, "and it goes on fading");

    // with no room at all the sound goes through as it came
    let (mut dry, level) = shipped("reverb", "level");
    dry.set_parameter(level, 0.0);
    dry.settle();
    let mut frame = [0.25, -0.5];
    dry.process(&mut frame);
    assert_eq!(frame, [0.25, -0.5]);
}

#[test]
fn the_swept_effects_move_the_sound_and_leave_it_alone_at_no_level() {
    for name in ["chorus", "flanger", "phaser"] {
        let (mut engine, level) = shipped(name, "level");
        let tone = |i: usize| (2.0 * PI * 440.0 * i as f32 / 44_100.0).sin() * 0.5;
        let (mut out, mut dry) = (Vec::new(), Vec::new());
        for i in 0..44_100 {
            let mut frame = [tone(i), tone(i)];
            engine.process(&mut frame);
            assert!(
                frame[0].is_finite() && frame[0].abs() <= 1.5,
                "{name} at {i}"
            );
            out.push(frame[0]);
            dry.push(tone(i));
        }
        let moved: Vec<f32> = out.iter().zip(&dry).map(|(a, b)| a - b).collect();
        assert!(
            rms(&moved[4410..]) > 0.01,
            "{name} changes the sound: {}",
            rms(&moved)
        );
        // the two sides are swept apart from each other
        let mut sides = [0.5, 0.5];
        engine.process(&mut sides);
        assert_ne!(sides[0], sides[1], "{name}");
        engine.set_parameter(level, 0.0);
        engine.settle();
        let mut frame = [0.25, -0.25];
        engine.process(&mut frame);
        assert_eq!(frame, [0.25, -0.25], "{name} at no level");
    }
}

#[test]
fn karaoke_takes_out_what_both_sides_share() {
    let (mut engine, _) = shipped("karaoke", "level");
    // a voice in the middle, at 1 kHz, above the low end that is kept
    let fall = gain_db(&mut engine, 1000.0, 0.5);
    assert!(fall < -40.0, "the middle is gone: {fall} dB");
    // what is on one side only stays
    let (mut engine, _) = shipped("karaoke", "level");
    let mut side = Vec::new();
    for i in 0..22_050 {
        let v = (2.0 * PI * 1000.0 * i as f32 / 44_100.0).sin() * 0.5;
        let mut frame = [v, 0.0];
        engine.process(&mut frame);
        side.push(frame[0]);
    }
    assert!(rms(&side[11_025..]) > 0.1, "a side stays: {}", rms(&side));
}
