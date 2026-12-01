// SPDX-License-Identifier: GPL-3.0-or-later

//! The playlists the music sources have, as a library keeps them while it shows: each
//! with what its source is known by, the sources' one after the other.

use alpaca_sources::{Group, Question};

use crate::looks::{source, Sources};
use crate::Shelf;

/// The most playlists a source is taken to have.
const LISTS: usize = 1000;

/// A playlist, with what its source is known by.
pub type Listed = (String, Group);

/// The playlists of the sources `shelves` as they answered so far; a playlist with no id
/// has no tracks to ask for and is left out. A source that has not said them, or could
/// not just now, keeps those it has among `before`; one among `out`, which nobody is
/// signed in to, has none and is not asked. With `ask` a source whose answer is not
/// there is asked for it.
///
/// Gives the playlists when they are others than `before`, and whether a source is being
/// asked.
pub fn gathered(
    shelves: &[Shelf],
    (asks, sources): &mut Sources,
    out: &[String],
    ask: bool,
    before: &[Listed],
) -> (Option<Vec<Listed>>, bool) {
    let mut asking = false;
    // what each source somebody is signed in to said, by what the source is known by
    let mut said = Vec::new();
    for shelf in shelves {
        let source = source(sources, shelf);
        let Some(source) = source.filter(|_| !out.contains(&shelf.key)) else {
            continue;
        };
        asking |= ask && asks.get(source, &Question::Playlists, LISTS).is_none();
        said.push((&shelf.key, asks.known(source, &Question::Playlists)));
    }
    let now = said.iter().flat_map(|(key, answer)| {
        let answered = answer.iter().flat_map(|answer| answer.groups.iter());
        let kept = before.iter().filter(|(of, _)| of == *key);
        let kept = kept.filter(|_| answer.is_none()).map(|(_, list)| list);
        let lists = answered.chain(kept).filter(|list| !list.id.is_empty());
        lists.map(move |list| (*key, list))
    });
    if now.clone().eq(before.iter().map(|(key, list)| (key, list))) {
        return (None, asking);
    }
    let lists = now.map(|(key, list)| (key.clone(), list.clone()));
    (Some(lists.collect()), asking)
}

/// Where among `lists` the playlist of the source known by `key` is that the source knows
/// by `id`: a playlist is the one it was by these two, whatever it is called now.
pub fn found_again(lists: &[Listed], (key, id): (&str, &str)) -> Option<usize> {
    lists
        .iter()
        .position(|(of, list)| of == key && list.id == id)
}

/// Lets go of what the sources said of the playlists that show, so that they are asked
/// again: the tracks of the playlist `picked`, and the playlists of its source; with
/// `all`, the playlists of every source.
pub fn forgotten(
    shelves: &[Shelf],
    (asks, sources): &mut Sources,
    picked: Option<&Listed>,
    all: bool,
) {
    for shelf in shelves {
        let Some(source) = source(sources, shelf) else {
            continue;
        };
        let its = picked.filter(|(key, _)| *key == shelf.key);
        if let Some((_, list)) = its {
            asks.forget_one(source, &Question::Tracks(list.id.clone()));
        }
        if all || its.is_some() {
            asks.forget_one(source, &Question::Playlists);
        }
    }
}
