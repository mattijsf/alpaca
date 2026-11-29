// SPDX-License-Identifier: GPL-3.0-or-later

//! Looking at the app with nobody at the screen: every window written as a picture, and
//! what a stretch of a run cost.

use std::path::Path;

use super::App;

impl App {
    /// Writes every window the shell shows into `folder` as `window-<n>-<id>.png`, bottom
    /// first, the skin's and the app's own, and `windows.txt`: a line for the skin, its
    /// size and the desktop point its layout counts from, and one for each window with its
    /// place in the order, its id, its frame on the desktop in points and its size in
    /// pixels. Gives the lines. For `--dump`.
    ///
    /// # Errors
    /// Says which file or folder could not be written, and why.
    pub fn dump(&self, folder: &Path) -> Result<Vec<String>, String> {
        let wrong = |error: &dyn std::fmt::Display| format!("{}: {error}", folder.display());
        std::fs::create_dir_all(folder).map_err(|e| wrong(&e))?;
        let (ox, oy) = self.origin();
        let skin = format!("skin {} zoom {}", self.skin_name(), self.zoom());
        let mut lines = vec![format!("{skin} origin {ox},{oy}")];
        for (n, view) in self.windows().iter().enumerate() {
            let file = folder.join(format!("window-{n}-{}.png", view.id));
            alpaca_skin::host::write_png(&file, view.w, view.h, view.pixels)
                .map_err(|e| wrong(&e))?;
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
