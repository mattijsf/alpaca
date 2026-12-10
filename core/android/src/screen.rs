// SPDX-License-Identifier: GPL-3.0-or-later

//! The Media Library's window, laid out for a phone, as native methods of
//! `nl.mattix.alpaca.core.shared.ScreenNative`: the same window the desktop's app shows
//! ([`alpaca_browse::Window`]), over the index of the phone's music. A screen is a handle
//! (`long`) made by `screenOpen` and dropped by `screenClose`; every other method takes it
//! first, from one thread at a time, the one that draws.
//!
//! The view hands over its size and its touches, in pixels, and the keys; each frame it
//! asks the screen to step (`screenStep`), copies the pixels that changed, and takes what
//! the screen asks of it (`screenTaken`): to close, to show the keyboard, to play tracks;
//! and the covers it wants read ([`crate::covers`]).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use alpaca_browse::{Art, Asked, Covers, Window, REFRESH};
use alpaca_library::Index;
use alpaca_shelves::Asks;
use alpaca_sources::MusicSource;
use alpaca_ui::browser::{Browser, Outcome, Pane};
use alpaca_ui::panel::Palette;
use alpaca_ui::text::UiFonts;
use alpaca_ui::{Canvas, Rect};
use jni::errors::{Error, Result, ThrowRuntimeExAndDefault};
use jni::objects::{JByteArray, JClass, JIntArray, JLongArray, JString};
use jni::sys::{jboolean, jfloat, jint, jlong};
use jni::{jni_mangle, EnvUnowned};

use crate::covers::Phone;
use crate::packed::{In, Out};
use crate::sources::clone_source;

/// How long a question of the screen waits for a scan of the index that is writing.
const PATIENCE: Duration = Duration::from_millis(100);

/// What the step says of the screen, as flags.
const DREW: jint = 1;
/// The pixels are new or of another size: the view takes them whole.
const WHOLE: jint = 2;
/// A source is being asked, or what was asked is still to be taken: the view steps again
/// soon though nothing moves.
const BUSY: jint = 4;
/// A list a finger threw still moves: the view steps again at its next frame.
const MOVING: jint = 8;
/// The compact search caret is blinking: the view steps again on a light cadence.
const BLINKING: jint = 16;

/// The kinds of what the screen asks of the view, as `screenTaken` packs them.
const CLOSE: i32 = 1;
const KEYBOARD: i32 = 2;
const PLAY: i32 = 3;
const ENQUEUE: i32 = 4;

/// The fonts of the phone's own windows, the first that is there: Android's own, as its
/// apps are written in.
const REGULAR: &[&str] = &[
    "/system/fonts/RobotoStatic-Regular.ttf",
    "/system/fonts/Roboto-Regular.ttf",
];
const BOLD: &[&str] = &["/system/fonts/RobotoStatic-Medium.ttf"];
/// Fallback symbol fonts for glyphs not present in Roboto (stars, notes, arrows, etc.).
const FALLBACKS: &[&str] = &[
    "/system/fonts/NotoSansSymbols-Regular-Subsetted.ttf",
    "/system/fonts/NotoSansSymbols-Regular-Subsetted2.ttf",
];

/// The window, what it shows and what it asked for.
pub(crate) struct Screen {
    window: Window,
    /// The covers of the albums in sight, and the large one of the album picked.
    pub(crate) covers: Covers<Phone>,
    pub(crate) large: Covers<Phone>,
    index: Option<Index>,
    asks: Asks,
    fonts: UiFonts,
    /// How many pixels a unit is: the screen's density.
    scale: f32,
    /// What the window asked of the view, not taken yet.
    asked: Vec<Asked>,
    /// Location (URI or path) of the track currently playing, if any.
    playing: Option<PathBuf>,
    /// Live built-in music sources attached to the screen.
    sources: Vec<Arc<dyn MusicSource>>,
    /// Source ids that are currently signed out.
    signed_out: Vec<String>,
}

/// A screen the view holds.
struct Held {
    screen: Mutex<Screen>,
}

