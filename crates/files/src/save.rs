use std::{
    fs::{self, File, Metadata, OpenOptions},
    io::{self, BufWriter, Seek, Write},
    path::{Path, PathBuf},
    sync::OnceLock,
};

use ropey::Rope;
use tempfile::NamedTempFile;

use crate::{
    Encoding, LineEnding, Stamp, encoding,
    stamp::{HASHED, Hash, stamp},
};

/// The texts name neither the character nor the file: they may end up in a log.
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error("the file was changed or removed by another program")]
    Changed,
    /// `line` counts from 0, as everywhere.
    #[error("the encoding does not have one of the characters")]
    Unencodable { character: char, line: usize },
    #[error(transparent)]
    Io(#[from] io::Error),
}

type Replace = fn(from: &Path, to: &Path) -> io::Result<()>;

/// Whether the file has other names, on Windows.
type IsShared = fn(&Path) -> bool;

static REPLACE: OnceLock<(Replace, IsShared)> = OnceLock::new();

/// Puts a complete new file in the place of an existing one, better than a rename can: on Windows, `ReplaceFileW` keeps
/// the access rights and the other streams of the file. A rename follows if it fails. A file for which `is_shared` says
/// that it has other names is written in place, so that they all keep the same text. Only the first call counts.
pub fn set_replace(replace: Replace, is_shared: IsShared) {
    _ = REPLACE.set((replace, is_shared));
}

/// Writes the text so that at any moment the disk has the old file or the new one, complete. `expected` is what the
/// file was when it was last read or written; `None` overwrites whatever is there. Blocks: not for the interface
/// thread.
pub fn save(
    path: &Path,
    text: &Rope,
    encoding: Encoding,
    line_ending: LineEnding,
    expected: Option<&Stamp>,
) -> Result<Stamp, SaveError> {
    let target = &followed(path)?;
    check(target, expected)?;
    if let Some((character, line)) = encoding.first_unencodable(text) {
        return Err(SaveError::Unencodable { character, line });
    }
    let old = writable(target)?;
    let write = |file: &mut File| -> io::Result<Written> {
        let mut out = Counting {
            out: BufWriter::with_capacity(256 * 1024, file),
            length: 0,
            hash: Hash::new(),
        };
        encoding::write(text, encoding, line_ending, &mut out)?;
        out.flush()?;
        let Counting { out, length, hash } = out;
        out.get_ref().sync_all()?;
        Ok(Written { length, hash })
    };
    let written = match (temporary(target, old.as_ref()), &old) {
        (Ok(mut file), _) => {
            let written = write(file.as_file_mut())?;
            // Writing took a moment.
            check(target, expected)?;
            match (replace(file, target, old.is_some()), &old) {
                (Ok(()), _) => written,
                // Another program has it open and does not let go of the name.
                (Err(_), Some(_)) if target.exists() => in_place(target, write)?,
                (Err(error), _) => return Err(error.into()),
            }
        }
        // The folder takes no new file, or the new one would belong to somebody else.
        (Err(_), Some(_)) => in_place(target, write)?,
        (Err(error), None) => return Err(error.into()),
    };
    Ok(Stamp::new(&fs::metadata(target)?, written.length, written.hash))
}

struct Written {
    length: u64,
    hash: Hash,
}

struct Counting<W> {
    out: W,
    length: u64,
    hash: Hash,
}

impl<W: Write> Write for Counting<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let count = self.out.write(bytes)?;
        self.length += count as u64;
        if self.length <= HASHED {
            self.hash.add(&bytes[..count]);
        }
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}

fn check(target: &Path, expected: Option<&Stamp>) -> Result<(), SaveError> {
    let Some(expected) = expected else {
        return Ok(());
    };
    match stamp(target) {
        Ok(found) if found == *expected => Ok(()),
        Ok(_) => Err(SaveError::Changed),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Err(SaveError::Changed),
        Err(error) => Err(error.into()),
    }
}

/// The file behind a link, so that the link stays one. It need not exist.
fn followed(path: &Path) -> io::Result<PathBuf> {
    let mut path = path.to_owned();
    for _ in 0..40 {
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.is_symlink() => path = folder(&path).join(fs::read_link(&path)?),
            _ => return Ok(path),
        }
    }
    Err(io::Error::other("too many links"))
}

fn folder(file: &Path) -> &Path {
    match file.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    }
}

