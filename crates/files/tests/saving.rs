use std::{fs, path::Path};

use files::{Encoding, LineEnding, SaveError, Stamp, load, save, stamp};
use ropey::Rope;
use tempfile::tempdir;

fn write(path: &Path, text: &str, expected: Option<&Stamp>) -> Result<Stamp, SaveError> {
    save(path, &Rope::from_str(text), Encoding::Utf8, LineEnding::Lf, expected)
}

fn names(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).unwrap();
    entries
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect()
}

#[test]
fn a_change_by_another_program_is_not_lost() {
    let folder = tempdir().unwrap();
    let path = folder.path().join("a.txt");
    let first = write(&path, "one", None).unwrap();
    let second = write(&path, "two", Some(&first)).unwrap();
    assert_ne!(first, second);
    // Same length, and the time put back: only the content tells.
    let time = fs::metadata(&path).unwrap().modified().unwrap();
    fs::write(&path, "2.0").unwrap();
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(time)
        .unwrap();
    assert!(matches!(write(&path, "three", Some(&second)), Err(SaveError::Changed)));
    assert_eq!(fs::read(&path).unwrap(), b"2.0");
    fs::remove_file(&path).unwrap();
    assert!(matches!(write(&path, "three", Some(&second)), Err(SaveError::Changed)));
    assert!(names(folder.path()).is_empty());
    write(&path, "three", None).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"three");
}

#[test]
fn a_new_time_alone_is_no_change() {
    let folder = tempdir().unwrap();
    let path = folder.path().join("a.txt");
    let first = write(&path, "one", None).unwrap();
    let file = fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(std::time::UNIX_EPOCH).unwrap();
    assert_eq!(stamp(&path).unwrap(), first);
}

#[test]
fn a_large_file_is_compared_by_its_time() {
    let folder = tempdir().unwrap();
    let path = folder.path().join("a.txt");
    let first = write(&path, &"a".repeat(3_000_000), None).unwrap();
    assert_eq!(load(&path).unwrap().stamp, first);
    assert_eq!(stamp(&path).unwrap(), first);
    let file = fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(std::time::UNIX_EPOCH).unwrap();
    assert!(matches!(write(&path, "b", Some(&first)), Err(SaveError::Changed)));
}

#[test]
fn a_character_the_encoding_does_not_have_stops_before_writing() {
    let folder = tempdir().unwrap();
    let path = folder.path().join("a.txt");
    fs::write(&path, "old").unwrap();
    let text = Rope::from_str(&format!("{}été €\n→ 日", "line\n".repeat(1000)));
    let error = save(&path, &text, Encoding::Windows1252, LineEnding::Lf, None).unwrap_err();
    assert!(!error.to_string().contains('→'));
    assert!(matches!(
        error,
        SaveError::Unencodable {
            character: '→',
            line: 1001
        }
    ));
    assert_eq!(fs::read(&path).unwrap(), b"old");
    assert_eq!(names(folder.path()), ["a.txt"]);
}

#[test]
fn a_read_only_file_stays_as_it_is() {
    let folder = tempdir().unwrap();
    let path = folder.path().join("a.txt");
    fs::write(&path, "old").unwrap();
    let writable = fs::metadata(&path).unwrap().permissions();
    let mut read_only = writable.clone();
    read_only.set_readonly(true);
    fs::set_permissions(&path, read_only).unwrap();
    let error = write(&path, "new", None).unwrap_err();
    assert!(matches!(error, SaveError::Io(error) if error.kind() == std::io::ErrorKind::PermissionDenied));
    assert_eq!(fs::read(&path).unwrap(), b"old");
    assert_eq!(names(folder.path()), ["a.txt"]);
    fs::set_permissions(&path, writable).unwrap();
}

#[test]
fn a_missing_folder_or_a_folder_is_an_error() {
    let folder = tempdir().unwrap();
    assert!(matches!(
        write(&folder.path().join("no/a.txt"), "x", None),
        Err(SaveError::Io(_))
    ));
    assert!(matches!(write(folder.path(), "x", None), Err(SaveError::Io(_))));
    assert!(names(folder.path()).is_empty());
}

