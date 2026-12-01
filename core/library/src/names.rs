// SPDX-License-Identifier: GPL-3.0-or-later

//! How the library compares names: without regard to capitals or to accents, so that
//! "Ólafur Arnalds" stands among the O and "BJÖRK", "Björk" and "Bjork" are one artist.
//! SQLite's own comparison without capitals knows the letters a to z only.
//!
//! The index's file declares its names `COLLATE NOCASE`; every [`Index`](crate::Index)
//! gives that name this comparison ([`give`]) before it asks anything, so the tables, their
//! indexes and every question agree.

use std::cmp::Ordering;

use rusqlite::Connection;

/// Has `db` compare what is declared `NOCASE` by [`compare`].
///
/// # Errors
/// Says why SQLite did not take it.
pub(crate) fn give(db: &Connection) -> Result<(), String> {
    db.create_collation("NOCASE", compare)
        .map_err(|why| why.to_string())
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
}
