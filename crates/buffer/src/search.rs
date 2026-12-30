//! Finding and replacing. Works on a copy of the rope, so that it can run in the background.

use std::{borrow::Cow, ops::Range};

use regex::{Captures, Regex, RegexBuilder};
use ropey::{Rope, RopeBuilder};

use crate::{LF, motion};

/// Read at once when no match can go over a line.
const PIECE: usize = 1 << 20;
/// Between two looks at whether the answer is still wanted.
const OFTEN: usize = 4096;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    pub text: String,
    pub regex: bool,
    pub case: bool,
    /// Whole words only.
    pub word: bool,
}

/// A query that is ready to run.
#[derive(Clone, Debug)]
pub struct Search {
    regex: Regex,
    expands: bool,
    /// A match may have several lines.
    over_lines: bool,
}

/// What a search found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub matches: Vec<Range<usize>>,
    /// There are more than were asked for.
    pub more: bool,
}

impl Query {
    /// `None` for an empty query, or an expression that is not valid.
    pub fn compile(&self) -> Option<Search> {
        if self.text.is_empty() {
            return None;
        }
        let mut pattern = if self.regex {
            self.text.clone()
        } else {
            regex::escape(&self.text)
        };
        if self.word {
            pattern = format!(r"\b{{start-half}}(?:{pattern})\b{{end-half}}");
        }
        let regex = RegexBuilder::new(&pattern)
            .case_insensitive(!self.case)
            .multi_line(true)
            .build()
            .ok()?;
        Some(Search {
            regex,
            expands: self.regex,
            over_lines: self.regex || self.text.contains('\n'),
        })
    }
}

impl Search {
    /// All matches in a text that is not in a file. Those without any letter are left out.
    pub fn within<'a>(&'a self, text: &'a str) -> impl Iterator<Item = Range<usize>> + 'a {
        let found = self.regex.find_iter(text).map(|one| one.range());
        found.filter(|range| !range.is_empty())
    }

    /// `most`: of the matches. `wanted`: asked now and then, `None` once it says no.
    pub fn all(&self, text: &Rope, most: usize, wanted: impl Fn() -> bool) -> Option<Found> {
        let mut found = Found::default();
        let mut is_wanted = true;
        self.pieces(text, |base, piece| {
            is_wanted = wanted();
            for one in self.regex.find_iter(piece) {
                if found.matches.len() == most {
                    found.more = true;
                    return false;
                }
                found.matches.push(base + one.start()..base + one.end());
                if found.matches.len().is_multiple_of(OFTEN) {
                    is_wanted = wanted();
                }
                if !is_wanted {
                    return false;
                }
            }
            is_wanted
        });
        is_wanted.then_some(found)
    }

    /// The text to put in place of this match, `None` when it is no match.
    pub fn replacement(&self, text: &Rope, range: Range<usize>, with: &str) -> Option<String> {
        // Whole lines: an expression may look at what is around.
        let start = motion::line_start(text, range.start);
        let lines = text
            .slice(start..motion::line_end(text, range.end).max(range.end))
            .to_string();
        let captures = self.regex.captures_at(&lines, range.start - start)?;
        let whole = captures.get(0)?.range();
        ((start + whole.start..start + whole.end) == range).then(|| self.expand(&captures, &self.template(with)))
    }

    /// The new text and how many were replaced.
    pub fn replace_all(&self, text: &Rope, with: &str, wanted: impl Fn() -> bool) -> Option<(Rope, usize)> {
        let template = self.template(with);
        let (mut new, mut count, mut is_wanted) = (RopeBuilder::new(), 0usize, true);
        self.pieces(text, |_, piece| {
            is_wanted = wanted();
            let mut copied = 0;
            for captures in self.regex.captures_iter(piece) {
                let Some(whole) = captures.get(0) else { continue };
                new.append(&piece[copied..whole.start()]);
                new.append(&self.expand(&captures, &template));
                copied = whole.end();
                count += 1;
                if count.is_multiple_of(OFTEN) {
                    is_wanted = wanted();
                }
                if !is_wanted {
                    return false;
                }
            }
            new.append(&piece[copied..]);
            is_wanted
        });
        is_wanted.then(|| (new.finish(), count))
    }

    fn expand(&self, captures: &Captures, template: &str) -> String {
        if !self.expands {
            return template.to_owned();
        }
        let mut text = String::new();
        captures.expand(template, &mut text);
        text
    }

    /// `\1` and `$1` are groups, `\n` and `\t` what they say, in an expression only.
    fn template<'a>(&self, with: &'a str) -> Cow<'a, str> {
        if !self.expands || !with.contains(['\\', '$']) {
            return Cow::Borrowed(with);
        }
        let mut template = String::with_capacity(with.len() + 8);
        let mut rest = with.chars().peekable();
        while let Some(c) = rest.next() {
            let next = rest.peek().copied();
            match (c, next) {
                ('\\' | '$', Some('0'..='9')) => {
                    // In braces, or a letter after it would belong to the name.
                    template.push_str("${");
                    while let Some(digit) = rest.next_if(char::is_ascii_digit) {
                        template.push(digit);
                    }
                    template.push('}');
                }
                ('\\', Some(escaped)) => {
                    rest.next();
                    match escaped {
                        'n' => template.push('\n'),
                        't' => template.push('\t'),
                        '$' => template.push_str("$$"),
                        '\\' => template.push('\\'),
                        other => template.extend(['\\', other]),
                    }
                }
                _ => template.push(c),
            }
        }
        Cow::Owned(template)
    }

    /// Gives the text in one part or in several, with where each begins, until `read` returns false.
    fn pieces(&self, text: &Rope, mut read: impl FnMut(usize, &str) -> bool) {
        if self.over_lines {
            let whole = text
                .as_str()
                .map_or_else(|| Cow::Owned(text.to_string()), Cow::Borrowed);
            read(0, &whole);
            return;
        }
        let (mut from, mut piece) = (0, String::new());
        loop {
            let to = if text.len() - from <= PIECE {
                text.len()
            } else {
                let line = text.byte_to_line_idx(from + PIECE, LF);
                if line + 1 < text.len_lines(LF) {
                    text.line_to_byte_idx(line + 1, LF)
                } else {
                    text.len()
                }
            };
            piece.clear();
            piece.extend(text.slice(from..to).chunks());
            if !read(from, &piece) || to == text.len() {
                return;
            }
            from = to;
        }
    }
}

/// The next place with this text, from an offset on, then from the start. For a key: reads the text as it is.
pub fn next_same(text: &Rope, wanted: &str, from: usize) -> Option<Range<usize>> {
    if wanted.is_empty() {
        return None;
    }
    let first = |mut from: usize, to: usize| {
        let mut piece = String::new();
        while from + wanted.len() <= to {
            let end = text.ceil_char_boundary((from + PIECE + wanted.len()).min(to));
            piece.clear();
            piece.extend(text.slice(from..end).chunks());
            if let Some(at) = piece.find(wanted) {
                return Some(from + at..from + at + wanted.len());
            }
            if end == to {
                break;
            }
            // Over the cut too.
            from = text.floor_char_boundary(end - wanted.len());
        }
        None
    };
    let around = text.ceil_char_boundary((from + wanted.len()).min(text.len()));
    first(from, text.len()).or_else(|| first(0, around))
}
