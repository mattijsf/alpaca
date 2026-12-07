// SPDX-License-Identifier: GPL-3.0-or-later

//! Real-time polyphonic stereo synthesizer and multi-section step sequencer.
//!
//! Renders 16-bit signed little-endian stereo PCM at [`alpaca_sources::SAMPLE_RATE`] (44,100 Hz)
//! on demand through `std::io::Read`, with deterministic seeking from `from_ms`.

use std::f32::consts::TAU;
use std::io::{self, Read};

use alpaca_sources::SAMPLE_RATE;

use crate::songs::{DrumStyle, Section, SongSpec, VoiceKind};

const SR: f32 = SAMPLE_RATE as f32;
const MAX_VOICES: usize = 24;

/// Streaming stereo PCM synthesizer implementing `std::io::Read`.
pub(crate) struct SynthStream {
    spec: &'static SongSpec,
    stereo_fx: bool,
    sample_pos: u64,
    total_samples: u64,
    next_step_sample: u64,
    step_index: u64,
    step_samples_base: f64,
    voices: [Voice; MAX_VOICES],
    drums: DrumEngine,
    delay: PingPongDelay,
    rng: u32,
    lofi_lp: f32,
    fade_in_left: u32,
    pending: [u8; 4],
    pending_len: usize,
    pending_pos: usize,
}

impl SynthStream {
    /// Creates a new stream for `spec`, seeking cleanly to `from_ms`.
    pub(crate) fn new(spec: &'static SongSpec, from_ms: i32, stereo_fx: bool) -> Self {
        let total_samples = ((spec.length_ms().max(1) as u64) * u64::from(SAMPLE_RATE)) / 1000;
        let start_ms = from_ms.max(0) as u64;
        let sample_pos = ((start_ms * u64::from(SAMPLE_RATE)) / 1000).min(total_samples);
        let step_samples_base = (f64::from(SAMPLE_RATE) * 60.0) / (f64::from(spec.bpm) * 4.0);
        let start_step = (sample_pos as f64 / step_samples_base).floor() as u64;
        let next_step_sample = step_start_sample(start_step, step_samples_base, spec.swing);

        // Tempo-synced dotted-eighth (L) and quarter (R) delay times, clamped to 1.2s
        let beat_samples = (SR * 60.0 / spec.bpm).clamp(4_000.0, SR * 1.1) as usize;
        let delay_l = (beat_samples * 3 / 4).max(1_024);
        let delay_r = beat_samples.max(1_536);

        let mut stream = Self {
            spec,
            stereo_fx,
            sample_pos,
            total_samples,
            next_step_sample,
            step_index: start_step,
            step_samples_base,
            voices: [Voice::inactive(); MAX_VOICES],
            drums: DrumEngine::new(spec.drums),
            delay: PingPongDelay::new(delay_l, delay_r, spec.delay_feedback),
            rng: 0x9E37_79B9 ^ (start_step as u32).wrapping_mul(2654435761),
            lofi_lp: 0.0,
            fade_in_left: if sample_pos > 0 { 660 } else { 220 },
            pending: [0; 4],
            pending_len: 0,
            pending_pos: 0,
        };

        // When seeking mid-song, pre-seed the sustained chord pad so music enters immediately.
        if sample_pos > 0 && sample_pos < total_samples {
            stream.seed_chord_at_step(start_step);
            if stream.next_step_sample < sample_pos {
                stream.step_index += 1;
                stream.next_step_sample =
                    step_start_sample(stream.step_index, step_samples_base, spec.swing);
            }
        }
        stream
    }

    fn seed_chord_at_step(&mut self, step: u64) {
        let bar = (step / 16) as usize;
        let section = self.section_at_bar(bar);
        let chord = self.spec.chords[bar % 4];
        let sustain_s = (self.step_samples_base as f32 * 14.0) / SR;
        self.trigger_chord(chord, section, sustain_s, 0.72);
    }

    fn section_at_bar(&self, bar: usize) -> Section {
        let idx = (bar / 4).min(self.spec.structure.len().saturating_sub(1));
        self.spec.structure[idx]
    }

