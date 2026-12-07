// SPDX-License-Identifier: GPL-3.0-or-later

//! The OpenGL context Milkdrop draws in, and the window that shows it.
//!
//! glutin makes the context on every system: through the Mac's OpenGL, WGL on Windows, GLX
//! or EGL elsewhere. One context lasts for as long as Milkdrop shows; it goes to another
//! window when Milkdrop moves between the skin and the Milkdrop window, so the engine made
//! in it draws on.

use std::ffi::{c_char, c_void, CStr};
use std::num::NonZeroU32;
use std::rc::Rc;

use glutin::config::{Config, ConfigTemplateBuilder, GlConfig};
use glutin::context::{
    ContextApi, ContextAttributesBuilder, GlProfile, NotCurrentGlContext, PossiblyCurrentContext,
    PossiblyCurrentGlContext, Version,
};
use glutin::display::{GetGlDisplay, GlDisplay};
use glutin::surface::{GlSurface, Surface, SurfaceAttributesBuilder, SwapInterval, WindowSurface};
use glutin_winit::DisplayBuilder;
use winit::event_loop::ActiveEventLoop;
use winit::raw_window_handle::HasWindowHandle;
use winit::window::{Window, WindowAttributes};

use crate::present;

/// The OpenGL version the engine needs at least.
const NEEDED: (u32, u32) = (3, 3);
/// `GL_VENDOR`.
const VENDOR: u32 = 0x1F00;
/// `GL_RENDERER`.
const RENDERER: u32 = 0x1F01;
/// `GL_VERSION`.
const VERSION: u32 = 0x1F02;
/// `GL_BGRA`: blue first, which read as one number is `0xAARRGGBB`.
const BGRA: u32 = 0x80E1;
/// `GL_UNSIGNED_BYTE`.
const BYTES: u32 = 0x1401;
/// `GL_PACK_ALIGNMENT`.
const PACK_ALIGNMENT: u32 = 0x0D05;

type ReadPixels = unsafe extern "system" fn(i32, i32, i32, i32, u32, u32, *mut c_void);
type PixelStore = unsafe extern "system" fn(u32, i32);
type GetString = unsafe extern "system" fn(u32) -> *const c_char;

/// A window with an OpenGL context current in it.
pub(crate) struct Canvas {
    // in the order they go: the surface before its context, the window last
    surface: Surface<WindowSurface>,
    context: PossiblyCurrentContext,
    config: Config,
    window: Rc<Window>,
}

