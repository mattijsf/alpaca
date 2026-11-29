// SPDX-License-Identifier: GPL-3.0-or-later

//! A song at one sample rate for a device at another: for the systems whose output does not
//! convert by itself.
//!
//! A windowed-sinc converter: every frame put out is a weighted sum of the source frames
//! around its place in time. The weights are a low-pass filter that ends at half the lower
//! of the two rates, so nothing above it folds back into what is heard, and it is flat up
//! to 20 kHz between 44.1 and 48 kHz. For each place between two source frames a frame
//! put out can fall on there is one row of weights, made when the converter is: 160 rows
//! from 44.1 to 48 kHz, where every 160th frame falls on the same place again.
//!
//! The place is counted in whole numbers, so the pitch and the time stay exact however long
//! a song is. Nothing is allocated after [`Resampler::new`].

use std::f64::consts::PI;

/// Source frames a frame put out is made of, when the device's rate is the higher one. A
/// lower device rate takes more, by as much as the rates differ.
const TAPS: usize = 128;
/// The most source frames a frame put out is made of.
const MOST_TAPS: usize = 768;
/// The most places between two source frames there is a row of weights for. Two rates
/// that need more, which none of the usual ones do, get the nearest row.
const MOST_ROWS: usize = 1024;
/// How far under the loudest the filter keeps what it does not let through, in dB.
const DEPTH: f64 = 90.0;
/// Source frames kept beyond those a frame put out is made of.
const HELD: usize = 4096;

/// Converts stereo frames from one rate to another, a block at a time.
pub struct Resampler {
    /// The weights, a row for each place: left's and right's in turn, so a row lies over
    /// the source frames as they are kept.
    weights: Vec<f32>,
    /// Samples in a row: twice the frames a frame put out is made of.
    row: usize,
    /// Rows in `weights`.
    rows: usize,
    /// Whole source frames to go on for each frame put out.
    step: usize,
    /// What is left of a step, in parts of `whole`.
    part: u32,
    /// The parts a source frame has.
    whole: u32,
    /// Where between two source frames the next frame put out lies, in parts.
    at: u32,
    /// Source frames, left and right in turn; those from `from` to `held` are still used.
    buffer: Vec<f32>,
    from: usize,
    held: usize,
}

impl Resampler {
    /// A converter from `from` frames a second to `to`.
    pub fn new(from: u32, to: u32) -> Resampler {
        let (from, to) = (from.max(1), to.max(1));
        let shared = shared(from, to);
        let (per, whole) = (from / shared, to / shared);
        // a lower rate out: the filter ends lower, and takes as many more frames
        let ratio = (f64::from(to) / f64::from(from)).min(1.0);
        let taps = ((TAPS as f64 / ratio).ceil() as usize).next_multiple_of(4);
        let taps = taps.min(MOST_TAPS);
        let rows = (whole as usize).min(MOST_ROWS);
        // a frame put out lies between the two middle frames of those it is made of: the
        // song's first frame is there for the first one, with silence before it
        let held = (taps / 2 - 1) * 2;
        Resampler {
            weights: weights(taps, rows, ratio),
            row: taps * 2,
            rows,
            step: (per / whole) as usize,
            part: per % whole,
            whole,
            at: 0,
            buffer: vec![0.0; (taps + HELD) * 2],
            from: 0,
            held,
        }
    }

    /// Fills `out` (left and right in turn, at the rate converted to), asking `fill` for
    /// source frames at the rate converted from as it needs them.
    pub fn run(&mut self, out: &mut [f32], fill: &mut dyn FnMut(&mut [f32])) {
        let frames = out.len() / 2;
        for (done, frame) in out.chunks_exact_mut(2).enumerate() {
            if self.from + self.row > self.held {
                self.take(frames - done, fill);
            }
            let row = if self.rows == self.whole as usize {
                self.at as usize
            } else {
                (u64::from(self.at) * self.rows as u64 / u64::from(self.whole)) as usize
            };
            let weights = &self.weights[row * self.row..][..self.row];
            let heard = &self.buffer[self.from..][..self.row];
            // eight sums side by side, which the compiler turns into wide instructions:
            // one sum in a fixed order it may not
            let mut sums = [0f32; 8];
            for (weights, heard) in weights.chunks_exact(8).zip(heard.chunks_exact(8)) {
                for ((sum, weight), sample) in sums.iter_mut().zip(weights).zip(heard) {
                    *sum += weight * sample;
                }
            }
            frame[0] = sums[0] + sums[2] + sums[4] + sums[6];
            frame[1] = sums[1] + sums[3] + sums[5] + sums[7];
            self.at += self.part;
            let mut step = self.step;
            if self.at >= self.whole {
                self.at -= self.whole;
                step += 1;
            }
            self.from += step * 2;
        }
    }