    fn trigger_step(&mut self, step: u64) {
        let bar = (step / 16) as usize;
        let sub = (step % 16) as usize;
        let section = self.section_at_bar(bar);
        let chord = self.spec.chords[bar % 4];
        let step_s = self.step_samples_base as f32 / SR;

        // 1. Chord pad / Rhodes comping on bar downbeat (plus gentle re-strike on beat 3 for Lo-Fi)
        if sub == 0 {
            let amp = match section {
                Section::Intro | Section::Outro => 0.75,
                Section::Bridge => 0.85,
                _ => 0.90,
            };
            self.trigger_chord(chord, section, step_s * 15.5, amp);
        } else if sub == 10 && self.spec.pad_voice == VoiceKind::Rhodes {
            self.trigger_chord(chord, section, step_s * 5.5, 0.48);
        }

        self.trigger_bass(chord, sub, section, step_s);
        self.trigger_arp(chord, sub, section, step_s);
        if sub.is_multiple_of(2) {
            self.trigger_melody(bar, sub, section, step_s);
        }
        self.trigger_drums(bar, sub, section);
    }

    fn trigger_bass(&mut self, chord: [u8; 4], sub: usize, section: Section, step_s: f32) {
        let skip = matches!(section, Section::Outro)
            || (section == Section::Intro && self.spec.drums == DrumStyle::None);
        if skip {
            return;
        }
        let code = self.spec.bass_pattern[sub];
        if code == 0 {
            return;
        }
        let note = resolve_bass_note(chord, code);
        let dur = if self.spec.bass_voice == VoiceKind::Rhodes {
            step_s * 6.0
        } else {
            step_s * 1.85
        };
        let vel = if sub.is_multiple_of(4) { 0.92 } else { 0.74 };
        self.spawn_voice(self.spec.bass_voice, note, vel, dur, 0.0, section);
    }

    fn trigger_arp(&mut self, chord: [u8; 4], sub: usize, section: Section, step_s: f32) {
        let play_arp = match section {
            Section::Intro => matches!(self.spec.drums, DrumStyle::Synthwave | DrumStyle::None),
            Section::Outro => self.spec.drums == DrumStyle::None,
            _ => true,
        };
        if !play_arp {
            return;
        }
        let arp_slot = self.spec.arp_pattern[sub];
        if arp_slot >= 4 {
            return;
        }
        let base_note = chord[arp_slot as usize];
        if base_note == 0 {
            return;
        }
        let octave_lift = if section == Section::ChorusB && sub % 4 == 2 {
            24
        } else {
            12
        };
        let pan = if sub.is_multiple_of(2) { -0.38 } else { 0.38 };
        let vel = if section == Section::Bridge {
            0.45
        } else {
            0.52
        };
        self.spawn_voice(
            self.spec.arp_voice,
            base_note.saturating_add(octave_lift),
            vel,
            step_s * 1.4,
            pan,
            section,
        );
    }

    fn trigger_melody(&mut self, bar: usize, sub: usize, section: Section, step_s: f32) {
        let mel_idx = ((bar % 2) * 8) + (sub / 2);
        let mel_note = match section {
            Section::Verse => self.spec.melody_a[mel_idx],
            Section::Chorus | Section::ChorusB => self.spec.melody_b[mel_idx],
            Section::Bridge => {
                if mel_idx.is_multiple_of(2) {
                    self.spec.melody_a[mel_idx]
                } else {
                    0
                }
            }
            Section::Intro | Section::Outro => 0,
        };
        if mel_note == 0 {
            return;
        }
        let vel = if matches!(section, Section::Chorus | Section::ChorusB) {
            0.88
        } else {
            0.72
        };
        let dur = step_s * 3.4;
        let pan = if section == Section::ChorusB {
            0.14
        } else {
            -0.10
        };
        self.spawn_voice(self.spec.lead_voice, mel_note, vel, dur, pan, section);
        // Add lush lower-octave shimmer during final chorus
        if section == Section::ChorusB && mel_idx.is_multiple_of(4) {
            self.spawn_voice(
                self.spec.pad_voice,
                mel_note.saturating_sub(12),
                0.40,
                dur,
                -0.25,
                section,
            );
        }
    }

    fn trigger_drums(&mut self, bar: usize, sub: usize, section: Section) {
        let play_drums = match section {
            Section::Intro => (bar % 4) >= 2 && self.spec.drums == DrumStyle::Club,
            Section::Bridge | Section::Outro => false,
            Section::Verse | Section::Chorus | Section::ChorusB => true,
        };
        if !play_drums {
            return;
        }
        let k = self.spec.kick[sub];
        let s = self.spec.snare[sub];
        let h = self.spec.hat[sub];
        if k > 0 {
            self.drums.trigger_kick(f32::from(k) / 10.0);
        }
        if s > 0 {
            self.drums.trigger_snare(f32::from(s) / 10.0);
        }
        if h > 0 {
            self.drums.trigger_hat(f32::from(h) / 10.0, h >= 7);
        }
    }

