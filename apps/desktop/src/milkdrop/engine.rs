// SPDX-License-Identifier: GPL-3.0-or-later

//! libprojectM, the Milkdrop engine, when it is beside the app.
//!
//! The library is built apart (`vis/build-projectm.sh`) and loaded when the visualizer first
//! shows: the app builds and runs without it. Only its C interface is used. An [`Engine`]
//! belongs to the OpenGL context that was current when it was made, and every call on it
//! wants that context current.

use std::ffi::{c_char, c_int, c_uint, c_void, CString};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// The names the library goes by on this system, the likeliest first.
#[cfg(target_os = "macos")]
const NAMES: [&str; 1] = ["libprojectM-4.dylib"];
#[cfg(windows)]
const NAMES: [&str; 2] = ["projectM-4.dll", "libprojectM-4.dll"];
#[cfg(not(any(windows, target_os = "macos")))]
const NAMES: [&str; 2] = ["libprojectM-4.so", "libprojectM-4.so.4"];

/// Seconds a preset takes to blend into the next.
const BLEND_SECONDS: f64 = 2.0;
/// Seconds the engine would keep a preset by itself: longer than a run, since the app says
/// when the next one comes.
const NEVER: f64 = 100_000.0;

type Handle = *mut c_void;

/// GLEW, which the engine is built against on Windows: the system's OpenGL library has the
/// calls of OpenGL 1.1 only, and GLEW looks up the rest in the context that is current.
#[cfg(windows)]
struct Glew {
    /// `glewInit`: 0 when it found them.
    init: unsafe extern "system" fn() -> c_uint,
    _loaded: libloading::Library,
}

#[cfg(windows)]
impl Glew {
    /// GLEW from beside the engine at `engine`, where the engine found it too.
    fn beside(engine: &Path) -> Option<Glew> {
        // the same library the engine has loaded already
        let loaded = unsafe { libloading::Library::new(engine.with_file_name("glew32.dll")) }
            .or_else(|_| unsafe { libloading::Library::new("glew32.dll") })
            .ok()?;
        // GLEW's function of that name takes nothing and gives a number
        let init = unsafe { *loaded.get(b"glewInit\0").ok()? };
        Some(Glew {
            init,
            _loaded: loaded,
        })
    }
}

/// Metal surface and GLSL-to-MSL callback symbols exported by our macOS Metal build of
/// `libprojectM-4.dylib`.
#[cfg(target_os = "macos")]
pub(crate) struct MetalApi {
    pub(crate) create_surface: unsafe extern "C" fn(*mut c_void, u32, u32) -> *mut c_void,
    pub(crate) attach: unsafe extern "C" fn(*mut c_void, *mut c_void, u32, u32),
    pub(crate) resize: unsafe extern "C" fn(*mut c_void, u32, u32),
    pub(crate) begin_frame: unsafe extern "C" fn(*mut c_void, u32, u32) -> bool,
    pub(crate) present: unsafe extern "C" fn(*mut c_void),
    pub(crate) present_and_read_bgra: unsafe extern "C" fn(*mut c_void, *mut u32, u32, u32) -> bool,
    pub(crate) destroy_surface: unsafe extern "C" fn(*mut c_void),
}

#[cfg(target_os = "macos")]
type GlslCompileFn = unsafe extern "C" fn(*const c_char, *const c_char) -> *mut c_char;
#[cfg(target_os = "macos")]
type GlslFreeFn = unsafe extern "C" fn(*mut c_char);

#[cfg(target_os = "macos")]
unsafe extern "C" fn compile_glsl_for_metal(
    vert_glsl: *const c_char,
    frag_glsl: *const c_char,
) -> *mut c_char {
    let result = if vert_glsl.is_null() || frag_glsl.is_null() {
        Err("null GLSL shader source".to_string())
    } else {
        let v = unsafe { std::ffi::CStr::from_ptr(vert_glsl) }.to_string_lossy();
        let f = unsafe { std::ffi::CStr::from_ptr(frag_glsl) }.to_string_lossy();
        alpaca_milkdrop_shader::compile_program(&v, &f)
    };
    let json = match result {
        Ok(program) => serde_json::json!({ "ok": program }).to_string(),
        Err(msg) => serde_json::json!({ "err": msg }).to_string(),
    };
    CString::new(json)
        .map(CString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

#[cfg(target_os = "macos")]
unsafe extern "C" fn free_glsl_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        let _ = unsafe { CString::from_raw(ptr) };
    }
}

/// The library's C functions.
pub(crate) struct Library {
    create: unsafe extern "C" fn() -> Handle,
    destroy: unsafe extern "C" fn(Handle),
    set_window_size: unsafe extern "C" fn(Handle, usize, usize),
    render: unsafe extern "C" fn(Handle),
    /// The samples, how many frames, and 1 for one channel or 2 for left and right in turn.
    add_samples: unsafe extern "C" fn(Handle, *const f32, c_uint, c_int),
    /// A preset's text, and whether to blend into it.
    load_preset: unsafe extern "C" fn(Handle, *const c_char, bool),
    set_fps: unsafe extern "C" fn(Handle, i32),
    set_mesh_size: unsafe extern "C" fn(Handle, usize, usize),
    set_soft_cut: unsafe extern "C" fn(Handle, f64),
    set_preset_duration: unsafe extern "C" fn(Handle, f64),
    #[cfg(target_os = "macos")]
    metal: MetalApi,
    #[cfg(windows)]
    glew: Option<Glew>,
    /// Keeps the functions above in memory.
    _loaded: libloading::Library,
}

