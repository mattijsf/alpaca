// SPDX-License-Identifier: GPL-3.0-or-later

//! A key as the app names it.

use winit::event::KeyEvent;
use winit::keyboard::{Key, KeyLocation, ModifiersState, NamedKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;

use crate::present::Edit;

/// Whether `event` is the key that goes on to the next of the app's windows, and if so
/// whether it goes back: Ctrl+Tab as in Winamp, with Shift for back. On a Mac it is the
/// system's Command and backtick, which `present::take_cycle_key` takes before a window
/// sees it.
pub(crate) fn cycles(event: &KeyEvent, held: ModifiersState) -> Option<bool> {
    let tab = event.logical_key == Key::Named(NamedKey::Tab);
    let ctrl_only = held.control_key() && !held.alt_key() && !held.super_key();
    (tab && ctrl_only).then(|| held.shift_key())
}

/// Whether `event` is the standard shortcut to close the focused auxiliary window:
/// Command+W on macOS, Control+W elsewhere.
pub(crate) fn closes(event: &KeyEvent, held: ModifiersState) -> bool {
    let Key::Character(letter) = event.key_without_modifiers() else {
        return false;
    };
    if !letter.eq_ignore_ascii_case("w") {
        return false;
    }
    if cfg!(target_os = "macos") {
        held.super_key() && !held.control_key() && !held.alt_key() && !held.shift_key()
    } else {
        held.control_key() && !held.super_key() && !held.alt_key() && !held.shift_key()
    }
}

/// The name the app knows the key of `event` by (`App::key_in`): the key itself, a letter in
/// lowercase or a word for a key with no letter (`left`, `delete`, `f1`, `num1` for a digit
/// of the number pad), with `ctrl+`, `alt+` and `shift+` before it, in that order, for those
/// held. `None` for a key it has no name for, and for any key with the system key held
/// (Command on a Mac), which is the system's or the menu bar's.
pub(crate) fn name(event: &KeyEvent, held: ModifiersState) -> Option<String> {
    if held.super_key() {
        return None;
    }
    // the key as it is with nothing held: Shift+1 is 1, not what Shift makes of it
    let name = match event.key_without_modifiers() {
        Key::Named(named) => match named {
            NamedKey::ArrowUp => "up".to_string(),
            NamedKey::ArrowDown => "down".into(),
            NamedKey::ArrowLeft => "left".into(),
            NamedKey::ArrowRight => "right".into(),
            NamedKey::Space => "space".into(),
            NamedKey::Backspace | NamedKey::Delete => "delete".into(),
            NamedKey::Enter => "return".into(),
            NamedKey::PageUp => "pageup".into(),
            NamedKey::PageDown => "pagedown".into(),
            NamedKey::Home => "home".into(),
            NamedKey::End => "end".into(),
            NamedKey::Insert => "insert".into(),
            NamedKey::Escape => "escape".into(),
            NamedKey::Tab => "tab".into(),
            NamedKey::F1 => "f1".into(),
            NamedKey::F2 => "f2".into(),
            NamedKey::F3 => "f3".into(),
            NamedKey::F4 => "f4".into(),
            NamedKey::F5 => "f5".into(),
            _ => return None,
        },
        Key::Character(text) => {
            let text = text.to_lowercase();
            let digit = text.len() == 1 && text.as_bytes()[0].is_ascii_digit();
            if digit && event.location == KeyLocation::Numpad {
                format!("num{text}")
            } else {
                text
            }
        }
        _ => return None,
    };
    let mut key = String::new();
    for (down, word) in [
        (held.control_key(), "ctrl+"),
        (held.alt_key(), "alt+"),
        (held.shift_key(), "shift+"),
    ] {
        if down {
            key.push_str(word);
        }
    }
    key.push_str(&name);
    Some(key)
}

/// What `event` types into a field: the letters it makes with the keys held, as the
/// keyboard is laid out. `None` for a key that types nothing, and while a key is held that
/// makes a command of it: the system's, Control without Alt, or (outside macOS, where Option
/// types characters) Alt without Control (Control+Alt together is `AltGr`, which types).
pub(crate) fn typed(event: &KeyEvent, held: ModifiersState) -> Option<String> {
    #[cfg(target_os = "macos")]
    let command = held.super_key() || (held.control_key() && !held.alt_key());
    #[cfg(not(target_os = "macos"))]
    let command = held.super_key() || (held.control_key() ^ held.alt_key());
    let text = event.text.as_ref().filter(|_| !command)?;
    (!text.is_empty() && !text.chars().any(char::is_control)).then(|| text.to_string())
}

/// What `event` asks of a field being typed in, where it is one of the keys for that:
/// Control with X, C, V or A. On a Mac those go with Command, which the menu bar has for
/// the player: `present::take_keys` takes them before it does.
pub(crate) fn edits(event: &KeyEvent, held: ModifiersState) -> Option<Edit> {
    let only_control = held.control_key() && !held.alt_key() && !held.shift_key();
    let Key::Character(letter) = event.key_without_modifiers() else {
        return None;
    };
    match letter.to_lowercase().as_str() {
        _ if !only_control || held.super_key() => None,
        "x" => Some(Edit::Cut),
        "c" => Some(Edit::Copy),
        "v" => Some(Edit::Paste),
        "a" => Some(Edit::All),
        _ => None,
    }
}
