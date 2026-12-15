// SPDX-License-Identifier: GPL-3.0-or-later

//! Built-in music sources for Android: native methods of
//! `nl.mattix.alpaca.core.shared.SourcesNative`.
//!
//! Exposes [`alpaca_sources_builtin::available`] and [`alpaca_sources::MusicSource`] over
//! JNI using the same packed buffer format (`packed`) as the index and screen, so
//! Kotlin never names any service and all built-in sources share one Rust implementation
//! across desktop and Android.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use alpaca_sources::{
    Account, Answer, Field, Kind, MusicSource, Question, Setting, Sound, Step, StreamAddress,
    Value, SAMPLE_RATE,
};
use jni::errors::{Error, Result, ThrowRuntimeExAndDefault};
use jni::objects::{JByteArray, JClass, JObject, JString, JValue};
use jni::sys::{jint, jlong};
use jni::{jni_mangle, jni_sig, jni_str, Env, EnvUnowned};

use crate::packed::{In, Out};

// Question tags matching `BuiltinSources.kt`.
const Q_TRACKS: i32 = 0;
const Q_ALBUMS: i32 = 1;
const Q_ARTISTS: i32 = 2;
const Q_PLAYLISTS: i32 = 3;
const Q_FOLDERS: i32 = 4;
const Q_GENRES: i32 = 5;
const Q_SEARCH: i32 = 6;
const Q_TRACK: i32 = 7;
const Q_STAMP: i32 = 8;

// Account tags matching `BuiltinSources.kt`.
const ACCT_NONE: i32 = 0;
const ACCT_OUT: i32 = 1;
const ACCT_IN: i32 = 2;

// Setting value tags matching `BuiltinSources.kt`.
const VAL_TOGGLE: i32 = 0;
const VAL_CHOICE: i32 = 1;
const VAL_TEXT: i32 = 2;

// Group kind tags matching `BuiltinSources.kt`.
const KIND_ARTIST: i32 = 0;
const KIND_ALBUM: i32 = 1;
const KIND_PLAYLIST: i32 = 2;
const KIND_FOLDER: i32 = 3;
const KIND_GENRE: i32 = 4;
const KIND_UNSAID: i32 = 5;

// Step tags passed to `SignInSteps.onStep(kind, text)`.
const STEP_OPEN: i32 = 0;
const STEP_SAY: i32 = 1;

fn throw_message<T>(env: &mut Env<'_>, message: &str) -> Result<T> {
    let msg = jni::strings::JNIString::from(message);
    let _ = env.throw_new(jni_str!("java/io/IOException"), msg);
    Err(Error::JavaException)
}

struct HeldSource {
    source: Arc<dyn MusicSource>,
    data_dir: PathBuf,
}

static NEXT_HANDLE: AtomicI64 = AtomicI64::new(1);
static SOURCES: OnceLock<Mutex<HashMap<jlong, Arc<HeldSource>>>> = OnceLock::new();
static STOPS: OnceLock<Mutex<HashMap<jlong, Arc<AtomicBool>>>> = OnceLock::new();
static WAV_TMP_SEQ: AtomicU64 = AtomicU64::new(1);

fn sources_table() -> &'static Mutex<HashMap<jlong, Arc<HeldSource>>> {
    SOURCES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn stops_table() -> &'static Mutex<HashMap<jlong, Arc<AtomicBool>>> {
    STOPS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn insert_source(held: HeldSource) -> jlong {
    let id = NEXT_HANDLE.fetch_add(1, Ordering::Relaxed);
    let mut table = sources_table()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    table.insert(id, Arc::new(held));
    id
}

fn remove_source(id: jlong) {
    if id == 0 {
        return;
    }
    let mut table = sources_table()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    table.remove(&id);
}

fn held_ref(env: &mut Env<'_>, id: jlong) -> Result<Arc<HeldSource>> {
    let found = if id == 0 {
        None
    } else {
        sources_table()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(&id)
            .cloned()
    };
    match found {
        Some(held) => Ok(held),
        None => throw_message(env, "source handle is closed"),
    }
}

fn source_ref(env: &mut Env<'_>, id: jlong) -> Result<Arc<dyn MusicSource>> {
    Ok(Arc::clone(&held_ref(env, id)?.source))
}

/// Clones the [`MusicSource`] behind a live native source handle, or `None` for 0 or closed.
pub(crate) fn clone_source(id: jlong) -> Option<Arc<dyn MusicSource>> {
    if id == 0 {
        return None;
    }
    sources_table()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .get(&id)
        .map(|held| Arc::clone(&held.source))
}

