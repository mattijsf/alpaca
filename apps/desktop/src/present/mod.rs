// SPDX-License-Identifier: GPL-3.0-or-later

//! What differs from system to system: showing a window's pixels, the screens, the cursor's
//! place, menus and messages, and whether winit counts the desktop in points or in pixels.
//! Each system's module has the same names.
//!
//! The core draws one pixel for each layout pixel, `0xAARRGGBB` with the color multiplied by
//! the alpha. A window shows them `zoom` times as large, with nearest pixels: the Mac's
//! window server scales a layer, the others copy each pixel as a square ([`scale`]).

#[cfg(windows)]
// the one module that calls the system's C functions
#[allow(unsafe_code)]
mod windows;
#[cfg(windows)]
#[allow(unsafe_code)]
mod windows_ipc;
#[cfg(windows)]
pub(crate) use self::windows::*;

#[cfg(target_os = "macos")]
// AppKit and the surfaces are the system's C and Objective-C
#[allow(unsafe_code)]
mod mac;
#[cfg(target_os = "macos")]
pub(crate) use self::mac::*;

#[cfg(not(any(windows, target_os = "macos")))]
mod other;
#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) use self::other::*;

mod media;
pub(crate) use self::media::{media_window, take_media_keys, tell_now_playing};

// getrusage and GetProcessTimes are the system's C functions
#[cfg_attr(any(windows, target_os = "macos"), allow(unsafe_code))]
mod usage;
pub(crate) use self::usage::usage;

/// What a key asks of a field being typed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Edit {
    /// Take the selected text out, onto the clipboard.
    Cut,
    /// Put the selected text on the clipboard.
    Copy,
    /// Put the clipboard's text in.
    Paste,
    /// Select all of the text.
    All,
}

/// A key as a menu shows it beside its item, from how the app spells it: `ctrl+shift+k` is
/// "Ctrl+Shift+K", `num1` "Num. 1", `return` "Enter".
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn key_label(key: &str) -> String {
    let parts: Vec<String> = key
        .split('+')
        .map(|part| match part {
            "ctrl" => "Ctrl".to_string(),
            "alt" => "Alt".into(),
            "shift" => "Shift".into(),
            "return" => "Enter".into(),
            digit if digit.len() == 4 && digit.starts_with("num") => {
                format!("Num. {}", &digit[3..])
            }
            // a word with its first letter large, a letter large
            other => {
                let mut letters = other.chars();
                letters.next().map_or(String::new(), |first| {
                    first.to_uppercase().chain(letters).collect()
                })
            }
        })
        .collect();
    parts.join("+")
}

/// Tells the listener something went wrong.
pub(crate) fn message(text: &str) {
    info(text, "");
}

/// Where on the desktop what was just dropped on a window fell: where the mouse is.
pub(crate) fn drop_point() -> Option<(i32, i32)> {
    cursor()
}

/// Detects the active OS locale tag, respecting `ALPACA_LANG`, `LC_ALL`, `LC_MESSAGES`,
/// and `LANG` overrides before querying the native desktop platform.
pub(crate) fn system_locale() -> Option<String> {
    for var in ["ALPACA_LANG", "LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = std::env::var(var) {
            let trimmed = val.trim();
            if !trimmed.is_empty() && trimmed != "C" && trimmed != "POSIX" {
                return Some(trimmed.to_string());
            }
        }
    }
    platform_locale()
}

/// Defaults shared by Windows and Linux (where the desktop counts in pixels and the menu bar
/// and key monitor belong to macOS).
#[cfg(not(target_os = "macos"))]
mod non_mac {
    use alpaca_app::MenuItem;
    use winit::dpi::{PhysicalPosition, PhysicalSize, Position, Size};
    use winit::window::Window;

    use super::{info, Edit, Handle, Surface};

    /// A place on the desktop as winit takes it: in pixels here.
    pub(crate) fn position(x: i32, y: i32) -> Position {
        PhysicalPosition::new(x, y).into()
    }

    /// The pixels a point of the desktop is, on a screen that shows everything `scale` times as
    /// large: a point here is a pixel.
    pub(crate) fn density(_scale: f64) -> f64 {
        1.0
    }

    /// A size on the desktop as winit takes it: in pixels here.
    pub(crate) fn size(w: i32, h: i32) -> Size {
        PhysicalSize::new(w.max(1) as u32, h.max(1) as u32).into()
    }

    /// What is set before the app starts: nothing here.
    pub(crate) fn prepare() {}

    /// The menu bar: this system has none for the player, whose menus are popups.
    pub(crate) fn menu_bar(_items: &[MenuItem], _picked: Box<dyn Fn(i32)>) {}

