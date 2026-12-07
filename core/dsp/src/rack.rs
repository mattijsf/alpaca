// SPDX-License-Identifier: GPL-3.0-or-later

//! The effect rack: the plug-ins the listener has, each on or off with its controls where
//! they were left, and the chain of engines the audio passes through.
//!
//! The [`Rack`] lives on the main thread with the player. The engines run on the audio
//! thread, in a [`RackVoice`]; what the listener changes crosses over as commands in a
//! ring, and a chain the audio thread is done with comes back the same way, so nothing is
//! allocated or freed there. Switching an effect fades it in or out over the dry signal, so a
//! switch never clicks.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use crate::graph::Engine;
use crate::lua::{Kind, Plugin};

/// How long an effect takes to fade in or out when it is switched, in milliseconds.
const FADE_MS: f32 = 20.0;
/// How many changes may wait for the audio thread.
const COMMANDS: usize = 1024;
/// Samples run through an effect at once, left and right in turn: 256 frames.
const PART: usize = 512;
/// Output peak limiter ceiling: -1 dBFS (`10^(-1/20)`).
const LIMITER_CEILING: f32 = 0.891_250_9;
/// Line prefix storing the output peak limiter switch in [`Rack::state`].
const LIMITER_LINE: &str = "#limiter";

/// Lock-free peak-limiter state and live telemetry shared between [`Rack`] and [`RackVoice`].
struct LimiterShared {
    on: AtomicBool,
    holding_db_bits: AtomicU32,
    sample_rate: AtomicU32,
    frames_processed: AtomicU64,
    clipped_at_frame: AtomicU64,
}

impl Default for LimiterShared {
    fn default() -> Self {
        Self {
            on: AtomicBool::new(false),
            holding_db_bits: AtomicU32::new(0.0f32.to_bits()),
            sample_rate: AtomicU32::new(44_100),
            frames_processed: AtomicU64::new(0),
            clipped_at_frame: AtomicU64::new(0),
        }
    }
}

/// One effect in the rack.
#[derive(Debug, Clone)]
pub struct Effect {
    /// The plug-in it was loaded from.
    pub plugin: Plugin,
    /// Whether the audio passes through it.
    pub on: bool,
    /// Where each control stands, in the plug-in's own units.
    pub values: Vec<f32>,
    /// Why the effect is left out of the stream playing, when it could not be built for it.
    pub error: String,
}

/// What crosses from the rack to the audio thread.
enum Command {
    /// A new chain, in place of the one running.
    Chain(Box<Chain>),
    /// A control moved.
    Value {
        effect: usize,
        index: usize,
        value: f32,
    },
    /// The controls of an effect jump to where they are going: a preset was applied.
    Settle { effect: usize },
    /// An effect was switched.
    On { effect: usize, on: bool },
}

/// One effect as the audio thread runs it.
struct Stage {
    /// Which effect of the rack it is.
    effect: usize,
    engine: Engine,
    on: bool,
    /// How much of the effect is heard now, 0..1.
    mix: f32,
}

/// The engines of the effects that could be built for the stream, in the rack's order.
pub struct Chain {
    stages: Vec<Stage>,
    /// How far an effect's mix moves in one frame while it fades.
    fade: f32,
}

/// The rack's end on the audio thread.
pub struct RackVoice {
    commands: rtrb::Consumer<Command>,
    done: rtrb::Producer<Box<Chain>>,
    chain: Option<Box<Chain>>,
    limiter: Arc<LimiterShared>,
    limiter_gain: f32,
    sample_rate: u32,
}

impl RackVoice {
    /// A voice with nothing in it and nobody to hear from.
    pub fn empty() -> RackVoice {
        let (_, commands) = rtrb::RingBuffer::new(1);
        let (done, _) = rtrb::RingBuffer::new(1);
        RackVoice {
            commands,
            done,
            chain: None,
            limiter: Arc::new(LimiterShared::default()),
            limiter_gain: 1.0,
            sample_rate: 44_100,
        }
    }