    fn trigger_chord(&mut self, chord: [u8; 4], section: Section, dur_s: f32, amp: f32) {
        let pans = [-0.45f32, -0.15, 0.15, 0.45];
        for (i, &note) in chord.iter().enumerate() {
            if note > 0 {
                self.spawn_voice(
                    self.spec.pad_voice,
                    note,
                    0.34 * amp,
                    dur_s,
                    pans[i],
                    section,
                );
            }
        }
    }

    fn spawn_voice(
        &mut self,
        kind: VoiceKind,
        midi: u8,
        vel: f32,
        dur_s: f32,
        pan: f32,
        section: Section,
    ) {
        let slot = self.find_voice_slot();
        let brightness = match section {
            Section::Intro | Section::Outro => 0.58,
            Section::Bridge => 0.68,
            Section::Verse => 0.82,
            Section::Chorus => 0.95,
            Section::ChorusB => 1.08,
        };
        self.voices[slot] = Voice::start(kind, midi, vel, dur_s, pan, brightness);
    }

    fn find_voice_slot(&self) -> usize {
        if let Some(pos) = self.voices.iter().position(|v| !v.active) {
            return pos;
        }
        // Steal the quietest voice to avoid clicks.
        let mut best = 0;
        let mut min_env = f32::MAX;
        for (i, v) in self.voices.iter().enumerate() {
            if v.env < min_env {
                min_env = v.env;
                best = i;
            }
        }
        best
    }

    fn next_frame(&mut self) -> (i16, i16) {
        while self.sample_pos >= self.next_step_sample {
            self.trigger_step(self.step_index);
            self.step_index += 1;
            self.next_step_sample =
                step_start_sample(self.step_index, self.step_samples_base, self.spec.swing);
        }

        let time_s = self.sample_pos as f32 / SR;
        // Subtle tape wow LFO for Lo-Fi tracks
        let pitch_mod = if self.spec.lofi_dust > 0.0 {
            1.0 + (time_s * TAU * 0.55).sin() * 0.0022 * self.spec.lofi_dust
        } else {
            1.0
        };

        let mut dry_l = 0.0f32;
        let mut dry_r = 0.0f32;
        let mut send_l = 0.0f32;
        let mut send_r = 0.0f32;

        for voice in &mut self.voices {
            if !voice.active {
                continue;
            }
            let (vl, vr, send) = voice.tick(pitch_mod, time_s);
            dry_l += vl;
            dry_r += vr;
            send_l += vl * send;
            send_r += vr * send;
        }

        let (dl, dr) = self.drums.tick(&mut self.rng);
        dry_l += dl;
        dry_r += dr;

        if self.spec.lofi_dust > 0.0 {
            let dust = self.tick_lofi_dust();
            dry_l += dust;
            dry_r += dust * 0.85;
        }

        let (mut out_l, mut out_r) = if self.stereo_fx && self.spec.delay_wet > 0.0 {
            let (wl, wr) = self.delay.tick(send_l, send_r);
            (
                dry_l + wl * self.spec.delay_wet,
                dry_r + wr * self.spec.delay_wet,
            )
        } else {
            (dry_l, dry_r)
        };

        // Smooth fade-in after start/seek and 2-second outro fade
        let mut gain = 0.82f32;
        if self.fade_in_left > 0 {
            let ramp = 1.0 - (self.fade_in_left as f32 / 660.0).min(1.0);
            gain *= ramp;
            self.fade_in_left -= 1;
        }
        let remaining = self.total_samples.saturating_sub(self.sample_pos);
        let fade_out_samples = u64::from(SAMPLE_RATE) * 2;
        if remaining < fade_out_samples {
            gain *= remaining as f32 / fade_out_samples as f32;
        }

        out_l = soft_clip(out_l * gain);
        out_r = soft_clip(out_r * gain);
        self.sample_pos += 1;

        let l16 = (out_l * 31_000.0).clamp(-32_767.0, 32_767.0) as i16;
        let r16 = (out_r * 31_000.0).clamp(-32_767.0, 32_767.0) as i16;
        (l16, r16)
    }

