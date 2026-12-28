use std::{
    fs::{File, Metadata},
    io::{self, Read},
    path::Path,
    time::UNIX_EPOCH,
};

use serde::{Deserialize, Serialize};

/// Files up to this size are compared by their content.
pub(crate) const HASHED: u64 = 1024 * 1024;

/// What a file was when it was read or written. Two are equal when the content is the same, as far as can be told
/// quickly: for a large file, the length and the time.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Stamp {
    length: u64,
    /// In nanoseconds since 1970.
    modified: i64,
    /// Network drives can have times of two seconds: a second change in that time would not show.
    hash: Option<u64>,
}

impl PartialEq for Stamp {
    fn eq(&self, other: &Self) -> bool {
        self.length == other.length
            && match (self.hash, other.hash) {
                // The same bytes with another time are no change to warn about.
                (Some(own), Some(other)) => own == other,
                _ => self.modified == other.modified,
            }
    }
}

impl Stamp {
    /// `bytes`: all of the file.
    pub(crate) fn of(metadata: &Metadata, bytes: &[u8]) -> Self {
        let mut hash = Hash::new();
        if bytes.len() as u64 <= HASHED {
            hash.add(bytes);
        }
        Self::new(metadata, bytes.len() as u64, hash)
    }

    pub(crate) fn new(metadata: &Metadata, length: u64, hash: Hash) -> Self {
        Self {
            length,
            modified: modified(metadata),
            hash: (length <= HASHED).then_some(hash.0),
        }
    }
}

/// Reads at most 1 MB, so it is quick enough each time the window gets the focus.
pub fn stamp(path: &Path) -> io::Result<Stamp> {
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    if metadata.len() > HASHED {
        return Ok(Stamp::new(&metadata, metadata.len(), Hash::new()));
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize + 1);
    file.take(HASHED + 1).read_to_end(&mut bytes)?;
    Ok(Stamp::of(&metadata, &bytes))
}

fn modified(metadata: &Metadata) -> i64 {
    let Ok(time) = metadata.modified() else {
        return 0;
    };
    match time.duration_since(UNIX_EPOCH) {
        Ok(after) => after.as_nanos() as i64,
        Err(before) => -(before.duration().as_nanos() as i64),
    }
}

/// FNV-1a: stays the same in every version of the program, as it is kept in the session.
pub(crate) struct Hash(u64);

impl Hash {
    pub fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    pub fn add(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 = (self.0 ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}
