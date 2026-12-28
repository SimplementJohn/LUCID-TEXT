//! Alone in its program: what replaces a file is set once.

use std::{
    fs, io,
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
};

use files::{Encoding, LineEnding, save, set_replace};
use ropey::Rope;

static CALLS: AtomicUsize = AtomicUsize::new(0);

/// As `ReplaceFileW` can: the second time it fails with the old file gone.
fn replace(from: &Path, to: &Path) -> io::Result<()> {
    if CALLS.fetch_add(1, Ordering::Relaxed) == 0 {
        return fs::rename(from, to);
    }
    fs::remove_file(to)?;
    Err(io::ErrorKind::Other.into())
}

#[test]
fn a_rename_follows_a_replacement_that_fails() {
    set_replace(replace, |path| path.ends_with("shared.txt"));
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.txt");
    for (index, text) in ["new file", "replaced", "failed"].into_iter().enumerate() {
        save(&path, &Rope::from_str(text), Encoding::Utf8, LineEnding::Lf, None).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
        // A new file has nothing to keep.
        assert_eq!(CALLS.load(Ordering::Relaxed), index);
    }
    // A file with other names keeps them: it is written in place.
    let (shared, other) = (folder.path().join("shared.txt"), folder.path().join("other.txt"));
    fs::write(&shared, "a longer old text").unwrap();
    fs::hard_link(&shared, &other).unwrap();
    save(&shared, &Rope::from_str("new"), Encoding::Utf8, LineEnding::Lf, None).unwrap();
    assert_eq!(fs::read_to_string(&other).unwrap(), "new");
}
