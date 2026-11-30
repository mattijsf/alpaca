// SPDX-License-Identifier: GPL-3.0-or-later

//! What a file with no tags is taken to be, from where it lies: `Artist/Album/03 Title.mp3`
//! is the way most music is kept.

use std::path::Path;

use crate::Read;

/// What the file `file` is taken to be, from its name and the folders it lies in under
/// `root`, the folder the listener picked: the title from the file's name without a
/// number before it, that number as the track's, the album from the folder it is in and
/// the artist from the folder above that. A folder named "Artist - Album" gives both.
/// What lies in `root` itself has only a title.
pub fn guess(root: &Path, file: &Path) -> Read {
    let mut read = Read::default();
    let name = file
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (track, title) = numbered(&name);
    read.track = track;
    read.title = title.to_string();
    let folders: Vec<String> = file
        .parent()
        .and_then(|folder| folder.strip_prefix(root).ok())
        .map(|inside| {
            let parts = inside.components();
            parts
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    match folders.as_slice() {
        [] => {}
        [only] => match only.split_once(" - ") {
            Some((artist, album)) => {
                read.artist = artist.trim().to_string();
                read.album = album.trim().to_string();
            }
            None => read.album.clone_from(only),
        },
        [.., artist, album] => {
            // a folder for each disc lies inside the album's
            let disc = disc_of(album);
            if disc > 0 && folders.len() >= 3 {
                read.disc = disc;
                read.album.clone_from(artist);
                read.artist.clone_from(&folders[folders.len() - 3]);
            } else {
                read.disc = disc;
                read.artist.clone_from(artist);
                read.album.clone_from(album);
            }
        }
    }
    // "Artist - Title" as a file's name, where the folders name no artist
    if read.artist.is_empty() {
        if let Some((artist, title)) = read.title.clone().split_once(" - ") {
            read.artist = artist.trim().to_string();
            read.title = title.trim().to_string();
        }
    }
    read
}

/// A name that starts with a number, as "03 Title", "03. Title", "3 - Title" or "1-03
/// Title": the number and the rest. A name that is a number and nothing else stays the
/// title.
fn numbered(name: &str) -> (i32, &str) {
    let trimmed = name.trim();
    let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || digits > 3 {
        return (0, trimmed);
    }
    let mut number = trimmed[..digits].parse().unwrap_or(0);
    let mut rest = &trimmed[digits..];
    // a disc before the track: "1-03 Title"
    if let Some(after) = rest.strip_prefix('-') {
        let more = after.bytes().take_while(u8::is_ascii_digit).count();
        if (1..=3).contains(&more) {
            number = after[..more].parse().unwrap_or(number);
            rest = &after[more..];
        }
    }
    let rest = rest.trim_start_matches(['.', ' ', '-', '_']).trim();
    if rest.is_empty() {
        (0, trimmed)
    } else {
        (number, rest)
    }
}

/// The disc a folder named "CD 2", "Disc 1" or "disk3" is; 0 for another name.
fn disc_of(folder: &str) -> i32 {
    let lower = folder.to_lowercase();
    ["cd", "disc", "disk"]
        .iter()
        .find_map(|word| lower.strip_prefix(word))
        .and_then(|rest| rest.trim().parse().ok())
        .unwrap_or(0)
}
