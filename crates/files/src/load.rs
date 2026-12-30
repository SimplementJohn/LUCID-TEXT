use std::{
    borrow::Cow,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};

use ropey::{Rope, RopeBuilder};

use crate::{Encoding, LineEnding, Stamp};

/// How much of a file tells whether it is a text.
const HEAD: usize = 8 * 1024;
/// A text needs several times its size in memory, and running out of it would end the program.
const MAX_TEXT: usize = 1 << 30;

pub enum Content {
    Text {
        text: Rope,
        encoding: Encoding,
        line_ending: LineEnding,
    },
    Binary(Vec<u8>),
}

pub struct Loaded {
    pub content: Content,
    pub stamp: Stamp,
}

/// Finds the encoding. Saving the result unchanged gives the same bytes. Blocks: not for the interface thread.
pub fn load(path: &Path) -> io::Result<Loaded> {
    let (bytes, stamp) = read(path)?;
    let is_large = bytes.len() > MAX_TEXT;
    if is_large && is_text(&bytes[..HEAD]) {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    let content = match detect(&bytes).filter(|_| !is_large) {
        Some((encoding, text)) => into_text(&text, encoding),
        None => Content::Binary(bytes),
    };
    Ok(Loaded { content, stamp })
}

/// Several at a time, in the order of `paths`: one on a slow drive does not hold up the others.
pub fn load_all(paths: &[PathBuf]) -> Vec<io::Result<Loaded>> {
    const AT_ONCE: usize = 8;

    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        while let Some((index, path)) = paths.iter().enumerate().nth(next.fetch_add(1, Ordering::Relaxed)) {
            done.push((index, load(path)));
        }
        done
    };
    let mut all: Vec<_> = thread::scope(|scope| {
        let others: Vec<_> = (1..AT_ONCE.min(paths.len())).map(|_| scope.spawn(work)).collect();
        let mut all = work();
        for other in others {
            all.extend(other.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)));
        }
        all
    });
    all.sort_by_key(|(index, _)| *index);
    all.into_iter().map(|(_, loaded)| loaded).collect()
}

/// Reads as `encoding` whatever the file looks like. The encoding of the result tells whether the file has a byte
/// order mark, so it may be the other variant of the one asked for. A sequence that is invalid in it is an error of the
/// kind `InvalidData`.
pub fn load_as(path: &Path, encoding: Encoding) -> io::Result<Loaded> {
    let (bytes, stamp) = read(path)?;
    if bytes.len() > MAX_TEXT {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    let (marked, unmarked) = encoding.variants();
    let (encoding, content) = match bytes.strip_prefix(marked.mark()) {
        Some(content) => (marked, content),
        None => (unmarked, &bytes[..]),
    };
    let text = encoding.decode(content).ok_or(io::ErrorKind::InvalidData)?;
    Ok(Loaded {
        content: into_text(&text, encoding),
        stamp,
    })
}

fn read(path: &Path) -> io::Result<(Vec<u8>, Stamp)> {
    // Before it is opened: that alone would wait for ever on a pipe.
    if !fs::metadata(path)?.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a file"));
    }
    let mut file = File::open(path)?;
    // Before reading: what another program writes in the meantime then counts as a change.
    let metadata = file.metadata()?;
    let mut bytes = Vec::new();
    // An error rather than the end of the program, and the other texts with it.
    let size = usize::try_from(metadata.len()).map_err(|_| io::ErrorKind::OutOfMemory)?;
    bytes.try_reserve_exact(size.saturating_add(1))?;
    file.read_to_end(&mut bytes)?;
    let stamp = Stamp::of(&metadata, &bytes);
    Ok((bytes, stamp))
}

