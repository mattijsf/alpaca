// SPDX-License-Identifier: GPL-3.0-or-later

//! A key as the app names it.

use winit::keyboard::{Key, ModifiersState, NamedKey};

/// The name the app knows `key` by (`App::key_in`), with `shift+` before the keys that move
/// the playlist's selection while Shift is held; `None` for a key it has no name for, and for
/// any key with Control, Alt or the system key held, which are the system's.
pub fn name(key: &Key, held: ModifiersState) -> Option<String> {
    if held.control_key() || held.alt_key() || held.super_key() {
        return None;
    }
    let name = match key {
        Key::Named(named) => match named {
            NamedKey::ArrowUp => "up",
            NamedKey::ArrowDown => "down",
            NamedKey::ArrowLeft => "left",
            NamedKey::ArrowRight => "right",
            NamedKey::Space => "space",
            NamedKey::Backspace | NamedKey::Delete => "delete",
            NamedKey::Enter => "return",
            NamedKey::PageUp => "pageup",
            NamedKey::PageDown => "pagedown",
            NamedKey::Home => "home",
            NamedKey::End => "end",
            _ => return None,
        }
        .to_string(),
        Key::Character(text) => text.to_lowercase(),
        _ => return None,
    };
    let moves = matches!(
        name.as_str(),
        "up" | "down" | "pageup" | "pagedown" | "home" | "end"
    );
    Some(if moves && held.shift_key() {
        format!("shift+{name}")
    } else {
        name
    })
}
