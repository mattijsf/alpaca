// SPDX-License-Identifier: GPL-3.0-or-later

//! A folder for a test to write in. A test gets the same folder at every run, emptied
//! first: what the tests leave behind is one folder for each use, however often they
//! run, and not one more for each run.
//!
//! The folders are under [`ROOT`] in the system's temporary folder, apart for each
//! checkout of these sources, each program of tests and each test. Tests that run at the
//! same time do not share one, whether they are threads of one program, programs beside
//! each other, or runs from two checkouts. Two runs of the same program from the same
//! checkout at once would.
//!
//! A test is known by the name of its thread, which the test harness names after it. A
//! test that asks from a thread it started itself gets the folders of that thread's name.
//!
//! This crate is for tests, examples and benchmarks only: a crate names it under its
//! `dev-dependencies`.
//!
//! ```
//! let folder = alpaca_scratch::folder("settings");
//! std::fs::write(folder.join("settings.txt"), "volume\t80\n").unwrap();
//! // asked for again, in this run or the next, it is the same folder and empty
//! assert_eq!(alpaca_scratch::folder("settings"), folder);
//! assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
//! ```

#![warn(missing_docs)]
#![forbid(unsafe_code)]

use std::path::PathBuf;

/// The folder in the system's temporary folder that holds every folder given out here.
pub const ROOT: &str = "alpaca-tests";

/// The folder `name` of the test that asks: there, and empty.
///
/// # Panics
/// When the folder cannot be made.
pub fn folder(name: &str) -> PathBuf {
    let dir = place(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a folder for the test to write in");
    dir
}

/// Where the folder `name` of the test that asks is, as the last run left it: it may be
/// there or not, with files or without.
pub fn place(name: &str) -> PathBuf {
    let checkout = hash(env!("CARGO_MANIFEST_DIR"));
    // a program of tests is named after what it tests and how it was built
    let program = std::env::current_exe().ok();
    let program = program.as_deref().and_then(|program| program.file_stem());
    let program = program.map(|name| name.to_string_lossy().into_owned());
    let thread = std::thread::current();
    let test = thread.name().unwrap_or("unnamed");
    std::env::temp_dir()
        .join(ROOT)
        .join(format!("{checkout:016x}"))
        .join(plain(&program.unwrap_or_default()))
        .join(plain(&format!("{test}-{name}")))
}

/// `text` as a name every file system takes: letters, digits, dots, dashes and
/// underscores as they are, a dash for anything else.
fn plain(text: &str) -> String {
    let kept = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_');
    let name: String = text
        .chars()
        .map(|c| if kept(c) { c } else { '-' })
        .collect();
    // a name of dots alone is a folder's own or the one above it
    if name.chars().all(|c| c == '.') {
        format!("-{name}")
    } else {
        name
    }
}

/// A number for `text`, the same in every run and every build (FNV-1a).
fn hash(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_made_plain() {
        assert_eq!(
            plain("library::kept::tests::a_test-x"),
            "library--kept--tests--a_test-x"
        );
        assert_eq!(plain("a b/c\\d:e"), "a-b-c-d-e");
        assert_eq!(plain(".."), "-..");
        assert_eq!(plain(""), "-");
        assert_ne!(hash("/one/checkout"), hash("/another/checkout"));
    }
}