impl Library {
    /// Loads the library from the first of `folders` that has it, or from where the system
    /// keeps its libraries. `None` when it is nowhere, or is not projectM 4.
    pub(crate) fn find(folders: &[PathBuf]) -> Option<Rc<Library>> {
        let beside = folders
            .iter()
            .flat_map(|folder| NAMES.iter().map(move |name| folder.join(name)))
            .filter(|file| file.is_file());
        let installed = NAMES.iter().map(PathBuf::from);
        beside
            .chain(installed)
            .find_map(|file| Library::load(&file))
            .map(Rc::new)
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn metal(&self) -> &MetalApi {
        &self.metal
    }

    fn load(file: &Path) -> Option<Library> {
        // loading runs the library's own start-up code: it is the one built for the app
        let loaded = unsafe { libloading::Library::new(file) }.ok()?;
        // each name is a function of projectM 4's C interface with the type given here
        unsafe {
            #[cfg(target_os = "macos")]
            let metal = {
                let set_compiler: unsafe extern "C" fn(GlslCompileFn, GlslFreeFn) =
                    *loaded.get(b"alpaca_metal_set_glsl_compiler\0").ok()?;
                set_compiler(compile_glsl_for_metal, free_glsl_string);
                MetalApi {
                    create_surface: *loaded.get(b"alpaca_metal_macos_create_surface\0").ok()?,
                    attach: *loaded.get(b"alpaca_metal_macos_attach\0").ok()?,
                    resize: *loaded.get(b"alpaca_metal_macos_resize\0").ok()?,
                    begin_frame: *loaded.get(b"alpaca_metal_macos_begin_frame\0").ok()?,
                    present: *loaded.get(b"alpaca_metal_macos_present\0").ok()?,
                    present_and_read_bgra: *loaded
                        .get(b"alpaca_metal_macos_present_and_read_bgra\0")
                        .ok()?,
                    destroy_surface: *loaded.get(b"alpaca_metal_macos_destroy_surface\0").ok()?,
                }
            };
            Some(Library {
                create: *loaded.get(b"projectm_create\0").ok()?,
                destroy: *loaded.get(b"projectm_destroy\0").ok()?,
                set_window_size: *loaded.get(b"projectm_set_window_size\0").ok()?,
                render: *loaded.get(b"projectm_opengl_render_frame\0").ok()?,
                add_samples: *loaded.get(b"projectm_pcm_add_float\0").ok()?,
                load_preset: *loaded.get(b"projectm_load_preset_data\0").ok()?,
                set_fps: *loaded.get(b"projectm_set_fps\0").ok()?,
                set_mesh_size: *loaded.get(b"projectm_set_mesh_size\0").ok()?,
                set_soft_cut: *loaded.get(b"projectm_set_soft_cut_duration\0").ok()?,
                set_preset_duration: *loaded.get(b"projectm_set_preset_duration\0").ok()?,
                #[cfg(target_os = "macos")]
                metal,
                #[cfg(windows)]
                glew: Glew::beside(file),
                _loaded: loaded,
            })
        }
    }
}

/// One Milkdrop: presets drawn into the OpenGL context that was current when it was made.
pub(crate) struct Engine {
    library: Rc<Library>,
    handle: Handle,
}

impl Engine {
    /// Makes an engine in the current OpenGL context, which must be 3.3 core or newer.
    /// `None` when the library could not start in it.
    pub(crate) fn new(library: &Rc<Library>) -> Option<Engine> {
        #[cfg(windows)]
        if let Some(glew) = &library.glew {
            // the caller has a context current, which is what GLEW reads
            if unsafe { (glew.init)() } != 0 {
                return None;
            }
        }
        // the caller has a context current, which is all the library asks
        let handle = unsafe { (library.create)() };
        if handle.is_null() {
            return None;
        }
        unsafe {
            (library.set_soft_cut)(handle, BLEND_SECONDS);
            (library.set_preset_duration)(handle, NEVER);
        }
        Some(Engine {
            library: library.clone(),
            handle,
        })
    }

    /// The size it draws at, in pixels.
    pub(crate) fn set_size(&self, width: u32, height: u32) {
        let (width, height) = (width.max(1) as usize, height.max(1) as usize);
        unsafe { (self.library.set_window_size)(self.handle, width, height) }
    }

    /// The frames a second it is drawn at, which a preset's motion counts in.
    pub(crate) fn set_fps(&self, fps: i32) {
        unsafe { (self.library.set_fps)(self.handle, fps) }
    }

    /// The grid a preset warps the picture on, columns by rows.
    pub(crate) fn set_mesh(&self, columns: i32, rows: i32) {
        let (columns, rows) = (columns.max(2) as usize, rows.max(2) as usize);
        unsafe { (self.library.set_mesh_size)(self.handle, columns, rows) }
    }

    /// Shows the preset at `file`, blending into it or cutting to it. False when the file
    /// could not be read.
    pub(crate) fn load(&self, file: &Path, blend: bool) -> bool {
        // the text is handed over, not the name: the library opens a file by a name in
        // the system's old encoding on Windows, which not every name has
        let Ok(mut text) = std::fs::read(file) else {
            return false;
        };
        text.retain(|byte| *byte != 0);
        let Ok(text) = CString::new(text) else {
            return false;
        };
        unsafe { (self.library.load_preset)(self.handle, text.as_ptr(), blend) };
        true
    }

    /// Takes samples heard, one channel, -1..1.
    pub(crate) fn hear(&self, samples: &[f32]) {
        if !samples.is_empty() {
            let count = samples.len() as c_uint;
            unsafe { (self.library.add_samples)(self.handle, samples.as_ptr(), count, 1) }
        }
    }

    /// Draws a frame into the context's framebuffer.
    pub(crate) fn render(&self) {
        unsafe { (self.library.render)(self.handle) }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // the handle is the one `create` gave, destroyed once
        unsafe { (self.library.destroy)(self.handle) }
    }
}
