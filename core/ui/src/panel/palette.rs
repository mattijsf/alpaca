// SPDX-License-Identifier: GPL-3.0-or-later

//! The colors a panel draws in, dark and light, derived from `design/tokens.json`.

use crate::paint::Color;
use crate::tokens;

/// The colors a panel draws in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// The background of the page shown.
    pub window: Color,
    /// The background of the list of pages.
    pub side: Color,
    /// The background of a group of rows.
    pub card: Color,
    /// The lines between rows and around controls.
    pub line: Color,
    /// The line around the panel and cards.
    pub edge: Color,
    /// Its text.
    pub text: Color,
    /// Text that matters less.
    pub dim: Color,
    /// A control's face.
    pub control: Color,
    /// The same with the mouse on it.
    pub control_lit: Color,
    /// A slider's track and a switch that is off.
    pub track: Color,
    /// What is on or set: a switch that is on, the part of a slider's track up to its value,
    /// an action's text.
    pub accent: Color,
    /// Soft tint of `accent` for active selection pills and preset chips.
    pub accent_soft: Color,
    /// Foreground text/icons over `accent` fills.
    pub on_accent: Color,
    /// Destructive action and clipping indicator color.
    pub danger: Color,
    /// The knob of a switch and of a slider.
    pub knob: Color,
    /// Laid over what the mouse is on.
    pub hover: Color,
    /// Laid over the page shown in the list, and over what is pressed.
    pub select: Color,
}

impl Default for Palette {
    fn default() -> Palette {
        Palette::dark()
    }
}

impl Palette {
    /// The colors for a system that shows its windows dark.
    pub const fn dark() -> Palette {
        Palette {
            window: Color::rgb(tokens::dark::WINDOW),
            side: Color::rgb(0x0014_1518),
            card: Color::rgb(tokens::dark::CARD),
            line: Color::rgb(tokens::dark::EDGE).alpha(140),
            edge: Color::rgb(tokens::dark::EDGE),
            text: Color::rgb(tokens::dark::TEXT),
            dim: Color::rgb(tokens::dark::DIM),
            control: Color::rgb(tokens::dark::CONTROL),
            control_lit: Color::rgb(tokens::dark::CONTROL_LIT),
            track: Color::rgb(0x0034_3844),
            accent: Color::rgb(tokens::dark::ACCENT),
            accent_soft: Color::rgb(tokens::dark::ACCENT_SOFT),
            on_accent: Color::rgb(tokens::dark::ON_ACCENT),
            danger: Color::rgb(0x00EF_4444),
            knob: Color::rgb(0x00FF_FFFF),
            hover: Color::rgb(0x00FF_FFFF).alpha(14),
            select: Color::rgb(0x00FF_FFFF).alpha(28),
        }
    }

    /// The colors for a system that shows its windows light.
    pub const fn light() -> Palette {
        Palette {
            window: Color::rgb(tokens::light::WINDOW),
            side: Color::rgb(0x00EE_F0F4),
            card: Color::rgb(tokens::light::CARD),
            line: Color::rgb(tokens::light::EDGE).alpha(160),
            edge: Color::rgb(tokens::light::EDGE),
            text: Color::rgb(tokens::light::TEXT),
            dim: Color::rgb(tokens::light::DIM),
            control: Color::rgb(tokens::light::CONTROL),
            control_lit: Color::rgb(tokens::light::CONTROL_LIT),
            track: Color::rgb(0x00D5_DAE3),
            accent: Color::rgb(tokens::light::ACCENT),
            accent_soft: Color::rgb(tokens::light::ACCENT_SOFT),
            on_accent: Color::rgb(tokens::light::ON_ACCENT),
            danger: Color::rgb(0x00DC_2626),
            knob: Color::rgb(0x00FF_FFFF),
            hover: Color::rgb(0).alpha(12),
            select: Color::rgb(0).alpha(24),
        }
    }
}
