//! Texts that were never given a place: each is a file in a folder of ours, named after its first line.

use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use ropey::Rope;

use crate::{Encoding, LineEnding, SaveError, Stamp, save, stamp, suggested_name};

/// Writes the text into the folder. `current`: where it was, and what that file was then. The name follows the first
/// line; the file of before goes only if nobody else changed it. No other draft is ever written over.
pub fn save_draft(
    folder: &Path,
    text: &Rope,
    extension: Option<&str>,
    (encoding, line_ending): (Encoding, LineEnding),
    current: Option<(&Path, &Stamp)>,
) -> Result<(PathBuf, Stamp), SaveError> {
    let mut name = PathBuf::from(suggested_name(text));
    if let Some(extension) = extension {
        name.set_extension(extension);
    }
    if let Some((path, known)) = current
        && (text.len() == 0 || fits(path, &name))
    {
        match save(path, text, encoding, line_ending, Some(known)) {
            Ok(stamp) => return Ok((path.to_owned(), stamp)),
            // Gone, or of somebody else now: this text gets a file of its own.
            Err(SaveError::Changed) => {}
            Err(error) => return Err(error),
        }
    }
    fs::create_dir_all(folder)?;
    let path = reserve(folder, &name)?;
    let stamp = match save(&path, text, encoding, line_ending, None) {
        Ok(stamp) => stamp,
        Err(error) => {
            // Still empty: it was only the name.
            _ = fs::remove_file(&path);
            return Err(error);
        }
    };
    if let Some((old, known)) = current {
        remove_draft(old, known);
    }
    Ok((path, stamp))
}

/// Unless somebody else changed it. When it fails, there is one file too many: nothing is lost.
pub fn remove_draft(path: &Path, known: &Stamp) {
    if stamp(path).is_ok_and(|now| now == *known) {
        _ = fs::remove_file(path);
    }
}

/// Those with a text, the newest first.
pub fn drafts(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut found: Vec<(SystemTime, PathBuf)> = entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let metadata = entry.metadata().ok()?;
            // What a crash leaves of a save has no name of ours.
            let is_whole = entry.path().extension().is_some_and(|extension| extension != "tmp");
            let is_text = metadata.is_file() && metadata.len() > 0 && is_whole;
            is_text.then(|| (metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH), entry.path()))
        })
        .collect();
    found.sort_by(|a, b| b.cmp(a));
    found.into_iter().map(|(_, path)| path).collect()
}

/// A free name, taken at once: two texts may begin with the same line.
fn reserve(folder: &Path, name: &Path) -> io::Result<PathBuf> {
    let mut number = 1;
    loop {
        let path = folder.join(numbered(name, number));
        match File::options().write(true).create_new(true).open(&path) {
            Ok(_) => return Ok(path),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => number += 1,
            Err(error) => return Err(error),
        }
    }
}

/// `note.txt`, then `note (2).txt`.
fn numbered(name: &Path, number: usize) -> PathBuf {
    if number < 2 {
        return name.to_owned();
    }
    let part = |part: Option<&std::ffi::OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
    PathBuf::from(format!(
        "{} ({number}).{}",
        part(name.file_stem()),
        part(name.extension())
    ))
}

/// Whether the file has this name already, with any number.
fn fits(path: &Path, name: &Path) -> bool {
    let (Some(own), Some(stem)) = (path.file_stem(), name.file_stem()) else {
        return false;
    };
    let (own, stem) = (own.to_string_lossy(), stem.to_string_lossy());
    let number = |rest: &str| {
        let digits = rest.strip_prefix(" (").and_then(|rest| rest.strip_suffix(')'));
        digits.is_some_and(|digits| digits.parse::<usize>().is_ok())
    };
    path.extension() == name.extension()
        && own
            .strip_prefix(stem.as_ref())
            .is_some_and(|rest| rest.is_empty() || number(rest))
}
