//! What is read and written again unchanged has the same bytes.

use std::{fs, io, path::Path};

use files::{Content, Encoding, LineEnding, load, load_as, save};
use ropey::Rope;
use tempfile::tempdir;

struct Text {
    text: Rope,
    encoding: Encoding,
    line_ending: LineEnding,
}

fn text(content: Content) -> Text {
    match content {
        Content::Text {
            text,
            encoding,
            line_ending,
        } => Text {
            text,
            encoding,
            line_ending,
        },
        Content::Binary(_) => panic!("binary"),
    }
}

fn is_binary(bytes: &[u8]) -> bool {
    let folder = tempdir().unwrap();
    let path = folder.path().join("a");
    fs::write(&path, bytes).unwrap();
    match load(&path).unwrap().content {
        Content::Binary(content) => {
            assert_eq!(content, bytes);
            true
        }
        Content::Text { .. } => false,
    }
}

/// Reads, writes back, compares the bytes.
fn round_trip(path: &Path, bytes: &[u8]) -> Text {
    fs::write(path, bytes).unwrap();
    let loaded = load(path).unwrap();
    let found = text(loaded.content);
    let stamp = save(
        path,
        &found.text,
        found.encoding,
        found.line_ending,
        Some(&loaded.stamp),
    )
    .unwrap();
    assert!(
        fs::read(path).unwrap() == bytes,
        "{:?} {:?}",
        found.encoding,
        found.line_ending
    );
    assert_eq!(stamp, files::stamp(path).unwrap());
    found
}

fn written(encoding: Encoding, text: &str) -> Vec<u8> {
    let wide = |bytes: fn(u16) -> [u8; 2]| text.encode_utf16().flat_map(bytes).collect::<Vec<u8>>();
    match encoding {
        Encoding::Utf8 => text.into(),
        Encoding::Utf8Bom => [b"\xEF\xBB\xBF", text.as_bytes()].concat(),
        Encoding::Utf16Le => [vec![0xFF, 0xFE], wide(u16::to_le_bytes)].concat(),
        Encoding::Utf16Be => [vec![0xFE, 0xFF], wide(u16::to_be_bytes)].concat(),
        Encoding::Utf16LeNoBom => wide(u16::to_le_bytes),
        Encoding::Utf16BeNoBom => wide(u16::to_be_bytes),
        Encoding::Windows1252 => text.chars().map(|character| u8::try_from(character).unwrap()).collect(),
    }
}

#[test]
fn every_encoding_with_every_line_ending() {
    let folder = tempdir().unwrap();
    let path = folder.path().join("a.txt");
    for encoding in Encoding::all() {
        for (lines, ending) in [
            ("un été\ndeux\n", LineEnding::Lf),
            ("un été\r\ndeux\r\n", LineEnding::CrLf),
            ("un été\r\ndeux\ntrois", LineEnding::Mixed),
            ("un été\rdeux\r", LineEnding::Mixed),
            ("un été\r\r\ndeux", LineEnding::Mixed),
            ("un été", LineEnding::system()),
        ] {
            let found = round_trip(&path, &written(*encoding, lines));
            assert_eq!((found.encoding, found.line_ending), (*encoding, ending), "{lines:?}");
            let expected = match ending {
                LineEnding::Mixed => lines.to_owned(),
                _ => lines.replace("\r\n", "\n"),
            };
            assert_eq!(found.text, expected.as_str());
        }
    }
}

/// Pieces of the rope end anywhere: in the middle of a line ending, before a character of several bytes.
#[test]
fn long_texts() {
    let folder = tempdir().unwrap();
    let path = folder.path().join("a.txt");
    for length in [0, 1, 2, 3, 61, 1021, 1022, 1023] {
        for end in ["\n", "\r\n"] {
            for encoding in Encoding::all() {
                let line = format!("{}é{end}", "x".repeat(length));
                round_trip(&path, &written(*encoding, &line.repeat(30_000 / (length + 20))));
            }
        }
    }
    let mixed = format!("{}\r\n{}\r\n\n\r", "x".repeat(1023), "y".repeat(1022)).repeat(100);
    assert_eq!(round_trip(&path, mixed.as_bytes()).line_ending, LineEnding::Mixed);
}

#[test]
fn small_files() {
    let folder = tempdir().unwrap();
    let path = folder.path().join("a.txt");
    for bytes in [
        &b""[..],
        b"\n",
        b"\r",
        b"\r\n",
        b"a",
        b"\xEF\xBB\xBF",
        b"\xFF\xFE",
        b"\xFE\xFF",
        // Half a mark is Windows-1252.
        b"\xEF\xBB",
        b"\xFF",
    ] {
        round_trip(&path, bytes);
    }
}

