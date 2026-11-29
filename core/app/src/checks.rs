// SPDX-License-Identifier: GPL-3.0-or-later

//! Looking at the app with nobody at the screen: every window written as a picture, and
//! what a stretch of a run cost.

use std::path::Path;

use walkit::draw::Rect;

use super::App;

/// A picture a shell drew itself, for [`App::dump`]: `w` by `h`, `0xAARRGGBB` from the top
/// row down.
#[derive(Debug, Clone, Copy)]
pub struct Picture<'a> {
    /// How wide, in pixels.
    pub w: i32,
    /// How high, in pixels.
    pub h: i32,
    /// The pixels, a row after the other.
    pub pixels: &'a [u32],
}

/// `picture` over the part `rect` of a window's `pixels`, `w` a row, stretched to that part
/// with nearest pixels.
fn pasted(pixels: &[u32], w: i32, picture: Picture, rect: Rect) -> Vec<u32> {
    let mut out = pixels.to_vec();
    let h = pixels.len() as i32 / w.max(1);
    for y in rect.top.max(0)..(rect.top + rect.height).min(h) {
        let from_y = (y - rect.top) * picture.h / rect.height.max(1);
        for x in rect.left.max(0)..(rect.left + rect.width).min(w) {
            let from_x = (x - rect.left) * picture.w / rect.width.max(1);
            if let Some(pixel) = picture.pixels.get((from_y * picture.w + from_x) as usize) {
                out[(y * w + x) as usize] = *pixel;
            }
        }
    }
    out
}

/// The line `--bench` prints for Milkdrop: the `frames` it drew in `seconds`, and the
/// `spent` seconds of the shell's thread they took.
///
/// ```
/// let line = alpaca_app::milkdrop_line(300, 0.9, 10.0);
/// assert_eq!(line, "Milkdrop: 30.0 frames/s, 3.00 ms of the main thread a frame");
/// ```
pub fn milkdrop_line(frames: u64, spent: f64, seconds: f64) -> String {
    let frames = frames as f64;
    format!(
        "Milkdrop: {:.1} frames/s, {:.2} ms of the main thread a frame",
        frames / seconds.max(0.001),
        spent / frames.max(1.0) * 1000.0
    )
}

impl App {
    /// Writes every window the shell shows into `folder` as `window-<n>-<id>.png`, bottom
    /// first, the skin's and the app's own, and `windows.txt`: a line for the skin, its
    /// size and the desktop point its layout counts from, and one for each window with its
    /// place in the order, its id, its frame on the desktop in points and its size in
    /// pixels. Gives the lines. For `--dump`.
    ///
    /// `visualizer` is a frame of Milkdrop, which the shell draws: it is written as
    /// `visualizer.png`, and into the skin's window where the visualizer shows in the skin,
    /// with a line that says in which window and where.
    ///
    /// # Errors
    /// Says which file or folder could not be written, and why.
    pub fn dump(&self, folder: &Path, visualizer: Option<Picture>) -> Result<Vec<String>, String> {
        let wrong = |error: &dyn std::fmt::Display| format!("{}: {error}", folder.display());
        std::fs::create_dir_all(folder).map_err(|e| wrong(&e))?;
        let (ox, oy) = self.origin();
        let skin = format!("skin {} zoom {}", self.skin_name(), self.zoom());
        let mut lines = vec![format!("{skin} origin {ox},{oy}")];
        for (n, view) in self.windows().iter().enumerate() {
            let file = folder.join(format!("window-{n}-{}.png", view.id));
            let in_skin = self.vis_area().filter(|(window, _)| *window == view.id);
            let with_visualizer = visualizer.zip(in_skin).map(|(picture, (_, rect))| {
                let Rect {
                    left,
                    top,
                    width,
                    height,
                } = rect;
                lines.push(format!(
                    "visualizer in window {} at {left},{top} {width}x{height}",
                    view.id
                ));
                pasted(view.pixels, view.w, picture, rect)
            });
            let pixels = with_visualizer.as_deref().unwrap_or(view.pixels);
            alpaca_skin::host::write_png(&file, view.w, view.h, pixels).map_err(|e| wrong(&e))?;
            let f = view.frame;
            lines.push(format!(
                "window {n} id {} frame {},{} {}x{} pixels {}x{}",
                view.id, f.x, f.y, f.w, f.h, view.w, view.h
            ));
        }
        if let Some(picture) = visualizer {
            let file = folder.join("visualizer.png");
            alpaca_skin::host::write_png(&file, picture.w, picture.h, picture.pixels)
                .map_err(|e| wrong(&e))?;
        }
        std::fs::write(folder.join("windows.txt"), lines.join("\n") + "\n")
            .map_err(|e| wrong(&e))?;
        Ok(lines)
    }
}

