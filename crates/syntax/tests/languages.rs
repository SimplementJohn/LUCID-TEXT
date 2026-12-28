use std::ops::Range;
use std::path::Path;
use std::time::{Duration, Instant};

use ropey::Rope;
use syntax::{Highlighter, Kind, Language, highlight_block};

fn of(path: &str) -> &'static str {
    let language = Language::of(Some(Path::new(path)), "");
    language.name().to_owned().leak()
}

fn soon() -> Instant {
    Instant::now() + Duration::from_secs(60)
}

fn kind_of(language: &str, code: &str, piece: &str) -> Option<Kind> {
    let at = code.find(piece).expect("piece is in the code");
    let line = code[..at].matches('\n').count();
    let column = at - code[..at].rfind('\n').map_or(0, |end| end + 1);
    let language = Language::named(language).expect("language is known");
    let highlighted = Highlighter::new(language).lines(&Rope::from_str(code), 0..line + 1, soon());
    assert!(highlighted.complete);
    highlighted.spans[line]
        .iter()
        .find(|span| span.range.contains(&column))
        .map(|span| span.kind)
}

#[test]
fn finds_the_language() {
    for (path, name) in [
        ("a/main.rs", "Rust"),
        ("README.md", "Markdown"),
        ("README.MD", "Markdown"),
        ("notes.txt", "Plain Text"),
        ("CMakeLists.txt", "CMake"),
        ("Cargo.lock", "TOML"),
        ("Makefile", "Makefile"),
        ("x.json", "JSON"),
        ("x.jsonc", "JSON"),
        ("x.yml", "YAML"),
        ("x.h", "C++"),
        ("x.fs", "F#"),
        ("app.csproj", "XML"),
        ("error.log.1", "Plain Text"),
        ("no-idea.zzz", "Plain Text"),
    ] {
        assert_eq!(of(path), name, "{path}");
    }
    let first_line = |line| Language::of(None, line).name().to_owned();
    assert_eq!(first_line("#!/usr/bin/env python3"), "Python");
    assert_eq!(first_line("#!/bin/sh -e"), "Bourne Again Shell (bash)");
    assert_eq!(first_line("<?xml version=\"1.0\"?>"), "XML");
    assert_eq!(first_line("<!DOCTYPE html>"), "HTML");
    assert_eq!(first_line("Dear é"), "Plain Text");
    assert!(Language::of(Some(Path::new("a.md")), "").is_markdown());
}

#[test]
fn every_offered_language_is_found_by_its_name() {
    let all = Language::all();
    assert!(all.len() > 100);
    assert!(all.contains(&Language::plain()));
    for language in &all {
        assert_eq!(Language::named(language.name()), Some(*language));
    }
    let names: Vec<_> = all.iter().map(|l| l.name().to_lowercase()).collect();
    assert!(names.is_sorted());
    assert_eq!(Language::named("klingon"), None);
    assert_eq!(Language::named(""), None);
}

#[test]
fn every_grammar_survives_odd_text() {
    let text = "# a \"b' `c` <d e=\"f\"> {{ g }} /* h */ // i\n\t- [j](k) $l @m \\n %o\n```rust\nfn é() {}\n---\n";
    for language in Language::all() {
        let spans = highlight_block(language.name(), text);
        assert_eq!(spans.len(), text.lines().count());
        for (line, spans) in text.lines().zip(spans) {
            for span in spans {
                assert!(line.get(span.range).is_some(), "{}", language.name());
            }
        }
    }
}

#[test]
fn colours_rust() {
    let code = "// note\n#[derive(Debug)]\nfn main() {\n    let x = \"a{}\\n\" + 42;\n    x.len();\n}\n";
    let kind = |piece| kind_of("Rust", code, piece);
    assert_eq!(kind("note"), Some(Kind::Comment));
    assert_eq!(kind("fn"), Some(Kind::Keyword));
    assert_eq!(kind("main"), Some(Kind::Function));
    assert_eq!(kind("let"), Some(Kind::Keyword));
    assert_eq!(kind("a{"), Some(Kind::String));
    assert_eq!(kind("\\n"), Some(Kind::Constant));
    assert_eq!(kind("42"), Some(Kind::Number));
    assert_eq!(kind("+"), Some(Kind::Operator));
    assert_eq!(kind("len"), Some(Kind::Function));
}

#[test]
fn colours_markdown() {
    let code = "# Title\n\nSome **bold** and *slanted* and `raw` [text](https://x.y).\n\n> said\n\n- item\n\n```rust\nlet a = 1;\n```\n";
    let kind = |piece| kind_of("Markdown", code, piece);
    assert_eq!(kind("Title"), Some(Kind::Heading));
    assert_eq!(kind("bold"), Some(Kind::Strong));
    assert_eq!(kind("slanted"), Some(Kind::Emphasis));
    assert_eq!(kind("raw"), Some(Kind::Code));
    assert_eq!(kind("https"), Some(Kind::Link));
    assert_eq!(kind("said"), Some(Kind::Quote));
    assert_eq!(kind("Some"), None);
    assert_eq!(kind("let"), Some(Kind::Keyword));
}