    fn tick_lofi_dust(&mut self) -> f32 {
        let n = next_noise(&mut self.rng);
        // Gentle warm hiss + rare soft vinyl ticks
        self.lofi_lp += 0.14 * (n * 0.008 - self.lofi_lp);
        let crackle = if (self.rng & 0x3FFF) == 1 {
            n * 0.075
        } else {
            0.0
        };
        (self.lofi_lp + crackle) * self.spec.lofi_dust
    }
}

impl Read for SynthStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut written = 0;

        // Flush any leftover bytes from an unaligned previous read.
        while self.pending_pos < self.pending_len && written < buf.len() {
            buf[written] = self.pending[self.pending_pos];
            self.pending_pos += 1;
            written += 1;
        }

        while written < buf.len() && self.sample_pos < self.total_samples {
            let (l, r) = self.next_frame();
            let lb = l.to_le_bytes();
            let rb = r.to_le_bytes();
            let frame = [lb[0], lb[1], rb[0], rb[1]];

            if buf.len() - written >= 4 {
                buf[written..written + 4].copy_from_slice(&frame);
                written += 4;
            } else {
                let take = buf.len() - written;
                buf[written..written + take].copy_from_slice(&frame[..take]);
                written += take;
                self.pending = frame;
                self.pending_pos = take;
                self.pending_len = 4;
            }
        }
        Ok(written)
    }
}

/// Polyphonic synthesizer voice with ADSR envelope and resonant 2-pole SVF low-pass filter.
#[derive(Clone, Copy)]
struct Voice {
    active: bool,
    kind: VoiceKind,
    freq: f32,
    phase_a: f32,
    phase_b: f32,
    vel: f32,
    pan_l: f32,
    pan_r: f32,
    brightness: f32,
    age: u32,
    hold_samples: u32,
    attack_step: f32,
    decay_mul: f32,
    sustain: f32,
    release_mul: f32,
    env: f32,
    releasing: bool,
    lp: f32,
    bp: f32,
    send: f32,
}

impl Voice {
    const fn inactive() -> Self {
        Self {
            active: false,
            kind: VoiceKind::AnalogPad,
            freq: 440.0,
            phase_a: 0.0,
            phase_b: 0.0,
            vel: 0.0,
            pan_l: 0.7,
            pan_r: 0.7,
            brightness: 1.0,
            age: 0,
            hold_samples: 0,
            attack_step: 0.01,
            decay_mul: 0.999,
            sustain: 0.5,
            release_mul: 0.999,
            env: 0.0,
            releasing: false,
            lp: 0.0,
            bp: 0.0,
            send: 0.0,
        }
    }

    fn start(kind: VoiceKind, midi: u8, vel: f32, dur_s: f32, pan: f32, brightness: f32) -> Self {
        let freq = midi_to_hz(midi);
        let hold_samples = (dur_s.max(0.04) * SR) as u32;
        let pan_angle = (pan.clamp(-1.0, 1.0) + 1.0) * 0.25 * std::f32::consts::PI;
        let (attack_s, decay_s, sustain, release_s, send) = match kind {
            VoiceKind::AnalogPad => (0.14, 0.45, 0.72, 0.55, 0.55),
            VoiceKind::AnalogLead => (0.012, 0.22, 0.62, 0.24, 0.65),
            VoiceKind::Rhodes => (0.005, 0.65, 0.28, 0.42, 0.48),
            VoiceKind::Pluck => (0.003, 0.22, 0.06, 0.18, 0.72),
            VoiceKind::SynthBass => (0.005, 0.18, 0.55, 0.10, 0.10),
            VoiceKind::ChipPulse => (0.002, 0.16, 0.55, 0.07, 0.35),
            VoiceKind::ChipTriangle => (0.002, 0.14, 0.70, 0.06, 0.05),
        };
        Self {
            active: true,
            kind,
            freq,
            phase_a: 0.0,
            phase_b: 0.31,
            vel,
            pan_l: pan_angle.cos(),
            pan_r: pan_angle.sin(),
            brightness,
            age: 0,
            hold_samples,
            attack_step: 1.0 / (attack_s * SR).max(1.0),
            decay_mul: (-1.0 / (decay_s * SR).max(1.0)).exp(),
            sustain,
            release_mul: (-1.0 / (release_s * SR).max(1.0)).exp(),
            env: 0.0,
            releasing: false,
            lp: 0.0,
            bp: 0.0,
            send,
        }
    }

