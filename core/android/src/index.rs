// SPDX-License-Identifier: GPL-3.0-or-later

//! The Media Library's index as native methods of `nl.mattix.alpaca.core.shared.Native`.
//! An index is a handle (`long`) made by `indexOpen` and dropped by `indexClose`; every
//! other method takes it first. Questions and answers are the packed buffers `asked.rs`
//! reads and writes. What goes wrong is thrown as a `RuntimeException` with the reason.
//!
//! A handle is asked from any thread, one call at a time: a second call waits for the
//! first. A scan holds its handle for as long as it runs, so the app opens a file twice,
//! once to scan and once to ask, as the index is made for.

use std::cell::RefCell;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use alpaca_library::scan::{no_artists, scan, Job, Page};
use alpaca_library::{Catalog, Index};
use jni::errors::{Error, Result, ThrowRuntimeExAndDefault};
use jni::objects::{JByteArray, JClass, JObject, JString, JThrowable, JValue};
use jni::refs::Global;
use jni::sys::{jint, jlong};
use jni::{jni_mangle, jni_sig, jni_str, Env, EnvUnowned};

use crate::asked;

/// An index the Kotlin side holds.
struct Held {
    index: Mutex<Index>,
}

// a handle is used from whichever thread the app calls on
const _: fn() = || {
    fn shared<T: Sync + Send>() {}
    shared::<Held>();
};

