// SPDX-License-Identifier: GPL-3.0-or-later

//! Programmatic `.avs` binary preset authoring and the built-in 12-preset [`AlpacaPack`].

mod alpaca_pack;
mod body;
mod builder;
mod pack_components;
mod writer;

pub use alpaca_pack::AlpacaPack;
pub use body::BodyWriter;
pub use builder::AvsAuthor;
pub use writer::AvsWriter;
