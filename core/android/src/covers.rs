// SPDX-License-Identifier: GPL-3.0-or-later

//! The covers the library's window shows on a phone. The window asks for them as the
//! desktop's does ([`alpaca_browse::Covers`]); the phone's are read by the view, from the
//! phone's media index, since a track there is an address of it and no file the core can
//! open. Each frame the view takes what is wanted (`screenCovers`), reads it off the thread
//! that draws, and hands each back (`screenCover`): native methods of
//! `nl.mattix.alpaca.core.shared.CoverNative`, on a screen's handle.

use alpaca_browse::{Answer, Ask, Read, Reader, Where};
use alpaca_ui::paint::Picture;
use jni::errors::{Result, ThrowRuntimeExAndDefault};
use jni::objects::{JByteArray, JClass, JIntArray};
use jni::sys::{jint, jlong};
use jni::{jni_mangle, EnvUnowned};

use crate::packed::Out;
use crate::screen::with;

/// Which of the window's covers an ask is of: those of its lists, or the large one in the
/// card over the tracks.
pub(crate) const LISTS: jint = 0;
pub(crate) const LARGE: jint = 1;

/// What the view found, as `screenCover` is told; anything else is no cover (0).
const FOUND: jint = 1;
const LET_GO: jint = 2;

/// The view as a [`Reader`]: what is asked waits for the view to take it, and what the view
/// read waits for the window to take it.
#[derive(Default)]
pub(crate) struct Phone {
    wanted: Vec<Ask>,
    came: Vec<Answer>,
}

impl Reader for Phone {
    fn ask(&mut self, ask: Ask) -> bool {
        // the phone's covers are of its tracks; a source's would be the source's to give
        if !matches!(ask.from, Where::Track(_)) {
            return false;
        }
        self.wanted.push(ask);
        true
    }

    fn answers(&mut self) -> Vec<Answer> {
        std::mem::take(&mut self.came)
    }
}

/// The covers wanted of the window's lists and of its card, `(lists, large)`, packed as
/// `screenCovers` gives them: how many, then for each which it is of ([`LISTS`],
/// [`LARGE`]), the album, the generation, the side in pixels and the track's address.
pub(crate) fn wanted((lists, large): (&mut Phone, &mut Phone)) -> Vec<u8> {
    let mut out = Out::default();
    let lists = std::mem::take(&mut lists.wanted)
        .into_iter()
        .map(|ask| (LISTS, ask));
    let large = std::mem::take(&mut large.wanted)
        .into_iter()
        .map(|ask| (LARGE, ask));
    let all: Vec<(jint, Ask)> = lists.chain(large).collect();
    out.count(all.len());
    for (which, ask) in all {
        let Where::Track(location) = &ask.from else {
            continue;
        };
        out.int(which);
        out.long(ask.album);
        out.long(ask.generation);
        out.int(ask.side);
        out.text(location);
    }
    out.bytes()
}

/// What the view found for a cover: `found` says whether it is a picture of `w` by `h`
/// `pixels`, `0xAARRGGBB` row after row, none, or one let go unread.
pub(crate) fn read(found: jint, (w, h): (i32, i32), pixels: Option<Vec<u32>>) -> Read {
    match (found, pixels) {
        (FOUND, Some(pixels)) if w > 0 && h > 0 && pixels.len() == (w * h) as usize => {
            Read::Cover(Picture { w, h, pixels })
        }
        (LET_GO, _) => Read::LetGo,
        _ => Read::None,
    }
}

/// The covers the window wants read, packed as `wanted` packs them. Each is asked for once.
#[jni_mangle("nl.mattix.alpaca.core.shared.CoverNative")]
pub fn screen_covers<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    held: jlong,
) -> JByteArray<'l> {
    env.with_env(|env| -> Result<JByteArray<'l>> {
        let bytes = with(held, |screen| {
            wanted((screen.covers.reader(), screen.large.reader()))
        })?;
        env.byte_array_from_slice(&bytes)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// What the view read for the cover of `album` of `which` (`LISTS`, `LARGE`), asked
/// for the index as ordered at `generation`, `side` pixels a side: `found` says whether it
/// is the picture `pixels` of `w` by `h` (null for none), none, or one let go unread.
#[allow(clippy::too_many_arguments)] // one cover, as the view has it, in one call
#[jni_mangle("nl.mattix.alpaca.core.shared.CoverNative")]
pub fn screen_cover<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    held: jlong,
    which: jint,
    album: jlong,
    generation: jlong,
    side: jint,
    found: jint,
    w: jint,
    h: jint,
    pixels: JIntArray<'l>,
) {
    env.with_env(|env| -> Result<()> {
        let pixels = if pixels.is_null() {
            None
        } else {
            let mut ints = vec![0; pixels.len(env)?];
            pixels.get_region(env, 0, &mut ints)?;
            // the same bits, as Rust has them
            Some(ints.into_iter().map(|p| p as u32).collect())
        };
        let read = read(found, (w, h), pixels);
        let answer = Answer {
            album,
            generation,
            side,
            read,
        };
        with(held, |screen| {
            let covers = if which == LARGE {
                &mut screen.large
            } else {
                &mut screen.covers
            };
            covers.reader().came.push(answer);
        })
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

#[cfg(test)]
mod tests {
    use alpaca_browse::{Ask, Read, Reader, Where};

    use super::{read, wanted, Phone, FOUND, LARGE, LET_GO, LISTS};
    use crate::packed::In;

    fn ask(album: i64, from: Where) -> Ask {
        Ask {
            album,
            generation: 3,
            from,
            side: 48,
        }
    }

    #[test]
    fn what_is_wanted_is_packed_once_and_a_sources_album_is_not_asked_of_the_phone() {
        let (mut lists, mut large) = (Phone::default(), Phone::default());
        assert!(lists.ask(ask(5, Where::Track("content://a/5".into()))));
        assert!(!lists.ask(ask(6, Where::Lent("shop".into(), "x".into()))));
        assert!(large.ask(ask(7, Where::Track("content://a/7".into()))));
        let bytes = wanted((&mut lists, &mut large));
        let mut read = In::new(&bytes);
        assert_eq!(read.count(), Some(2));
        let one = |read: &mut In| {
            (
                read.int().unwrap(),
                read.long().unwrap(),
                read.long().unwrap(),
                read.int().unwrap(),
                read.text().unwrap(),
            )
        };
        assert_eq!(one(&mut read), (LISTS, 5, 3, 48, "content://a/5".into()));
        assert_eq!(one(&mut read), (LARGE, 7, 3, 48, "content://a/7".into()));
        let again = wanted((&mut lists, &mut large));
        assert_eq!(In::new(&again).count(), Some(0), "each is asked for once");
    }

    #[test]
    fn what_the_view_found_is_a_picture_none_or_let_go() {
        let picture = read(FOUND, (2, 1), Some(vec![1, 2]));
        assert!(matches!(picture, Read::Cover(p) if p.w == 2 && p.pixels == [1, 2]));
        assert!(
            matches!(read(FOUND, (2, 2), Some(vec![1])), Read::None),
            "short"
        );
        assert!(matches!(read(0, (0, 0), None), Read::None));
        assert!(matches!(read(LET_GO, (0, 0), None), Read::LetGo));
    }
}