    /// Moves the source frames still used to the start and asks `fill` for more: what
    /// `frames` more frames out need, or as many as fit.
    fn take(&mut self, frames: usize, fill: &mut dyn FnMut(&mut [f32])) {
        // a step longer than a row (a rate out hundreds of times under the song's) goes
        // past frames that were never asked for: they are asked for and left
        let mut past = self.from.saturating_sub(self.held);
        self.from -= past;
        while past > 0 {
            let some = past.min(self.buffer.len());
            fill(&mut self.buffer[..some]);
            past -= some;
        }
        self.buffer.copy_within(self.from..self.held, 0);
        self.held -= self.from;
        self.from = 0;
        // how far the last of these frames lies from the first, in source frames
        let each = self.step as u64 * u64::from(self.whole) + u64::from(self.part);
        let far = (u64::from(self.at) + (frames as u64 - 1) * each) / u64::from(self.whole);
        let wanted = (self.row + far as usize * 2).saturating_sub(self.held);
        let wanted = wanted.min(self.buffer.len() - self.held);
        fill(&mut self.buffer[self.held..self.held + wanted]);
        self.held += wanted;
    }
}

/// The largest number both divide by.
fn shared(a: u32, b: u32) -> u32 {
    if b == 0 {
        a
    } else {
        shared(b, a % b)
    }
}

/// The filter, a row of `taps` weights (each twice, for left and right) for each of
/// `rows` places between two source frames. `ratio` is the rate out over the rate in when
/// that is under one, else one: the filter ends at that part of half the source's rate.
fn weights(taps: usize, rows: usize, ratio: f64) -> Vec<f32> {
    // a Kaiser window: its shape for the depth asked, and with it how wide the slope
    // between what passes and what does not is, which is put wholly under the end
    let shape = 0.1102 * (DEPTH - 8.7);
    let slope = (DEPTH - 7.95) / (2.285 * 2.0 * PI * taps as f64);
    let end = (0.5 * ratio - slope / 2.0).max(0.05 * ratio);
    let middle = (taps / 2 - 1) as f64;
    let half = taps as f64 / 2.0;
    let mut weights = Vec::with_capacity(rows * taps * 2);
    let mut row = vec![0f64; taps];
    for place in 0..rows {
        let between = place as f64 / rows as f64;
        for (tap, weight) in row.iter_mut().enumerate() {
            let away = tap as f64 - middle - between;
            let edge = (away / half).clamp(-1.0, 1.0);
            let window = bessel(shape * (1.0 - edge * edge).sqrt());
            let turn = 2.0 * PI * end * away;
            let sinc = if turn.abs() < 1e-9 {
                1.0
            } else {
                turn.sin() / turn
            };
            *weight = 2.0 * end * sinc * window;
        }
        // every row lets a steady level through as it is
        let sum: f64 = row.iter().sum();
        for weight in &row {
            let weight = (weight / sum) as f32;
            weights.extend([weight, weight]);
        }
    }
    weights
}

/// The modified Bessel function of the first kind, order zero, by its series.
fn bessel(x: f64) -> f64 {
    let quarter = x * x / 4.0;
    let (mut sum, mut term) = (1.0, 1.0);
    for n in 1..64 {
        term *= quarter / f64::from(n * n);
        sum += term;
        if term < sum * 1e-17 {
            break;
        }
    }
    sum
}