#[test]
fn all_bytes_of_windows_1252() {
    let folder = tempdir().unwrap();
    let path = folder.path().join("a.txt");
    let bytes: Vec<u8> = (0..=255).collect();
    fs::write(&path, &bytes).unwrap();
    let loaded = load_as(&path, Encoding::Windows1252).unwrap();
    let found = text(loaded.content);
    assert_eq!(found.text.chars().count(), 256);
    save(
        &path,
        &found.text,
        found.encoding,
        found.line_ending,
        Some(&loaded.stamp),
    )
    .unwrap();
    assert_eq!(fs::read(&path).unwrap(), bytes);
}

#[test]
fn invalid_sequences_are_kept_or_refused() {
    let folder = tempdir().unwrap();
    let path = folder.path().join("a.txt");
    // Valid UTF-8 up to the last byte.
    let found = round_trip(&path, "été €\n\u{e9}".as_bytes().split_last().unwrap().1);
    assert_eq!(found.encoding, Encoding::Windows1252);
    // A mark, then no UTF-8.
    assert_eq!(round_trip(&path, b"\xEF\xBB\xBFa\xFFb").encoding, Encoding::Windows1252);

    let refused = |bytes: &[u8], encoding| {
        fs::write(&path, bytes).unwrap();
        assert_eq!(
            load_as(&path, encoding).err().unwrap().kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(fs::read(&path).unwrap(), bytes);
    };
    refused(b"a\xFF", Encoding::Utf8);
    // Half a character, then half a pair.
    refused(b"a\0b", Encoding::Utf16Le);
    refused(b"a\0\0\xD8", Encoding::Utf16LeNoBom);
}

#[test]
fn the_encoding_can_be_forced() {
    let folder = tempdir().unwrap();
    let path = folder.path().join("a.txt");
    fs::write(&path, "é").unwrap();
    let forced = |encoding| text(load_as(&path, encoding).unwrap().content);
    assert_eq!(forced(Encoding::Windows1252).text, "Ã©");
    assert_eq!(forced(Encoding::Utf16Be).text, "\u{C3A9}");
    // There is no mark in the file: saving must not add one.
    assert_eq!(forced(Encoding::Utf16Be).encoding, Encoding::Utf16BeNoBom);
    assert_eq!(forced(Encoding::Utf8Bom).encoding, Encoding::Utf8);
    fs::write(&path, "\u{FEFF}é").unwrap();
    let found = text(load_as(&path, Encoding::Utf8).unwrap().content);
    assert_eq!((found.encoding, found.text), (Encoding::Utf8Bom, Rope::from_str("é")));
    // Also what looks like a binary file.
    fs::write(&path, b"\0\x01\x02").unwrap();
    let found = text(load_as(&path, Encoding::Utf8).unwrap().content);
    assert_eq!(found.text, "\0\x01\x02");
}

#[test]
fn binary_files() {
    assert!(is_binary(b"MZ\x90\0\x03\0\0\0\x04\0\0\0\xFF\xFF"));
    assert!(is_binary(b"\x89PNG\r\n\x1A\n\0\0\0\rIHDR"));
    // Small numbers, not UTF-16.
    assert!(is_binary(&[1, 0, 2, 0, 3, 0, 4, 0]));
    // UTF-32 starts with the mark of UTF-16.
    assert!(is_binary(b"\xFF\xFE\0\0a\0\0\0"));
    assert!(is_binary(&[0; 100]));
    let mut late = b"%PDF-1.7\n".repeat(2000);
    late.extend(b"\xFF\0\xFE");
    assert!(is_binary(&late));
    // Only letters, but its numbers are places in the file.
    assert!(is_binary(b"%PDF-1.4\n1 0 obj\n<<>>\nendobj\n"));
    assert!(!is_binary(b"\x1B[31mred\x1B[0m\tlog\x0C\n"));
}

#[test]
fn a_change_of_the_line_endings_changes_all_of_them() {
    let folder = tempdir().unwrap();
    let path = folder.path().join("a.txt");
    // A `\r\n` over the end of a piece of the rope.
    let text = Rope::from_str(&format!("{}\r\na\nb\rc\r\n", "x".repeat(1023)));
    for (ending, end) in [(LineEnding::Lf, "\n"), (LineEnding::CrLf, "\r\n")] {
        save(&path, &text, Encoding::Utf8, ending, None).unwrap();
        let expected = format!("{}{end}a{end}b{end}c{end}", "x".repeat(1023));
        assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    }
}

#[test]
fn folders_and_missing_files_are_errors() {
    let folder = tempdir().unwrap();
    assert!(load(folder.path()).is_err());
    let missing = load(&folder.path().join("missing"));
    assert_eq!(missing.err().unwrap().kind(), io::ErrorKind::NotFound);
}