/// What a run has cost up to a moment. `--bench` prints what lies between two of them
/// ([`App::bench_line`]).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Cost {
    /// Seconds of processor time in the app's code, as the system counts them.
    pub user: f64,
    /// Seconds of processor time in the system for the app.
    pub system: f64,
    drawing: alpaca_skin::Stats,
    underruns: u64,
}

/// What a shell knows of a run as a whole, for [`App::bench_line`].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Run {
    /// The memory the process has when the stretch ends, in bytes.
    pub memory_bytes: u64,
    /// Milliseconds from the process starting to the first window showing.
    pub first_window_ms: f64,
    /// Of those, the milliseconds the skin, the playlist and the first drawing took.
    pub start_ms: f64,
}

impl App {
    /// What the run has cost so far: the processor time the shell read from the system,
    /// in seconds, with the app's count of its steps and drawings.
    pub fn cost(&self, user: f64, system: f64) -> Cost {
        Cost {
            user,
            system,
            drawing: self
                .skin
                .as_ref()
                .map(|skin| skin.stats())
                .unwrap_or_default(),
            underruns: self.player.borrow().underruns(),
        }
    }

    /// The line `--bench` prints for the `seconds` between `from` and `to`: the share of a
    /// core the app took, its steps and drawings a second, what the engine and the drawing
    /// took of each second, the memory at its end and how long the start took.
    pub fn bench_line(&self, from: Cost, to: Cost, seconds: f64, run: Run) -> String {
        let seconds = seconds.max(0.001);
        let share = |spent: f64| spent / seconds * 100.0;
        let (user, system) = (to.user - from.user, to.system - from.system);
        let steps = to.drawing.steps.saturating_sub(from.drawing.steps) as f64;
        let drawn = to
            .drawing
            .windows_drawn
            .saturating_sub(from.drawing.windows_drawn) as f64;
        let engine = to
            .drawing
            .engine_nanos
            .saturating_sub(from.drawing.engine_nanos) as f64;
        let draw = to
            .drawing
            .draw_nanos
            .saturating_sub(from.drawing.draw_nanos) as f64;
        let a_window = if drawn > 0.0 { draw / drawn / 1e3 } else { 0.0 };
        format!(
            "{} zoom {}, {seconds:.0} s: {:.1}% of a core ({:.1}% own code, {:.1}% system); \
             {:.1} steps/s, {:.1} windows drawn/s; engine {:.2} ms/s, drawing {:.2} ms/s \
             ({a_window:.0} us a window); memory {:.0} MB; {} songs, {} underruns; \
             first window {:.0} ms after the start, of which the skin, the playlist and the \
             first drawing took {:.0} ms",
            self.skin_name(),
            self.zoom(),
            share(user + system),
            share(user),
            share(system),
            steps / seconds,
            drawn / seconds,
            engine / seconds / 1e6,
            draw / seconds / 1e6,
            run.memory_bytes as f64 / 1_048_576.0,
            self.player.borrow().entries().len(),
            to.underruns.saturating_sub(from.underruns),
            run.first_window_ms,
            run.start_ms,
        )
    }
}
