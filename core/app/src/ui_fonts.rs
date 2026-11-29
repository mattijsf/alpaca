// SPDX-License-Identifier: GPL-3.0-or-later

//! The fonts the app's own windows are written in: the system's font for its windows where
//! its file is found, else the font the app brings. The windows' crate reads no file, so
//! the files are read here.

use std::rc::Rc;

use super::App;
use alpaca_skin::font_files;
use alpaca_skin::fonts::Fonts;
use alpaca_ui::text::UiFonts;

/// The system's font for its windows, the first that is there.
#[cfg(target_os = "macos")]
const SYSTEM_REGULAR: &[&str] = &["/System/Library/Fonts/SFNS.ttf"];
/// Its bold cut. Where there is none the regular letters are thickened.
#[cfg(target_os = "macos")]
const SYSTEM_BOLD: &[&str] = &[];
#[cfg(target_os = "windows")]
const SYSTEM_REGULAR: &[&str] = &["C:\\Windows\\Fonts\\segoeui.ttf"];
#[cfg(target_os = "windows")]
const SYSTEM_BOLD: &[&str] = &["C:\\Windows\\Fonts\\seguisb.ttf"];
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const SYSTEM_REGULAR: &[&str] = &[
    "/usr/share/fonts/truetype/inter/Inter-Regular.ttf",
    "/usr/share/fonts/inter/Inter-Regular.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
];
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const SYSTEM_BOLD: &[&str] = &[
    "/usr/share/fonts/truetype/inter/Inter-SemiBold.ttf",
    "/usr/share/fonts/inter/Inter-SemiBold.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-SemiBold.ttf",
    "/usr/share/fonts/noto/NotoSans-SemiBold.ttf",
    "/usr/share/fonts/google-noto/NotoSans-SemiBold.ttf",
];

/// The app's own font, as the fonts under every skin have it.
const OWN_REGULAR: &str = "fonts/LiberationSans.ttf";
/// Its bold cut.
const OWN_BOLD: &str = "fonts/LiberationSans-Bold.ttf";

/// Reads the fonts for the app's own windows, with the app's fonts in `fonts` for a system
/// that has none of the ones looked for. The app's bold cut goes with the app's font only:
/// a system font with no bold file has its regular letters thickened.
pub(super) fn read(fonts: &Rc<Fonts>) -> UiFonts {
    let read = |paths: &[&str]| paths.iter().find_map(|path| std::fs::read(path).ok());
    if let Some(regular) = read(SYSTEM_REGULAR) {
        return UiFonts::new(Some(regular), read(SYSTEM_BOLD));
    }
    let own = font_files(fonts);
    let bytes = |file: &str| own.read(file).map(|bytes| bytes.to_vec());
    UiFonts::new(bytes(OWN_REGULAR), bytes(OWN_BOLD))
}

impl App {
    /// Reads the fonts for the app's own windows.
    pub(super) fn ui_fonts(&self) -> UiFonts {
        read(&self.fonts)
    }
}
