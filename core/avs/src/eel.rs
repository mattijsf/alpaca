// SPDX-License-Identifier: GPL-3.0-or-later

//! Safe ns-eel2 scripting context powered by `projectm-eval` (MIT; see `NOTICE.md`).
//!
//! Each scripted AVS component owns its own [`Eel`] context so component variables (`x`, `y`,
//! `n`, `i`, user variables, and local `megabuf`) stay isolated per component, while components
//! loaded into the same [`EelScope`] share `reg00..reg99` and `gmegabuf`.

#[allow(unsafe_code)]
mod ffi;

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use crate::audio::AvsAudioFrame;
use ffi::{RawEel, RawScope};

type TranslatorFn = Arc<dyn Fn(&str) -> String + Send + Sync>;

thread_local! {
    static DEFAULT_SCOPE: Arc<RawScope> = RawScope::new();
    static TRANSLATOR: RefCell<Option<TranslatorFn>> = const { RefCell::new(None) };
}

/// Runs `f` with an active `AVSTrans` script translator on the current thread, restoring the
/// previous translator even if `f` panics.
pub fn with_translator<R>(translator: Option<TranslatorFn>, f: impl FnOnce() -> R) -> R {
    struct Guard(Option<TranslatorFn>);
    impl Drop for Guard {
        fn drop(&mut self) {
            let prev = self.0.take();
            TRANSLATOR.with(|slot| {
                *slot.borrow_mut() = prev;
            });
        }
    }
    let prev = TRANSLATOR.with(|slot| std::mem::replace(&mut *slot.borrow_mut(), translator));
    let _guard = Guard(prev);
    f()
}

/// wait-free check whether `source` contains any executable ns-eel statements after comment and
/// empty-statement stripping.
pub fn has_code(source: &str) -> bool {
    !as_eel(source).trim().is_empty()
}

/// Normalizes an AVS script for `projectm-eval`:
/// 1. Applies any active `AVSTrans` translator on this thread.
/// 2. Strips `//` line comments.
/// 3. Converts top-level `,` statement separators (outside `(...)`) into `;`.
/// 4. Trims statements and removes empty leading, trailing, or doubled `;` separators.
pub fn as_eel(source: &str) -> String {
    let translated = TRANSLATOR.with(|slot| slot.borrow().as_ref().map(|tr| tr(source)));
    let code = translated.as_deref().unwrap_or(source);
    let bare = if code.contains("//") {
        code.lines()
            .map(|line| line.split_once("//").map_or(line, |(head, _)| head))
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        code.to_string()
    };
    let mut normalized = String::with_capacity(bare.len());
    let mut depth: i32 = 0;
    for ch in bare.chars() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if ch == ',' && depth == 0 {
            normalized.push(';');
        } else {
            normalized.push(ch);
        }
    }
    normalized
        .split(';')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(";")
}

/// Shared preset-level `reg00..reg99` and `gmegabuf` namespace for one loaded preset.
#[derive(Clone)]
pub struct EelScope {
    raw: Arc<RawScope>,
}

impl EelScope {
    /// Allocates a fresh isolated `reg00..reg99` and `gmegabuf` namespace.
    pub fn new() -> Self {
        Self {
            raw: RawScope::new(),
        }
    }
}

impl Default for EelScope {
    fn default() -> Self {
        Self::new()
    }
}

/// Handle to a registered variable inside an [`Eel`] context.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EelVar(usize);

/// Handle to a compiled expression inside an [`Eel`] context.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EelCode(usize);

/// One ns-eel execution context: its registered variables and compiled expressions.
pub struct Eel {
    raw: RawEel,
    by_name: HashMap<String, EelVar>,
}

impl Eel {
    /// Creates a new context sharing the calling thread's default [`EelScope`].
    pub fn new() -> Self {
        let raw_scope = DEFAULT_SCOPE.with(Arc::clone);
        Self {
            raw: RawEel::new(raw_scope),
            by_name: HashMap::new(),
        }
    }

    /// Creates a new context sharing `scope`'s `reg00..reg99` and `gmegabuf`.
    pub fn in_scope(scope: &EelScope) -> Self {
        Self {
            raw: RawEel::new(Arc::clone(&scope.raw)),
            by_name: HashMap::new(),
        }
    }

    /// Hands the calling thread's active audio frame to `getosc` and `getspec`.
    ///
    /// Does nothing while no [`Eel`] context exists.
    pub fn hear(audio: &AvsAudioFrame) {
        ffi::set_thread_audio(audio.waveform(), audio.spectrum());
    }

    /// Registers (or looks up) a case-insensitive variable in this context.
    pub fn variable(&mut self, name: &str) -> EelVar {
        let key = name.to_ascii_lowercase();
        if let Some(&existing) = self.by_name.get(&key) {
            return existing;
        }
        let var = EelVar(self.raw.register_variable(name));
        self.by_name.insert(key, var);
        var
    }

    /// Reads the current value of `var` (`0.0` if this context has been closed).
    pub fn get(&self, var: EelVar) -> f64 {
        self.raw.get_var(var.0)
    }

    /// Sets `var` to `value` (ignored if this context has been closed).
    pub fn set(&mut self, var: EelVar, value: f64) {
        self.raw.set_var(var.0, value);
    }

    /// Compiles `source` against this context, returning `None` on syntax error
    /// (inspect [`Eel::last_error`] for line and column details).
    pub fn compile(&mut self, source: &str) -> Option<EelCode> {
        self.raw.compile(source).map(EelCode)
    }

    /// Executes `code` and returns the value of its final expression (`0.0` if closed).
    pub fn run(&mut self, code: EelCode) -> f64 {
        self.raw.execute(code.0)
    }

    /// Reason the most recent [`Eel::compile`] failed, including line and column.
    pub fn last_error(&self) -> Option<&str> {
        self.raw.last_error()
    }

    /// Resets all context-local variables to `0.0` while keeping their [`EelVar`] handles valid.
    pub fn reset(&mut self) {
        self.raw.reset();
    }

    /// Whether [`Eel::close`] has been called.
    pub fn is_closed(&self) -> bool {
        self.raw.is_closed()
    }

    /// Explicitly destroys all compiled expressions and this native context. Calling `close`
    /// more than once is harmless, and subsequent `get`/`run` calls return `0.0`.
    pub fn close(&mut self) {
        self.by_name.clear();
        self.raw.close();
    }
}

impl Default for Eel {
    fn default() -> Self {
        Self::new()
    }
}
