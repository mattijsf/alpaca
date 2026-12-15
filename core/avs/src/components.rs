// SPDX-License-Identifier: GPL-3.0-or-later

//! AVS built-in component identifiers and legacy APE-to-built-in mappings.
//!
//! IDs are transcribed from `grandchild/AVS-File-Decoder` (MIT) and legacy APE replacements
//! from `vis_avs` `rlib.cpp` `NamedApeToBuiltinTrans` (BSD 3-clause; see `NOTICE.md`).

/// Display metadata for an AVS built-in component: editor name and category (`Render`, `Trans`, `Misc`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AvsComponentType {
    /// Display name shown in AVS's editor and looked up in [`crate::AvsEngine`].
    pub name: &'static str,
    /// Editor group (`"Render"`, `"Trans"`, or `"Misc"`).
    pub group: &'static str,
}

/// Built-in component table and legacy APE replacement table.
pub struct AvsComponents;

impl AvsComponents {
    /// Effect List ID (`0xFFFF_FFFE` read as a signed 32-bit integer).
    pub const EFFECT_LIST: i32 = -2;

    /// Threshold at or above which a component code denotes an APE with a 32-byte name block.
    pub const APE_MIN: i32 = 16_384;

    const BUILTINS: [AvsComponentType; 46] = [
        AvsComponentType {
            name: "Simple",
            group: "Render",
        },
        AvsComponentType {
            name: "Dot Plane",
            group: "Render",
        },
        AvsComponentType {
            name: "Oscilliscope Star",
            group: "Render",
        },
        AvsComponentType {
            name: "FadeOut",
            group: "Trans",
        },
        AvsComponentType {
            name: "Blitter Feedback",
            group: "Misc",
        },
        AvsComponentType {
            name: "OnBeat Clear",
            group: "Render",
        },
        AvsComponentType {
            name: "Blur",
            group: "Trans",
        },
        AvsComponentType {
            name: "Bass Spin",
            group: "Trans",
        },
        AvsComponentType {
            name: "Moving Particle",
            group: "Render",
        },
        AvsComponentType {
            name: "Roto Blitter",
            group: "Trans",
        },
        AvsComponentType {
            name: "SVP",
            group: "Render",
        },
        AvsComponentType {
            name: "Colorfade",
            group: "Trans",
        },
        AvsComponentType {
            name: "Color Clip",
            group: "Trans",
        },
        AvsComponentType {
            name: "Rotating Stars",
            group: "Render",
        },
        AvsComponentType {
            name: "Ring",
            group: "Render",
        },
        AvsComponentType {
            name: "Movement",
            group: "Trans",
        },
        AvsComponentType {
            name: "Scatter",
            group: "Trans",
        },
        AvsComponentType {
            name: "Dot Grid",
            group: "Render",
        },
        AvsComponentType {
            name: "Buffer Save",
            group: "Misc",
        },
        AvsComponentType {
            name: "Dot Fountain",
            group: "Render",
        },
        AvsComponentType {
            name: "Water",
            group: "Trans",
        },
        AvsComponentType {
            name: "Comment",
            group: "Misc",
        },
        AvsComponentType {
            name: "Brightness",
            group: "Trans",
        },
        AvsComponentType {
            name: "Interleave",
            group: "Trans",
        },
        AvsComponentType {
            name: "Grain",
            group: "Trans",
        },
        AvsComponentType {
            name: "Clear Screen",
            group: "Render",
        },
        AvsComponentType {
            name: "Mirror",
            group: "Trans",
        },
        AvsComponentType {
            name: "Starfield",
            group: "Render",
        },
        AvsComponentType {
            name: "Text",
            group: "Render",
        },
        AvsComponentType {
            name: "Bump",
            group: "Trans",
        },
        AvsComponentType {
            name: "Mosaic",
            group: "Trans",
        },
        AvsComponentType {
            name: "Water Bump",
            group: "Trans",
        },
        AvsComponentType {
            name: "AVI",
            group: "Trans",
        },
        AvsComponentType {
            name: "Custom BPM",
            group: "Misc",
        },
        AvsComponentType {
            name: "Picture",
            group: "Render",
        },
        AvsComponentType {
            name: "Dynamic Distance Modifier",
            group: "Trans",
        },
        AvsComponentType {
            name: "Super Scope",
            group: "Render",
        },
        AvsComponentType {
            name: "Invert",
            group: "Trans",
        },
        AvsComponentType {
            name: "Unique Tone",
            group: "Trans",
        },
        AvsComponentType {
            name: "Timescope",
            group: "Render",
        },
        AvsComponentType {
            name: "Set Render Mode",
            group: "Misc",
        },
        AvsComponentType {
            name: "Interferences",
            group: "Trans",
        },
        AvsComponentType {
            name: "Dynamic Shift",
            group: "Trans",
        },
        AvsComponentType {
            name: "Dynamic Movement",
            group: "Trans",
        },
        AvsComponentType {
            name: "Fast Brightness",
            group: "Trans",
        },
        AvsComponentType {
            name: "Color Modifier",
            group: "Trans",
        },
    ];

    const FORMER_APES: [(&'static str, i32); 12] = [
        ("Winamp Brightness APE v1", 22),
        ("Winamp Interleave APE v1", 23),
        ("Winamp Grain APE v1", 24),
        ("Winamp ClearScreen APE v1", 25),
        ("Nullsoft MIRROR v1", 26),
        ("Winamp Starfield v1", 27),
        ("Winamp Text v1", 28),
        ("Winamp Bump v1", 29),
        ("Winamp Mosaic v1", 30),
        ("Winamp AVIAPE v1", 32),
        ("Nullsoft Picture Rendering v1", 34),
        ("Winamp Interf APE v1", 41),
    ];

    /// Looks up a built-in component by its integer ID (`0..=45`).
    pub fn get(id: i32) -> Option<AvsComponentType> {
        usize::try_from(id)
            .ok()
            .and_then(|idx| Self::BUILTINS.get(idx).copied())
    }

    /// Returns the built-in ID that replaced `ape_name` when Nullsoft folded twelve early APEs
    /// into built-ins (`rlib.cpp` `NamedApeToBuiltinTrans`).
    pub fn replacing(ape_name: &str) -> Option<i32> {
        Self::FORMER_APES
            .iter()
            .find_map(|&(name, id)| (name == ape_name).then_some(id))
    }

    /// Range of all valid built-in IDs (`0..46`).
    pub fn ids() -> std::ops::Range<i32> {
        0..(Self::BUILTINS.len() as i32)
    }
}
