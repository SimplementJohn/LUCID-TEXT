use ropey::Rope;

/// Enough for a name and to recognise Markdown, whatever the size of the text.
const LOOKED_AT: usize = 8 * 1024;
const LONGEST: usize = 60;

/// A name for a text that has no file yet: its first line, without what Windows does not allow, with `.md` or `.txt`.
pub fn suggested_name(text: &Rope) -> String {
    let start: String = text.chars().take(LOOKED_AT).collect();
    let extension = if start.lines().any(is_markdown) { "md" } else { "txt" };
    let line = start.lines().find(|line| !line.trim().is_empty()).unwrap_or_default();
    let line = line.trim_start().trim_start_matches('#');
    let allowed: String = line
        .chars()
        .map(|character| match character {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => ' ',
            // Those that turn the direction of the text can hide the real extension.
            '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}' => ' ',
            other if other.is_control() => ' ',
            other => other,
        })
        .collect();
    let words = allowed.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = words.trim_start_matches('.').chars().take(LONGEST).collect();
    let mut name = short.trim_matches([' ', '.']).to_owned();
    if name.is_empty() {
        name = "document".into();
    }
    if is_reserved(&name) {
        name.insert(0, '_');
    }
    format!("{name}.{extension}")
}

fn is_markdown(line: &str) -> bool {
    let rest = line.trim_start_matches('#');
    let level = line.len() - rest.len();
    line.starts_with("```") || ((1..=6).contains(&level) && rest.starts_with(' '))
}

/// Devices of Windows, with any extension.
fn is_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim().to_uppercase();
    let numbered = |prefix: &str| {
        stem.strip_prefix(prefix).is_some_and(|rest| {
            matches!(
                rest,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    };
    matches!(&*stem, "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") || numbered("COM") || numbered("LPT")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        for (text, name) in [
            ("", "document.txt"),
            ("\n\n  Shopping list \nmilk", "Shopping list.txt"),
            ("# Notes: a/b\n", "Notes a b.md"),
            ("Plan\n\n## First\n", "Plan.md"),
            ("Code\n```rust\n", "Code.md"),
            ("#!/bin/sh\n", "! bin sh.txt"),
            ("con", "_con.txt"),
            ("LPT1.old", "_LPT1.old.txt"),
            ("contract", "contract.txt"),
            ("../../etc", "etc.txt"),
            ("???", "document.txt"),
            ("a\u{202E}txt.exe", "a txt.exe.txt"),
            ("dots...", "dots.txt"),
            ("Été à Paris", "Été à Paris.txt"),
        ] {
            assert_eq!(suggested_name(&Rope::from_str(text)), name);
        }
        let long = suggested_name(&Rope::from_str(&"é".repeat(100_000)));
        assert_eq!(long.chars().count(), LONGEST + 4);
    }
}