/// The screen behind the handle `held`, for this call alone.
pub(crate) fn with<T>(held: jlong, act: impl FnOnce(&mut Screen) -> T) -> Result<T> {
    if held == 0 {
        return Err(Error::NullPtr("screen handle"));
    }
    // SAFETY: the handle is a pointer `screen_open` made with `Box::into_raw`, alive until
    // `screen_close`, which the Kotlin side calls once and after every other call.
    let held = unsafe { &*(held as *const Held) };
    let mut screen = held
        .screen
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    Ok(act(&mut screen))
}

impl Screen {
    fn open(file: &str, dark: bool) -> Screen {
        let palette = if dark {
            Palette::dark()
        } else {
            Palette::light()
        };
        let mut browser = Browser::new("Library", Vec::new(), palette);
        browser.placeholder = "Search".into();
        browser.list_mut(Pane::Albums).set_pictured(true);
        browser.set_compact(true);
        let mut window = Window::new(browser, (0, 0));
        // the phone's music is a catalog: there are no folders of files on a phone
        window.files = false;
        let index = Index::open(Path::new(file)).ok();
        if let Some(index) = index.as_ref() {
            let _ = index.set_patience(PATIENCE);
        }
        let read = |paths: &[&str]| paths.iter().find_map(|path| std::fs::read(path).ok());
        let fallbacks = FALLBACKS
            .iter()
            .filter_map(|path| std::fs::read(path).ok())
            .collect();
        Screen {
            window,
            covers: Covers::default(),
            large: Covers::few(4, Phone::default()),
            index,
            asks: Asks::default(),
            fonts: UiFonts::new(read(REGULAR), read(BOLD)).with_fallbacks(fallbacks),
            scale: 1.0,
            asked: Vec::new(),
            playing: None,
            sources: Vec::new(),
            signed_out: Vec::new(),
        }
    }

    /// Does what a touch or a key came to.
    fn did(&mut self, outcome: Outcome) {
        let asked = self.window.act(
            outcome,
            self.index.as_ref(),
            (&mut self.asks, &self.sources),
        );
        if asked != Asked::Nothing {
            self.asked.push(asked);
        }
    }

    /// Follows the index and the sources, and draws where something changed.
    fn step(&mut self) -> jint {
        let mut flags = 0;
        if let Some(index) = self.index.as_ref() {
            let asked = self
                .window
                .ready(index, &mut self.asks, (&self.sources, &self.signed_out));
            if asked != Asked::Nothing {
                self.asked.push(asked);
            }
        }
        let window = &mut self.window;
        // a list a finger threw goes on
        window.browser.animate(Instant::now());
        window.browser.status = match self.index.as_ref() {
            None => "The library has no index".into(),
            Some(_) => window.says(),
        };
        window.browser.note = window.note();
        // the phone has no folders to add: only what asks the sources again
        window.browser.extra = window.offer(true).filter(|offer| offer == REFRESH);
        let (stamp, pages) = window.shows(self.index.as_ref(), (0, self.playing.as_deref(), &[]));
        let (covers, large) = (&mut self.covers, &mut self.large);
        let art = match self.index.as_ref() {
            Some(index) => window.pictures((index, &pages), (covers, large), self.scale),
            None => Art::default(),
        };
        let of = |album| self.covers.of(album);
        let shown = art.with(&of);
        let painted = window.paint(&mut self.fonts, (true, self.scale), (stamp, pages), &shown);
        if painted.changed.is_some() {
            flags |= DREW;
        }
        if painted.whole {
            flags |= WHOLE;
        }
        if window.browser.moving() {
            flags |= MOVING;
        }
        if window.browser.blinking() {
            flags |= BLINKING;
        }
        if window.asking || self.asks.waiting() || !self.asked.is_empty() {
            flags |= BUSY;
        }
        flags
    }
}

