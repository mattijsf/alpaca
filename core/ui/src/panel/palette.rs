// SPDX-License-Identifier: GPL-3.0-or-later

//! The colors a panel draws in, dark and light.

use crate::paint::Color;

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
    /// The line around the panel.
    pub edge: Color,
    /// Its text.
    pub text: Color,
    /// Text that matters less.
    pub dim: Color,
    /// A control's face, and its face with the mouse on it.
    pub control: Color,
    /// The same with the mouse on it.
    pub control_lit: Color,
    /// A slider's track and a switch that is off.
    pub track: Color,
    /// What is on or set: a switch that is on, the part of a slider's track up to its value,
    /// an action's text.
    pub accent: Color,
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
            window: Color::rgb(0x0020_2023),
            side: Color::rgb(0x0018_181b),
            card: Color::rgb(0x002b_2b2f),
            line: Color::rgb(0x00ff_ffff).alpha(20),
            edge: Color::rgb(0x00ff_ffff).alpha(34),
            text: Color::rgb(0x00f4_f4f5),
            dim: Color::rgb(0x00a1_a1aa),
            control: Color::rgb(0x003c_3c42),
            control_lit: Color::rgb(0x004a_4a52),
            track: Color::rgb(0x003f_3f45),
            accent: Color::rgb(0x004f_8ef7),
            knob: Color::rgb(0x00ff_ffff),
            hover: Color::rgb(0x00ff_ffff).alpha(14),
            select: Color::rgb(0x00ff_ffff).alpha(28),
        }
    }

    /// The colors for a system that shows its windows light.
    pub const fn light() -> Palette {
        Palette {
            window: Color::rgb(0x00f5_f5f7),
            side: Color::rgb(0x00ea_eaed),
            card: Color::rgb(0x00ff_ffff),
            line: Color::rgb(0).alpha(24),
            edge: Color::rgb(0).alpha(48),
            text: Color::rgb(0x001d_1d1f),
            dim: Color::rgb(0x006e_6e76),
            control: Color::rgb(0x00f1_f1f3),
            control_lit: Color::rgb(0x00e6_e6ea),
            track: Color::rgb(0x00d9_d9de),
            accent: Color::rgb(0x002f_6fed),
            knob: Color::rgb(0x00ff_ffff),
            hover: Color::rgb(0).alpha(12),
            select: Color::rgb(0).alpha(24),
        }
    }
}
