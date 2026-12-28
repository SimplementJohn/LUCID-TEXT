use std::{
    borrow::Cow,
    io::{self, Write},
};

use encoding_rs::{UTF_16BE, UTF_16LE, WINDOWS_1252};
use ropey::Rope;
use serde::{Deserialize, Serialize};

/// How the characters are written in the file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Encoding {
    #[default]
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    /// As `Utf16Le`, for a file without a byte order mark: it must not get one when it is saved.
    Utf16LeNoBom,
    Utf16BeNoBom,
    Windows1252,
}

impl Encoding {
    pub fn all() -> &'static [Self] {
        &[
            Self::Utf8,
            Self::Utf8Bom,
            Self::Utf16Le,
            Self::Utf16Be,
            Self::Utf16LeNoBom,
            Self::Utf16BeNoBom,
            Self::Windows1252,
        ]
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf8Bom => "UTF-8 BOM",
            Self::Utf16Le => "UTF-16 LE BOM",
            Self::Utf16Be => "UTF-16 BE BOM",
            Self::Utf16LeNoBom => "UTF-16 LE",
            Self::Utf16BeNoBom => "UTF-16 BE",
            Self::Windows1252 => "Windows-1252",
        }
    }

    /// The byte order mark at the start of the file.
    pub(crate) fn mark(self) -> &'static [u8] {
        match self {
            Self::Utf8Bom => b"\xEF\xBB\xBF",
            Self::Utf16Le => b"\xFF\xFE",
            Self::Utf16Be => b"\xFE\xFF",
            Self::Utf8 | Self::Utf16LeNoBom | Self::Utf16BeNoBom | Self::Windows1252 => b"",
        }
    }

    /// The same characters with a mark, and without one.
    pub(crate) fn variants(self) -> (Self, Self) {
        match self {
            Self::Utf8 | Self::Utf8Bom => (Self::Utf8Bom, Self::Utf8),
            Self::Utf16Le | Self::Utf16LeNoBom => (Self::Utf16Le, Self::Utf16LeNoBom),
            Self::Utf16Be | Self::Utf16BeNoBom => (Self::Utf16Be, Self::Utf16BeNoBom),
            Self::Windows1252 => (Self::Windows1252, Self::Windows1252),
        }
    }

    /// `bytes` come after the mark. `None` when one sequence is invalid: nothing is replaced.
    pub(crate) fn decode(self, bytes: &[u8]) -> Option<Cow<'_, str>> {
        let encoding = match self {
            Self::Utf8 | Self::Utf8Bom => return std::str::from_utf8(bytes).ok().map(Cow::Borrowed),
            Self::Utf16Le | Self::Utf16LeNoBom => UTF_16LE,
            Self::Utf16Be | Self::Utf16BeNoBom => UTF_16BE,
            // That of the web standard: its five holes are control characters, so all 256 bytes come back.
            Self::Windows1252 => WINDOWS_1252,
        };
        encoding.decode_without_bom_handling_and_without_replacement(bytes)
    }

    fn encode(self, text: &str, out: &mut impl Write) -> io::Result<()> {
        let mut wide = |bytes_of: fn(u16) -> [u8; 2]| {
            let bytes: Vec<u8> = text.encode_utf16().flat_map(bytes_of).collect();
            out.write_all(&bytes)
        };
        match self {
            Self::Utf8 | Self::Utf8Bom => out.write_all(text.as_bytes()),
            Self::Utf16Le | Self::Utf16LeNoBom => wide(u16::to_le_bytes),
            Self::Utf16Be | Self::Utf16BeNoBom => wide(u16::to_be_bytes),
            Self::Windows1252 => match WINDOWS_1252.encode(text) {
                (bytes, _, false) => out.write_all(&bytes),
                // `first_unencodable` came before.
                _ => Err(io::ErrorKind::InvalidData.into()),
            },
        }
    }

    /// The character and its line, from 0.
    pub(crate) fn first_unencodable(self, text: &Rope) -> Option<(char, usize)> {
        if self != Self::Windows1252 {
            return None;
        }
        let fails = |text: &str| WINDOWS_1252.encode(text).2;
        let mut line = 0;
        for chunk in text.chunks() {
            if fails(chunk) {
                let (at, character) = chunk
                    .char_indices()
                    .find(|(_, character)| fails(character.encode_utf8(&mut [0; 4])))?;
                return Some((character, line + chunk[..at].matches('\n').count()));
            }
            line += chunk.matches('\n').count();
        }
        None
    }
}

/// What ends the lines in the file. In the rope it is always `\n`, except with `Mixed`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LineEnding {
    Lf,
    CrLf,
    /// The rope has every `\r` of the file, and saving writes the text as it is.
    Mixed,
}

impl LineEnding {
    pub fn name(self) -> &'static str {
        match self {
            Self::Lf => "LF",
            Self::CrLf => "CRLF",
            Self::Mixed => "CRLF + LF",
        }
    }

    /// For a new text.
    pub fn system() -> Self {
        if cfg!(windows) { Self::CrLf } else { Self::Lf }
    }
}

impl Default for LineEnding {
    fn default() -> Self {
        Self::system()
    }
}

/// The whole file: mark, line endings, characters. Every ending in the text becomes `ending`, unless it is `Mixed`.
pub(crate) fn write(text: &Rope, encoding: Encoding, ending: LineEnding, out: &mut impl Write) -> io::Result<()> {
    out.write_all(encoding.mark())?;
    let new = match ending {
        LineEnding::Mixed => {
            return text.chunks().try_for_each(|chunk| encoding.encode(chunk, out));
        }
        LineEnding::Lf => "\n",
        LineEnding::CrLf => "\r\n",
    };
    let mut after_return = false;
    let mut line = String::new();
    for chunk in text.chunks() {
        if new == "\n" && !after_return && !chunk.contains('\r') {
            encoding.encode(chunk, out)?;
            continue;
        }
        line.clear();
        for part in chunk.split_inclusive(['\r', '\n']) {
            let (content, end) = match part.as_bytes().last() {
                Some(b'\r' | b'\n') => part.split_at(part.len() - 1),
                _ => (part, ""),
            };
            line.push_str(content);
            // The `\n` of a `\r\n` whose `\r` was already written as an ending.
            let second_half = after_return && content.is_empty() && end == "\n";
            if !end.is_empty() && !second_half {
                line.push_str(new);
            }
            after_return = end == "\r";
        }
        encoding.encode(&line, out)?;
    }
    Ok(())
}
