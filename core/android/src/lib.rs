// SPDX-License-Identifier: GPL-3.0-or-later

//! The core for Android: `libalpaca_android.so`, a JNI library the Kotlin app asks. Its
//! surface is the static native methods of `nl.mattix.alpaca.core.shared.Native` (the index)
//! and `ScreenNative` (the window), which the Kotlin classes of the app's `:core:shared`
//! module wrap; nothing else on the Kotlin side names them.
//!
//! It has the Media Library's index ([`alpaca_library`]): opened, brought up to date with
//! what the phone lists, and asked for the rows a window shows ([`index`]); and the
//! library's window the desktop shows, laid out for a phone ([`screen`]): its pixels for
//! a view to show, the view's touches and keys, and the covers the view reads for it
//! ([`covers`]).
//!
//! A question and its answer cross the boundary once each, as a packed buffer (`packed.rs`):
//! a call per field of a track would cost more than the question. What the app is asked
//! back, a page of a catalog's tracks during a scan, crosses the same way.
//!
//! This crate is the boundary: an index is a handle the Kotlin side holds as a `long`, and
//! reading it back is what Rust marks unsafe. Nothing else here is. The modules below
//! [`index`] know nothing of JNI and are tested as plain Rust.

#![warn(missing_docs)]

mod asked;
pub mod covers;
pub mod index;
mod packed;
pub mod screen;
pub mod sources;