/// Opens the library's window over the index in `file`, in the dark colors or the light.
#[jni_mangle("nl.mattix.alpaca.core.shared.ScreenNative")]
pub fn screen_open<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    file: JString<'l>,
    dark: jboolean,
) -> jlong {
    env.with_env(|env| -> Result<jlong> {
        let file = file.try_to_string(env)?;
        let held = Held {
            screen: Mutex::new(Screen::open(&file, dark)),
        };
        Ok(Box::into_raw(Box::new(held)) as jlong)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Drops the screen; the handle is dead after.
#[jni_mangle("nl.mattix.alpaca.core.shared.ScreenNative")]
pub fn screen_close<'l>(mut env: EnvUnowned<'l>, _class: JClass<'l>, held: jlong) {
    env.with_env(|_env| -> Result<()> {
        if held != 0 {
            // SAFETY: the handle is the pointer `screen_open` made, given back once by the
            // Kotlin side, which makes no call on it after.
            drop(unsafe { Box::from_raw(held as *mut Held) });
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// The view is `w` by `h` pixels, `density` pixels a unit.
#[jni_mangle("nl.mattix.alpaca.core.shared.ScreenNative")]
pub fn screen_size<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    held: jlong,
    w: jint,
    h: jint,
    density: jfloat,
    bottom_inset: jint,
) {
    env.with_env(|_env| {
        with(held, |screen| {
            screen.scale = density.max(0.5);
            let units = |pixels: jint| (pixels as f32 / screen.scale).floor() as i32;
            screen.window.browser.set_size(units(w), units(h));
            screen
                .window
                .browser
                .set_bottom_inset(units(bottom_inset).max(0));
        })
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// A finger went down (0), moved (1) or came up (2) at `x`, `y` in pixels; another kind
/// (3) lets go of it with nothing done, as when the system takes the gesture.
#[jni_mangle("nl.mattix.alpaca.core.shared.ScreenNative")]
pub fn screen_touch<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    held: jlong,
    kind: jint,
    x: jfloat,
    y: jfloat,
) {
    env.with_env(|_env| {
        with(held, |screen| {
            let (scale, now) = (screen.scale, Instant::now());
            let at = (x / scale, y / scale);
            let browser = &mut screen.window.browser;
            let outcome = match kind {
                0 => browser.touch_down(&mut screen.fonts, at, scale, now),
                1 => browser.touch_move(&mut screen.fonts, at, scale, now),
                2 => browser.touch_up(at, now),
                _ => {
                    browser.let_go();
                    Outcome::Changed
                }
            };
            screen.did(outcome);
        })
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// A key by its name: `back`, `delete`, `return` and the like.
#[jni_mangle("nl.mattix.alpaca.core.shared.ScreenNative")]
pub fn screen_key<'l>(mut env: EnvUnowned<'l>, _class: JClass<'l>, held: jlong, key: JString<'l>) {
    env.with_env(|env| -> Result<()> {
        let key = key.try_to_string(env)?;
        with(held, |screen| {
            let outcome = screen.window.browser.key(&key);
            screen.did(outcome);
        })
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// Text typed on the keyboard.
#[jni_mangle("nl.mattix.alpaca.core.shared.ScreenNative")]
pub fn screen_text<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    held: jlong,
    text: JString<'l>,
) {
    env.with_env(|env| -> Result<()> {
        let text = text.try_to_string(env)?;
        with(held, |screen| {
            let outcome = screen.window.browser.typed(&text);
            screen.did(outcome);
        })
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// Tells the screen whether the soft keyboard is currently accepting input for the search field.
#[jni_mangle("nl.mattix.alpaca.core.shared.ScreenNative")]
pub fn screen_keyboard<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    held: jlong,
    open: jboolean,
) {
    env.with_env(|_env| {
        with(held, |screen| {
            screen.window.browser.set_searching(open);
        })
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// Attaches the live built-in music source handles and packed list of signed-out source ids.
#[jni_mangle("nl.mattix.alpaca.core.shared.ScreenNative")]
pub fn screen_sources<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    held: jlong,
    handles: JLongArray<'l>,
    signed_out: JByteArray<'l>,
) {
    env.with_env(|env| -> Result<()> {
        let count = handles.len(env)?;
        let mut raw = vec![0i64; count];
        if count > 0 {
            handles.get_region(env, 0, &mut raw)?;
        }
        let sources: Vec<Arc<dyn MusicSource>> = raw.into_iter().filter_map(clone_source).collect();
        let bytes = env.convert_byte_array(&signed_out)?;
        let mut reader = In::new(&bytes);
        let out_count = reader.count().unwrap_or(0);
        let mut out = Vec::with_capacity(out_count);
        for _ in 0..out_count {
            if let Some(id) = reader.text() {
                out.push(id);
            }
        }
        with(held, |screen| {
            screen.sources = sources;
            screen.signed_out = out;
        })
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// Tells the screen the location (URI or path) of the track currently playing, or null/empty if none,
/// and whether playback is actively running (animating the playing indicator).
#[jni_mangle("nl.mattix.alpaca.core.shared.ScreenNative")]
pub fn screen_playing<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    held: jlong,
    location: JString<'l>,
    active: jboolean,
) {
    env.with_env(|env| -> Result<()> {
        let playing = if location.is_null() {
            None
        } else {
            let text = location.try_to_string(env)?;
            (!text.is_empty()).then(|| PathBuf::from(text))
        };
        with(held, |screen| {
            screen.playing = playing;
            screen.window.browser.set_playing_active(active);
        })
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// Follows the index and the sources and draws where something changed: the flags say
/// whether it drew (`DREW`), whether the pixels are new (`WHOLE`) and whether it is
/// to step again soon (BUSY).
#[jni_mangle("nl.mattix.alpaca.core.shared.ScreenNative")]
pub fn screen_step<'l>(mut env: EnvUnowned<'l>, _class: JClass<'l>, held: jlong) -> jint {
    env.with_env(|_env| with(held, Screen::step))
        .resolve::<ThrowRuntimeExAndDefault>()
}

/// The pixels' size and the part the last drawing changed: width, height, left, top,
/// width, height.
#[jni_mangle("nl.mattix.alpaca.core.shared.ScreenNative")]
pub fn screen_frame<'l>(mut env: EnvUnowned<'l>, _class: JClass<'l>, held: jlong) -> JIntArray<'l> {
    env.with_env(|env| -> Result<JIntArray<'l>> {
        let frame = with(held, |screen| {
            let (canvas, changed) = (&screen.window.canvas, screen.window.changed);
            [
                canvas.w,
                canvas.h,
                changed.left,
                changed.top,
                changed.width,
                changed.height,
            ]
        })?;
        let array = env.new_int_array(frame.len())?;
        array.set_region(env, 0, &frame)?;
        Ok(array)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Copies the pixels into `out`, row after row, `0xAARRGGBB` each, when it holds as many:
/// with `whole` all of them, else the rows of the part the last drawing changed, each at
/// its place.
#[jni_mangle("nl.mattix.alpaca.core.shared.ScreenNative")]
pub fn screen_pixels<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    held: jlong,
    out: JIntArray<'l>,
    whole: jboolean,
) {
    env.with_env(|env| -> Result<()> {
        let length = out.len(env)?;
        with(held, |screen| -> Result<()> {
            let canvas = &screen.window.canvas;
            if canvas.pixels.len() != length {
                return Ok(());
            }
            let part = if whole {
                Rect::new(0, 0, canvas.w, canvas.h)
            } else {
                screen.window.changed
            };
            for (from, row) in rows(canvas, part) {
                // the same bits, as Java has an int
                let ints: Vec<i32> = row.iter().map(|p| *p as i32).collect();
                out.set_region(env, from, &ints)?;
            }
            Ok(())
        })?
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// The rows of `part` that lie on `canvas`, each with where it starts among the pixels.
fn rows(canvas: &Canvas, part: Rect) -> impl Iterator<Item = (jint, &[u32])> {
    let part = part.cut_to(&Rect::new(0, 0, canvas.w, canvas.h));
    let width = part.width.max(0) as usize;
    let tall = if width > 0 {
        part.top..part.bottom()
    } else {
        0..0
    };
    tall.map(move |y| {
        let from = y * canvas.w + part.left;
        let at = from as usize;
        (from, &canvas.pixels[at..at + width])
    })
}

/// What the window asked of the view since it was last asked, packed: how many, then for
/// each its kind (`CLOSE`, `KEYBOARD`, `PLAY`, `ENQUEUE`), where to play from (-1 for
/// the start), how many tracks and each track's location, title, artist and length.
#[jni_mangle("nl.mattix.alpaca.core.shared.ScreenNative")]
pub fn screen_taken<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    held: jlong,
) -> JByteArray<'l> {
    env.with_env(|env| -> Result<JByteArray<'l>> {
        let asked = with(held, |screen| std::mem::take(&mut screen.asked))?;
        env.byte_array_from_slice(&taken(&asked))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// `asked` as `screenTaken` packs it.
fn taken(asked: &[Asked]) -> Vec<u8> {
    let mut out = Out::default();
    let wanted: Vec<(i32, i64, &[alpaca_library::Track])> = asked
        .iter()
        .filter_map(|asked| match asked {
            Asked::Close => Some((CLOSE, -1, &[][..])),
            Asked::Write => Some((KEYBOARD, -1, &[][..])),
            Asked::Play(tracks, from) => {
                let from = from.map_or(-1, |at| at as i64);
                Some((PLAY, from, tracks.as_slice()))
            }
            Asked::Enqueue(tracks) => Some((ENQUEUE, -1, tracks.as_slice())),
            Asked::Nothing | Asked::Folders => None,
        })
        .collect();
    out.count(wanted.len());
    for (kind, from, tracks) in wanted {
        out.int(kind);
        out.long(from);
        out.count(tracks.len());
        for track in tracks {
            out.text(&track.location);
            out.text(&track.title);
            out.text(&track.artist);
            out.int(track.length_ms);
        }
    }
    out.bytes()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use alpaca_library::scan::{no_artists, scan, Job};
    use alpaca_library::{Catalog, Index, Read};
    use alpaca_ui::browser::Pane;

    use alpaca_ui::{Canvas, Rect};

    use super::{rows, taken, Asked, Screen, BLINKING, BUSY, DREW, WHOLE};
    use crate::packed::In;

    const PLACE: &str = "content://media/external/audio/media/";

    /// A screen of 400 by 760 units, three pixels a unit, over an index in a file with a
    /// phone of two albums.
    fn screen(name: &str) -> Screen {
        let file = alpaca_scratch::folder(name).join("music.db");
        let index = Index::open(&file).unwrap();
        let read = |artist: &str, album: &str, number: i32, title: &str| Read {
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            track: number,
            length_ms: 200_000,
            ..Read::default()
        };
        let catalogs = [Catalog {
            key: "phone".into(),
            name: "This Phone".into(),
            place: PLACE.into(),
            stamp: "1".into(),
        }];
        let job = Job {
            folders: &[],
            list: &|_| None,
            read: &|_| None,
            stop: &AtomicBool::new(false),
            catalogs: &catalogs,
            page: &|_, _| {
                let tracks = vec![
                    ("10".to_string(), read("Apple", "Core", 1, "Seed")),
                    ("11".to_string(), read("Apple", "Core", 2, "Pip")),
                    ("20".to_string(), read("Sky", "Clouds", 1, "Mist")),
                ];
                Some((tracks, false))
            },
            artists: &no_artists,
        };
        scan(&index, &job, &mut |_| {}).unwrap();
        let mut screen = Screen::open(&file.to_string_lossy(), true);
        screen.scale = 3.0;
        screen.window.browser.set_size(400, 760);
        screen
    }

    /// A tap on the middle of row `row` of the list in front.
    fn tap(screen: &mut Screen, row: i32) {
        let browser = &screen.window.browser;
        let pane = browser.front();
        let at = browser.rect(pane);
        let high = browser.list(pane).row_height();
        let (x, y) = (at.left + 20, at.top + 6 + row * high + high / 2);
        let scale = screen.scale;
        let pressed = screen.window.browser.press(&mut screen.fonts, x, y, scale);
        screen.did(pressed);
        let released = screen.window.browser.release(x, y, false);
        screen.did(released);
    }

    #[test]
    fn the_window_is_laid_out_for_the_phone_and_drawn_where_it_changed() {
        let mut screen = screen("screen-draws");
        assert!(screen.window.browser.compact());
        let first = screen.step();
        assert_eq!(first & (DREW | WHOLE), DREW | WHOLE);
        assert_eq!(
            (screen.window.canvas.w, screen.window.canvas.h),
            (1200, 2280)
        );
        assert_eq!(screen.step() & (DREW | WHOLE), 0, "nothing changed");
        // the phone is a source of its own down the side, and there are no files
        let names: Vec<&str> = screen
            .window
            .sources
            .iter()
            .map(|s| s.name.as_str())
            .collect();
        assert_eq!(names, ["This Phone"]);
        // With only a single local source, the top-left shows the plain Library title (no source dropdown)
        assert_eq!(
            screen.window.browser.spot(50, 27),
            None,
            "single source hides redundant source switcher"
        );
        assert_eq!(screen.window.browser.status, "3 tracks");
        assert_eq!(
            screen.window.browser.extra, None,
            "no folders to add on a phone"
        );
        assert_eq!(
            first & BLINKING,
            0,
            "caret does not blink before keyboard opens"
        );
        screen.window.browser.set_searching(true);
        assert_ne!(screen.step() & BLINKING, 0, "caret blinks while searching");
        screen.window.browser.set_searching(false);
        assert_eq!(
            screen.step() & BLINKING,
            0,
            "caret stops blinking when keyboard closes"
        );
    }

    #[test]
    fn the_rows_of_a_changed_part_are_those_on_the_canvas() {
        let mut canvas = Canvas::new(4, 3);
        canvas.pixels = (0..12).collect();
        let got: Vec<(i32, Vec<u32>)> = rows(&canvas, Rect::new(1, 1, 2, 5))
            .map(|(from, row)| (from, row.to_vec()))
            .collect();
        assert_eq!(got, [(5, vec![5, 6]), (9, vec![9, 10])]);
        let off = rows(&canvas, Rect::new(-3, 0, 2, 3));
        assert_eq!(off.count(), 0, "nothing of it is on the canvas");
    }

    fn tap_chip(screen: &mut Screen, index: usize) {
        let y = 56 + 18;
        let x = (16..384)
            .find(|&x| {
                screen.window.browser.spot(x, y) == Some(alpaca_ui::browser::Spot::Chip(index))
            })
            .expect("chip hit rect");
        let scale = screen.scale;
        let pressed = screen.window.browser.press(&mut screen.fonts, x, y, scale);
        screen.did(pressed);
        let released = screen.window.browser.release(x, y, false);
        screen.did(released);
    }

    #[test]
    fn with_one_album_the_row_of_all_of_them_shows_its_cover() {
        let mut screen = screen("screen-lone-album");
        screen.step();
        // Opens directly on Albums; tap the Music chip (index 1), then Björk
        assert_eq!(screen.window.browser.front(), Pane::Albums);
        tap_chip(&mut screen, 1);
        screen.step();
        let albums = |screen: &Screen| screen.window.browser.list(Pane::Albums).stand_in();
        assert_eq!(albums(&screen), None, "every artist: two albums");
        tap(&mut screen, 2);
        screen.step();
        assert_eq!(screen.window.browser.front(), Pane::Albums);
        assert_eq!(albums(&screen), Some((0, 1)), "one album");
    }

    #[test]
    fn a_tap_on_a_place_an_artist_an_album_and_a_track_plays_it() {
        let mut screen = screen("screen-plays");
        screen.step();
        // Opens directly on Albums; tap the Music chip (index 1) to browse Artists
        assert_eq!(screen.window.browser.front(), Pane::Albums);
        tap_chip(&mut screen, 1);
        screen.step();
        assert_eq!(screen.window.browser.front(), Pane::Artists);
        // Apple, after the row of all of them
        tap(&mut screen, 1);
        screen.step();
        assert_eq!(screen.window.browser.front(), Pane::Albums);
        // Core
        tap(&mut screen, 1);
        screen.step();
        assert_eq!(screen.window.browser.front(), Pane::Tracks);
        // Pip, the second of the album: a single tap plays the album from it without keeping selection
        tap(&mut screen, 1);
        let flags = screen.step();
        assert_ne!(flags & BUSY, 0, "what is asked is still to be taken");
        assert_eq!(screen.window.browser.list(Pane::Tracks).chosen(), None);
        let asked = std::mem::take(&mut screen.asked);
        let [Asked::Play(tracks, from)] = &asked[..] else {
            panic!("asked {asked:?}");
        };
        let titles: Vec<&str> = tracks.iter().map(|t| t.title.as_str()).collect();
        assert_eq!((titles, *from), (vec!["Seed", "Pip"], Some(1)));
        assert_eq!(tracks[1].location, format!("{PLACE}11"));
        let scale = screen.scale;
        // Finish the slide transition, then verify setting/clearing the playing track redraws
        screen
            .window
            .browser
            .animate(std::time::Instant::now() + std::time::Duration::from_millis(250));
        screen.step();
        assert_eq!(screen.step() & DREW, 0, "steady state before marking");
        screen.playing = Some(std::path::PathBuf::from(format!("{PLACE}10")));
        assert_ne!(screen.step() & DREW, 0, "marking playing track redraws");
        assert_eq!(screen.step() & DREW, 0, "steady state does not redraw");
        screen.playing = None;
        assert_ne!(screen.step() & DREW, 0, "clearing playing track redraws");
        // Back twice to the root Artists view, and once more closes
        let back = |screen: &mut Screen| {
            let outcome = screen.window.browser.key("back");
            screen.did(outcome);
        };
        for _ in 0..2 {
            back(&mut screen);
        }
        assert_eq!(screen.window.browser.front(), Pane::Artists);
        back(&mut screen);
        assert_eq!(screen.asked, [Asked::Close]);
        screen.asked.clear();
        // Close button in the top-right nav bar also emits Asked::Close
        let (close_x, close_y) = (400 - 16 - 18, 56 / 2);
        let pressed = screen
            .window
            .browser
            .press(&mut screen.fonts, close_x, close_y, scale);
        screen.did(pressed);
        let released = screen.window.browser.release(close_x, close_y, false);
        screen.did(released);
        assert_eq!(screen.asked, [Asked::Close]);
    }

    #[test]
    fn what_is_asked_is_packed_for_the_view() {
        let track = |title: &str| alpaca_library::Track {
            location: format!("{PLACE}{title}"),
            title: title.into(),
            artist: "Sky".into(),
            length_ms: 1000,
            ..alpaca_library::Track::default()
        };
        let asked = [
            Asked::Write,
            Asked::Play(vec![track("a"), track("b")], Some(1)),
            Asked::Folders,
            Asked::Enqueue(vec![track("c")]),
            Asked::Close,
        ];
        let bytes = taken(&asked);
        let mut from = In::new(&bytes);
        assert_eq!(from.count(), Some(4), "what the view cannot do is left out");
        let mut said = Vec::new();
        for _ in 0..4 {
            let (kind, at) = (from.int().unwrap(), from.long().unwrap());
            let mut titles = Vec::new();
            for _ in 0..from.count().unwrap() {
                let location = from.text().unwrap();
                let title = from.text().unwrap();
                assert_eq!(location, format!("{PLACE}{title}"));
                assert_eq!(
                    (from.text().unwrap(), from.int().unwrap()),
                    ("Sky".to_string(), 1000)
                );
                titles.push(title);
            }
            said.push((kind, at, titles));
        }
        assert_eq!(from.int(), None);
        let none: Vec<String> = Vec::new();
        assert_eq!(
            said,
            [
                (2, -1, none.clone()),
                (3, 1, vec!["a".to_string(), "b".to_string()]),
                (4, -1, vec!["c".to_string()]),
                (1, -1, none),
            ]
        );
    }
}
