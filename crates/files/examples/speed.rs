//! Times loading and saving: `cargo run --release -p files --example speed [megabytes]`. Writes in a temporary folder.

use std::{fs, time::Instant};

use files::{Content, load, save};

fn main() {
    let megabytes: usize = std::env::args()
        .nth(1)
        .and_then(|text| text.parse().ok())
        .unwrap_or(100);
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = folder.path().join("large.txt");
    for (name, line) in [
        (
            "UTF-8, LF",
            &b"2026-01-01 12:00:00 INFO a line as in a log, not too long\n"[..],
        ),
        (
            "UTF-8, CRLF",
            b"2026-01-01 12:00:00 INFO a line as in a log, not too long\r\n",
        ),
        (
            "UTF-8, accents",
            "Un été à la forêt, où l’élève a mangé des pâtes\n".as_bytes(),
        ),
        (
            "Windows-1252",
            b"Un \xE9t\xE9 \xE0 la for\xEAt, o\xF9 l'\xE9l\xE8ve a mang\xE9\r\n",
        ),
        ("Binary", b"\0\x01\x02\x03\x04\x05\x06\x07"),
    ] {
        fs::write(&path, line.repeat(megabytes * 1_000_000 / line.len())).expect("room on the disk");
        let mut best = u128::MAX;
        for _ in 0..5 {
            let start = Instant::now();
            let loaded = load(&path).expect("the file");
            best = best.min(start.elapsed().as_millis());
            drop(loaded);
        }
        print!("{name}: {megabytes} MB read in {best} ms");
        let loaded = load(&path).expect("the file");
        if let Content::Text {
            text,
            encoding,
            line_ending,
        } = loaded.content
        {
            let start = Instant::now();
            save(&path, &text, encoding, line_ending, Some(&loaded.stamp)).expect("saved");
            print!(", saved in {} ms", start.elapsed().as_millis());
        }
        println!();
    }
}
