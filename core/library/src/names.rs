// SPDX-License-Identifier: GPL-3.0-or-later

//! How the library compares names: without regard to capitals or to accents, so that
//! "Ólafur Arnalds" stands among the O and "BJÖRK", "Björk" and "Bjork" are one artist.
//! SQLite's own comparison without capitals knows the letters a to z only.
//!
//! The index's file declares its names `COLLATE NOCASE`; every [`Index`](crate::Index)
//! gives that name this comparison ([`give`]) before it asks anything, so the tables, their
//! indexes and every question agree. Whether a name has a text in it (`LIKE`) is told by
//! the same letters ([`like`]): "bjork" is in "Björk".

use std::cmp::Ordering;

use rusqlite::functions::{Context, FunctionFlags};
use rusqlite::types::ValueRef;
use rusqlite::Connection;

/// Has `db` compare what is declared `NOCASE` by [`compare`], and tell what a name is
/// `LIKE` by [`like`].
///
/// # Errors
/// Says why SQLite did not take it.
pub(crate) fn give(db: &Connection) -> Result<(), String> {
    db.create_collation("NOCASE", compare)
        .map_err(|why| why.to_string())?;
    // SQLite asks `like` with the pattern and the text, and with what `ESCAPE` names
    let flags = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC;
    for told in [2, 3] {
        db.create_scalar_function("like", told, flags, |asked| liked(asked))
            .map_err(|why| why.to_string())?;
    }
    Ok(())
}

/// SQLite's `like` by [`like`]; nothing for what is not text.
#[expect(
    clippy::unnecessary_wraps,
    reason = "it is the shape SQLite's functions have"
)]
fn liked(asked: &Context<'_>) -> rusqlite::Result<Option<bool>> {
    let text = |at: usize| match asked.get_raw(at) {
        ValueRef::Text(text) => std::str::from_utf8(text).ok(),
        _ => None,
    };
    let (Some(pattern), Some(name)) = (text(0), text(1)) else {
        return Ok(None);
    };
    let escape = (asked.len() > 2)
        .then(|| text(2).and_then(|escape| escape.chars().next()))
        .flatten();
    Ok(Some(like(pattern, name, escape)))
}

/// One piece of what a name is to be like.
enum Part {
    /// Any letters, or none.
    Any,
    /// One letter, whichever.
    One,
    /// This letter.
    Letter(char),
}

/// Whether `name` is like `pattern` as SQLite's `LIKE` writes one: `%` for any letters,
/// `_` for one, and `escape` before a letter that is meant as itself. The letters are
/// those [`folded`] gives, of both.
pub(crate) fn like(pattern: &str, name: &str, escape: Option<char>) -> bool {
    // any name at all, which is what a list that is not narrowed asks of every row
    if !pattern.is_empty() && pattern.bytes().all(|byte| byte == b'%') {
        return true;
    }
    let mut parts = Vec::new();
    let mut letters = pattern.chars();
    while let Some(letter) = letters.next() {
        let meant = (Some(letter) == escape).then(|| letters.next()).flatten();
        match (meant, letter) {
            (None, '%') => parts.push(Part::Any),
            (None, '_') => parts.push(Part::One),
            (meant, letter) => {
                let letter = meant.unwrap_or(letter);
                parts.extend(folded(letter.encode_utf8(&mut [0; 4])).map(Part::Letter));
            }
        }
    }
    let name: Vec<char> = folded(name).collect();
    // where to go on from when a letter does not fit: the part after the last `%`, tried
    // one letter further on
    let mut back: Option<(usize, usize)> = None;
    let (mut at, mut part) = (0, 0);
    while at < name.len() {
        match parts.get(part) {
            Some(Part::Any) => {
                part += 1;
                back = Some((part, at));
            }
            Some(Part::One) => (at, part) = (at + 1, part + 1),
            Some(Part::Letter(letter)) if *letter == name[at] => (at, part) = (at + 1, part + 1),
            _ => match back {
                Some((after, from)) => {
                    (part, at) = (after, from + 1);
                    back = Some((after, from + 1));
                }
                None => return false,
            },
        }
    }
    parts[part..].iter().all(|part| matches!(part, Part::Any))
}

/// Compares two names letter by letter as [`folded`] has them. Names of plain letters,
/// which most are, are compared byte by byte with nothing made, up to the first letter
/// that tells them apart.
pub(crate) fn compare(a: &str, b: &str) -> Ordering {
    let (x, y) = (a.as_bytes(), b.as_bytes());
    for (p, q) in x.iter().zip(y) {
        // a letter beyond the plain ones: the long way, from the start
        if (p | q) & 0x80 != 0 {
            return folded(a).cmp(folded(b));
        }
        let (p, q) = (p.to_ascii_lowercase(), q.to_ascii_lowercase());
        if p != q {
            return p.cmp(&q);
        }
    }
    // one is the start of the other: the shorter first, unless what follows is an
    // accent alone
    let shared = x.len().min(y.len());
    if x[shared..].is_ascii() && y[shared..].is_ascii() {
        return x.len().cmp(&y.len());
    }
    folded(a).cmp(folded(b))
}