fn insert_stop() -> jlong {
    let id = NEXT_HANDLE.fetch_add(1, Ordering::Relaxed);
    let mut table = stops_table()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    table.insert(id, Arc::new(AtomicBool::new(false)));
    id
}

fn remove_stop(id: jlong) {
    if id == 0 {
        return;
    }
    let mut table = stops_table()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    table.remove(&id);
}

fn stop_ref(env: &mut Env<'_>, id: jlong) -> Result<Arc<AtomicBool>> {
    let found = if id == 0 {
        None
    } else {
        stops_table()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(&id)
            .cloned()
    };
    match found {
        Some(flag) => Ok(flag),
        None => throw_message(env, "stop handle is closed"),
    }
}

/// Packs the list of built-in sources enabled in this build: count, then `(id, name)` each.
pub(crate) fn pack_available() -> Vec<u8> {
    let builtin = alpaca_sources_builtin::available();
    #[cfg(feature = "dev-music")]
    let extra: &[(&str, &str)] = &[(alpaca_dev_synth::ID, alpaca_dev_synth::NAME)];
    #[cfg(not(feature = "dev-music"))]
    let extra: &[(&str, &str)] = &[];

    let mut out = Out::default();
    out.count(builtin.len() + extra.len());
    for b in builtin {
        out.text(b.id);
        out.text(b.name);
    }
    for &(id, name) in extra {
        out.text(id);
        out.text(name);
    }
    out.bytes()
}

/// Packs an [`Account`]: tag (0 = None, 1 = Out, 2 = In), plus `who` when `In`.
pub(crate) fn pack_account(account: &Account) -> Vec<u8> {
    let mut out = Out::default();
    match account {
        Account::None => out.int(ACCT_NONE),
        Account::Out => out.int(ACCT_OUT),
        Account::In(who) => {
            out.int(ACCT_IN);
            out.text(who);
        }
    }
    out.bytes()
}

/// Packs sign-in [`Field`] rows: count, then `(id, label, placeholder, secret, value)` each.
pub(crate) fn pack_fields(fields: &[Field]) -> Vec<u8> {
    let mut out = Out::default();
    out.count(fields.len());
    for field in fields {
        out.text(&field.id);
        out.text(&field.label);
        out.text(&field.placeholder);
        out.int(i32::from(field.secret));
        out.text(&field.value);
    }
    out.bytes()
}

/// Unpacks `(key, value)` pairs sent to `signInWith`.
pub(crate) fn unpack_pairs(bytes: &[u8]) -> Option<Vec<(String, String)>> {
    let mut read = In::new(bytes);
    let count = read.count()?;
    let mut pairs = Vec::with_capacity(count);
    for _ in 0..count {
        pairs.push((read.text()?, read.text()?));
    }
    Some(pairs)
}

/// Packs [`Setting`] rows: count, then `(id, label, tag, ...)` each.
pub(crate) fn pack_settings(settings: &[Setting]) -> Vec<u8> {
    let mut out = Out::default();
    out.count(settings.len());
    for setting in settings {
        out.text(&setting.id);
        out.text(&setting.label);
        match &setting.value {
            Value::Toggle(on) => {
                out.int(VAL_TOGGLE);
                out.int(i32::from(*on));
            }
            Value::Choice { value, options } => {
                out.int(VAL_CHOICE);
                out.text(value);
                out.count(options.len());
                for (id, label) in options {
                    out.text(id);
                    out.text(label);
                }
            }
            Value::Text(text) => {
                out.int(VAL_TEXT);
                out.text(text);
            }
        }
    }
    out.bytes()
}

/// Unpacks a [`Question`] sent from Kotlin: tag + optional string argument.
pub(crate) fn unpack_question(bytes: &[u8]) -> Option<Question> {
    let mut read = In::new(bytes);
    match read.int()? {
        Q_TRACKS => Some(Question::Tracks(read.text()?)),
        Q_ALBUMS => Some(Question::Albums(read.text()?)),
        Q_ARTISTS => Some(Question::Artists),
        Q_PLAYLISTS => Some(Question::Playlists),
        Q_FOLDERS => Some(Question::Folders),
        Q_GENRES => Some(Question::Genres),
        Q_SEARCH => Some(Question::Search(read.text()?)),
        Q_TRACK => Some(Question::Track(read.text()?)),
        Q_STAMP => Some(Question::Stamp),
        _ => None,
    }
}

