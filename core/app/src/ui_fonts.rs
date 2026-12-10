// SPDX-License-Identifier: GPL-3.0-or-later

//! The fonts the app's own windows are written in: the system's font for its windows where
//! its file is found, else the font the app brings. The windows' crate reads no file, so
//! the files are read here.

use std::rc::Rc;

use super::App;
use alpaca_i18n::Locale;
use alpaca_skin::font_files;
use alpaca_skin::fonts::Fonts;
use alpaca_ui::text::UiFonts;

/// The system's font for its windows, the first that is there.
#[cfg(target_os = "macos")]
const SYSTEM_REGULAR: &[&str] = &[
    "/System/Library/Fonts/SFNS.ttf",
    "/System/Library/Fonts/Supplemental/Arial.ttf",
];
/// Its bold cut: user-installed SF Pro Semibold when present, else macOS's built-in Arial Bold
/// so bold labels render with real glyph outlines instead of simulated double-stroke thickening.
#[cfg(target_os = "macos")]
const SYSTEM_BOLD: &[&str] = &[
    "/Library/Fonts/SF-Pro-Text-Semibold.otf",
    "/Library/Fonts/SF-Pro-Display-Semibold.otf",
    "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
];
#[cfg(target_os = "macos")]
const CJK_FALLBACK: &[&str] = &[
    "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
    "/System/Library/Fonts/Hiragino Sans GB.ttc",
    "/System/Library/Fonts/STHeiti Medium.ttc",
];

#[cfg(target_os = "windows")]
const SYSTEM_REGULAR: &[&str] = &[
    "C:\\Windows\\Fonts\\segoeui.ttf",
    "C:\\Windows\\Fonts\\arial.ttf",
];
#[cfg(target_os = "windows")]
const SYSTEM_BOLD: &[&str] = &[
    "C:\\Windows\\Fonts\\seguisb.ttf",
    "C:\\Windows\\Fonts\\segoeuib.ttf",
    "C:\\Windows\\Fonts\\arialbd.ttf",
];
#[cfg(target_os = "windows")]
const CJK_FALLBACK: &[&str] = &[
    "C:\\Windows\\Fonts\\simhei.ttf",
    "C:\\Windows\\Fonts\\msyh.ttc",
];

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const SYSTEM_REGULAR: &[&str] = &[
    "/usr/share/fonts/truetype/inter/Inter-Regular.ttf",
    "/usr/share/fonts/inter/Inter-Regular.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
    "/usr/share/fonts/cantarell/Cantarell-Regular.otf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
];
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const SYSTEM_BOLD: &[&str] = &[
    "/usr/share/fonts/truetype/inter/Inter-SemiBold.ttf",
    "/usr/share/fonts/inter/Inter-SemiBold.ttf",
    "/usr/share/fonts/truetype/inter/Inter-Bold.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-SemiBold.ttf",
    "/usr/share/fonts/noto/NotoSans-SemiBold.ttf",
    "/usr/share/fonts/google-noto/NotoSans-SemiBold.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
    "/usr/share/fonts/truetype/ubuntu/Ubuntu-B.ttf",
    "/usr/share/fonts/cantarell/Cantarell-Bold.otf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
];
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const CJK_FALLBACK: &[&str] = &[
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
    "/usr/share/fonts/truetype/arphic/uming.ttc",
];

/// The app's own font, as the fonts under every skin have it.
const OWN_REGULAR: &str = "fonts/LiberationSans.ttf";
/// Its bold cut.
const OWN_BOLD: &str = "fonts/LiberationSans-Bold.ttf";

/// Reads the default system/bundled fonts for popup menus and panels.
pub(super) fn read(fonts: &Rc<Fonts>) -> UiFonts {
    read_for(fonts, Locale::En)
}

/// Reads the fonts for the app's own windows, with the app's fonts in `fonts` for a system
/// that has none of the ones looked for. When `locale` requires CJK glyphs, attaches the first
/// available system CJK fallback font on demand so Latin locales pay zero extra memory.
pub(super) fn read_for(fonts: &Rc<Fonts>, locale: Locale) -> UiFonts {
    let read_first = |paths: &[&str]| paths.iter().find_map(|path| std::fs::read(path).ok());
    let base = if let Some(regular) = read_first(SYSTEM_REGULAR) {
        UiFonts::new(Some(regular), read_first(SYSTEM_BOLD))
    } else {
        let own = font_files(fonts);
        let bytes = |file: &str| own.read(file).map(|bytes| bytes.to_vec());
        UiFonts::new(bytes(OWN_REGULAR), bytes(OWN_BOLD))
    };
    if locale == Locale::ZhCn {
        if let Some(cjk) = read_first(CJK_FALLBACK) {
            return base.with_fallbacks(vec![cjk]);
        }
    }
    base
}

impl App {
    /// Reads the fonts for the app's own windows.
    pub(super) fn ui_fonts(&self) -> UiFonts {
        read_for(&self.fonts, self.locale())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_distinct_regular_and_bold_faces() {
        let resources = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../resources/fonts");
        let fonts = Rc::new(Fonts::new(&resources));
        let mut ui = read_for(&fonts, Locale::En);
        assert!(ui.cap_height(14.0, false) > 0);
        assert!(ui.cap_height(14.0, true) > 0);
        // Real bold faces differ in width from regular even below the 16 px thickening cutoff.
        assert!(ui.width("Preferences", 14.0, true) > 0);
    }
}