    /// Lets `other` go from the group around `main` before it moves: nothing to do here, where
    /// the system moves no window along with another.
    pub(crate) fn let_go(_main: Handle, _other: Handle) {}

    /// Shows a window that only shows, as a tooltip does: the keys stay where they are (it was
    /// made not to take them), and the mouse goes to what is under it.
    pub(crate) fn show_passive(window: &Window) {
        let _ = window.set_cursor_hittest(false);
        window.set_visible(true);
    }

    /// What a window OpenGL draws in needs before its first frame: nothing here.
    pub(crate) fn plain_pixels(_window: &Window) {}

    /// The size OpenGL draws at in `window`, in pixels.
    pub(crate) fn gl_size(window: &Window) -> (u32, u32) {
        let size = window.inner_size();
        (size.width, size.height)
    }

    /// The system keeps no key from a window here: Ctrl+Tab and the keys that edit a field are
    /// read from the keys a window gets.
    pub(crate) fn take_keys(_cycle: Box<dyn Fn(bool)>, _edit: Box<dyn Fn(Edit)>) {}

    /// Says whether the window the keys go to has a field being typed in: nothing to do here.
    pub(crate) fn typing(_on: bool) {}

    /// Takes the app's windows out of sight: the main window is minimized, and what it owns
    /// goes with it.
    pub(crate) fn hide(main: &Window) {
        main.set_minimized(true);
    }

    /// Shows who made the app.
    pub(crate) fn about() {
        info("Alpaca", concat!("Version ", env!("CARGO_PKG_VERSION")));
    }

    impl Surface {
        /// The system's default shadow behavior for frameless/layered windows.
        #[allow(clippy::unused_self)]
        pub(crate) fn set_shadow(&mut self, _shadow: bool) {}
    }
}
#[cfg(not(target_os = "macos"))]
pub(crate) use self::non_mac::*;

/// Defaults shared by macOS and Windows (where X11/XWayland window hints, custom popup menu
/// themes, and async WM resize/staging workarounds are not used).
#[cfg(any(windows, target_os = "macos"))]
mod non_x11 {
    use alpaca_app::Area;
    use winit::dpi::Position;
    use winit::window::WindowAttributes;

    use super::{position, Surface};

    /// Whether the app is running on an X11/`XWayland` server.
    pub(crate) fn x11() -> bool {
        false
    }

    /// What a window that shows the app's pixels is made with: nothing more here.
    pub(crate) fn clear(attributes: WindowAttributes) -> WindowAttributes {
        attributes
    }

    /// What a window that only shows, as a tooltip does, is made with: nothing more here.
    pub(crate) fn passive(attributes: WindowAttributes) -> WindowAttributes {
        attributes
    }

    /// Secondary skin window hint: nothing extra here.
    pub(crate) fn utility(attributes: WindowAttributes) -> WindowAttributes {
        attributes
    }

    /// Where an OpenGL overlay window goes: `frame` on the desktop.
    pub(crate) fn over_place(frame: Area, _inside: (i32, i32)) -> Position {
        position(frame.x, frame.y)
    }

    /// Says what the app's own menus look like: nothing here, where the system draws the menus.
    pub(crate) fn look(_resources: &std::path::Path, _scale: f64, _dark: bool) {}

    impl Surface {
        /// Re-presents after a resize; nothing beyond [`Surface::update`] is needed here.
        pub(crate) fn resized(&self, frame: Area, opacity: i32) {
            self.update(frame, opacity);
        }

        /// No-op here, where windows draw synchronously before showing.
        #[allow(clippy::unused_self)]
        pub(crate) fn hide_until_painted(&mut self) {}

        /// No-op here, where windows draw synchronously before showing.
        #[allow(clippy::unused_self)]
        pub(crate) fn reveal_painted(&mut self, _opacity: i32) {}

        /// No-op here, where moves and resizes apply synchronously.
        #[allow(clippy::unused_self)]
        pub(crate) fn re_place(&mut self, _frame: Area) {}

        /// No-op here, where external WM clamping is not used.
        #[allow(clippy::unused_self)]
        pub(crate) fn note_moved(&mut self, _x: i32, _y: i32) {}
    }
}
#[cfg(any(windows, target_os = "macos"))]
pub(crate) use self::non_x11::*;

/// Defaults shared by macOS and Linux (where OpenGL overlays pass clicks through like passive
/// windows and owner windows are linked after creation rather than in `WindowAttributes`).
#[cfg(not(windows))]
mod non_windows {
    use winit::window::{Window, WindowAttributes};

