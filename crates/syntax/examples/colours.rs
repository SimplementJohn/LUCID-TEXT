//! Prints a file with its colours, to see what a grammar makes of it:
//! `cargo run -p syntax --example colours -- <file>`

use std::path::PathBuf;
use std::time::{Duration, Instant};

use ropey::{LineType, Rope};
use syntax::{Highlighter, Kind, Language};

fn main() -> std::io::Result<()> {
    let Some(path) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("which file?");
        return Ok(());
    };
    let source = std::fs::read_to_string(&path)?;
    let language = Language::of(Some(&path), source.lines().next().unwrap_or_default());
    let text = Rope::from_str(&source);
    let start = Instant::now();
    let lines = text.len_lines(LineType::LF);
    let highlighted = Highlighter::new(language).lines(&text, 0..lines, start + Duration::from_secs(60));
    let elapsed = start.elapsed();
    for (line, spans) in source.lines().zip(&highlighted.spans) {
        let mut position = 0;
        for span in spans {
            print!("{}", &line[position..span.range.start]);
            print!("\x1b[{}m{}\x1b[0m", code(span.kind), &line[span.range.clone()]);
            position = span.range.end;
        }
        println!("{}", &line[position..]);
    }
    eprintln!("{}: {lines} lines in {elapsed:?}", language.name());
    Ok(())
}

fn code(kind: Kind) -> &'static str {
    match kind {
        Kind::Comment | Kind::Quote => "90",
        Kind::String | Kind::Code => "32",
        Kind::Number | Kind::Constant => "33",
        Kind::Keyword => "35",
        Kind::Function => "36",
        Kind::Type | Kind::Attribute => "93",
        Kind::Operator | Kind::Tag => "31",
        Kind::Heading | Kind::Strong => "1",
        Kind::Emphasis => "3",
        Kind::Link => "34",
    }
}