    /// Runs `samples` (left and right in turn) through the effects that are on.
    pub fn run(&mut self, samples: &mut [f32]) {
        while let Ok(command) = self.commands.pop() {
            match command {
                Command::Chain(chain) => {
                    if let Some(old) = self.chain.replace(chain) {
                        // full only if the rack stopped collecting: then it is freed here
                        let _ = self.done.push(old);
                    }
                }
                Command::Value {
                    effect,
                    index,
                    value,
                } => {
                    if let Some(stage) = self.stage(effect) {
                        stage.engine.set_parameter(index, value);
                    }
                }
                Command::Settle { effect } => {
                    if let Some(stage) = self.stage(effect) {
                        stage.engine.settle();
                    }
                }
                Command::On { effect, on } => {
                    if let Some(stage) = self.stage(effect) {
                        // an effect that comes on from silence starts with nothing remembered
                        if on && stage.mix == 0.0 {
                            stage.engine.clear();
                        }
                        stage.on = on;
                    }
                }
            }
        }
        if let Some(chain) = &mut self.chain {
            let fade = chain.fade;
            for stage in &mut chain.stages {
                if !stage.on && stage.mix == 0.0 {
                    continue;
                }
                let target = if stage.on { 1.0 } else { 0.0 };
                for part in samples.chunks_mut(PART) {
                    let even = part.len() / 2 * 2;
                    let part = &mut part[..even];
                    if stage.mix == 1.0 && target == 1.0 {
                        stage.engine.run(part);
                        continue;
                    }
                    // fading: what came in is mixed with what the effect made, frame by frame
                    let mut dry = [0.0f32; PART];
                    dry[..part.len()].copy_from_slice(part);
                    stage.engine.run(part);
                    for (frame, dry) in part.chunks_exact_mut(2).zip(dry.chunks_exact(2)) {
                        if stage.mix != target {
                            stage.mix = if stage.on {
                                (stage.mix + fade).min(1.0)
                            } else {
                                (stage.mix - fade).max(0.0)
                            };
                        }
                        if stage.mix < 1.0 {
                            frame[0] = dry[0] + (frame[0] - dry[0]) * stage.mix;
                            frame[1] = dry[1] + (frame[1] - dry[1]) * stage.mix;
                        }
                    }
                }
            }
        }
        apply_output_limiter(
            samples,
            &mut self.limiter_gain,
            self.sample_rate,
            &self.limiter,
        );
    }

    fn stage(&mut self, effect: usize) -> Option<&mut Stage> {
        self.chain
            .as_mut()?
            .stages
            .iter_mut()
            .find(|s| s.effect == effect)
    }
}

/// The rack's line to the audio thread of the output that plays now.
struct Link {
    commands: rtrb::Producer<Command>,
    done: rtrb::Consumer<Box<Chain>>,
    sample_rate: u32,
}

/// The effects the listener has.
#[derive(Default)]
pub struct Rack {
    effects: Vec<Effect>,
    link: Option<Link>,
    limiter: Arc<LimiterShared>,
    /// Set when a change did not fit in the ring: the audio thread's chain is behind, and a
    /// new one is built as soon as there is room.
    behind: bool,
}

impl Rack {
    /// The effects, in the order the audio passes through them.
    pub fn effects(&self) -> &[Effect] {
        &self.effects
    }

    /// Whether the output peak limiter (-1 dBFS ceiling) is enabled.
    pub fn limiter_on(&self) -> bool {
        self.limiter.on.load(Ordering::Acquire)
    }

    /// Enables or disables the output peak limiter (-1 dBFS ceiling).
    pub fn set_limiter_on(&mut self, on: bool) {
        self.limiter.on.store(on, Ordering::Release);
        if !on {
            self.limiter
                .holding_db_bits
                .store(0.0f32.to_bits(), Ordering::Relaxed);
        }
    }