/// The index behind the handle `held`, for this call alone.
fn index<'a>(held: jlong) -> Result<MutexGuard<'a, Index>> {
    if held == 0 {
        return Err(Error::NullPtr("index handle"));
    }
    // SAFETY: the handle is a pointer `index_open` made with `Box::into_raw`, alive until
    // `index_close`, which the Kotlin side calls once and after every other call.
    let held = unsafe { &*(held as *const Held) };
    // a call that panicked left the index as SQLite has it, which is whole
    Ok(held.index.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Throws a `RuntimeException` with `reason`; the native call returns its default after.
fn throw(env: &mut Env, reason: &str) -> Error {
    let class = jni_str!("java/lang/RuntimeException");
    let text = jni::strings::JNIString::from(reason);
    match env.throw_new(class, &text) {
        Ok(()) => Error::JavaException,
        Err(error) => error,
    }
}

/// What the index said, or its reason thrown.
fn said<T>(env: &mut Env, answer: std::result::Result<T, String>) -> Result<T> {
    answer.map_err(|reason| throw(env, &reason))
}

/// A row or a count as the `int` the Kotlin side takes.
fn number(count: usize) -> jint {
    jint::try_from(count).unwrap_or(jint::MAX)
}

/// An `int` of the Kotlin side as a row or a count: 0 for one below 0.
fn row(number: jint) -> usize {
    usize::try_from(number).unwrap_or(0)
}

/// Opens the index in `file`, or one kept nowhere for an empty `file`, that waits
/// `patience_ms` for another handle of the file that is writing.
#[jni_mangle("nl.mattix.alpaca.core.shared.Native")]
pub fn index_open<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    file: JString<'l>,
    patience_ms: jint,
) -> jlong {
    env.with_env(|env| -> Result<jlong> {
        let file = file.try_to_string(env)?;
        let opened = if file.is_empty() {
            Index::in_memory()
        } else {
            Index::open(Path::new(&file))
        };
        let patience = Duration::from_millis(u64::try_from(patience_ms).unwrap_or(0));
        let opened = opened.and_then(|index| index.set_patience(patience).map(|()| index));
        let held = Held {
            index: Mutex::new(said(env, opened)?),
        };
        Ok(Box::into_raw(Box::new(held)) as jlong)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Drops the index; the handle is dead after.
#[jni_mangle("nl.mattix.alpaca.core.shared.Native")]
pub fn index_close<'l>(mut env: EnvUnowned<'l>, _class: JClass<'l>, held: jlong) {
    env.with_env(|_env| -> Result<()> {
        if held != 0 {
            // SAFETY: the handle is the pointer `index_open` made, given back once by the
            // Kotlin side, which makes no call on it after.
            drop(unsafe { Box::from_raw(held as *mut Held) });
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// What a call of the lister failed with: its exception, or a reason.
enum Failed {
    Thrown(Global<JThrowable<'static>>),
    Reason(String),
}

/// A page of `catalog`'s tracks as the lister (`Lister.page(key, page): ByteArray?`) gives
/// it; `None` when it gives none or fails, and then `failed` has why.
fn page(
    env: &Env,
    lister: &JObject,
    failed: &RefCell<Option<Failed>>,
    catalog: &Catalog,
    page: u32,
) -> Option<Page> {
    // after a failure nothing more is asked: the scan ends with what it has
    if failed.borrow().is_some() {
        return None;
    }
    let keep = |failure: Failed| {
        failed.borrow_mut().get_or_insert(failure);
    };
    let asked: Result<Option<Vec<u8>>> = env.with_local_frame(8, |env| {
        let key = env.new_string(&catalog.key)?;
        let page = jint::try_from(page).unwrap_or(jint::MAX);
        let answer = env.call_method(
            lister,
            jni_str!("page"),
            jni_sig!("(Ljava/lang/String;I)[B"),
            &[JValue::Object(&key), JValue::Int(page)],
        );
        let bytes = match answer.and_then(jni::objects::JValueOwned::l) {
            Ok(bytes) => bytes,
            Err(error) => {
                // the exception is taken off the thread, so the scan can go on to its end
                if let Some(thrown) = env.exception_occurred() {
                    env.exception_clear();
                    keep(Failed::Thrown(env.new_global_ref(&thrown)?));
                    return Ok(None);
                }
                return Err(error);
            }
        };
        if bytes.is_null() {
            return Ok(None);
        }
        let bytes = JByteArray::cast_local(env, bytes)?;
        Ok(Some(env.convert_byte_array(&bytes)?))
    });
    match asked {
        Ok(Some(bytes)) => {
            let page = asked::page(&bytes);
            if page.is_none() {
                keep(Failed::Reason(
                    "a page the app listed could not be read".into(),
                ));
            }
            page
        }
        Ok(None) => None,
        Err(Error::CaughtJavaException { exception, .. }) => {
            keep(Failed::Thrown(exception));
            None
        }
        Err(error) => {
            keep(Failed::Reason(error.to_string()));
            None
        }
    }
}

/// Brings the index up to date with the catalogs packed in `catalogs`, in their order;
/// one that is not among them goes with its tracks. A catalog whose stamp is not the one
/// it had is listed a page at a time by `lister` (`Lister.page(key, page): ByteArray?`),
/// on this thread. Gives what the scan did, packed. An exception of the lister ends the
/// scan and is thrown again here; what was written until then stays.
#[jni_mangle("nl.mattix.alpaca.core.shared.Native")]
pub fn index_scan<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    held: jlong,
    catalogs: JByteArray<'l>,
    lister: JObject<'l>,
) -> JByteArray<'l> {
    env.with_env(|env| -> Result<JByteArray<'l>> {
        let packed = env.convert_byte_array(&catalogs)?;
        let read = asked::catalogs(&packed).ok_or("the catalogs could not be read".to_string());
        let catalogs = said(env, read)?;
        let failed = RefCell::new(None);
        let done = {
            let index = index(held)?;
            let asking: &Env = env;
            let job = Job {
                folders: &[],
                list: &|_| None,
                read: &|_| None,
                stop: &AtomicBool::new(false),
                catalogs: &catalogs,
                page: &|catalog, number| page(asking, &lister, &failed, catalog, number),
                artists: &no_artists,
            };
            scan(&index, &job, &mut |_| {})
        };
        match failed.into_inner() {
            Some(Failed::Thrown(thrown)) => {
                env.throw(&*thrown)?;
                return Err(Error::JavaException);
            }
            Some(Failed::Reason(reason)) => return Err(throw(env, &reason)),
            None => {}
        }
        let done = said(env, done)?;
        env.byte_array_from_slice(&asked::done(done))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// A number that goes up whenever a scan changed what the index has.
#[jni_mangle("nl.mattix.alpaca.core.shared.Native")]
pub fn index_generation<'l>(mut env: EnvUnowned<'l>, _class: JClass<'l>, held: jlong) -> jlong {
    env.with_env(|env| -> Result<jlong> {
        let generation = index(held)?.generation();
        said(env, generation)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// How many tracks the packed `view` has.
#[jni_mangle("nl.mattix.alpaca.core.shared.Native")]
pub fn index_count<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    held: jlong,
    view: JByteArray<'l>,
) -> jint {
    env.with_env(|env| -> Result<jint> {
        let view = env.convert_byte_array(&view)?;
        let count = asked::count(&*index(held)?, &view);
        Ok(number(said(env, count)?))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// The tracks of the packed `view` from its row `from`, `most` of them at most, packed.
#[jni_mangle("nl.mattix.alpaca.core.shared.Native")]
pub fn index_tracks<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    held: jlong,
    view: JByteArray<'l>,
    from: jint,
    most: jint,
) -> JByteArray<'l> {
    env.with_env(|env| -> Result<JByteArray<'l>> {
        let view = env.convert_byte_array(&view)?;
        let tracks = asked::tracks(&*index(held)?, &view, row(from), row(most));
        let tracks = said(env, tracks)?;
        env.byte_array_from_slice(&tracks)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// The tracks at the packed `locations` that the index holds, packed.
#[jni_mangle("nl.mattix.alpaca.core.shared.Native")]
pub fn index_at<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    held: jlong,
    locations: JByteArray<'l>,
) -> JByteArray<'l> {
    env.with_env(|env| -> Result<JByteArray<'l>> {
        let locations = env.convert_byte_array(&locations)?;
        let tracks = asked::at(&*index(held)?, &locations);
        let tracks = said(env, tracks)?;
        env.byte_array_from_slice(&tracks)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// A list of artists, albums or genres as the packed `asked` names it, packed.
#[jni_mangle("nl.mattix.alpaca.core.shared.Native")]
pub fn index_groups<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    held: jlong,
    asked: JByteArray<'l>,
) -> JByteArray<'l> {
    env.with_env(|env| -> Result<JByteArray<'l>> {
        let asked = env.convert_byte_array(&asked)?;
        let groups = asked::groups(&*index(held)?, &asked);
        let groups = said(env, groups)?;
        env.byte_array_from_slice(&groups)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// The album the track at `location` is on, as the catalog `key` has it or all the music
/// for an empty key: a packed list of one, or of none.
#[jni_mangle("nl.mattix.alpaca.core.shared.Native")]
pub fn index_album_of<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    held: jlong,
    key: JString<'l>,
    location: JString<'l>,
) -> JByteArray<'l> {
    env.with_env(|env| -> Result<JByteArray<'l>> {
        let (key, location) = (key.try_to_string(env)?, location.try_to_string(env)?);
        let album = asked::album_of(&*index(held)?, &key, &location);
        let album = said(env, album)?;
        env.byte_array_from_slice(&album)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// The catalogs the index has, in their order, packed.
#[jni_mangle("nl.mattix.alpaca.core.shared.Native")]
pub fn index_catalogs<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    held: jlong,
) -> JByteArray<'l> {
    env.with_env(|env| -> Result<JByteArray<'l>> {
        let catalogs = asked::listed(&*index(held)?);
        let catalogs = said(env, catalogs)?;
        env.byte_array_from_slice(&catalogs)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}