    fn tick(&mut self, pitch_mod: f32, time_s: f32) -> (f32, f32, f32) {
        self.advance_envelope();
        if !self.active {
            return (0.0, 0.0, 0.0);
        }

        let f = self.freq * pitch_mod;
        let sample = match self.kind {
            VoiceKind::AnalogPad => self.osc_analog_pad(f, time_s),
            VoiceKind::AnalogLead => self.osc_analog_lead(f, time_s),
            VoiceKind::Rhodes => self.osc_rhodes(f, time_s),
            VoiceKind::Pluck => self.osc_pluck(f),
            VoiceKind::SynthBass => self.osc_synth_bass(f),
            VoiceKind::ChipPulse => self.osc_chip_pulse(f, time_s),
            VoiceKind::ChipTriangle => self.osc_chip_triangle(f),
        };

        let amp = sample * self.env * self.vel;
        (amp * self.pan_l, amp * self.pan_r, self.send)
    }

    fn advance_envelope(&mut self) {
        self.age += 1;
        if self.age >= self.hold_samples {
            self.releasing = true;
        }
        if self.releasing {
            self.env *= self.release_mul;
            if self.env < 0.0005 {
                self.active = false;
            }
        } else if self.age as f32 * self.attack_step < 1.0 {
            self.env = (self.env + self.attack_step).min(1.0);
        } else {
            self.env = self.sustain + (self.env - self.sustain) * self.decay_mul;
        }
    }

    fn svf_lp(&mut self, input: f32, cutoff_hz: f32, damping: f32) -> f32 {
        let f = (2.0 * (std::f32::consts::PI * cutoff_hz / SR).sin()).clamp(0.01, 0.72);
        let q = damping.clamp(0.45, 1.4);
        self.lp += f * self.bp;
        let hp = input - self.lp - q * self.bp;
        self.bp += f * hp;
        self.lp
    }

    fn osc_analog_pad(&mut self, f: f32, time_s: f32) -> f32 {
        self.phase_a = (self.phase_a + (f * 0.9965) / SR).fract();
        self.phase_b = (self.phase_b + (f * 1.0035) / SR).fract();
        let saw_a = 2.0 * self.phase_a - 1.0;
        let saw_b = 2.0 * self.phase_b - 1.0;
        let tri = 4.0 * (self.phase_a - 0.5).abs() - 1.0;
        let raw = (saw_a + saw_b) * 0.34 + tri * 0.32;
        let lfo = 0.5 + 0.5 * (time_s * TAU * 0.22).sin();
        let cutoff = (650.0 + (1_650.0 * self.env + 750.0 * lfo) * self.brightness).min(6_500.0);
        self.svf_lp(raw, cutoff, 0.85) * 0.65
    }

    fn osc_analog_lead(&mut self, f: f32, time_s: f32) -> f32 {
        let vib = 1.0 + (time_s * TAU * 5.2).sin() * 0.004;
        self.phase_a = (self.phase_a + (f * vib * 0.997) / SR).fract();
        self.phase_b = (self.phase_b + (f * vib * 1.003) / SR).fract();
        let raw = (2.0 * self.phase_a - 1.0 + 2.0 * self.phase_b - 1.0) * 0.45;
        let cutoff = (900.0 + 3_400.0 * self.env * self.brightness).min(8_200.0);
        self.svf_lp(raw, cutoff, 0.72) * 0.58
    }

    fn osc_rhodes(&mut self, f: f32, time_s: f32) -> f32 {
        self.phase_a = (self.phase_a + f / SR).fract();
        let p = self.phase_a * TAU;
        let tine_decay = (-((self.age as f32) / (SR * 0.18))).exp();
        let mod_idx = (1.6 * tine_decay + 0.25) * self.brightness;
        let carrier = (p + mod_idx * (p * 2.0).sin()).sin();
        let sparkle = (p * 7.0).sin() * tine_decay * 0.08;
        let trem = 0.88 + 0.12 * (time_s * TAU * 3.2).sin();
        (carrier * 0.72 + sparkle) * trem
    }

