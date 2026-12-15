// SPDX-License-Identifier: GPL-3.0-or-later

//! Unsafe FFI boundary to `csrc/avs_eel.c` and symbol-prefixed `projectm-eval`.
//!
//! All raw pointers and C callbacks are encapsulated here behind [`RawScope`] and [`RawEel`],
//! synchronized so safe callers in the rest of `alpaca-avs` cannot cause undefined behavior,
//! use-after-free, or data races even across threads.

use std::cell::Cell;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::ptr;
use std::sync::{Arc, Condvar, Mutex, Once, OnceLock};
use std::time::Instant;

const SAMPLES: usize = 576;

#[repr(C)]
#[derive(Clone, Copy)]
struct RawAudio {
    waveform: [i32; SAMPLES],
    spectrum: [i32; SAMPLES],
}

impl Default for RawAudio {
    fn default() -> Self {
        Self {
            waveform: [0; SAMPLES],
            spectrum: [0; SAMPLES],
        }
    }
}

extern "C" {
    fn alpaca_avs_eel_register_host(
        lock_fn: extern "C" fn(),
        unlock_fn: extern "C" fn(),
        audio_fn: extern "C" fn() -> *const RawAudio,
        time_fn: extern "C" fn() -> f64,
    );
    fn alpaca_avs_eel_mem_create() -> *mut c_void;
    fn alpaca_avs_eel_mem_destroy(buffer: *mut c_void);
    fn alpaca_avs_eel_context_create(
        global_mem: *mut c_void,
        global_vars_100: *mut f64,
    ) -> *mut c_void;
    fn alpaca_avs_eel_context_destroy(ctx: *mut c_void);
    fn alpaca_avs_eel_context_reset_variables(ctx: *mut c_void);
    fn alpaca_avs_eel_register_variable(ctx: *mut c_void, name: *const c_char) -> *mut f64;
    fn alpaca_avs_eel_code_compile(ctx: *mut c_void, source: *const c_char) -> *mut c_void;
    fn alpaca_avs_eel_code_destroy(code: *mut c_void);
    fn alpaca_avs_eel_code_execute(code: *mut c_void) -> f64;
    fn alpaca_avs_eel_get_error(
        ctx: *mut c_void,
        line: *mut c_int,
        column: *mut c_int,
    ) -> *const c_char;
}

static HOST_INIT: Once = Once::new();
static MEM_LOCK: OnceLock<(Mutex<bool>, Condvar)> = OnceLock::new();
static CLOCK_ORIGIN: OnceLock<Instant> = OnceLock::new();

thread_local! {
    static THREAD_AUDIO: Cell<RawAudio> = Cell::new(RawAudio::default());
    // Snapshot cell whose address is handed to C during expression evaluation on this thread.
    static THREAD_AUDIO_VIEW: std::cell::UnsafeCell<RawAudio> =
        std::cell::UnsafeCell::new(RawAudio::default());
}

fn mem_lock_pair() -> &'static (Mutex<bool>, Condvar) {
    MEM_LOCK.get_or_init(|| (Mutex::new(false), Condvar::new()))
}

extern "C" fn host_lock() {
    let (lock, cvar) = mem_lock_pair();
    let mut held = lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    while *held {
        held = cvar
            .wait(held)
            .unwrap_or_else(std::sync::PoisonError::into_inner);
    }
    *held = true;
}

extern "C" fn host_unlock() {
    let (lock, cvar) = mem_lock_pair();
    let mut held = lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *held = false;
    cvar.notify_one();
}

extern "C" fn host_audio() -> *const RawAudio {
    THREAD_AUDIO.with(|src| {
        let current = src.get();
        THREAD_AUDIO_VIEW.with(|view| {
            // SAFETY: `THREAD_AUDIO_VIEW` is thread-local, never borrowed as a Rust reference,
            // and `csrc/avs_eel.c` only reads through the returned pointer synchronously inside
            // `avs_get_osc` / `avs_get_spec` on this same thread without re-entering `host_audio`.
            unsafe {
                *view.get() = current;
            }
            view.get().cast_const()
        })
    })
}

extern "C" fn host_time() -> f64 {
    // Add a small positive base offset so `gettime(0)` is strictly > 0.0 even on the very first
    // instruction after initialization (matching steady_clock::time_since_epoch behavior).
    1.0 + CLOCK_ORIGIN
        .get_or_init(Instant::now)
        .elapsed()
        .as_secs_f64()
}

fn ensure_host() {
    HOST_INIT.call_once(|| {
        let _ = CLOCK_ORIGIN.get_or_init(Instant::now);
        // SAFETY: Registers static `extern "C"` function pointers before any evaluator context runs.
        unsafe {
            alpaca_avs_eel_register_host(host_lock, host_unlock, host_audio, host_time);
        }
    });
}