/// Packs an [`Answer`]: tracks, groups, stamp, more, unknown.
pub(crate) fn pack_answer(answer: &Answer) -> Vec<u8> {
    let mut out = Out::default();
    out.count(answer.tracks.len());
    for t in &answer.tracks {
        out.text(&t.id);
        out.text(&t.title);
        out.text(&t.artist);
        out.text(&t.album);
        out.int(t.length_ms);
        out.int(t.number);
        out.int(t.disc);
        out.int(t.year);
        out.text(&t.genre);
        out.text(&t.album_artist);
    }
    out.count(answer.groups.len());
    for g in &answer.groups {
        out.text(&g.id);
        out.text(&g.name);
        out.text(&g.detail);
        out.int(match g.kind {
            Kind::Artist => KIND_ARTIST,
            Kind::Album => KIND_ALBUM,
            Kind::Playlist => KIND_PLAYLIST,
            Kind::Folder => KIND_FOLDER,
            Kind::Genre => KIND_GENRE,
            Kind::Unsaid => KIND_UNSAID,
        });
    }
    out.text(&answer.stamp);
    out.int(i32::from(answer.more));
    out.int(i32::from(answer.unknown));
    out.bytes()
}

/// Packs a [`Sound::Stream`] address: `url`, `extension`, `sought`, header count + pairs.
pub(crate) fn pack_stream(stream: &alpaca_sources::StreamAddress) -> Vec<u8> {
    let mut out = Out::default();
    out.text(&stream.url);
    out.text(&stream.extension);
    out.int(i32::from(stream.sought));
    out.count(stream.headers.len());
    for (k, v) in &stream.headers {
        out.text(k);
        out.text(v);
    }
    out.bytes()
}

