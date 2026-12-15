// SPDX-License-Identifier: GPL-3.0-or-later

//! Cross-platform Winamp Advanced Visualization Studio (`.avs`) preset parser, software
//! framebuffer engine, and ns-eel2 scripting host (`projectm-eval`).
//!
//! `alpaca-avs` is completely self-contained and window/GPU-independent: it accepts mono PCM
//! samples (`-1.0..=1.0`), parses binary `.avs` presets, evaluates ns-eel2 scripts inside isolated
//! per-component [`Eel`] contexts, and renders opaque `0xAARRGGBB` pixel frames ready for desktop
//! and mobile display surfaces.
//!
//! # Example
//!
//! ```
//! use alpaca_avs::{AvsAudio, AvsBeat, AvsEngine, AvsIdlePreset, OPAQUE};
//!
//! let mut engine = AvsEngine::new(64, 48);
//! engine.load(&AvsIdlePreset::preset());
//! assert!(engine.unimplemented().is_empty());
//!
//! let mut audio = AvsAudio::new();
//! let mut beat = AvsBeat::new();
//! audio.feed(&[0.5; 576]);
//! let _bins = audio.capture();
//! let is_beat = beat.update(audio.captured_waveform());
//! let frame = engine.render(&audio.frame(is_beat));
//! assert!(frame.pixels().iter().any(|&px| px != OPAQUE));
//! ```

#![warn(missing_docs)]
#![deny(unsafe_code)]

pub mod audio;
pub mod author;
pub mod beat;
pub mod blend;
pub mod buffers;
pub mod builtins;
pub mod check;
pub mod components;
pub mod draw;
pub mod eel;
pub(crate) mod fields;
pub mod frame;
pub mod idle;
pub mod images;
pub mod parser;
pub mod playlist;
pub mod preset;
pub mod reader;
pub mod renderer;
pub(crate) mod rng;
pub mod text;
pub mod trans;

mod engine;

pub use audio::{AvsAudio, AvsAudioChannel, AvsAudioFrame, AvsAudioSource, AVS_SAMPLES};
pub use author::{AlpacaPack, AvsAuthor, AvsWriter, BodyWriter};
pub use beat::AvsBeat;
pub use blend::{AvsBlend, AvsBlendMode};
pub use buffers::{AvsBuffers, BUFFER_COUNT};
pub use check::{AvsOutline, AvsOutlinePart, AvsPresetCheck, PresetGaps, MAX_PRESET_BYTES};
pub use components::{AvsComponentType, AvsComponents};
pub use draw::{AvsDraw, LineStyle};
pub use eel::{Eel, EelCode, EelScope, EelVar};
pub use engine::AvsEngine;
pub use frame::{AvsFrame, OPAQUE};
pub use idle::AvsIdlePreset;
pub use images::{AvsImage, AvsImages, NoAvsImages};
pub use parser::AvsParser;
pub use playlist::AvsPlaylist;
pub use preset::{AvsComponent, AvsEffectListConfig, AvsFormatError, AvsPreset};
pub use reader::BodyReader;
pub use renderer::{AvsComponentRenderer, AvsRenderState, SavedRenderState};
pub use text::{AvsFont, AvsTextMask, AvsTextPainter, NoAvsTextPainter};
pub use trans::{AvsTrans, AvsTransMode, AvsTransSettings};