/// Updates the calling thread's audio snapshot read by `getosc` and `getspec`.
pub(super) fn set_thread_audio(waveform: &[f32], spectrum: &[f32]) {
    let mut raw = RawAudio::default();
    for (i, &sample) in waveform.iter().take(SAMPLES).enumerate() {
        raw.waveform[i] = ((sample * 128.0) as i32).clamp(-128, 127);
    }
    for (i, &mag) in spectrum.iter().take(SAMPLES).enumerate() {
        raw.spectrum[i] = ((mag * 255.0) as i32).clamp(0, 255);
    }
    THREAD_AUDIO.with(|slot| slot.set(raw));
}

struct ScopeState {
    mem: *mut c_void,
    regs: Box<[f64; 100]>,
}

/// Shared preset-level storage (`gmegabuf` and `reg00..reg99`) across components in one scope.
pub(super) struct RawScope {
    state: Mutex<ScopeState>,
}

// SAFETY: Every access to `mem` and `regs` (including compiled expression execution that may
// touch `gmegabuf` or `reg00..reg99`) is serialized through `RawScope::state`'s `Mutex`, and
// `projectm-eval` uses no thread-affine resources.
unsafe impl Send for RawScope {}
// SAFETY: Shared references to `RawScope` only access internal pointers while holding `state`.
unsafe impl Sync for RawScope {}

impl RawScope {
    pub(super) fn new() -> Arc<Self> {
        ensure_host();
        // SAFETY: Host callbacks are initialized; `alpaca_avs_eel_mem_create` allocates an
        // independent `gmegabuf` table owned by this `RawScope`.
        let mem = unsafe { alpaca_avs_eel_mem_create() };
        assert!(!mem.is_null(), "could not allocate ns-eel global memory");
        Arc::new(Self {
            state: Mutex::new(ScopeState {
                mem,
                regs: Box::new([0.0; 100]),
            }),
        })
    }
}

impl Drop for RawScope {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.state.lock() {
            if !guard.mem.is_null() {
                // SAFETY: `RawScope` is held via `Arc` by every `RawEel` created in it, so this
                // `Drop` runs only after every context referencing `mem` has been destroyed.
                unsafe {
                    alpaca_avs_eel_mem_destroy(guard.mem);
                }
                guard.mem = ptr::null_mut();
            }
        }
    }
}

struct VarSlot {
    ptr: *mut f64,
    is_shared_reg: bool,
}

fn is_shared_reg_name(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() == 5
        && b[..3].eq_ignore_ascii_case(b"reg")
        && b[3].is_ascii_digit()
        && b[4].is_ascii_digit()
}

/// Owned `projectm-eval` context, its variable slots, and its compiled program handles.
pub(super) struct RawEel {
    scope: Arc<RawScope>,
    ctx: *mut c_void,
    vars: Vec<VarSlot>,
    codes: Vec<*mut c_void>,
    last_error: Option<String>,
}

// SAFETY: `RawEel` exclusively owns `ctx`, `vars`, and `codes` (requiring `&mut self` for
// mutation/execution), and synchronizes shared `gmegabuf`/`reg00..reg99` access via `scope.state`.
unsafe impl Send for RawEel {}

impl RawEel {
    pub(super) fn new(scope: Arc<RawScope>) -> Self {
        ensure_host();
        let ctx = {
            let mut guard = scope
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let mem = guard.mem;
            let regs = guard.regs.as_mut_ptr();
            // SAFETY: `mem` and `regs` live inside `Arc<RawScope>`, which outlives `ctx` because
            // `RawEel` destroys `ctx` in `close()` / `Drop` before dropping `self.scope`.
            unsafe { alpaca_avs_eel_context_create(mem, regs) }
        };
        assert!(!ctx.is_null(), "could not create an ns-eel context");
        Self {
            scope,
            ctx,
            vars: Vec::new(),
            codes: Vec::new(),
            last_error: None,
        }
    }

    pub(super) fn is_closed(&self) -> bool {
        self.ctx.is_null()
    }

    pub(super) fn register_variable(&mut self, name: &str) -> usize {
        if self.ctx.is_null() {
            return usize::MAX;
        }
        let clean = name.split('\0').next().unwrap_or("");
        let c_name = CString::new(clean).expect("NUL stripped");
        let _guard = self
            .scope
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // SAFETY: `self.ctx` is valid and `c_name` is NUL-terminated; `scope.state` serializes
        // potential `reg00..reg99` binding.
        let slot = unsafe { alpaca_avs_eel_register_variable(self.ctx, c_name.as_ptr()) };
        assert!(!slot.is_null(), "could not register variable \"{clean}\"");
        let id = self.vars.len();
        self.vars.push(VarSlot {
            ptr: slot,
            is_shared_reg: is_shared_reg_name(clean),
        });
        id
    }