#[cfg(windows)]
mod on_windows {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};

    use super::*;

    const HIDDEN: u32 = 2;

    #[test]
    fn a_hidden_file_stays_hidden() {
        let folder = tempdir().unwrap();
        let path = folder.path().join("a.txt");
        fs::File::options()
            .write(true)
            .create_new(true)
            .attributes(HIDDEN)
            .open(&path)
            .unwrap();
        write(&path, "new", None).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_ne!(fs::metadata(&path).unwrap().file_attributes() & HIDDEN, 0);
    }

    /// Another program allows writing but not a new file under the name.
    #[test]
    fn a_file_that_is_open_elsewhere_is_written_in_place() {
        let folder = tempdir().unwrap();
        let path = folder.path().join("a.txt");
        fs::write(&path, "old and long").unwrap();
        // FILE_SHARE_READ | FILE_SHARE_WRITE
        let open = fs::File::options().read(true).share_mode(3).open(&path).unwrap();
        let written = write(&path, "new", None).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(written, stamp(&path).unwrap());
        assert_eq!(names(folder.path()), ["a.txt"]);
        drop(open);
        // Reading only: a clear error, nothing changed.
        let open = fs::File::options().read(true).share_mode(1).open(&path).unwrap();
        assert!(matches!(write(&path, "newer", None), Err(SaveError::Io(_))));
        drop(open);
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(names(folder.path()), ["a.txt"]);
    }
}

#[cfg(unix)]
mod on_unix {
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

    use super::*;

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o7777
    }

    #[test]
    fn permissions_stay() {
        let folder = tempdir().unwrap();
        let path = folder.path().join("a.sh");
        fs::write(&path, "old").unwrap();
        for wanted in [0o600, 0o755, 0o664] {
            fs::set_permissions(&path, fs::Permissions::from_mode(wanted)).unwrap();
            write(&path, "new", None).unwrap();
            assert_eq!(mode(&path), wanted);
        }
        let new = folder.path().join("new.txt");
        write(&new, "new", None).unwrap();
        fs::write(folder.path().join("usual"), "").unwrap();
        assert_eq!(mode(&new), mode(&folder.path().join("usual")));
    }

    #[test]
    fn links_stay_links() {
        let folder = tempdir().unwrap();
        let sub = folder.path().join("sub");
        fs::create_dir(&sub).unwrap();
        fs::write(sub.join("real"), "old").unwrap();
        symlink("sub/real", folder.path().join("link")).unwrap();
        symlink("link", folder.path().join("second")).unwrap();
        symlink("sub/later", folder.path().join("dangling")).unwrap();
        write(&folder.path().join("second"), "new", None).unwrap();
        write(&folder.path().join("dangling"), "later", None).unwrap();
        assert_eq!(fs::read(sub.join("real")).unwrap(), b"new");
        assert_eq!(fs::read(sub.join("later")).unwrap(), b"later");
        assert!(folder.path().join("second").is_symlink() && folder.path().join("link").is_symlink());
        symlink("round", folder.path().join("round")).unwrap();
        assert!(matches!(
            write(&folder.path().join("round"), "x", None),
            Err(SaveError::Io(_))
        ));
    }

    #[test]
    fn the_other_name_of_a_file_has_the_new_text() {
        let folder = tempdir().unwrap();
        let (a, b) = (folder.path().join("a"), folder.path().join("b"));
        fs::write(&a, "old and long").unwrap();
        fs::hard_link(&a, &b).unwrap();
        write(&a, "new", None).unwrap();
        assert_eq!(fs::read(&b).unwrap(), b"new");
        assert_eq!(fs::metadata(&a).unwrap().nlink(), 2);
    }

    #[test]
    fn a_folder_that_takes_no_new_file() {
        let folder = tempdir().unwrap();
        let path = folder.path().join("a.txt");
        fs::write(&path, "old and long").unwrap();
        fs::set_permissions(folder.path(), fs::Permissions::from_mode(0o555)).unwrap();
        let result = write(&path, "new", None);
        fs::set_permissions(folder.path(), fs::Permissions::from_mode(0o755)).unwrap();
        result.unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(names(folder.path()), ["a.txt"]);
    }
}
