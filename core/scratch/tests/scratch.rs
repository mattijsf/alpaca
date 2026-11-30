// SPDX-License-Identifier: GPL-3.0-or-later

//! The folders tests write in: the same one for the same test and name, empty each time,
//! and another for another test.

use std::path::PathBuf;

use alpaca_scratch::{folder, place, ROOT};

#[test]
fn a_test_gets_the_same_folder_again_and_finds_it_empty() {
    let first = folder("settings");
    assert!(first.is_dir());
    assert!(first.starts_with(std::env::temp_dir().join(ROOT)));
    std::fs::write(first.join("left.txt"), "from the run before").unwrap();
    std::fs::create_dir_all(first.join("deeper/still")).unwrap();
    assert_eq!(place("settings"), first);
    assert!(
        first.join("left.txt").exists(),
        "asking where it is empties nothing"
    );
    let again = folder("settings");
    assert_eq!(again, first);
    assert_eq!(std::fs::read_dir(&again).unwrap().count(), 0);
    // another name is another folder, beside it
    let other = folder("music");
    assert_ne!(other, first);
    assert_eq!(other.parent(), first.parent());
    // a name with what a file system does not take is still one folder deep
    let odd = folder("a/b: c");
    assert_eq!(odd.parent(), first.parent());
}

#[test]
fn another_test_has_folders_of_its_own() {
    let mine = place("settings");
    let name = mine.file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!(name, "another_test_has_folders_of_its_own-settings");
    // so has a thread a test starts, by the thread's name
    let named = std::thread::Builder::new().name("helper".into());
    let theirs: PathBuf = named.spawn(|| place("settings")).unwrap().join().unwrap();
    assert_eq!(
        theirs.file_name().unwrap().to_string_lossy(),
        "helper-settings"
    );
    assert_eq!(theirs.parent(), mine.parent());
}