    /// Returns `(limiter_on, holding_db, clipped_recently)` for the live output readout.
    ///
    /// `holding_db` is `<= 0.0` (gain reduction in dB while limiting), and `clipped_recently`
    /// is true when any output sample exceeded full scale within the last 2 seconds.
    pub fn peak_reading(&self) -> (bool, f32, bool) {
        let on = self.limiter.on.load(Ordering::Acquire);
        let holding_db = f32::from_bits(self.limiter.holding_db_bits.load(Ordering::Relaxed));
        let sr = u64::from(self.limiter.sample_rate.load(Ordering::Relaxed).max(8_000));
        let frames = self.limiter.frames_processed.load(Ordering::Relaxed);
        let clipped_at = self.limiter.clipped_at_frame.load(Ordering::Relaxed);
        let clipped_recently = clipped_at > 0 && frames.saturating_sub(clipped_at) < sr * 2;
        (on, if on { holding_db } else { 0.0 }, clipped_recently)
    }

    /// Adds a plug-in from its source, off and at its defaults; its place in the rack. A
    /// plug-in with the id of one already there takes that one's place, and keeps its settings
    /// where the controls still exist.
    ///
    /// # Errors
    /// Says why the plug-in was refused, as [`Plugin::load`] does.
    pub fn add(&mut self, source: &str) -> Result<usize, String> {
        let plugin = Plugin::load(source)?;
        let mut effect = Effect {
            values: plugin.params.iter().map(|p| p.default).collect(),
            plugin,
            on: false,
            error: String::new(),
        };
        let at = if let Some(at) = self
            .effects
            .iter()
            .position(|e| e.plugin.info.id == effect.plugin.info.id)
        {
            let old = &self.effects[at];
            effect.on = old.on;
            for (param, value) in effect.plugin.params.iter().zip(&mut effect.values) {
                if let Some(i) = old.plugin.params.iter().position(|p| p.id == param.id) {
                    *value = old.values[i];
                }
            }
            self.effects[at] = effect;
            at
        } else {
            self.effects.push(effect);
            self.effects.len() - 1
        };
        self.rebuild();
        Ok(at)
    }

    /// Which effects are on, in what order they sit, where their controls stand, and whether
    /// the output peak limiter is on, as text for the next run: a line for each effect, its id,
    /// 1 or 0 for on, and its controls as `id=value`, with tabs between.
    pub fn state(&self) -> String {
        let mut out: String = self
            .effects
            .iter()
            .map(|effect| {
                let values: Vec<String> = effect
                    .plugin
                    .params
                    .iter()
                    .zip(&effect.values)
                    .map(|(param, value)| format!("{}={value}", param.id))
                    .collect();
                format!(
                    "{}\t{}\t{}\n",
                    effect.plugin.info.id,
                    u8::from(effect.on),
                    values.join("\t")
                )
            })
            .collect();
        if self.limiter_on() {
            out.push_str(&format!("{LIMITER_LINE}\t1\n"));
        }
        out
    }

    /// Puts back what [`Rack::state`] gave, for the effects that are in the rack: restores
    /// their chain order, which ones are on, where their controls stand, and the output peak
    /// limiter. A control the text does not name stays where it is, and one the plug-in no
    /// longer has is ignored.
    pub fn restore(&mut self, state: &str) {
        let mut target_pos = 0usize;
        let mut reordered = false;
        for line in state.lines() {
            let mut parts = line.split('\t');
            let (Some(id), Some(on)) = (parts.next(), parts.next()) else {
                continue;
            };
            if id == LIMITER_LINE {
                self.set_limiter_on(on == "1");
                continue;
            }
            let Some(found) = self.effects[target_pos..]
                .iter()
                .position(|e| e.plugin.info.id == id)
                .map(|rel| target_pos + rel)
            else {
                continue;
            };
            if found != target_pos {
                let effect = self.effects.remove(found);
                self.effects.insert(target_pos, effect);
                reordered = true;
            }
            let index = target_pos;
            target_pos += 1;
            for part in parts {
                let Some((param, value)) = part.split_once('=') else {
                    continue;
                };
                let place = self.effects[index]
                    .plugin
                    .params
                    .iter()
                    .position(|p| p.id == param);
                if let (Some(place), Ok(value)) = (place, value.parse::<f32>()) {
                    self.set_value(index, place, value);
                }
            }
            self.send(Command::Settle { effect: index });
            self.set_on(index, on == "1");
        }
        if reordered {
            self.rebuild();
        }
    }

