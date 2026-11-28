// SPDX-License-Identifier: GPL-3.0-or-later

//! What differs from system to system: showing a window's pixels, the screens, the cursor's
//! place, popup menus and messages. Each system's module has the same names.
//!
//! The core draws one pixel for each layout pixel, `0xAARRGGBB` with the color multiplied by
//! the alpha. A window shows them `zoom` times as large, with nearest pixels ([`scale`]).

#[cfg(windows)]
// the one module that calls the system's C functions
#[allow(unsafe_code)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;

#[cfg(not(windows))]
mod other;
#[cfg(not(windows))]
pub use self::other::*;

/// A part of a window's pixels: left, top, width, height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Copies the part `part` of `src`, `w` pixels a row, into `dst`, which is `zoom` times as
/// wide and as high, each pixel a square of `zoom` by `zoom`.
pub fn scale(src: &[u32], w: i32, dst: &mut [u32], zoom: i32, part: Part) {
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
    use super::{scale, Part};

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
}