    fn osc_pluck(&mut self, f: f32) -> f32 {
        self.phase_a = (self.phase_a + f / SR).fract();
        let p = self.phase_a * TAU;
        let bright = (-((self.age as f32) / (SR * 0.09))).exp();
        let fm = (p + 2.2 * bright * (p * 3.0).sin()).sin();
        let body = p.sin();
        let raw = fm * 0.65 + body * 0.35;
        let cutoff = (900.0 + 5_000.0 * bright * self.brightness).min(9_500.0);
        self.svf_lp(raw, cutoff, 0.95) * 0.62
    }

    fn osc_synth_bass(&mut self, f: f32) -> f32 {
        self.phase_a = (self.phase_a + f / SR).fract();
        let saw = 2.0 * self.phase_a - 1.0;
        let sub = (self.phase_a * TAU).sin();
        let f_env = (-((self.age as f32) / (SR * 0.12))).exp();
        let cutoff = (170.0 + 1_450.0 * f_env * self.brightness).min(3_200.0);
        let filtered = self.svf_lp(saw, cutoff, 0.58);
        filtered * 0.52 + sub * 0.58
    }

    fn osc_chip_pulse(&mut self, f: f32, time_s: f32) -> f32 {
        self.phase_a = (self.phase_a + f / SR).fract();
        let duty = 0.25 + 0.14 * (time_s * TAU * 1.4).sin();
        let sq = if self.phase_a < duty { 0.7 } else { -0.7 };
        self.svf_lp(sq, 6_500.0, 1.0) * 0.42
    }

    fn osc_chip_triangle(&mut self, f: f32) -> f32 {
        self.phase_a = (self.phase_a + f / SR).fract();
        let tri = 4.0 * (self.phase_a - 0.5).abs() - 1.0;
        // 4-bit NES quantization steps
        let stepped = (tri * 7.5).round() / 7.5;
        stepped * 0.68
    }
}

/// Synthesized drum machine tuned per [`DrumStyle`].
struct DrumEngine {
    style: DrumStyle,
    kick_env: f32,
    kick_phase: f32,
    kick_age: f32,
    snare_env: f32,
    snare_phase: f32,
    snare_lp: f32,
    hat_env: f32,
    hat_decay: f32,
    hat_prev: f32,
}

impl DrumEngine {
    const fn new(style: DrumStyle) -> Self {
        Self {
            style,
            kick_env: 0.0,
            kick_phase: 0.0,
            kick_age: 0.0,
            snare_env: 0.0,
            snare_phase: 0.0,
            snare_lp: 0.0,
            hat_env: 0.0,
            hat_decay: 0.995,
            hat_prev: 0.0,
        }
    }

    fn trigger_kick(&mut self, vel: f32) {
        self.kick_env = vel;
        self.kick_phase = 0.0;
        self.kick_age = 0.0;
    }

    fn trigger_snare(&mut self, vel: f32) {
        self.snare_env = vel;
        self.snare_phase = 0.0;
    }

    fn trigger_hat(&mut self, vel: f32, open: bool) {
        self.hat_env = vel;
        let decay_s = match (self.style, open) {
            (DrumStyle::LoFi, false) => 0.025,
            (DrumStyle::LoFi, true) => 0.09,
            (_, false) => 0.032,
            (_, true) => 0.16,
        };
        self.hat_decay = (-1.0 / (decay_s * SR)).exp();
    }

