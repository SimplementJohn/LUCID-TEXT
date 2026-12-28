//! Putting a finished file in the place of another.

use std::{io, path::Path};

/// Puts `from` in the place of `to`, in one step: `to` is the old file or the new one, never a part of one. Both are in
/// the same folder. The caller has written `from` through to the disk, and gives the target of a link, not the link.
///
/// On Windows the new file keeps what the old one had besides its text: permissions, attributes, creation date, other
/// streams. Elsewhere the caller copies the permissions before.
///
/// After an error `from` is still there. Look whether `to` is too before you delete it: Windows can fail between its two
/// steps, and `from` is then the only copy.
pub fn replace_file(from: &Path, to: &Path) -> io::Result<()> {
    replace(from, to)
}

/// Whether the file has another name somewhere (a hard link): putting a new file in its place would separate them.
pub fn is_shared(path: &Path) -> bool {
    names(path).is_ok_and(|names| names > 1)
}

#[cfg(not(windows))]
fn names(path: &Path) -> io::Result<u64> {
    use std::os::unix::fs::MetadataExt as _;

    Ok(std::fs::metadata(path)?.nlink())
}

#[cfg(windows)]
fn names(path: &Path) -> io::Result<u64> {
    use std::os::windows::io::AsRawHandle as _;

    use windows::Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle},
    };

    let file = std::fs::File::open(path)?;
    let mut found = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is open until `file` is dropped, and `found` outlives the call.
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut found) }?;
    Ok(found.nNumberOfLinks.into())
}

#[cfg(not(windows))]
fn replace(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::rename(from, to)
}

#[cfg(windows)]
fn replace(from: &Path, to: &Path) -> io::Result<()> {
    use windows::Win32::{
        Foundation::{
            ERROR_CALL_NOT_IMPLEMENTED, ERROR_FILE_NOT_FOUND, ERROR_INVALID_FUNCTION, ERROR_INVALID_PARAMETER,
            ERROR_NOT_SUPPORTED, ERROR_UNABLE_TO_MOVE_REPLACEMENT,
        },
        Storage::FileSystem::{
            MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW, REPLACE_FILE_FLAGS, ReplaceFileW,
        },
    };

    let (from, to) = (long(from)?, long(to)?);
    // SAFETY: both paths end with a NUL and outlive the call; the reserved pointers are null.
    let replaced = unsafe { ReplaceFileW(&to, &from, None, REPLACE_FILE_FLAGS(0), None, None) };
    let Err(error) = replaced else { return Ok(()) };
    let moves = [
        // A new file.
        ERROR_FILE_NOT_FOUND,
        // The old one is gone already, and the new one has its own name still.
        ERROR_UNABLE_TO_MOVE_REPLACEMENT,
        // The volume, or the server that shares it, does not know how.
        ERROR_CALL_NOT_IMPLEMENTED,
        ERROR_INVALID_FUNCTION,
        ERROR_INVALID_PARAMETER,
        ERROR_NOT_SUPPORTED,
    ];
    if !moves.iter().any(|known| known.to_hresult() == error.code()) {
        return Err(error.into());
    }
    // SAFETY: as above.
    unsafe { MoveFileExW(&from, &to, MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) }?;
    Ok(())
}

/// Windows takes paths of 260 characters and more only in this form.
#[cfg(windows)]
fn long(path: &Path) -> io::Result<windows::core::HSTRING> {
    let path = std::path::absolute(path)?;
    let text = path.as_os_str();
    let is_plain = !text.as_encoded_bytes().starts_with(br"\\");
    if text.len() < 248 || !is_plain {
        return Ok(text.into());
    }
    let mut long = std::ffi::OsString::from(r"\\?\");
    long.push(text);
    Ok(long.into())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn the_new_file_takes_the_place_of_the_old_one() {
        let folder = tempfile::tempdir().unwrap();
        let (from, to) = (folder.path().join("a.tmp"), folder.path().join("é.txt"));
        for text in ["first", "second"] {
            fs::write(&from, text).unwrap();
            replace_file(&from, &to).unwrap();
            assert_eq!(fs::read_to_string(&to).unwrap(), text);
            assert!(!from.exists());
        }
    }

    #[test]
    fn another_name_is_seen() {
        let folder = tempfile::tempdir().unwrap();
        let (one, other) = (folder.path().join("a"), folder.path().join("b"));
        fs::write(&one, "x").unwrap();
        assert!(!is_shared(&one));
        fs::hard_link(&one, &other).unwrap();
        assert!(is_shared(&one) && is_shared(&other));
        assert!(!is_shared(&folder.path().join("missing")));
    }

    #[test]
    fn a_failure_keeps_both_files() {
        let folder = tempfile::tempdir().unwrap();
        let (from, to) = (folder.path().join("a.tmp"), folder.path().join("b"));
        fs::write(&from, "new").unwrap();
        fs::create_dir(&to).unwrap();
        fs::write(to.join("inside"), "").unwrap();
        assert!(replace_file(&from, &to).is_err());
        assert_eq!(fs::read_to_string(&from).unwrap(), "new");
        assert!(to.join("inside").exists());
        assert!(replace_file(&folder.path().join("missing"), &folder.path().join("c")).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn what_belongs_to_the_old_file_stays() {
        use std::os::windows::fs::MetadataExt as _;

        let folder = tempfile::tempdir().unwrap();
        let (from, to) = (folder.path().join("a.tmp"), folder.path().join("b.txt"));
        fs::write(&to, "old").unwrap();
        let stream = folder.path().join("b.txt:note");
        fs::write(&stream, "kept").unwrap();
        let created = fs::metadata(&to).unwrap().creation_time();
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(&from, "new").unwrap();
        assert_ne!(fs::metadata(&from).unwrap().creation_time(), created);
        replace_file(&from, &to).unwrap();
        assert_eq!(fs::read_to_string(&to).unwrap(), "new");
        assert_eq!(fs::read_to_string(&stream).unwrap(), "kept");
        assert_eq!(fs::metadata(&to).unwrap().creation_time(), created);
    }

    /// Another program has the file open and lets nobody touch it.
    #[cfg(windows)]
    #[test]
    fn a_locked_file_stays_as_it_is() {
        use std::os::windows::fs::OpenOptionsExt as _;

        let folder = tempfile::tempdir().unwrap();
        let (from, to) = (folder.path().join("a.tmp"), folder.path().join("b.txt"));
        fs::write(&to, "old").unwrap();
        fs::write(&from, "new").unwrap();
        let lock = fs::OpenOptions::new().read(true).share_mode(0).open(&to).unwrap();
        assert!(replace_file(&from, &to).is_err());
        drop(lock);
        assert_eq!(fs::read_to_string(&to).unwrap(), "old");
        assert_eq!(fs::read_to_string(&from).unwrap(), "new");
    }

    #[cfg(windows)]
    #[test]
    fn a_long_path_works() {
        let folder = tempfile::tempdir().unwrap();
        let deep = folder.path().join("a".repeat(120)).join("b".repeat(120));
        fs::create_dir_all(&deep).unwrap();
        let (from, to) = (deep.join("a.tmp"), deep.join("b.txt"));
        for text in ["first", "second"] {
            fs::write(&from, text).unwrap();
            replace_file(&from, &to).unwrap();
            assert_eq!(fs::read_to_string(&to).unwrap(), text);
        }
    }
}
