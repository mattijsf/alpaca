// SPDX-License-Identifier: GPL-3.0-or-later

//! Built-in fallback AVS preset rendered before any user or pack preset is loaded.

use crate::components::AvsComponents;
use crate::preset::{AvsComponent, AvsPreset};

const SIMPLE: i32 = 0x00;
const FADE_OUT: i32 = 0x03;
const BLITTER_FEEDBACK: i32 = 0x04;
const MOVING_PARTICLE: i32 = 0x08;

const LINE_SCOPE_CENTRE: i32 = 0x22;
const ZOOM_DRIFT: i32 = 0x2C;
const ZOOM_KICK: i32 = 0x48;
const FADE_SPEED: i32 = 6;

const PARTICLE_FLAGS: i32 = 0x03;
const PARTICLE_DISTANCE: i32 = 12;
const PARTICLE_SIZE: i32 = 6;
const PARTICLE_BEAT_SIZE: i32 = 16;

const GREEN: i32 = 0x0000_FF66;
const CYAN: i32 = 0x0000_CCFF;
const WHITE: i32 = 0x00FF_FFFF;

/// Evaluator-free fallback AVS preset (`Blitter Feedback` + `FadeOut` + `Simple` +
/// `Moving Particle`).
pub struct AvsIdlePreset;

impl AvsIdlePreset {
    /// Constructs the fallback [`AvsPreset`].
    pub fn preset() -> AvsPreset {
        AvsPreset::new(
            false,
            vec![
                builtin(BLITTER_FEEDBACK, &[ZOOM_DRIFT, ZOOM_KICK, 1, 1]),
                builtin(FADE_OUT, &[FADE_SPEED, 0]),
                builtin(SIMPLE, &[LINE_SCOPE_CENTRE, 2, GREEN, CYAN]),
                builtin(
                    MOVING_PARTICLE,
                    &[
                        PARTICLE_FLAGS,
                        WHITE,
                        PARTICLE_DISTANCE,
                        PARTICLE_SIZE,
                        PARTICLE_BEAT_SIZE,
                        1,
                    ],
                ),
            ],
        )
    }
}

fn builtin(id: i32, words: &[i32]) -> AvsComponent {
    let mut body = Vec::with_capacity(words.len() * 4);
    for &w in words {
        body.extend_from_slice(&w.to_le_bytes());
    }
    let kind = AvsComponents::get(id).expect("idle preset references a known built-in component");
    AvsComponent::Builtin { id, kind, body }
}