    fn tick(&mut self, rng: &mut u32) -> (f32, f32) {
        if self.style == DrumStyle::None {
            return (0.0, 0.0);
        }
        let mut l = 0.0f32;
        let mut r = 0.0f32;

        // Kick: pitch-swept sine + click
        if self.kick_env > 0.001 {
            let (start_hz, end_hz, decay) = match self.style {
                DrumStyle::Club => (155.0, 44.0, 0.99945),
                DrumStyle::LoFi => (115.0, 48.0, 0.99915),
                DrumStyle::Chiptune => (180.0, 52.0, 0.9989),
                _ => (145.0, 46.0, 0.99935),
            };
            let sweep = (-self.kick_age * 28.0).exp();
            let hz = end_hz + (start_hz - end_hz) * sweep;
            self.kick_phase = (self.kick_phase + hz / SR).fract();
            self.kick_age += 1.0 / SR;
            let body = (self.kick_phase * TAU).sin();
            let click = (-self.kick_age * 240.0).exp() * 0.28;
            let level = match self.style {
                DrumStyle::LoFi => 0.56,
                DrumStyle::Chiptune => 0.52,
                _ => 0.70,
            };
            let k = (body + click) * self.kick_env * level;
            l += k;
            r += k;
            self.kick_env *= decay;
        }

        // Snare / Clap: tonal body + filtered noise
        if self.snare_env > 0.001 {
            let noise = next_noise(rng);
            let tone_hz = match self.style {
                DrumStyle::LoFi => 165.0,
                DrumStyle::Chiptune => 210.0,
                _ => 188.0,
            };
            self.snare_phase = (self.snare_phase + tone_hz / SR).fract();
            let tone = (self.snare_phase * TAU).sin() * 0.42;
            let alpha = if self.style == DrumStyle::LoFi {
                0.20
            } else {
                0.55
            };
            self.snare_lp += alpha * (noise - self.snare_lp);
            let decay = match self.style {
                DrumStyle::Synthwave => 0.9992,
                DrumStyle::LoFi => 0.9988,
                DrumStyle::Chiptune => 0.9986,
                _ => 0.9990,
            };
            let level = if self.style == DrumStyle::LoFi {
                0.34
            } else {
                0.42
            };
            let s = (tone + self.snare_lp * 0.72) * self.snare_env * level;
            l += s * 0.95;
            r += s * 1.05;
            self.snare_env *= decay;
        }

        // Hi-Hat: crisp high-pass noise
        if self.hat_env > 0.001 {
            let noise = next_noise(rng);
            let hp = noise - self.hat_prev;
            self.hat_prev = noise * 0.85;
            let level = match self.style {
                DrumStyle::LoFi => 0.12,
                DrumStyle::Chiptune => 0.14,
                _ => 0.18,
            };
            let h = hp * self.hat_env * level;
            l += h * 0.82;
            r += h * 1.18;
            self.hat_env *= self.hat_decay;
        }

        (l, r)
    }
}

/// Tempo-synced stereo ping-pong delay with warm low-pass feedback damping.
struct PingPongDelay {
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    pos_l: usize,
    pos_r: usize,
    feedback: f32,
    damp_l: f32,
    damp_r: f32,
}

impl PingPongDelay {
    fn new(len_l: usize, len_r: usize, feedback: f32) -> Self {
        Self {
            buf_l: vec![0.0; len_l.max(1)],
            buf_r: vec![0.0; len_r.max(1)],
            pos_l: 0,
            pos_r: 0,
            feedback: feedback.clamp(0.0, 0.70),
            damp_l: 0.0,
            damp_r: 0.0,
        }
    }

    fn tick(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let out_l = self.buf_l[self.pos_l];
        let out_r = self.buf_r[self.pos_r];
        // One-pole low-pass damping keeps repeats warm and spacious
        self.damp_l += 0.34 * (out_l - self.damp_l);
        self.damp_r += 0.34 * (out_r - self.damp_r);
        self.buf_l[self.pos_l] = in_l + self.damp_r * self.feedback;
        self.buf_r[self.pos_r] = in_r + self.damp_l * self.feedback;
        self.pos_l = (self.pos_l + 1) % self.buf_l.len();
        self.pos_r = (self.pos_r + 1) % self.buf_r.len();
        (out_l, out_r)
    }
}

fn step_start_sample(step: u64, step_samples: f64, swing: f32) -> u64 {
    let base = step as f64 * step_samples;
    let swing_offset = if step % 2 == 1 {
        step_samples * f64::from(swing)
    } else {
        0.0
    };
    (base + swing_offset).round() as u64
}

fn resolve_bass_note(chord: [u8; 4], code: u8) -> u8 {
    let root = chord[0];
    match code {
        1 => root.saturating_sub(12),
        2 => root,
        3 => root.saturating_sub(5),
        4 => root.saturating_add(12),
        5 => chord[1].saturating_sub(12),
        _ => root.saturating_sub(12),
    }
}

fn midi_to_hz(midi: u8) -> f32 {
    440.0 * 2.0_f32.powf((f32::from(midi) - 69.0) / 12.0)
}

fn next_noise(state: &mut u32) -> f32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    (x as f32 / u32::MAX as f32) * 2.0 - 1.0
}

fn soft_clip(x: f32) -> f32 {
    // Smooth warm tanh saturator that prevents digital clipping while staying punchy
    (x * 1.15).tanh() * 0.94
}