    /// Takes effect `index` out of the rack.
    pub fn remove(&mut self, index: usize) {
        if index < self.effects.len() {
            self.effects.remove(index);
            self.rebuild();
        }
    }

    /// Moves effect `from` to position `to` in the signal chain and rebuilds the audio chain.
    pub fn move_effect(&mut self, from: usize, to: usize) {
        if from < self.effects.len() && to < self.effects.len() && from != to {
            let effect = self.effects.remove(from);
            self.effects.insert(to, effect);
            self.rebuild();
        }
    }

    /// Applies several `(param, value)` updates to effect `index` in one settled step.
    pub fn set_values(&mut self, index: usize, values: &[(usize, f32)]) {
        for &(param, value) in values {
            self.set_value(index, param, value);
        }
        self.send(Command::Settle { effect: index });
    }

    /// Switches effect `index`.
    pub fn set_on(&mut self, index: usize, on: bool) {
        if let Some(effect) = self.effects.get_mut(index) {
            effect.on = on;
            self.send(Command::On { effect: index, on });
        }
    }

    /// Moves control `param` of effect `index` to `value`, held to the control's range; a
    /// choice goes to the nearest of its options.
    pub fn set_value(&mut self, index: usize, param: usize, value: f32) {
        let Some(effect) = self.effects.get_mut(index) else {
            return;
        };
        let Some(spec) = effect.plugin.params.get(param) else {
            return;
        };
        let value = match &spec.kind {
            Kind::Number => value.clamp(spec.min, spec.max),
            Kind::Toggle => f32::from(u8::from(value >= 0.5)),
            Kind::Choice(options) => options
                .iter()
                .map(|o| o.1)
                .min_by(|a, b| (a - value).abs().total_cmp(&(b - value).abs()))
                .unwrap_or(value),
        };
        if !value.is_finite() {
            return;
        }
        effect.values[param] = value;
        self.send(Command::Value {
            effect: index,
            index: param,
            value,
        });
    }

    /// Applies preset `preset` of effect `index`: its values in one step, so nothing sweeps.
    pub fn apply_preset(&mut self, index: usize, preset: usize) {
        let Some(values) = self
            .effects
            .get(index)
            .and_then(|e| e.plugin.presets.get(preset))
            .map(|p| p.values.clone())
        else {
            return;
        };
        for (param, value) in values {
            self.set_value(index, param, value);
        }
        self.send(Command::Settle { effect: index });
    }

    /// Puts every control of effect `index` back at its default, in one step.
    pub fn reset(&mut self, index: usize) {
        let Some(defaults) = self.effects.get(index).map(|e| {
            e.plugin
                .params
                .iter()
                .map(|p| p.default)
                .collect::<Vec<_>>()
        }) else {
            return;
        };
        for (param, value) in defaults.into_iter().enumerate() {
            self.set_value(index, param, value);
        }
        self.send(Command::Settle { effect: index });
    }

    /// Makes the audio thread's end for an output at `sample_rate`, with the rack's effects
    /// built for it. The rack talks to this end from now on.
    pub fn connect(&mut self, sample_rate: u32) -> RackVoice {
        let (commands, incoming) = rtrb::RingBuffer::new(COMMANDS);
        let (done, collected) = rtrb::RingBuffer::new(16);
        self.link = Some(Link {
            commands,
            done: collected,
            sample_rate,
        });
        self.rebuild();
        RackVoice {
            commands: incoming,
            done,
            chain: None,
            limiter: Arc::clone(&self.limiter),
            limiter_gain: 1.0,
            sample_rate: sample_rate.max(8_000),
        }
    }

