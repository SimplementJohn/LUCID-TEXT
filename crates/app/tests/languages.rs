//! Every text of the program is in every file of `crates/win/languages`, and nothing else is.

use std::{collections::BTreeSet, path::Path};

/// The string that starts here, without its quotes, and what follows it.
fn string(text: &str) -> Option<(String, &str)> {
    let mut read = String::new();
    let mut letters = text.strip_prefix('"')?.char_indices();
    while let Some((at, letter)) = letters.next() {
        match letter {
            '"' => return Some((read, &text[at + 2..])),
            '\\' => match letters.next()?.1 {
                // The line goes on: the spaces before its text do not count.
                '\n' | '\r' => {
                    let rest = letters.as_str();
                    let skipped = rest.len() - rest.trim_start().len();
                    while letters.as_str().len() > rest.len() - skipped {
                        letters.next();
                    }
                }
                // Written like this in the files too.
                'n' => read.push_str(r"\n"),
                other => read.push(other),
            },
            other => read.push(other),
        }
    }
    None
}

/// The English texts of `tr(french, english)` and `tr_count(number, french, english)`.
fn texts_of(source: &str, found: &mut BTreeSet<String>) {
    for (call, _) in source.match_indices("tr(").chain(source.match_indices("tr_count(")) {
        let is_word = |letter: char| letter.is_alphanumeric() || letter == '_';
        if source[..call].ends_with(is_word) || source[..call].ends_with("fn ") {
            continue;
        }
        let Some(open) = source[call..].find('"') else { continue };
        // Only a name or a number may stand before the first text.
        if source[call..call + open].contains([';', '{', '}']) {
            continue;
        }
        let Some((_, rest)) = string(&source[call + open..]) else {
            continue;
        };
        let rest = rest.trim_start().strip_prefix(',').map(str::trim_start);
        let english = rest.and_then(string);
        let (english, _) = english.unwrap_or_else(|| panic!("no English text: {}", &source[call..call + open + 20]));
        found.insert(english);
    }
}

fn visit(folder: &Path, found: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            visit(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") && !path.ends_with("i18n.rs") {
            texts_of(&std::fs::read_to_string(&path).unwrap(), found);
        }
    }
}

/// What stands for something else, and must be in the translation too.
fn places(text: &str) -> Vec<&str> {
    let mut places: Vec<_> = text
        .split('{')
        .skip(1)
        .map(|rest| rest.split('}').next().unwrap())
        .collect();
    places.sort_unstable();
    places
}

#[test]
fn every_text_is_in_every_language() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut texts = BTreeSet::new();
    for folder in ["app/src", "ui", "win/src"] {
        visit(&crates.join(folder), &mut texts);
    }
    assert!(texts.len() > 200, "only {} texts are found", texts.len());
    let mut troubles = Vec::new();
    for entry in std::fs::read_dir(crates.join("win/languages")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let file = std::fs::read_to_string(&path).unwrap();
        let mut translated = BTreeSet::new();
        for line in file.lines() {
            let (english, text) = line.split_once(" = ").unwrap_or_else(|| panic!("{name}: {line}"));
            if text.trim().is_empty() || places(english) != places(text) {
                troubles.push(format!("{name}: {line}"));
            }
            translated.insert(english.to_owned());
        }
        let missing = texts
            .difference(&translated)
            .map(|text| format!("{name}: missing: {text}"));
        let useless = translated
            .difference(&texts)
            .map(|text| format!("{name}: not used: {text}"));
        troubles.extend(missing.chain(useless));
    }
    assert!(troubles.is_empty(), "{}", troubles.join("\n"));
}
