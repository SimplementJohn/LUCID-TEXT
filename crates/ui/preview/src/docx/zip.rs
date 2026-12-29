//! The parts of a document, which is a zip file. It may come from anywhere: every place in it is checked, and what it
//! unpacks to is counted.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Files in it. A real document has some hundreds.
const MOST_ENTRIES: usize = 20_000;
/// Bytes that all its parts may unpack to.
const MOST_UNPACKED: usize = 768 << 20;

struct Entry {
    /// Of its own head, before the bytes.
    offset: usize,
    packed: usize,
    is_packed: bool,
}

pub struct Zip {
    bytes: Arc<Vec<u8>>,
    /// By their names in small letters: they are told apart that way.
    entries: HashMap<String, Entry>,
    /// Bytes that may still be unpacked.
    left: AtomicUsize,
}

fn short(bytes: &[u8], at: usize) -> Option<usize> {
    let two = bytes.get(at..at.checked_add(2)?)?;
    Some(usize::from(u16::from_le_bytes(two.try_into().ok()?)))
}

fn long(bytes: &[u8], at: usize) -> Option<usize> {
    let four = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(four.try_into().ok()?) as usize)
}

/// Calls `see` with the name and the head of each file, until it says `true`.
fn walk(bytes: &[u8], mut see: impl FnMut(&[u8], &[u8]) -> bool) -> Option<()> {
    if !bytes.starts_with(b"PK") {
        return None;
    }
    // The list is told at the end, before a comment.
    let from = bytes.len().saturating_sub(22 + 65_535);
    let end = from + bytes[from..].windows(4).rposition(|four| four == b"PK\x05\x06")?;
    let count = short(bytes, end + 10)?.min(MOST_ENTRIES);
    let mut at = long(bytes, end + 16)?;
    for _ in 0..count {
        let head = bytes.get(at..at.checked_add(46)?)?;
        if !head.starts_with(b"PK\x01\x02") {
            return None;
        }
        let (name, more, comment) = (short(head, 28)?, short(head, 30)?, short(head, 32)?);
        if see(bytes.get(at + 46..at + 46 + name)?, head) {
            break;
        }
        at += 46 + name + more + comment;
    }
    Some(())
}

/// Whether there is a document of Word in it.
pub fn has_document(bytes: &[u8]) -> bool {
    let mut found = false;
    walk(bytes, |name, _| {
        // Some programs number it.
        found = name.starts_with(b"word/document") && name.ends_with(b".xml");
        found
    });
    found
}

impl Zip {
    pub fn open(bytes: Arc<Vec<u8>>) -> Option<Self> {
        let mut entries = HashMap::new();
        walk(&bytes, |name, head| {
            let entry = || {
                Some(Entry {
                    offset: long(head, 42)?,
                    packed: long(head, 20)?,
                    is_packed: match short(head, 10)? {
                        0 => false,
                        8 => true,
                        _ => return None,
                    },
                })
            };
            if let Some(entry) = entry() {
                entries.insert(plain(&String::from_utf8_lossy(name)), entry);
            }
            false
        })?;
        Some(Self {
            bytes,
            entries,
            left: AtomicUsize::new(MOST_UNPACKED),
        })
    }

    pub fn has(&self, name: &str) -> bool {
        self.entries.contains_key(&plain(name))
    }

    /// `None` when it is not there, broken, or larger than `most`.
    pub fn read(&self, name: &str, most: usize) -> Option<Vec<u8>> {
        let entry = self.entries.get(&plain(name))?;
        let head = entry.offset;
        if !self.bytes.get(head..)?.starts_with(b"PK\x03\x04") {
            return None;
        }
        let start = head + 30 + short(&self.bytes, head + 26)? + short(&self.bytes, head + 28)?;
        let bytes = self.bytes.get(start..start.checked_add(entry.packed)?)?;
        let most = most.min(self.left.load(Ordering::Relaxed));
        let unpacked = if entry.is_packed {
            miniz_oxide::inflate::decompress_to_vec_with_limit(bytes, most).ok()?
        } else {
            (bytes.len() <= most).then(|| bytes.to_vec())?
        };
        Some(unpacked)
    }

    /// The text of a part, whichever way it is written. It counts for what the whole file may unpack to.
    pub fn text(&self, name: &str, most: usize) -> Option<String> {
        let bytes = self.read(name, most)?;
        let left = self.left.load(Ordering::Relaxed);
        self.left.store(left.saturating_sub(bytes.len()), Ordering::Relaxed);
        let wide = |of: fn([u8; 2]) -> u16| {
            let units: Vec<u16> = bytes[2..].as_chunks::<2>().0.iter().map(|pair| of(*pair)).collect();
            String::from_utf16(&units).ok()
        };
        match bytes.get(..2)? {
            [0xff, 0xfe] => wide(u16::from_le_bytes),
            [0xfe, 0xff] => wide(u16::from_be_bytes),
            _ => match String::from_utf8(bytes) {
                Ok(text) if text.starts_with('\u{feff}') => Some(text[3..].to_owned()),
                Ok(text) => Some(text),
                Err(error) => Some(String::from_utf8_lossy(error.as_bytes()).into_owned()),
            },
        }
    }
}

fn plain(name: &str) -> String {
    name.trim_start_matches('/').replace('\\', "/").to_lowercase()
}

/// The files of Office from before, and those with a password, are a file system of their own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Old {
    /// A `.doc`.
    Word,
    Locked,
}

