// SPDX-License-Identifier: GPL-3.0-or-later

//! Milkdrop: libprojectM drawing presets to what plays, in a window with OpenGL.
//!
//! Which presets there are, which one shows and where is the app's. This is the engine and
//! the window it draws in. The window is the Milkdrop window or one over the skin's place for the
//! visualizer; the shell says which, and feeds each frame the samples heard since the last.

// libprojectM is C, loaded when the visualizer first shows
#[allow(unsafe_code)]
mod engine;
// a context and a surface are made from a window's raw handle (OpenGL on Windows/Linux, Metal on macOS)
#[cfg(not(target_os = "macos"))]
#[allow(unsafe_code)]
mod canvas;
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod metal;

use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowAttributes};

#[cfg(not(target_os = "macos"))]
use canvas::Canvas;
use engine::Engine;
pub(crate) use engine::Library;
#[cfg(target_os = "macos")]
use metal::Canvas;

/// The engine, drawing in a window.
pub(crate) struct Milkdrop {
    // the engine goes first, while its context is still there
    engine: Engine,
    canvas: Canvas,
    /// Frames drawn so far and the time they took on the event loop, for `--bench`.
    frames: u64,
    spent: Duration,
}

impl Milkdrop {
    /// Opens a window with `attributes` and starts the engine in it.
    ///
    /// # Errors
    /// Says why Milkdrop cannot show on this system.
    pub(crate) fn open(
        library: &Rc<Library>,
        event_loop: &ActiveEventLoop,
        attributes: WindowAttributes,
    ) -> Result<Milkdrop, String> {
        #[cfg(target_os = "macos")]
        let canvas = Canvas::open(library, event_loop, attributes)?;
        #[cfg(not(target_os = "macos"))]
        let canvas = Canvas::open(event_loop, attributes)?;
        let engine = Engine::new(library).ok_or("the Milkdrop engine did not start")?;
        let milkdrop = Milkdrop {
            engine,
            canvas,
            frames: 0,
            spent: Duration::ZERO,
        };
        milkdrop.resized();
        Ok(milkdrop)
    }

    /// Moves Milkdrop into a new window with `attributes`; the one it was in closes.
    ///
    /// # Errors
    /// Says why the window did not open; Milkdrop then stays where it was.
    pub(crate) fn move_to(
        &mut self,
        event_loop: &ActiveEventLoop,
        attributes: WindowAttributes,
    ) -> Result<(), String> {
        self.canvas.reopen(event_loop, attributes)?;
        self.resized();
        Ok(())
    }

    /// The window it shows in.
    pub(crate) fn window(&self) -> &Rc<Window> {
        self.canvas.window()
    }

    /// The window has another size: the picture fills it.
    pub(crate) fn resized(&self) {
        #[cfg(not(target_os = "macos"))]
        self.canvas.make_current();
        let (width, height) = self.canvas.fit();
        self.engine.set_size(width, height);
    }

    /// The frames a second it is drawn at, and the grid a preset warps the picture on.
    pub(crate) fn set_pace(&self, fps: i32, mesh: (i32, i32)) {
        #[cfg(not(target_os = "macos"))]
        self.canvas.make_current();
        self.engine.set_fps(fps);
        self.engine.set_mesh(mesh.0, mesh.1);
    }

    /// Shows the preset at `file`, blending into it or cutting to it.
    pub(crate) fn load(&self, file: &Path, blend: bool) {
        #[cfg(not(target_os = "macos"))]
        self.canvas.make_current();
        if !self.engine.load(file, blend) {
            eprintln!("alpaca: the preset {} could not be read", file.display());
        }
    }

    /// One frame: the samples heard since the last one go in, and a picture comes out.
    pub(crate) fn frame(&mut self, heard: &[f32]) {
        let began = Instant::now();
        #[cfg(target_os = "macos")]
        {
            if self.canvas.begin_frame() {
                self.engine.hear(heard);
                self.engine.render();
                self.canvas.swap();
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            self.draw(heard);
            self.canvas.swap();
        }
        self.frames += 1;
        self.spent += began.elapsed();
    }

    /// One frame, given as a picture too: width, height and `0xAARRGGBB` from the top row
    /// down. For `--dump`.
    pub(crate) fn picture(&mut self, heard: &[f32]) -> Option<(i32, i32, Vec<u32>)> {
        #[cfg(target_os = "macos")]
        {
            if !self.canvas.begin_frame() {
                return None;
            }
            self.engine.hear(heard);
            self.engine.render();
            self.canvas.present_and_read()
        }
        #[cfg(not(target_os = "macos"))]
        {
            self.draw(heard);
            let drawn = self.canvas.drawn();
            self.canvas.swap();
            drawn
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn draw(&self, heard: &[f32]) {
        self.canvas.make_current();
        self.engine.hear(heard);
        self.engine.render();
    }

    /// Frames drawn so far, and the time they took on the event loop.
    pub(crate) fn cost(&self) -> (u64, Duration) {
        (self.frames, self.spent)
    }
}
