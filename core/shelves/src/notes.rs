// SPDX-License-Identifier: GPL-3.0-or-later

//! What a library says where its tracks would be while there are none.

/// How the sources stand with what the tracks would be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    /// One is being asked just now.
    Asking,
    /// The one asked could not say.
    Unanswered,
    /// What was asked is answered, or nothing was asked.
    Answered,
}

/// What the place of the tracks says while there are none: that a source is being asked
/// for them, that it did not answer, that a search found nothing, or that the source
/// gave no tracks for the playlist, the artist or the album picked. Empty where nothing
/// is to be said.
///
/// `listed` is the name of the source of the playlist picked, `found` that of the source
/// where a search found the artist or album picked: the source the words name is the
/// first of the two there is. `typed` is whether something is searched for among the
/// tracks.
pub fn note(asked: Asked, listed: Option<&str>, found: Option<&str>, typed: bool) -> String {
    let source = listed.or(found);
    match (asked, source, typed) {
        (Asked::Asking, Some(source), _) => format!("Asking {source}…"),
        (Asked::Asking, None, _) => "Asking the sources…".to_string(),
        (Asked::Unanswered, Some(source), _) => format!("{source} did not answer"),
        (_, _, true) => "Nothing found".to_string(),
        (_, Some(source), false) if listed.is_some() => {
            format!("{source} gave no tracks for this playlist")
        }
        (_, Some(source), false) => format!("{source} gave no tracks for it"),
        (_, None, false) => String::new(),
    }
}