/// The letters of `text` as names are compared by: small, and without their accents. A
/// letter that is two in plain writing, as æ and ß, is those two.
fn folded(text: &str) -> impl Iterator<Item = char> + '_ {
    text.chars()
        .flat_map(char::to_lowercase)
        // an accent written apart from its letter, or left over from a capital's
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .flat_map(|c| {
            let (first, second) = plain(c);
            std::iter::once(first).chain(second)
        })
}

/// A small letter without its accent, and the second letter of one that is two.
fn plain(c: char) -> (char, Option<char>) {
    let one = |c: char| (c, None);
    match c {
        'à'..='å' | 'ā' | 'ă' | 'ą' => one('a'),
        'æ' => ('a', Some('e')),
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => one('c'),
        'ð' | 'ď' | 'đ' => one('d'),
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => one('e'),
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => one('g'),
        'ĥ' | 'ħ' => one('h'),
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => one('i'),
        'ĵ' => one('j'),
        'ķ' => one('k'),
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => one('l'),
        'ñ' | 'ń' | 'ņ' | 'ň' => one('n'),
        'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => one('o'),
        'œ' => ('o', Some('e')),
        'ŕ' | 'ŗ' | 'ř' => one('r'),
        'ś' | 'ŝ' | 'ş' | 'š' => one('s'),
        'ß' => ('s', Some('s')),
        'ţ' | 'ť' | 'ŧ' => one('t'),
        'þ' => ('t', Some('h')),
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => one('u'),
        'ŵ' => one('w'),
        'ý' | 'ÿ' | 'ŷ' => one('y'),
        'ź' | 'ż' | 'ž' => one('z'),
        other => one(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_compare_without_capitals_and_accents() {
        let same = |a: &str, b: &str| compare(a, b) == Ordering::Equal;
        assert!(same("BJÖRK", "Björk") && same("Björk", "bjork"));
        // an accent written apart from its letter
        assert!(same("Cafe\u{301}", "CAFÉ"));
        assert!(same("Mötley Crüe", "motley crue"));
        assert!(same("Sigur Rós", "sigur ros") && same("Æon", "aeon"));
        assert!(same("İstanbul", "istanbul"));
        assert!(!same("Bjork", "Bjorn") && !same("a", "ab"));
        // in the alphabet with the plain letters, not after them
        let mut names = vec!["Zebra", "Ólafur", "apple", "Édith", "Nina", "ÆON", "Abba"];
        names.sort_by(|a, b| compare(a, b));
        assert_eq!(
            names,
            ["Abba", "ÆON", "apple", "Édith", "Nina", "Ólafur", "Zebra"]
        );
        // plain names as before: capitals are no matter, digits and marks come first
        assert_eq!(compare("abc", "ABX"), Ordering::Less);
        assert_eq!(compare("10cc", "Abba"), Ordering::Less);
        assert_eq!(compare("", "a"), Ordering::Less);
        // a name in other letters is compared by them, and the same either way
        assert_eq!(compare("Кино", "кино"), Ordering::Equal);
        assert_eq!(compare("a", "Кино"), compare("A", "кино"));
    }

    #[test]
    fn a_name_has_a_text_in_it_whatever_the_capitals_and_accents() {
        let has = |pattern: &str, name: &str| like(pattern, name, Some('\\'));
        assert!(has("%jor%", "Björk") && has("%JÖR%", "bjork") && has("%ö%", "Bjork"));
        assert!(has("bj%", "Björk") && has("%rk", "BJÖRK") && has("björk", "Bjork"));
        assert!(!has("%jar%", "Björk") && !has("jor%", "Björk") && !has("%jor", "Björk"));
        // a letter that is two in plain writing, and an accent written apart
        assert!(has("%aeo%", "Æon") && has("%æ%", "Aeon") && has("%fe", "Cafe\u{301}"));
        // one letter, any letters, and nothing at all
        assert!(has("b_ork", "Björk") && !has("b_rk", "Björk"));
        assert!(has("%", "") && has("%%", "x") && has("", "") && !has("", "x") && !has("_", ""));
        assert!(has("%a%b%a%", "abracadabra") && !has("%a%z%a%", "abracadabra"));
        // the marks meant as themselves
        assert!(has("%100\\%%", "100% Pure") && !has("%100\\%%", "1000 Pure"));
        assert!(has("%a\\_b%", "a_b") && !has("%a\\_b%", "axb"));
        assert!(like("%50!%", "50%", Some('!')) && like("%\\%", "a\\b", None));
    }
}