const OLE: &[u8] = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1";
/// Parts of the list of its files that are looked at.
const MOST_SECTORS: usize = 64;

pub fn old(bytes: &[u8]) -> Option<Old> {
    if !bytes.starts_with(OLE) {
        return None;
    }
    let size = 1_usize << short(bytes, 30)?.clamp(7, 16);
    let place = |sector: usize| sector.checked_add(1)?.checked_mul(size);
    let next = |sector: usize| {
        let table = sector / (size / 4);
        // The first 109 tables are named in the head. A list behind them is not looked for.
        let table = (table < 109).then(|| long(bytes, 76 + table * 4))??;
        long(bytes, place(table)?.checked_add(sector % (size / 4) * 4)?)
    };
    let is = |entry: &[u8], wanted: &str| {
        let wide: Vec<u8> = wanted.encode_utf16().flat_map(u16::to_le_bytes).collect();
        entry.starts_with(&wide) && entry[wide.len()..].starts_with(&[0, 0])
    };
    let mut sector = long(bytes, 48)?;
    let mut found = None;
    for _ in 0..MOST_SECTORS {
        let list = place(sector).and_then(|at| bytes.get(at..at.checked_add(size)?));
        for entry in list.unwrap_or_default().as_chunks::<128>().0 {
            if is(entry, "EncryptedPackage") {
                return Some(Old::Locked);
            }
            if is(entry, "WordDocument") {
                found = Some(Old::Word);
            }
        }
        match next(sector) {
            Some(after) => sector = after,
            None => break,
        }
    }
    found
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A zip file with these parts, packed.
    pub fn pack(parts: &[(&str, &[u8])]) -> Vec<u8> {
        let (mut bytes, mut list) = (Vec::new(), Vec::new());
        for (name, part) in parts {
            let packed = miniz_oxide::deflate::compress_to_vec(part, 6);
            let mut head = Vec::new();
            for number in [20_u16, 0, 8, 0, 0] {
                head.extend(number.to_le_bytes());
            }
            head.extend(0_u32.to_le_bytes());
            head.extend((packed.len() as u32).to_le_bytes());
            head.extend((part.len() as u32).to_le_bytes());
            head.extend((name.len() as u16).to_le_bytes());
            head.extend(0_u16.to_le_bytes());
            list.extend(b"PK\x01\x02\x14\0");
            list.extend(&head);
            list.extend([0; 10]);
            list.extend((bytes.len() as u32).to_le_bytes());
            list.extend(name.as_bytes());
            bytes.extend(b"PK\x03\x04");
            bytes.extend(&head);
            bytes.extend(name.as_bytes());
            bytes.extend(packed);
        }
        let start = bytes.len() as u32;
        bytes.extend(&list);
        bytes.extend(b"PK\x05\x06\0\0\0\0");
        bytes.extend((parts.len() as u16).to_le_bytes());
        bytes.extend((parts.len() as u16).to_le_bytes());
        bytes.extend((list.len() as u32).to_le_bytes());
        bytes.extend(start.to_le_bytes());
        bytes.extend([0, 0]);
        bytes
    }

    /// A compound file with one name in its list.
    pub fn compound(name: &str) -> Vec<u8> {
        let mut bytes = vec![0; 512 * 3];
        bytes[..8].copy_from_slice(OLE);
        bytes[30] = 9;
        // The table of the sectors is the second one, the list of the names the first.
        bytes[76] = 1;
        bytes[1024..1028].copy_from_slice(&0xffff_fffe_u32.to_le_bytes());
        let wide: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        bytes[640..640 + wide.len()].copy_from_slice(&wide);
        bytes
    }

    #[test]
    fn finds_and_unpacks_its_parts() {
        let bytes = pack(&[("a.txt", b"one"), ("Word/Document.xml", b"\xef\xbb\xbf<a/>")]);
        assert!(!has_document(&bytes));
        let zip = Zip::open(Arc::new(bytes)).unwrap();
        assert_eq!(zip.read("a.txt", 3).unwrap(), b"one");
        assert_eq!(zip.text("/word/document.xml", 99).unwrap(), "<a/>");
        assert!(zip.read("a.txt", 2).is_none() && zip.read("b", 9).is_none());
        assert!(has_document(&pack(&[("a", b""), ("word/document2.xml", b"<a/>")])));
    }

    #[test]
    fn a_broken_one_is_only_refused() {
        let bytes = pack(&[("word/document.xml", b"some text, some text")]);
        for end in 0..bytes.len() {
            let cut = bytes[..end].to_vec();
            has_document(&cut);
            if let Some(zip) = Zip::open(Arc::new(cut)) {
                zip.read("word/document.xml", 100);
            }
        }
        let locked = compound("EncryptedPackage");
        for at in 0..bytes.len().max(locked.len()) {
            for file in [&bytes, &locked] {
                let mut wrong = file.clone();
                if let Some(byte) = wrong.get_mut(at) {
                    *byte = 0xff;
                }
                has_document(&wrong);
                old(&wrong);
                if let Some(zip) = Zip::open(Arc::new(wrong)) {
                    zip.read("word/document.xml", 100);
                }
            }
        }
    }

    #[test]
    fn knows_the_files_from_before() {
        assert_eq!(old(&compound("WordDocument")), Some(Old::Word));
        assert_eq!(old(&compound("EncryptedPackage")), Some(Old::Locked));
        assert_eq!(old(&compound("Workbook")), None);
        assert_eq!(old(&compound("WordDocument")[..40]), None);
    }
}