impl Canvas {
    /// Opens a window with `attributes` and makes an OpenGL context, 3.3 core or newer,
    /// current in it.
    ///
    /// # Errors
    /// Says why there is no such window or context on this system.
    pub(crate) fn open(
        event_loop: &ActiveEventLoop,
        attributes: WindowAttributes,
    ) -> Result<Canvas, String> {
        let wrong = |error: &dyn std::fmt::Display| error.to_string();
        let template = ConfigTemplateBuilder::new()
            .with_alpha_size(8)
            .with_transparency(false);
        // one the graphics card draws, before one the system draws itself; and the picture
        // is drawn into the engine's own buffers first, so the window's needs no samples
        let plainest = |configs: Box<dyn Iterator<Item = Config> + '_>| {
            configs
                .min_by_key(|config| (!config.hardware_accelerated(), config.num_samples()))
                .expect("a system that lists no configuration reports an error instead")
        };
        let (window, config) = DisplayBuilder::new()
            .with_window_attributes(Some(attributes))
            .build(event_loop, template, plainest)
            .map_err(|error| wrong(&error))?;
        let window = Rc::new(window.ok_or("the window did not open")?);
        let handle = window.window_handle().map_err(|e| wrong(&e))?.as_raw();
        let wanted = ContextAttributesBuilder::new()
            .with_context_api(ContextApi::OpenGl(Some(Version::new(
                NEEDED.0 as u8,
                NEEDED.1 as u8,
            ))))
            .with_profile(GlProfile::Core)
            .build(Some(handle));
        let fallback = ContextAttributesBuilder::new().build(Some(handle));
        // The window the handle names is alive and outlives the context (see field order).
        // Try OpenGL 3.3 Core first; fall back to default context creation on drivers that
        // reject explicit Core profile requests, then verify GL_VERSION >= 3.3 below.
        let context = unsafe { config.display().create_context(&config, &wanted) }
            .or_else(|_| unsafe { config.display().create_context(&config, &fallback) })
            .map_err(|e| with_platform_hint(&wrong(&e)))?;
        let surface = surface(&window, &config)?;
        let context = context.make_current(&surface).map_err(|e| wrong(&e))?;
        let canvas = Canvas {
            surface,
            context,
            config,
            window,
        };
        canvas.settle();
        match canvas.version() {
            Some(version) if version >= NEEDED => Ok(canvas),
            Some((major, minor)) => Err(with_platform_hint(&format!(
                "this system's OpenGL is version {major}.{minor}{} and Milkdrop needs {}.{}",
                canvas.driver_tag(),
                NEEDED.0,
                NEEDED.1
            ))),
            None => Err(with_platform_hint(&format!(
                "this system's OpenGL{} does not say which version it is",
                canvas.driver_tag()
            ))),
        }
    }

    /// Moves the context into a new window with `attributes`; the one it was in closes.
    ///
    /// # Errors
    /// Says why the window did not open; the context then stays where it was.
    pub(crate) fn reopen(
        &mut self,
        event_loop: &ActiveEventLoop,
        attributes: WindowAttributes,
    ) -> Result<(), String> {
        let window = glutin_winit::finalize_window(event_loop, attributes, &self.config)
            .map_err(|error| error.to_string())?;
        let window = Rc::new(window);
        let surface = surface(&window, &self.config)?;
        self.context
            .make_current(&surface)
            .map_err(|error| error.to_string())?;
        self.surface = surface;
        self.window = window;
        self.settle();
        Ok(())
    }

    /// What a window just taken needs once: frames are handed over without waiting for the
    /// screen, which would hold up the event loop, and the surface has the window's size.
    fn settle(&self) {
        let _ = self
            .surface
            .set_swap_interval(&self.context, SwapInterval::DontWait);
        present::plain_pixels(&self.window);
        self.fit();
    }

    /// Reads an OpenGL info string (`GL_VENDOR`, `GL_RENDERER`, `GL_VERSION`).
    fn gl_string(&self, name: u32) -> Option<String> {
        let get = self.config.display().get_proc_address(c"glGetString");
        if get.is_null() {
            return None;
        }
        // the address is OpenGL's function of that name, which gives text that stays
        let text = unsafe {
            let get: GetString = std::mem::transmute(get);
            let text = get(name);
            if text.is_null() {
                return None;
            }
            CStr::from_ptr(text).to_string_lossy().into_owned()
        };
        let trimmed = text.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_string())
    }

    /// Short parenthesized driver identifier (`" (Vendor / Renderer)"`) for diagnostics.
    fn driver_tag(&self) -> String {
        match (self.gl_string(VENDOR), self.gl_string(RENDERER)) {
            (Some(v), Some(r)) => format!(" ({v} / {r}),"),
            (Some(v), None) => format!(" ({v}),"),
            (None, Some(r)) => format!(" ({r}),"),
            (None, None) => String::new(),
        }
    }

    /// The version of OpenGL the context has, which can be older than the one asked for
    /// where a system has no driver for its graphics card: major and minor.
    fn version(&self) -> Option<(u32, u32)> {
        let text = self.gl_string(VERSION)?;
        parse_version(&text)
    }

    /// The window the context draws in.
    pub(crate) fn window(&self) -> &Rc<Window> {
        &self.window
    }

    /// Makes the context the current one, for the calls of the engine made in it.
    pub(crate) fn make_current(&self) {
        if !self.context.is_current() {
            let _ = self.context.make_current(&self.surface);
        }
    }

    /// Brings the surface to the window's size, and gives it in pixels.
    pub(crate) fn fit(&self) -> (u32, u32) {
        let (width, height) = present::gl_size(&self.window);
        if let (Some(w), Some(h)) = (NonZeroU32::new(width), NonZeroU32::new(height)) {
            self.surface.resize(&self.context, w, h);
        }
        (width.max(1), height.max(1))
    }

    /// Shows the frame just drawn.
    pub(crate) fn swap(&self) {
        let _ = self.surface.swap_buffers(&self.context);
    }

    /// The frame drawn and not yet shown, as the core writes pictures: width, height, and
    /// `0xAARRGGBB` from the top row down. `None` on a system whose OpenGL lacks the two
    /// calls, which none does.
    pub(crate) fn drawn(&self) -> Option<(i32, i32, Vec<u32>)> {
        let display = self.config.display();
        let named = |name: &CStr| {
            let found = display.get_proc_address(name);
            (!found.is_null()).then_some(found)
        };
        let (read, store) = (named(c"glReadPixels")?, named(c"glPixelStorei")?);
        let (width, height) = present::gl_size(&self.window);
        let (w, h) = (width.max(1) as usize, height.max(1) as usize);
        let mut rows = vec![0u32; w * h];
        // the two addresses are OpenGL's functions of these names, with these types; the
        // buffer holds four bytes for each pixel asked for
        unsafe {
            let read: ReadPixels = std::mem::transmute(read);
            let store: PixelStore = std::mem::transmute(store);
            store(PACK_ALIGNMENT, 4);
            read(
                0,
                0,
                w as i32,
                h as i32,
                BGRA,
                BYTES,
                rows.as_mut_ptr().cast(),
            );
        }
        // OpenGL counts rows from the bottom, and the window shows no alpha
        let mut pixels = Vec::with_capacity(w * h);
        for row in rows.chunks_exact(w).rev() {
            pixels.extend(row.iter().map(|pixel| pixel | 0xFF00_0000));
        }
        Some((w as i32, h as i32, pixels))
    }
}