    use super::{show_passive, Handle};

    /// Shows a window OpenGL draws in over one of the skin's: without the keys, and the mouse
    /// goes to the skin's window under it.
    pub(crate) fn show_over(window: &Window) {
        show_passive(window);
    }

    /// Links a new window to `owner` at creation time: not used here.
    pub(crate) fn owned_by(
        attributes: WindowAttributes,
        _owner: Option<Handle>,
    ) -> WindowAttributes {
        attributes
    }
}
#[cfg(not(windows))]
pub(crate) use self::non_windows::*;

/// Opens `file` with whatever the system opens it with.
pub(crate) fn open(file: &std::path::Path) {
    run(OPEN, file);
}

/// Shows `file` in its folder.
#[cfg(any(windows, target_os = "macos"))]
pub(crate) fn reveal(file: &std::path::Path) {
    run(REVEAL, file);
}

/// Starts the system's program `how` names, with `file` after what goes before it.
fn run(how: (&str, &[&str]), file: &std::path::Path) {
    let started = std::process::Command::new(how.0)
        .args(how.1)
        .arg(file)
        .spawn();
    if let Err(error) = started {
        eprintln!("alpaca: {}: {error}", how.0);
    }
}

/// A part of a window's pixels: left, top, width, height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Part {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Part {
    /// The smallest part that holds this one and `other`.
    pub(crate) fn union(self, other: Part) -> Part {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        let right = (self.x + self.w).max(other.x + other.w);
        let bottom = (self.y + self.h).max(other.y + other.h);
        Part {
            x,
            y,
            w: right - x,
            h: bottom - y,
        }
    }

    /// The part of this one inside a picture of `w` by `h`.
    pub(crate) fn within(self, w: i32, h: i32) -> Part {
        let (x, y) = (self.x.clamp(0, w), self.y.clamp(0, h));
        let right = (self.x + self.w).clamp(x, w);
        let bottom = (self.y + self.h).clamp(y, h);
        Part {
            x,
            y,
            w: right - x,
            h: bottom - y,
        }
    }
}

/// The stretches of a row of pixels that are not clear, each by its first pixel and the
/// one after its last.
#[cfg_attr(any(windows, target_os = "macos"), allow(dead_code))]
pub(crate) fn solid_runs(row: &[u32]) -> Vec<(i32, i32)> {
    let mut runs = Vec::new();
    let mut from = None;
    for (x, pixel) in row.iter().enumerate() {
        match (pixel >> 24 != 0, from) {
            (true, None) => from = Some(x as i32),
            (false, Some(start)) => {
                runs.push((start, x as i32));
                from = None;
            }
            _ => {}
        }
    }
    if let Some(start) = from {
        runs.push((start, row.len() as i32));
    }
    runs
}

/// The solid part of a picture as boxes, from the solid stretches of each of its rows
/// ([`solid_runs`]): rows one under the other with the same stretches share their boxes.
/// The boxes are `zoom` times as large as the picture's pixels.
#[cfg_attr(any(windows, target_os = "macos"), allow(dead_code))]
pub(crate) fn solid_boxes(rows: &[Vec<(i32, i32)>], zoom: i32) -> Vec<Part> {
    let mut boxes = Vec::new();
    let mut top = 0;
    while top < rows.len() {
        let same = rows[top..]
            .iter()
            .take_while(|row| **row == rows[top])
            .count();
        for (from, to) in &rows[top] {
            boxes.push(Part {
                x: from * zoom,
                y: top as i32 * zoom,
                w: (to - from) * zoom,
                h: same as i32 * zoom,
            });
        }
        top += same;
    }
    boxes
}

/// Whether the place `at` on the desktop is on a window at `frame`.
pub(crate) fn holds(frame: alpaca_app::Area, at: (i32, i32)) -> bool {
    at.0 >= frame.x && at.0 < frame.x + frame.w && at.1 >= frame.y && at.1 < frame.y + frame.h
}

