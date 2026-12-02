// SPDX-License-Identifier: GPL-3.0-or-later

//! The colors an album with no cover shows instead, picked from its name: the same name gives
//! the same colors on every system and in every run, and names that differ mostly differ in
//! hue. They are soft, a little darker or lighter than the window, so a list of albums with
//! no covers stays calm.

use crate::paint::Color;

/// The two colors of what stands for a cover of `name`, the lighter first, for a window in
/// dark colors or in light ones.
pub fn of(name: &str, dark: bool) -> (Color, Color) {
    // FNV-1a over the name as it is written, without case
    let mut hash: u32 = 0x811c_9dc5;
    for byte in name.trim().to_lowercase().bytes() {
        hash = (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193);
    }
    // mixed once more, so names that differ only at their end differ all over
    hash ^= hash >> 16;
    hash = hash.wrapping_mul(0x85eb_ca6b);
    hash ^= hash >> 13;
    hash = hash.wrapping_mul(0xc2b2_ae35);
    hash ^= hash >> 16;
    let hue = (hash % 360) as f32;
    // the second color a little further round, so the two blend into one another
    let turn = 24.0 + (hash >> 16 & 0x0f) as f32;
    if dark {
        (hsv(hue, 0.42, 0.46), hsv(hue + turn, 0.52, 0.27))
    } else {
        (hsv(hue, 0.26, 0.93), hsv(hue + turn, 0.36, 0.78))
    }
}

/// Whether a window of `back` is in dark colors.
pub fn dark(back: Color) -> bool {
    let channel = |shift: u32| ((back.0 >> shift) & 0xff) as f32;
    // the light the eye sees in it, roughly
    0.299 * channel(16) + 0.587 * channel(8) + 0.114 * channel(0) < 128.0
}

/// The opaque color of `hue` (degrees), `saturation` and `value` (0..1).
fn hsv(hue: f32, saturation: f32, value: f32) -> Color {
    let hue = hue.rem_euclid(360.0) / 60.0;
    let chroma = value * saturation;
    let x = chroma * (1.0 - (hue % 2.0 - 1.0).abs());
    let (r, g, b) = match hue as u32 {
        0 => (chroma, x, 0.0),
        1 => (x, chroma, 0.0),
        2 => (0.0, chroma, x),
        3 => (0.0, x, chroma),
        4 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let m = value - chroma;
    let byte = |c: f32| ((c + m) * 255.0).round().clamp(0.0, 255.0) as u32;
    Color::rgb(byte(r) << 16 | byte(g) << 8 | byte(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_has_the_same_colors_whatever_its_case_and_others_mostly_others() {
        assert_eq!(
            of("Night Fire Shadow", true),
            of(" night fire shadow", true)
        );
        let names = [
            "Merlin",
            "Download",
            "Music",
            "WhatsApp Audio",
            "Stone Rain Glass",
        ];
        let mut firsts: Vec<u32> = names.iter().map(|name| of(name, true).0 .0).collect();
        firsts.dedup();
        assert_eq!(firsts.len(), names.len());
        assert_ne!(of("Merlin", true), of("Merlin", false));
    }

    #[test]
    fn the_colors_are_soft_and_as_dark_or_light_as_the_window() {
        for name in ["a", "Merlin", "Sun Fire Summer", "Zzz"] {
            let (lighter, darker) = of(name, true);
            assert!(dark(lighter) && dark(darker), "{name}: on a dark window");
            let (lighter, darker) = of(name, false);
            assert!(!dark(lighter) && !dark(darker), "{name}: on a light one");
        }
        assert_eq!(hsv(0.0, 1.0, 1.0), Color::rgb(0x00ff_0000));
    }
}