    pub(super) fn get_var(&self, index: usize) -> f64 {
        if self.ctx.is_null() {
            return 0.0;
        }
        let Some(slot) = self.vars.get(index) else {
            return 0.0;
        };
        if slot.is_shared_reg {
            let _guard = self
                .scope
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            // SAFETY: `slot.ptr` points into `scope.regs` while `!self.ctx.is_null()`, and
            // `scope.state` serializes concurrent `reg00..reg99` accesses.
            unsafe { *slot.ptr }
        } else {
            // SAFETY: Non-`reg*` variables live inside `self.ctx` exclusively owned by `&self`,
            // so no other thread can mutate `*slot.ptr` concurrently.
            unsafe { *slot.ptr }
        }
    }

    pub(super) fn set_var(&mut self, index: usize, value: f64) {
        if self.ctx.is_null() {
            return;
        }
        let Some(slot) = self.vars.get(index) else {
            return;
        };
        if slot.is_shared_reg {
            let _guard = self
                .scope
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            // SAFETY: `slot.ptr` points into `scope.regs` while `!self.ctx.is_null()`, and
            // `scope.state` serializes concurrent `reg00..reg99` accesses.
            unsafe {
                *slot.ptr = value;
            }
        } else {
            // SAFETY: Non-`reg*` variables live inside `self.ctx` exclusively owned by `&mut self`.
            unsafe {
                *slot.ptr = value;
            }
        }
    }

    pub(super) fn compile(&mut self, source: &str) -> Option<usize> {
        if self.ctx.is_null() {
            self.last_error = Some("context is closed".to_string());
            return None;
        }
        let Ok(c_src) = CString::new(source) else {
            self.last_error = Some("unexpected NUL byte in script".to_string());
            return None;
        };
        let _guard = self
            .scope
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // SAFETY: `self.ctx` is live and `c_src` is NUL-terminated.
        let code = unsafe { alpaca_avs_eel_code_compile(self.ctx, c_src.as_ptr()) };
        if code.is_null() {
            let mut line: c_int = 0;
            let mut col: c_int = 0;
            // SAFETY: `self.ctx` is live; returned error pointer is owned by `self.ctx`.
            let err_ptr =
                unsafe { alpaca_avs_eel_get_error(self.ctx, &raw mut line, &raw mut col) };
            self.last_error = if err_ptr.is_null() {
                Some("compile error".to_string())
            } else {
                // SAFETY: `projectm_eval_get_error` returns a valid NUL-terminated C string.
                let msg = unsafe { CStr::from_ptr(err_ptr) }.to_string_lossy();
                Some(format!("{msg} (line {line}, column {col})"))
            };
            None
        } else {
            self.last_error = None;
            let id = self.codes.len();
            self.codes.push(code);
            Some(id)
        }
    }

    pub(super) fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub(super) fn execute(&mut self, code_index: usize) -> f64 {
        if self.ctx.is_null() {
            return 0.0;
        }
        let Some(&code) = self.codes.get(code_index) else {
            return 0.0;
        };
        if code.is_null() {
            return 0.0;
        }
        let _guard = self
            .scope
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // SAFETY: `code` was compiled against `self.ctx` (both still alive), and `scope.state`
        // serializes access to `gmegabuf` and `reg00..reg99`.
        unsafe { alpaca_avs_eel_code_execute(code) }
    }

    pub(super) fn reset(&mut self) {
        if self.ctx.is_null() {
            return;
        }
        let _guard = self
            .scope
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // SAFETY: `self.ctx` is alive.
        unsafe {
            alpaca_avs_eel_context_reset_variables(self.ctx);
        }
    }

    pub(super) fn close(&mut self) {
        if self.ctx.is_null() {
            return;
        }
        let _guard = self
            .scope
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for code in self.codes.drain(..) {
            if !code.is_null() {
                // SAFETY: Each code handle belongs to `self.ctx` and is destroyed before `ctx`.
                unsafe {
                    alpaca_avs_eel_code_destroy(code);
                }
            }
        }
        self.vars.clear();
        // SAFETY: All code handles have been destroyed; `self.ctx` is destroyed at most once.
        unsafe {
            alpaca_avs_eel_context_destroy(self.ctx);
        }
        self.ctx = ptr::null_mut();
    }
}

impl Drop for RawEel {
    fn drop(&mut self) {
        self.close();
    }
}
