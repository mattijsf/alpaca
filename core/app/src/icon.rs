// SPDX-License-Identifier: GPL-3.0-or-later

//! The app's icon as a picture, for a system that shows one on a window: in the taskbar on
//! Windows, in a desktop's list of windows on Linux. A Mac takes its icon from the app's
//! bundle.

use std::path::Path;

/// The file of the icon among what comes with the app.
const FILE: &str = "icon.png";

/// The icon's pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Icon {
    /// Its width in pixels.
    pub width: u32,
    /// Its height in pixels.
    pub height: u32,
    /// Its pixels row by row from the top, four bytes each: red, green, blue and alpha,
    /// the color not multiplied by the alpha.
    pub rgba: Vec<u8>,
}

/// The app's icon, read from `resources`, the folder of what comes with the app. `None`
/// when the file is not there.
pub fn icon(resources: &Path) -> Option<Icon> {
    let bytes = std::fs::read(resources.join(FILE)).ok()?;
    let picture = alpaca_skin::host::read_picture(&bytes)?;
    let rgba = picture
        .argb
        .iter()
        .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, (p >> 24) as u8])
        .collect();
    Some(Icon {
        width: picture.w.max(0) as u32,
        height: picture.h.max(0) as u32,
        rgba,
    })
}
