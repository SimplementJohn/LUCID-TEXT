//! A part of the text that is written in the preview itself: which lines it has, and where the caret goes.

use std::ops::Range;
use std::sync::Arc;

use gpui_kit::AnyView;

use crate::document::{Document, Leaf};

/// How far a letter is looked for in the source: more would be the end of an address.
const FAR: usize = 400;

/// Where the caret goes.
#[derive(Clone, Debug, PartialEq)]
pub enum Caret {
    Start,
    End,
    /// After these letters of the page, and before this one.
    After(String, Option<char>),
}

/// The view that stands in the page in place of what these lines look like.
pub(crate) struct Part {
    /// Empty: a new part at the end.
    pub lines: Range<usize>,
    pub view: AnyView,
}

impl Document {
    /// The lines of the block a row belongs to. Empty behind the last row.
    pub fn block(&self, row: usize) -> Range<usize> {
        let Some(leaf) = self.rows.get(row).map(|row| &row.leaf) else {
            let end = self.lines.last().copied().unwrap_or_default();
            return end..end;
        };
        let start = self.lines[row];
        let goes_on = |other: usize| match (leaf, &self.rows[other].leaf) {
            // Long code stands in several rows.
            (Leaf::Code { code: one, .. }, Leaf::Code { code: other, .. }) => Arc::ptr_eq(one, other),
            _ => self.lines[other] == start,
        };
        let first = (0..row).rev().take_while(|other| goes_on(*other)).last().unwrap_or(row);
        let after = (row + 1..self.rows.len())
            .find(|other| !goes_on(*other))
            .unwrap_or(self.rows.len());
        let start = self.lines[first];
        start..self.lines[after].max(start + 1)
    }

    /// The rows that these lines look like.
    pub fn rows_of(&self, lines: &Range<usize>) -> Range<usize> {
        let count = self.rows.len();
        if lines.is_empty() {
            return count..count + 1;
        }
        let starts = &self.lines[..count];
        let first = starts.partition_point(|line| *line < lines.start);
        let after = starts.partition_point(|line| *line < lines.end);
        if first < after {
            return first..after;
        }
        // Nothing is seen of them.
        let row = first.saturating_sub(1);
        row..row + 1
    }
}

/// The place in the source of what was clicked in the page. The letters of the page are in the source in the same order,
/// with marks between them.
pub fn place_in_source(source: &str, caret: &Caret) -> usize {
    let (before, next) = match caret {
        Caret::Start => return 0,
        Caret::End => return source.len(),
        Caret::After(before, next) => (before, next),
    };
    // The language of a code block is not in the code.
    let mut at = match source.trim_start() {
        fenced if fenced.starts_with("```") || fenced.starts_with("~~~") => {
            source.find('\n').map_or(source.len(), |end| end + 1)
        }
        _ => 0,
    };
    let find = |letter: char, from: usize| {
        let mut places = source[from..].char_indices().take(FAR);
        places
            .find(|(_, other)| *other == letter)
            .map(|(place, _)| from + place)
    };
    let mut has_any = false;
    for letter in before.chars().filter(|letter| !letter.is_whitespace()) {
        // One that is not there was made by the page, as the number of a footnote.
        if let Some(place) = find(letter, at) {
            at = place + letter.len_utf8();
            has_any = true;
        }
    }
    let ends_in_space = before.ends_with(char::is_whitespace);
    match next.filter(|next| !next.is_whitespace()) {
        // Behind the marks of the line, or behind the space.
        Some(next) if !has_any || ends_in_space => find(next, at).unwrap_or(at),
        _ => at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parse;

    #[test]
    fn a_block_has_all_of_its_lines() {
        let code: String = (0..100).map(|n| format!("line {n}\n")).collect();
        let source = format!("# Title\n\nOne\ntwo\n\n- a\n- b\n\n```\n{code}```\n\nend\n");
        let document = parse(&source);
        let lines: Vec<&str> = source.lines().collect();
        let block = |row| lines[document.block(row)].join("\n").trim_end().to_owned();
        assert_eq!(block(0), "# Title");
        assert_eq!(block(1), "One\ntwo");
        assert_eq!((block(2), block(3)), ("- a".into(), "- b".into()));
        let whole = format!("```\n{code}```");
        assert!(document.rows.len() > 6);
        for row in 4..document.rows.len() - 1 {
            assert_eq!(block(row), whole);
            assert_eq!(document.rows_of(&document.block(row)), 4..document.rows.len() - 1);
        }
        assert_eq!(block(document.rows.len() - 1), "end");
        assert!(document.block(document.rows.len()).is_empty());
        assert_eq!(document.rows_of(&(3..3)).start, document.rows.len());
    }

    #[test]
    fn nothing_breaks_without_any_text() {
        let document = parse("");
        assert_eq!((document.block(0), document.rows_of(&(0..0))), (0..0, 0..1));
    }

    #[test]
    fn the_caret_goes_where_the_click_was() {
        let place = |source: &str, before: &str, next: Option<char>| {
            let at = place_in_source(source, &Caret::After(before.into(), next));
            format!("{}|{}", &source[..at], &source[at..])
        };
        assert_eq!(place("## Hello", "", Some('H')), "## |Hello");
        assert_eq!(place("a **bold** word", "a bo", Some('l')), "a **bo|ld** word");
        assert_eq!(place("a **bold** word", "a ", Some('b')), "a **|bold** word");
        assert_eq!(
            place("see [this](https://x.y) é", "see this é", None),
            "see [this](https://x.y) é|"
        );
        assert_eq!(
            place("```rust\nfn a() {}\n```", "fn ", Some('a')),
            "```rust\nfn |a() {}\n```"
        );
        assert_eq!(place("x", "completely else", None), "x|".replace("x|", "|x"));
        assert_eq!(place_in_source("abc", &Caret::End), 3);
    }
}
