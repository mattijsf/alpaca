// SPDX-License-Identifier: GPL-3.0-or-later

//! The macOS Metal surface Milkdrop draws into (`CAMetalLayer`), and the `winit` window that
//! hosts it. Replaces deprecated macOS OpenGL (`glutin` / `NSOpenGL`) completely.

use std::ffi::c_void;
use std::rc::Rc;

use winit::event_loop::ActiveEventLoop;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowAttributes};

use super::engine::Library;
use crate::present;

/// A `winit` window backed by a `CAMetalLayer` managed inside `libprojectM-4.dylib`.
pub(crate) struct Canvas {
    library: Rc<Library>,
    surface: *mut c_void,
    window: Rc<Window>,
}

impl Canvas {
    /// Opens a window with `attributes` and attaches a Metal surface to its `NSView`.
    ///
    /// # Errors
    /// Says why the window or Metal surface could not be created.
    pub(crate) fn open(
        library: &Rc<Library>,
        event_loop: &ActiveEventLoop,
        attributes: WindowAttributes,
    ) -> Result<Canvas, String> {
        let window = Rc::new(
            event_loop
                .create_window(attributes)
                .map_err(|error| error.to_string())?,
        );
        let ns_view = ns_view_of(&window)?;
        let (width, height) = present::gl_size(&window);
        let surface =
            unsafe { (library.metal().create_surface)(ns_view, width.max(1), height.max(1)) };
        if surface.is_null() {
            return Err("Metal device or CAMetalLayer could not be initialized".into());
        }
        Ok(Canvas {
            library: library.clone(),
            surface,
            window,
        })
    }

    /// Moves the Metal layer onto a new window with `attributes`; the previous window closes
    /// while the Metal device and `projectM` engine stay alive.
    ///
    /// # Errors
    /// Says why the new window could not open; the Metal layer stays on the previous window.
    pub(crate) fn reopen(
        &mut self,
        event_loop: &ActiveEventLoop,
        attributes: WindowAttributes,
    ) -> Result<(), String> {
        let window = Rc::new(
            event_loop
                .create_window(attributes)
                .map_err(|error| error.to_string())?,
        );
        let ns_view = ns_view_of(&window)?;
        let (width, height) = present::gl_size(&window);
        unsafe {
            (self.library.metal().attach)(self.surface, ns_view, width.max(1), height.max(1));
        }
        self.window = window;
        Ok(())
    }

    /// The window the Metal layer draws into.
    pub(crate) fn window(&self) -> &Rc<Window> {
        &self.window
    }

    /// Updates the `CAMetalLayer` drawable size to match the window and returns `(width, height)`.
    pub(crate) fn fit(&self) -> (u32, u32) {
        let (width, height) = present::gl_size(&self.window);
        let (w, h) = (width.max(1), height.max(1));
        unsafe {
            (self.library.metal().resize)(self.surface, w, h);
        }
        (w, h)
    }

    /// Acquires the next `CAMetalDrawable` and begins a Metal command buffer for one frame.
    pub(crate) fn begin_frame(&self) -> bool {
        let (width, height) = present::gl_size(&self.window);
        unsafe { (self.library.metal().begin_frame)(self.surface, width.max(1), height.max(1)) }
    }

    /// Ends the active render encoder, presents the drawable, and commits the command buffer.
    pub(crate) fn swap(&self) {
        unsafe {
            (self.library.metal().present)(self.surface);
        }
    }

    /// Ends the frame, presents the drawable, waits for GPU completion, and returns top-down
    /// `0xAARRGGBB` pixels for `--dump`.
    pub(crate) fn present_and_read(&self) -> Option<(i32, i32, Vec<u32>)> {
        let (width, height) = present::gl_size(&self.window);
        let (w, h) = (width.max(1), height.max(1));
        let mut pixels = vec![0u32; (w as usize) * (h as usize)];
        let ok = unsafe {
            (self.library.metal().present_and_read_bgra)(self.surface, pixels.as_mut_ptr(), w, h)
        };
        ok.then_some((w as i32, h as i32, pixels))
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        if !self.surface.is_null() {
            unsafe {
                (self.library.metal().destroy_surface)(self.surface);
            }
            self.surface = std::ptr::null_mut();
        }
    }
}

fn ns_view_of(window: &Window) -> Result<*mut c_void, String> {
    let raw = window
        .window_handle()
        .map_err(|error| error.to_string())?
        .as_raw();
    match raw {
        RawWindowHandle::AppKit(handle) => Ok(handle.ns_view.as_ptr()),
        _ => Err("window has no AppKit NSView handle".into()),
    }
}