/// Copies the part `part` of `src`, `w` pixels a row, into `dst`, which is `zoom` times as
/// wide and as high, each pixel a square of `zoom` by `zoom`.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn scale(src: &[u32], w: i32, dst: &mut [u32], zoom: i32, part: Part) {
    let (w, z) = (w as usize, zoom.max(1) as usize);
    let stride = w * z;
    let (x0, x1) = (part.x.max(0) as usize, (part.x + part.w).max(0) as usize);
    let (y0, y1) = (part.y.max(0) as usize, (part.y + part.h).max(0) as usize);
    let x1 = x1.min(w);
    for y in y0..y1 {
        let Some(row) = src.get(y * w + x0..y * w + x1) else {
            break;
        };
        let first = y * z * stride;
        let Some(line) = dst.get_mut(first + x0 * z..first + x1 * z) else {
            break;
        };
        if z == 1 {
            line.copy_from_slice(row);
        } else {
            for (pixel, out) in row.iter().zip(line.chunks_exact_mut(z)) {
                out.fill(*pixel);
            }
        }
        // the other rows of the square are the same
        for copy in 1..z {
            let to = first + copy * stride;
            if to + x1 * z > dst.len() {
                break;
            }
            dst.copy_within(first + x0 * z..first + x1 * z, to + x0 * z);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{holds, scale, solid_boxes, solid_runs, Part};
    use alpaca_app::Area;

    #[test]
    fn a_place_is_on_a_window_inside_its_frame_only() {
        let frame = Area::new(100, 50, 275, 116);
        assert!(holds(frame, (100, 50)) && holds(frame, (374, 165)));
        assert!(!holds(frame, (99, 50)) && !holds(frame, (375, 100)) && !holds(frame, (200, 166)));
    }

    #[test]
    fn pixels_become_squares_only_where_they_changed() {
        let src = [1, 2, 3, 4, 5, 6];
        let mut dst = vec![0; 6 * 4];
        scale(
            &src,
            3,
            &mut dst,
            2,
            Part {
                x: 0,
                y: 0,
                w: 3,
                h: 2,
            },
        );
        assert_eq!(
            dst,
            [
                1, 1, 2, 2, 3, 3, //
                1, 1, 2, 2, 3, 3, //
                4, 4, 5, 5, 6, 6, //
                4, 4, 5, 5, 6, 6,
            ]
        );
        let mut part = vec![0; 6 * 4];
        scale(
            &src,
            3,
            &mut part,
            2,
            Part {
                x: 1,
                y: 1,
                w: 1,
                h: 1,
            },
        );
        assert_eq!(part.iter().filter(|p| **p == 5).count(), 4);
        assert_eq!(part.iter().filter(|p| **p != 0).count(), 4);
        // a part past the edges is cut to the window
        let mut one = vec![0; 6];
        scale(
            &src,
            3,
            &mut one,
            1,
            Part {
                x: 2,
                y: 1,
                w: 9,
                h: 9,
            },
        );
        assert_eq!(one, [0, 0, 0, 0, 0, 6]);
    }

    #[test]
    fn the_solid_part_of_a_picture_is_a_few_boxes() {
        let (o, x) = (0u32, 0xff00_0000u32);
        assert_eq!(solid_runs(&[o, x, x, o, 0x0100_0000, o]), [(1, 3), (4, 5)]);
        assert_eq!(solid_runs(&[x, x]), [(0, 2)]);
        assert!(solid_runs(&[o, o]).is_empty());

        // a picture of four by four with a notch out of its top right corner
        let picture = [[x, x, o, o], [x, x, o, o], [x, x, x, x], [o, o, o, o]];
        let rows: Vec<Vec<(i32, i32)>> = picture.iter().map(|row| solid_runs(row)).collect();
        let part = |x, y, w, h| Part { x, y, w, h };
        assert_eq!(solid_boxes(&rows, 1), [part(0, 0, 2, 2), part(0, 2, 4, 1)]);
        assert_eq!(solid_boxes(&rows, 2), [part(0, 0, 4, 4), part(0, 4, 8, 2)]);
        assert!(solid_boxes(&[], 1).is_empty());
    }

    #[test]
    fn keys_read_as_a_menu_shows_them() {
        use super::key_label;
        assert_eq!(key_label("ctrl+shift+k"), "Ctrl+Shift+K");
        assert_eq!(key_label("l"), "L");
        assert_eq!(key_label("num1"), "Num. 1");
        assert_eq!(key_label("alt+f4"), "Alt+F4");
        assert_eq!(key_label("left"), "Left");
        assert_eq!(key_label("return"), "Enter");
        assert_eq!(key_label("ctrl+delete"), "Ctrl+Delete");
    }

    #[test]
    fn parts_join_and_stay_inside_the_picture() {
        let part = |x, y, w, h| Part { x, y, w, h };
        assert_eq!(part(2, 3, 4, 1).union(part(0, 3, 1, 5)), part(0, 3, 6, 5));
        assert_eq!(part(-2, 5, 10, 10).within(6, 8), part(0, 5, 6, 3));
        assert_eq!(part(9, 9, 2, 2).within(6, 8), part(6, 8, 0, 0));
    }
}