/// A surface for `window` to draw on with `config`.
fn surface(window: &Window, config: &Config) -> Result<Surface<WindowSurface>, String> {
    let handle = window
        .window_handle()
        .map_err(|error| error.to_string())?
        .as_raw();
    let size = window.inner_size();
    let one = NonZeroU32::MIN;
    let wanted = SurfaceAttributesBuilder::<WindowSurface>::new().build(
        handle,
        NonZeroU32::new(size.width).unwrap_or(one),
        NonZeroU32::new(size.height).unwrap_or(one),
    );
    // the window the handle names is alive, and outlives the surface: see Canvas's fields
    unsafe { config.display().create_window_surface(config, &wanted) }
        .map_err(|error| error.to_string())
}

/// Parses the leading `major.minor` pair from a `GL_VERSION` string such as
/// `"4.1 Metal - 89.4"`, `"1.1.0"`, `"3.3.0 NVIDIA 550.54"`, or `"4.6 (Core Profile) Mesa 24.0"`.
fn parse_version(text: &str) -> Option<(u32, u32)> {
    let mut numbers = text.trim().split(['.', ' ']).map(str::parse::<u32>);
    Some((numbers.next()?.ok()?, numbers.next()?.ok()?))
}

/// Appends actionable OpenGL compatibility guidance on Windows (especially Windows ARM64, where
/// stock Windows only ships GDI Generic OpenGL 1.1 unless the Compatibility Pack or Mesa is present).
#[cfg(windows)]
fn with_platform_hint(message: &str) -> String {
    format!(
        "{message}. On Windows (including Windows ARM64), install Microsoft's OpenCL, OpenGL, \
         and Vulkan Compatibility Pack or place Mesa's opengl32.dll beside alpaca.exe."
    )
}

#[cfg(not(windows))]
fn with_platform_hint(message: &str) -> String {
    message.to_string()
}

#[cfg(test)]
mod tests {
    use super::parse_version;

    #[test]
    fn parses_standard_opengl_version_strings() {
        assert_eq!(parse_version("4.1 Metal - 89.4"), Some((4, 1)));
        assert_eq!(parse_version("3.3.0 NVIDIA 550.54"), Some((3, 3)));
        assert_eq!(parse_version("1.1.0"), Some((1, 1)));
        assert_eq!(parse_version("4.6 (Core Profile) Mesa 24.0"), Some((4, 6)));
        assert_eq!(parse_version("OpenGL ES 3.0"), None);
        assert_eq!(parse_version(""), None);
    }
}