#[test]
fn colours_data_and_others() {
    let json = "{\n  \"key\": \"value\",\n  \"n\": 12, \"t\": true\n}";
    assert_eq!(kind_of("JSON", json, "key"), Some(Kind::Tag));
    assert_eq!(kind_of("JSON", json, "value"), Some(Kind::String));
    assert_eq!(kind_of("JSON", json, "12"), Some(Kind::Number));
    assert_eq!(kind_of("JSON", json, "true"), Some(Kind::Constant));

    let toml = "# c\n[part]\nname = \"x\"\nn = 5\n";
    assert_eq!(kind_of("TOML", toml, "# c"), Some(Kind::Comment));
    assert!(kind_of("TOML", toml, "part").is_some());
    assert!(kind_of("TOML", toml, "name").is_some());
    assert_eq!(kind_of("TOML", toml, "\"x"), Some(Kind::String));

    let python = "def f(a):\n    return f\"{a} b\" # c\nclass Thing: pass\n";
    assert_eq!(kind_of("Python", python, "def"), Some(Kind::Keyword));
    assert_eq!(kind_of("Python", python, "return"), Some(Kind::Keyword));
    assert_eq!(kind_of("Python", python, " b"), Some(Kind::String));
    assert_eq!(kind_of("Python", python, "Thing"), Some(Kind::Type));

    let html = "<p class=\"x\">hi <b>you</b></p><script>var a = 1;</script>\n";
    assert_eq!(kind_of("HTML", html, "p "), Some(Kind::Tag));
    assert_eq!(kind_of("HTML", html, "class"), Some(Kind::Attribute));
    assert_eq!(kind_of("HTML", html, "hi"), None);
    assert_eq!(kind_of("HTML", html, "var"), Some(Kind::Keyword));
}

fn rust_lines(count: usize) -> String {
    (0..count)
        .map(|n| format!("    let value_{n} = call(\"text\", {n}); // note\n"))
        .collect()
}

fn lines(highlighter: &mut Highlighter, text: &str, range: Range<usize>) -> Vec<Vec<syntax::Span>> {
    let highlighted = highlighter.lines(&Rope::from_str(text), range, soon());
    assert!(highlighted.complete);
    highlighted.spans
}

#[test]
fn an_edit_gives_the_same_as_a_fresh_start() {
    let language = Language::named("rust").unwrap();
    let before = rust_lines(500);
    let mut highlighter = Highlighter::new(language);
    lines(&mut highlighter, &before, 0..500);

    // Opens a comment that nobody closes, in the middle of a step.
    let after = before.replacen("    let value_205", "/*  let value_205", 1);
    highlighter.changed_from(205);
    let again = lines(&mut highlighter, &after, 180..420);
    assert_eq!(again, lines(&mut Highlighter::new(language), &after, 180..420));
    assert_eq!(again[100][0].kind, Kind::Comment);

    highlighter.changed_from(205);
    assert_eq!(
        lines(&mut highlighter, &before, 180..420),
        lines(&mut Highlighter::new(language), &before, 180..420)
    );
}

#[test]
fn out_of_time_it_guesses_and_goes_on_later() {
    let text = Rope::from_str(&rust_lines(3_000));
    let mut highlighter = Highlighter::new(Language::named("rust").unwrap());
    // The patterns compile here.
    highlighter.lines(&text, 0..10, soon());
    let mut highlighted = highlighter.lines(&text, 2_900..2_950, Instant::now());
    assert!(!highlighted.complete);
    assert!(!highlighted.spans[0].is_empty(), "no guess");
    let mut calls = 0;
    while !highlighted.complete {
        let until = Instant::now() + Duration::from_millis(20);
        highlighted = highlighter.lines(&text, 2_900..2_950, until);
        calls += 1;
        assert!(calls < 3_000, "does not go on");
    }
    assert!(highlighted.spans.iter().all(|spans| !spans.is_empty()));
}

#[test]
fn long_lines_and_lines_past_the_end_have_no_colours() {
    let text = format!("let a = 1;\nlet b = \"{}\";\nlet c = 2;", "x".repeat(10_000));
    let spans = lines(&mut Highlighter::new(Language::named("rust").unwrap()), &text, 0..6);
    assert_eq!(spans.len(), 6);
    assert!(!spans[0].is_empty() && !spans[2].is_empty());
    assert!(spans[1].is_empty() && spans[3].is_empty() && spans[5].is_empty());
}

#[test]
fn works_on_another_thread() {
    fn is_send<T: Send>(_: &T) {}
    let highlighter = Highlighter::new(Language::named("rust").unwrap());
    is_send(&highlighter);
}

/// `cargo test --release -p syntax -- --ignored --nocapture`
#[test]
#[ignore = "a measurement"]
fn measure() {
    let start = Instant::now();
    syntax::prepare();
    println!("load: {:?}", start.elapsed());
    let markdown = "# Title\n\nSome **bold** and `raw` [text](https://x.y) in a line of usual length.\n\n- item\n";
    let json = "  {\"key\": \"value\", \"number\": 12, \"list\": [1, 2, true, null]},\n";
    let python = "def name(argument, other=None):\n    return call(argument, f\"text {other}\")  # note\n";
    let html = "<div class=\"a\" id=\"b\"><p>Some <b>text</b></p></div>\n";
    let toml = "[part]\nname = \"value\"\nlist = [1, 2, 3]\n";
    for (name, line) in [
        ("Rust", rust_lines(1).as_str()),
        ("Markdown", markdown),
        ("JSON", json),
        ("Python", python),
        ("TOML", toml),
        ("HTML", html),
    ] {
        let text = Rope::from_str(&line.repeat(20_000));
        let mut highlighter = Highlighter::new(Language::named(name).unwrap());
        let start = Instant::now();
        highlighter.lines(&text, 0..100, soon());
        let first = start.elapsed();
        highlighter.changed_from(50);
        let start = Instant::now();
        highlighter.lines(&text, 0..100, soon());
        let edit = start.elapsed();
        let start = Instant::now();
        highlighter.lines(&text, 19_000..19_100, Instant::now() + Duration::from_millis(10));
        let jump = start.elapsed();
        println!("{name}: first 100 lines {first:?}, after an edit {edit:?}, jump {jump:?}");
    }
}
