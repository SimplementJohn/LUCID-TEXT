//! Texts without a place of their own.

use std::{fs, path::Path};

use files::{Encoding, LineEnding, SaveError, Stamp, drafts, save_draft};
use ropey::Rope;

const FORMAT: (Encoding, LineEnding) = (Encoding::Utf8, LineEnding::Lf);

fn keep(folder: &Path, text: &str, current: Option<(&Path, &Stamp)>) -> (std::path::PathBuf, Stamp) {
    save_draft(folder, &Rope::from_str(text), None, FORMAT, current).unwrap()
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn the_name_follows_the_first_line() {
    let place = tempfile::tempdir().unwrap();
    let folder = &place.path().join("drafts");
    let (first, stamp) = keep(folder, "shop", None);
    let (second, stamp) = keep(folder, "shopping list\nmilk", Some((&first, &stamp)));
    assert_eq!(names(folder), ["shopping list.txt"]);
    let (third, stamp) = keep(folder, "shopping list\nmilk\nbread", Some((&second, &stamp)));
    assert_eq!(third, second);
    // An emptied text keeps its file, and is not offered.
    let (fourth, _) = keep(folder, "", Some((&third, &stamp)));
    assert_eq!(fourth, third);
    assert!(drafts(folder).is_empty());
}

#[test]
fn the_same_first_line_never_writes_over_another_draft() {
    let place = tempfile::tempdir().unwrap();
    let folder = place.path();
    keep(folder, "note\none", None);
    let (second, stamp) = keep(folder, "note\ntwo", None);
    assert_eq!(keep(folder, "note\ntwo and more", Some((&second, &stamp))).0, second);
    assert_eq!(names(folder), ["note (2).txt", "note.txt"]);
    assert_eq!(fs::read(folder.join("note.txt")).unwrap(), b"note\none");
    assert_eq!(drafts(folder).len(), 2);
}

#[test]
fn what_somebody_else_changed_stays() {
    let place = tempfile::tempdir().unwrap();
    let folder = place.path();
    let (path, stamp) = keep(folder, "note", None);
    fs::write(&path, "of somebody else").unwrap();
    let (own, _) = keep(folder, "note\nmine", Some((&path, &stamp)));
    assert_ne!(own, path);
    assert_eq!(fs::read(&path).unwrap(), b"of somebody else");
    // Also when the name changes.
    let (path, stamp) = keep(folder, "a", None);
    fs::write(&path, "of somebody else").unwrap();
    keep(folder, "b", Some((&path, &stamp)));
    assert_eq!(fs::read(&path).unwrap(), b"of somebody else");
}

#[test]
fn a_draft_that_fails_leaves_the_one_of_before() {
    let place = tempfile::tempdir().unwrap();
    let folder = place.path();
    let format = (Encoding::Windows1252, LineEnding::Lf);
    let (path, stamp) = save_draft(folder, &Rope::from_str("caf\u{e9}"), None, format, None).unwrap();
    let failed = save_draft(folder, &Rope::from_str("\u{65e5}"), None, format, Some((&path, &stamp)));
    assert!(matches!(failed, Err(SaveError::Unencodable { .. })));
    assert_eq!(names(folder).len(), 1);
    assert_eq!(fs::read(&path).unwrap(), b"caf\xe9");
}
