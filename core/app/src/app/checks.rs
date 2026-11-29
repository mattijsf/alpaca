// SPDX-License-Identifier: GPL-3.0-or-later

//! Looking at the app with nobody at the screen: every window written as a picture.

use std::path::Path;

use super::App;

impl App {
    /// Writes every window the shell shows into `folder` as `window-<n>-<id>.png`, bottom
    /// first, the skin's and the app's own, and `windows.txt` with a line for the skin and
    /// its size and one for each window: its place in the order, its id, its frame on the
    /// desktop in points and its size in pixels. Gives the lines. For `--dump`.
    pub fn dump(&self, folder: &Path) -> Result<Vec<String>, String> {
        let wrong = |error: &dyn std::fmt::Display| format!("{}: {error}", folder.display());
        std::fs::create_dir_all(folder).map_err(|e| wrong(&e))?;
        let mut lines = vec![format!("skin {} zoom {}", self.skin_name(), self.zoom())];
        for (n, view) in self.windows().iter().enumerate() {
            let mut picture = image::RgbaImage::new(view.w.max(0) as u32, view.h.max(0) as u32);
            for (pixel, out) in view.pixels.iter().zip(picture.pixels_mut()) {
                // the color is multiplied by the alpha in the window, and not in a PNG
                let a = pixel >> 24;
                let plain = |shift: u32| {
                    let c = (pixel >> shift) & 0xff;
                    (c * 255).checked_div(a).unwrap_or(0).min(255) as u8
                };
                *out = image::Rgba([plain(16), plain(8), plain(0), a as u8]);
            }
            let file = folder.join(format!("window-{n}-{}.png", view.id));
            picture.save(&file).map_err(|e| wrong(&e))?;
            let f = view.frame;
            lines.push(format!(
                "window {n} id {} frame {},{} {}x{} pixels {}x{}",
                view.id, f.x, f.y, f.w, f.h, view.w, view.h
            ));
        }
        std::fs::write(folder.join("windows.txt"), lines.join("\n") + "\n")
            .map_err(|e| wrong(&e))?;
        Ok(lines)
    }
}
