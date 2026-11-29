// SPDX-License-Identifier: GPL-3.0-or-later

//! Alpaca's effects.
//!
//! - [`graph`] is the engine: a graph of built-in primitives, checked, compiled to a program
//!   and run over the samples. It needs nothing but the standard library and builds for every
//!   system, the browser included.
//! - With the feature `lua`, which is on unless switched off: [`lua`] reads a plug-in, a Lua
//!   file that describes such a graph; [`rack`] is the chain of effects the player's audio
//!   passes through; [`describe`] spells the rack out for a window of controls.
//!
//! No Lua runs while audio plays: a plug-in builds its graph once, and the engine runs the
//! compiled program.
//!
//! This crate depends on no other crate of Alpaca. It opens no file, starts no thread and
//! has no audio device: who uses it hands it a plug-in's text and the samples.

#![warn(missing_docs)]
#![forbid(unsafe_code)]

#[cfg(feature = "lua")]
pub mod describe;
pub mod graph;
#[cfg(feature = "lua")]
pub mod lua;
#[cfg(feature = "lua")]
pub mod rack;