/// `None` for a binary file.
fn detect(bytes: &[u8]) -> Option<(Encoding, Cow<'_, str>)> {
    // It may begin with letters only, and its numbers are places in the file: written as a text, it would be broken.
    if bytes.starts_with(b"%PDF-") {
        return None;
    }
    let read_as = |encoding: Encoding| {
        let text = encoding.decode(bytes.strip_prefix(encoding.mark())?)?;
        is_text(&text.as_bytes()[..text.len().min(HEAD)]).then_some((encoding, text))
    };
    let marked = [Encoding::Utf8Bom, Encoding::Utf16Le, Encoding::Utf16Be]
        .into_iter()
        .find(|encoding| bytes.starts_with(encoding.mark()));
    if let Some(found) = marked.and_then(read_as) {
        return Some(found);
    }
    let head = &bytes[..bytes.len().min(HEAD)];
    if let Some(found) = wide_by_zeros(head).and_then(read_as) {
        return Some(found);
    }
    if !is_text(head) {
        return None;
    }
    // Any bytes at all are Windows-1252: a zero further on still tells that this is no text.
    read_as(Encoding::Utf8).or_else(|| {
        if bytes.contains(&0) {
            return None;
        }
        read_as(Encoding::Windows1252)
    })
}

/// Latin letters have one zero each in UTF-16, always on the same side.
fn wide_by_zeros(head: &[u8]) -> Option<Encoding> {
    let zeros = |side: usize| head.iter().skip(side).step_by(2).filter(|byte| **byte == 0).count();
    let enough = |zeros: usize| zeros > 0 && zeros * 10 >= head.len() / 2 * 3;
    match (zeros(0), zeros(1)) {
        (0, low) if enough(low) => Some(Encoding::Utf16LeNoBom),
        (high, 0) if enough(high) => Some(Encoding::Utf16BeNoBom),
        _ => None,
    }
}

/// No zero, and next to no control characters. Escape is not one: logs with colours are texts.
fn is_text(head: &[u8]) -> bool {
    let odd = |byte: &&u8| matches!(**byte, 1..=7 | 0x0E..=0x1A | 0x1C..=0x1F | 0x7F);
    let count = head.iter().filter(odd).count();
    !head.contains(&0) && (count < 2 || count * 20 <= head.len())
}

fn into_text(text: &str, encoding: Encoding) -> Content {
    let line_ending = line_ending(text.as_bytes());
    let text = if line_ending == LineEnding::CrLf {
        without_returns(text)
    } else {
        Rope::from_str(text)
    };
    Content::Text {
        text,
        encoding,
        line_ending,
    }
}

fn line_ending(bytes: &[u8]) -> LineEnding {
    let returns = count(bytes, bytes, |byte, _| byte == b'\r');
    if returns == 0 {
        return if bytes.contains(&b'\n') {
            LineEnding::Lf
        } else {
            LineEnding::system()
        };
    }
    let feeds = count(bytes, bytes, |byte, _| byte == b'\n');
    let pairs = count(&bytes[..bytes.len() - 1], &bytes[1..], |a, b| a == b'\r' && b == b'\n');
    if pairs == returns && pairs == feeds {
        LineEnding::CrLf
    } else {
        LineEnding::Mixed
    }
}

/// How many pairs of bytes at the same place in `a` and `b` are `wanted`.
fn count(a: &[u8], b: &[u8], wanted: impl Fn(u8, u8) -> bool) -> usize {
    // A sum of 255 at most fits in a byte, and the processor then adds many at once.
    let sums = a.chunks(255).zip(b.chunks(255)).map(|(a, b)| {
        let found = a.iter().zip(b).map(|(a, b)| u8::from(wanted(*a, *b)));
        usize::from(found.sum::<u8>())
    });
    sums.sum()
}

/// Every `\r` comes before a `\n`.
fn without_returns(text: &str) -> Rope {
    const BLOCK: usize = 64 * 1024;
    let mut builder = RopeBuilder::new();
    let mut block = String::with_capacity(2 * BLOCK);
    for part in text.split('\r') {
        block.push_str(part);
        if block.len() >= BLOCK {
            builder.append(&block);
            block.clear();
        }
    }
    builder.append(&block);
    builder.finish()
}