    /// Frees the chains the audio thread is done with, and catches the audio thread up when
    /// it fell behind.
    pub fn collect(&mut self) {
        if let Some(link) = &mut self.link {
            while link.done.pop().is_ok() {}
            if self.behind && link.commands.slots() > COMMANDS / 2 {
                self.behind = false;
                self.rebuild();
            }
        }
    }

    /// Builds every effect for the stream playing and hands the audio thread the new chain.
    fn rebuild(&mut self) {
        let Some(rate) = self.link.as_ref().map(|l| l.sample_rate) else {
            return;
        };
        let mut stages = Vec::new();
        for (index, effect) in self.effects.iter_mut().enumerate() {
            match effect.plugin.build(rate, 2) {
                Ok(program) => {
                    effect.error.clear();
                    let mut engine = Engine::new(program);
                    for (param, value) in effect.values.iter().enumerate() {
                        engine.set_parameter(param, *value);
                    }
                    engine.settle();
                    stages.push(Stage {
                        effect: index,
                        engine,
                        on: effect.on,
                        mix: if effect.on { 1.0 } else { 0.0 },
                    });
                }
                // left out of this stream; playback goes on
                Err(message) => effect.error = message,
            }
        }
        let fade = 1.0 / (FADE_MS / 1000.0 * rate as f32).max(1.0);
        self.send(Command::Chain(Box::new(Chain { stages, fade })));
    }

    fn send(&mut self, command: Command) {
        if let Some(link) = &mut self.link {
            while link.done.pop().is_ok() {}
            // full only when the output does not run and changes piled up: a chain built
            // later carries where everything stands
            if link.commands.push(command).is_err() {
                self.behind = true;
            }
        }
    }
}

/// Applies the optional stereo-linked -1 dBFS output peak limiter and updates peak telemetry.
fn apply_output_limiter(
    samples: &mut [f32],
    gain: &mut f32,
    sample_rate: u32,
    shared: &LimiterShared,
) {
    let limiter = shared.on.load(Ordering::Relaxed);
    let sr = sample_rate.max(8_000) as f32;
    let release = (-1.0 / (0.060 * sr)).exp();
    let mut min_gain = 1.0f32;
    let mut clipped = false;

    for frame in samples.chunks_exact_mut(2) {
        let peak = frame[0].abs().max(frame[1].abs());
        if limiter {
            let target = if peak > LIMITER_CEILING {
                LIMITER_CEILING / peak
            } else {
                1.0
            };
            if target < *gain {
                *gain = target;
            } else {
                *gain = 1.0 - release * (1.0 - *gain);
            }
            if *gain < min_gain {
                min_gain = *gain;
            }
            frame[0] *= *gain;
            frame[1] *= *gain;
            if frame[0].abs() > 1.0 || frame[1].abs() > 1.0 {
                clipped = true;
                frame[0] = frame[0].clamp(-1.0, 1.0);
                frame[1] = frame[1].clamp(-1.0, 1.0);
            }
        } else {
            *gain = 1.0;
            if peak > 1.0 {
                clipped = true;
            }
        }
    }

    let holding_db = if limiter && min_gain < 0.999 {
        20.0 * min_gain.log10()
    } else {
        0.0
    };
    shared
        .holding_db_bits
        .store(holding_db.to_bits(), Ordering::Relaxed);
    shared
        .sample_rate
        .store(sample_rate.max(8_000), Ordering::Relaxed);
    let now_frame = shared
        .frames_processed
        .fetch_add((samples.len() / 2) as u64, Ordering::Relaxed)
        + (samples.len() / 2) as u64;
    if clipped {
        shared
            .clipped_at_frame
            .store(now_frame.max(1), Ordering::Relaxed);
    }
}