/// Returns the packed list of built-in music sources enabled in this build.
#[jni_mangle("nl.mattix.alpaca.core.shared.SourcesNative")]
pub fn available<'l>(mut env: EnvUnowned<'l>, _class: JClass<'l>) -> JByteArray<'l> {
    env.with_env(|env| -> Result<JByteArray<'l>> { env.byte_array_from_slice(&pack_available()) })
        .resolve::<ThrowRuntimeExAndDefault>()
}

/// Opens built-in source `id`, keeping credentials and settings in `data_dir`.
#[jni_mangle("nl.mattix.alpaca.core.shared.SourcesNative")]
pub fn open<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    id: JString<'l>,
    data_dir: JString<'l>,
) -> jlong {
    env.with_env(|env| -> Result<jlong> {
        let id = id.to_string();
        let data_dir = PathBuf::from(data_dir.to_string());
        let source = if let Some(builtin) = alpaca_sources_builtin::available()
            .into_iter()
            .find(|b| b.id == id)
        {
            builtin.open(&data_dir)
        } else {
            #[cfg(feature = "dev-music")]
            if id == alpaca_dev_synth::ID {
                alpaca_dev_synth::DevSynthSource::open()
            } else {
                return throw_message(env, &format!("Unknown built-in source: {id}"));
            }
            #[cfg(not(feature = "dev-music"))]
            return throw_message(env, &format!("Unknown built-in source: {id}"));
        };
        Ok(insert_source(HeldSource { source, data_dir }))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Closes a source handle created by [`open`].
#[jni_mangle("nl.mattix.alpaca.core.shared.SourcesNative")]
pub fn close<'l>(mut env: EnvUnowned<'l>, _class: JClass<'l>, held: jlong) {
    let _ = env.with_env(|_env| -> Result<()> {
        remove_source(held);
        Ok(())
    });
}

/// Returns the packed [`Account`] status for the source `held`.
#[jni_mangle("nl.mattix.alpaca.core.shared.SourceAuthNative")]
pub fn account<'l>(mut env: EnvUnowned<'l>, _class: JClass<'l>, held: jlong) -> JByteArray<'l> {
    env.with_env(|env| -> Result<JByteArray<'l>> {
        let source = source_ref(env, held)?;
        env.byte_array_from_slice(&pack_account(&source.account()))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Returns the packed sign-in [`Field`] rows for form-based sign-in (empty for step-based).
#[jni_mangle("nl.mattix.alpaca.core.shared.SourceAuthNative")]
pub fn sign_in_fields<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    held: jlong,
) -> JByteArray<'l> {
    env.with_env(|env| -> Result<JByteArray<'l>> {
        let source = source_ref(env, held)?;
        env.byte_array_from_slice(&pack_fields(&source.sign_in_fields()))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Submits packed `(id, value)` pairs for form-based sign-in.
#[jni_mangle("nl.mattix.alpaca.core.shared.SourceAuthNative")]
pub fn sign_in_with<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    held: jlong,
    values: JByteArray<'l>,
) {
    env.with_env(|env| -> Result<()> {
        let source = source_ref(env, held)?;
        let raw = env.convert_byte_array(&values)?;
        let Some(pairs) = unpack_pairs(&raw) else {
            return throw_message(env, "Malformed sign-in fields");
        };
        if let Err(why) = source.sign_in_with(&pairs) {
            return throw_message(env, &why);
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// Allocates a cancellation flag handle for interactive [`sign_in`].
#[jni_mangle("nl.mattix.alpaca.core.shared.SourceAuthNative")]
pub fn sign_in_stop_new<'l>(mut env: EnvUnowned<'l>, _class: JClass<'l>) -> jlong {
    env.with_env(|_env| -> Result<jlong> { Ok(insert_stop()) })
        .resolve::<ThrowRuntimeExAndDefault>()
}

/// Signals an in-flight [`sign_in`] to stop.
#[jni_mangle("nl.mattix.alpaca.core.shared.SourceAuthNative")]
pub fn sign_in_stop_set<'l>(mut env: EnvUnowned<'l>, _class: JClass<'l>, stop: jlong) {
    let _ = env.with_env(|env| -> Result<()> {
        stop_ref(env, stop)?.store(true, Ordering::Relaxed);
        Ok(())
    });
}

/// Frees a cancellation flag handle created by [`sign_in_stop_new`].
#[jni_mangle("nl.mattix.alpaca.core.shared.SourceAuthNative")]
pub fn sign_in_stop_close<'l>(mut env: EnvUnowned<'l>, _class: JClass<'l>, stop: jlong) {
    let _ = env.with_env(|_env| -> Result<()> {
        remove_stop(stop);
        Ok(())
    });
}

/// Runs interactive step-based sign-in, calling `steps.onStep(kind, text)` for each [`Step`].
#[jni_mangle("nl.mattix.alpaca.core.shared.SourceAuthNative")]
pub fn sign_in<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    held: jlong,
    stop: jlong,
    steps: JObject<'l>,
) {
    env.with_env(|env| -> Result<()> {
        let source = source_ref(env, held)?;
        let flag = stop_ref(env, stop)?;
        let done = source.sign_in(flag.as_ref(), &mut |step| {
            let (kind, text) = match step {
                Step::Open(url) => (STEP_OPEN, url),
                Step::Say(msg) => (STEP_SAY, msg),
            };
            if let Ok(jtext) = env.new_string(&text) {
                let _ = env.call_method(
                    &steps,
                    jni_str!("onStep"),
                    jni_sig!("(ILjava/lang/String;)V"),
                    &[JValue::Int(kind), JValue::Object(&jtext)],
                );
            }
        });
        if let Err(why) = done {
            return throw_message(env, &why);
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// Signs out of the source `held`.
#[jni_mangle("nl.mattix.alpaca.core.shared.SourceAuthNative")]
pub fn sign_out<'l>(mut env: EnvUnowned<'l>, _class: JClass<'l>, held: jlong) {
    env.with_env(|env| -> Result<()> {
        let source = source_ref(env, held)?;
        if let Err(why) = source.sign_out() {
            return throw_message(env, &why);
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// Returns the packed [`Setting`] rows for the source `held`.
#[jni_mangle("nl.mattix.alpaca.core.shared.SourcesNative")]
pub fn settings<'l>(mut env: EnvUnowned<'l>, _class: JClass<'l>, held: jlong) -> JByteArray<'l> {
    env.with_env(|env| -> Result<JByteArray<'l>> {
        let source = source_ref(env, held)?;
        match source.settings() {
            Ok(list) => env.byte_array_from_slice(&pack_settings(&list)),
            Err(why) => throw_message(env, &why),
        }
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Sets setting `id` to `value` on the source `held`.
#[jni_mangle("nl.mattix.alpaca.core.shared.SourcesNative")]
pub fn set<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    held: jlong,
    id: JString<'l>,
    value: JString<'l>,
) {
    env.with_env(|env| -> Result<()> {
        let source = source_ref(env, held)?;
        let id = id.to_string();
        let value = value.to_string();
        if let Err(why) = source.set(&id, &value) {
            return throw_message(env, &why);
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// Answers one packed [`Question`] at `page` (0-based), returning a packed [`Answer`].
#[jni_mangle("nl.mattix.alpaca.core.shared.SourcesNative")]
pub fn ask<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    held: jlong,
    question: JByteArray<'l>,
    page: jint,
) -> JByteArray<'l> {
    env.with_env(|env| -> Result<JByteArray<'l>> {
        let source = source_ref(env, held)?;
        let raw = env.convert_byte_array(&question)?;
        let Some(parsed) = unpack_question(&raw) else {
            return throw_message(env, "Malformed source question");
        };
        let page = u32::try_from(page).unwrap_or(0);
        match source.ask(&parsed, page) {
            Ok(answer) => env.byte_array_from_slice(&pack_answer(&answer)),
            Err(why) => throw_message(env, &why),
        }
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Returns the packed HTTP [`Sound::Stream`] address for `track` starting at `from_ms`.
#[jni_mangle("nl.mattix.alpaca.core.shared.SourcesNative")]
pub fn sound<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    held: jlong,
    track: JString<'l>,
    from_ms: jint,
) -> JByteArray<'l> {
    env.with_env(|env| -> Result<JByteArray<'l>> {
        let held = held_ref(env, held)?;
        let track = track.to_string();
        match held.source.sound(&track, from_ms) {
            Ok(Sound::Stream(addr)) => env.byte_array_from_slice(&pack_stream(&addr)),
            Ok(Sound::Pcm(reader)) => match cache_pcm_as_wav(&held.data_dir, &track, reader) {
                Ok(addr) => env.byte_array_from_slice(&pack_stream(&addr)),
                Err(why) => throw_message(env, &why),
            },
            Err(why) => throw_message(env, &why),
        }
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Renders a stereo 16-bit 44.1 kHz PCM source stream into a cached local WAV file so Android's
/// Media3 `DefaultDataSource` can play and seek it through the full EQ/DSP/visualizer pipeline.
fn cache_pcm_as_wav(
    data_dir: &Path,
    track: &str,
    mut reader: Box<dyn std::io::Read + Send>,
) -> std::result::Result<StreamAddress, String> {
    let dir = data_dir.join("pcm-cache");
    std::fs::create_dir_all(&dir).map_err(|e| format!("create pcm cache: {e}"))?;
    let safe: String = track
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let wav_path = dir.join(format!("{safe}.wav"));
    if !wav_path.is_file() {
        let mut pcm = Vec::new();
        reader
            .read_to_end(&mut pcm)
            .map_err(|e| format!("read pcm stream: {e}"))?;
        let data_len = u32::try_from(pcm.len()).unwrap_or(u32::MAX - 36);
        let seq = WAV_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp_path = dir.join(format!("{safe}.{seq}.wav.tmp"));
        let mut file =
            std::fs::File::create(&tmp_path).map_err(|e| format!("create wav cache: {e}"))?;
        let channels: u16 = 2;
        let bits: u16 = 16;
        let byte_rate = SAMPLE_RATE * u32::from(channels) * u32::from(bits / 8);
        let block_align = channels * (bits / 8);
        file.write_all(b"RIFF").map_err(|e| e.to_string())?;
        file.write_all(&(36u32.saturating_add(data_len)).to_le_bytes())
            .map_err(|e| e.to_string())?;
        file.write_all(b"WAVEfmt ").map_err(|e| e.to_string())?;
        file.write_all(&16u32.to_le_bytes())
            .map_err(|e| e.to_string())?;
        file.write_all(&1u16.to_le_bytes())
            .map_err(|e| e.to_string())?;
        file.write_all(&channels.to_le_bytes())
            .map_err(|e| e.to_string())?;
        file.write_all(&SAMPLE_RATE.to_le_bytes())
            .map_err(|e| e.to_string())?;
        file.write_all(&byte_rate.to_le_bytes())
            .map_err(|e| e.to_string())?;
        file.write_all(&block_align.to_le_bytes())
            .map_err(|e| e.to_string())?;
        file.write_all(&bits.to_le_bytes())
            .map_err(|e| e.to_string())?;
        file.write_all(b"data").map_err(|e| e.to_string())?;
        file.write_all(&data_len.to_le_bytes())
            .map_err(|e| e.to_string())?;
        file.write_all(&pcm[..data_len as usize])
            .map_err(|e| e.to_string())?;
        file.flush().map_err(|e| e.to_string())?;
        drop(file);
        std::fs::rename(&tmp_path, &wav_path).map_err(|e| format!("commit wav cache: {e}"))?;
    }
    Ok(StreamAddress {
        url: format!("file://{}", wav_path.display()),
        headers: Vec::new(),
        extension: "wav".into(),
        sought: false,
    })
}

/// Returns raw PNG/JPEG cover bytes for track or group `id`.
#[jni_mangle("nl.mattix.alpaca.core.shared.SourcesNative")]
pub fn picture<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    held: jlong,
    id: JString<'l>,
) -> JByteArray<'l> {
    env.with_env(|env| -> Result<JByteArray<'l>> {
        let source = source_ref(env, held)?;
        let id = id.to_string();
        match source.picture(&id) {
            Ok(bytes) => env.byte_array_from_slice(&bytes),
            Err(why) => throw_message(env, &why),
        }
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use alpaca_sources::{Group, StreamAddress, Track};

    #[test]
    fn available_lists_enabled_builtin_sources() {
        let bytes = pack_available();
        let mut read = In::new(&bytes);
        let count = read.count().unwrap();
        assert!(count >= 3, "expected at least 3 built-in sources");
        let mut ids = Vec::new();
        for _ in 0..count {
            ids.push((read.text().unwrap(), read.text().unwrap()));
        }
        assert!(ids
            .iter()
            .all(|(id, name)| !id.is_empty() && !name.is_empty()));
    }

    #[test]
    fn packs_and_unpacks_questions_answers_settings_and_streams() {
        let mut q = Out::default();
        q.int(Q_SEARCH);
        q.text("ambient");
        assert_eq!(
            unpack_question(&q.bytes()),
            Some(Question::Search("ambient".into()))
        );

        let mut pairs = Out::default();
        pairs.count(2);
        pairs.text("server");
        pairs.text("https://music.example");
        pairs.text("user");
        pairs.text("alice");
        assert_eq!(
            unpack_pairs(&pairs.bytes()),
            Some(vec![
                ("server".into(), "https://music.example".into()),
                ("user".into(), "alice".into()),
            ])
        );

        let answer = Answer {
            tracks: vec![Track {
                id: "t:1".into(),
                title: "Song".into(),
                artist: "Artist".into(),
                album: "Album".into(),
                length_ms: 123_000,
                number: 1,
                disc: 1,
                year: 2026,
                genre: "Electronic".into(),
                album_artist: "Artist".into(),
                rating: 0,
            }],
            groups: vec![Group {
                id: "a:1".into(),
                name: "Album".into(),
                detail: "Artist".into(),
                kind: Kind::Album,
            }],
            stamp: "1:1".into(),
            more: true,
            unknown: false,
        };
        let packed = pack_answer(&answer);
        let mut r = In::new(&packed);
        assert_eq!(r.count(), Some(1));
        assert_eq!(r.text().as_deref(), Some("t:1"));
        assert_eq!(r.text().as_deref(), Some("Song"));

        let stream = StreamAddress {
            url: "https://music.example/stream".into(),
            headers: vec![("Authorization".into(), "Bearer tok".into())],
            extension: "flac".into(),
            sought: true,
        };
        let sp = pack_stream(&stream);
        let mut sr = In::new(&sp);
        assert_eq!(sr.text().as_deref(), Some("https://music.example/stream"));
        assert_eq!(sr.text().as_deref(), Some("flac"));
        assert_eq!(sr.int(), Some(1));
        assert_eq!(sr.count(), Some(1));
    }

    #[test]
    fn packs_all_account_variants() {
        let none = pack_account(&Account::None);
        let mut r = In::new(&none);
        assert_eq!(r.int(), Some(ACCT_NONE));

        let out = pack_account(&Account::Out);
        let mut r = In::new(&out);
        assert_eq!(r.int(), Some(ACCT_OUT));

        let signed = pack_account(&Account::In("alice".into()));
        let mut r = In::new(&signed);
        assert_eq!(r.int(), Some(ACCT_IN));
        assert_eq!(r.text().as_deref(), Some("alice"));
    }

    #[test]
    fn stop_handle_stays_alive_for_in_flight_clone_after_remove() {
        let id = insert_stop();
        let in_flight = stops_table().lock().unwrap().get(&id).cloned().unwrap();
        assert!(!in_flight.load(Ordering::Relaxed));

        in_flight.store(true, Ordering::Relaxed);
        remove_stop(id);
        remove_stop(id);

        assert!(stops_table().lock().unwrap().get(&id).is_none());
        assert!(in_flight.load(Ordering::Relaxed));
    }
}