/// An error if the file may not be written: a rename would not ask. `None` for a new file.
fn writable(target: &Path) -> io::Result<Option<Metadata>> {
    let metadata = match fs::metadata(target) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if !metadata.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a file"));
    }
    if metadata.permissions().readonly() {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "the file is read-only"));
    }
    OpenOptions::new().write(true).open(target)?;
    Ok(Some(metadata))
}

/// In the same folder, with what can be kept of the old file. An error means that a new file cannot take its place.
fn temporary(target: &Path, old: Option<&Metadata>) -> io::Result<NamedTempFile> {
    #[cfg(unix)]
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt, fchown};
    #[cfg(windows)]
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};

    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    if let Some(old) = old {
        if REPLACE.get().is_some_and(|(_, is_shared)| is_shared(target)) {
            return Err(io::Error::other("the other names of the file would keep the old text"));
        }
        // Hidden, system, archive, not indexed: those that can be given at the start.
        #[cfg(windows)]
        options.attributes(old.file_attributes() & 0x2026);
        #[cfg(unix)]
        {
            if old.nlink() > 1 {
                return Err(io::Error::other("the other names of the file would keep the old text"));
            }
            // Nobody else may read it before it has the rights of the old one.
            options.mode(0o600);
        }
        #[cfg(not(any(unix, windows)))]
        let _ = old;
    }
    let file = tempfile::Builder::new()
        .prefix(".lucid-")
        .suffix(".tmp")
        .make_in(folder(target), |path| options.open(path))?;
    #[cfg(unix)]
    if let Some(old) = old {
        let new = file.as_file().metadata()?;
        if (new.uid(), new.gid()) != (old.uid(), old.gid()) {
            fchown(file.as_file(), Some(old.uid()), Some(old.gid()))?;
        }
        file.as_file().set_permissions(old.permissions())?;
    }
    Ok(file)
}

fn replace(file: NamedTempFile, target: &Path, exists: bool) -> io::Result<()> {
    let mut file = file.into_temp_path();
    let kept = exists && REPLACE.get().is_some_and(|(replace, _)| replace(&file, target).is_ok());
    let renamed = if kept { Ok(()) } else { fs::rename(&file, target) };
    // `ReplaceFileW` can fail with the old file already gone: the new text is then in the temporary file only.
    if renamed.is_ok() || (exists && !target.exists()) {
        file.disable_cleanup(true);
    }
    renamed?;
    #[cfg(unix)]
    if let Ok(folder) = File::open(folder(target)) {
        // Makes the new name last. Some file systems cannot, and the text is complete in any case.
        _ = folder.sync_all();
    }
    Ok(())
}

/// Writes over the old content, with a copy of it elsewhere until the new one is complete.
fn in_place(target: &Path, write: impl Fn(&mut File) -> io::Result<Written>) -> io::Result<Written> {
    let mut copy = tempfile::Builder::new()
        .prefix("lucid-text-")
        .suffix(".backup")
        .tempfile()?;
    io::copy(&mut File::open(target)?, &mut copy)?;
    copy.as_file().sync_all()?;
    let mut file = OpenOptions::new().write(true).open(target)?;
    let result = write(&mut file).and_then(|written| {
        file.set_len(written.length)?;
        file.sync_all()?;
        Ok(written)
    });
    let Err(error) = result else {
        return result;
    };
    let mut restore = || -> io::Result<()> {
        copy.rewind()?;
        file.rewind()?;
        let length = io::copy(&mut copy, &mut file)?;
        file.set_len(length)?;
        file.sync_all()
    };
    if restore().is_ok() {
        return Err(error);
    }
    copy.disable_cleanup(true);
    let place = copy.path().display();
    Err(io::Error::new(
        error.kind(),
        format!("{error}. The file is damaged; its previous content is in {place}"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_in_place_brings_the_old_content_back() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.txt");
        fs::write(&path, "old and long").unwrap();
        let error = in_place(&path, |file| {
            file.write_all(b"new")?;
            Err(io::ErrorKind::StorageFull.into())
        });
        assert_eq!(error.err().unwrap().kind(), io::ErrorKind::StorageFull);
        assert_eq!(fs::read(&path).unwrap(), b"old and long");
    }

    #[test]
    fn in_place_shortens_the_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.txt");
        fs::write(&path, "old and long").unwrap();
        let written = in_place(&path, |file| {
            file.write_all(b"new")?;
            Ok(Written {
                length: 3,
                hash: Hash::new(),
            })
        });
        assert!(written.is_ok());
        assert_eq!(fs::read(&path).unwrap(), b"new");
    }
}
