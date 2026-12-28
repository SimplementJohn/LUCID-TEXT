//! A Markdown text as rows, so that only the visible ones are laid out.
//!
//! What contains other blocks (quotes, lists) is taken apart: each row knows what it stands in.
//! So a list of ten thousand items is ten thousand rows, not one enormous block.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use syntax::Span;

#[derive(Debug, Default)]
pub struct Document {
    pub rows: Vec<Row>,
    /// The line of the source each row begins with, and the end of the source.
    pub lines: Vec<usize>,
    /// Rows to scroll to for `#name`.
    pub anchors: HashMap<String, usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// From the outside to the inside.
    pub frames: Vec<Frame>,
    /// How many of the frames began before this row.
    pub shared: usize,
    /// Space above, in the size of the text.
    pub gap: f32,
    pub align: Align,
    pub leaf: Leaf,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Frame {
    Quote(Option<Alert>),
    /// Only the first row of an item has the marker. `room` in the size of the text.
    Item {
        marker: Option<Marker>,
        room: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Alert {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Marker {
    /// How deep the list is, from 0.
    Bullet(usize),
    Number(u64),
    Task(bool),
    Footnote(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Leaf {
    Heading {
        level: u8,
        pieces: Vec<Piece>,
    },
    Text(Vec<Piece>),
    AlertTitle(Alert),
    Code {
        code: Arc<Code>,
        lines: Range<usize>,
    },
    Cells {
        table: Arc<Table>,
        /// 0 is the header.
        index: usize,
        cells: Vec<Words>,
        last: bool,
    },
    FrontMatter(Arc<str>),
    Rule,
    /// The text was too long to show all of it.
    Cut,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    Words(Words),
    Picture(Picture),
}

/// At both ends of inline code, so that its ground is a little wider. No line breaks there.
pub const CODE_END: &str = "\u{202f}";

/// Text in one or more looks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Words {
    pub text: String,
    /// Lengths in bytes, together the whole text.
    pub looks: Vec<(usize, Look)>,
    pub links: Vec<(Range<usize>, Arc<str>)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub strong: bool,
    pub emphasis: bool,
    pub strike: bool,
    pub code: bool,
    pub key: bool,
    pub link: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    pub address: String,
    pub alt: String,
    pub link: Option<Arc<str>>,
    pub width: Option<f32>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Table {
    pub aligns: Vec<Align>,
    /// Wanted, in the size of the text.
    pub widths: Vec<f32>,
}

/// A code block. Its colours come when it is first seen.
#[derive(Debug)]
pub struct Code {
    pub language: String,
    pub lines: Vec<String>,
    colours: OnceLock<Vec<Vec<Span>>>,
    asked: AtomicBool,
}

impl PartialEq for Code {
    fn eq(&self, other: &Self) -> bool {
        self.language == other.language && self.lines == other.lines
    }
}

/// Characters of a line of code that are shown.
const LONGEST_CODE_LINE: usize = 3_000;

impl Code {
    pub fn new(language: &str, text: &str) -> Self {
        let lines = text
            .lines()
            .map(|line| {
                let mut line = line.replace('\t', "    ");
                if let Some((end, _)) = line.char_indices().nth(LONGEST_CODE_LINE) {
                    line.truncate(end);
                    line.push('…');
                }
                line
            })
            .collect();
        Self {
            language: language.to_owned(),
            lines,
            colours: OnceLock::new(),
            asked: AtomicBool::new(false),
        }
    }

    pub fn colours(&self) -> Option<&Vec<Vec<Span>>> {
        self.colours.get()
    }

    /// Slow: for a background thread.
    pub fn colour(&self) {
        self.asked.store(true, Ordering::Relaxed);
        self.colours
            .get_or_init(|| syntax::highlight_block(&self.language, &self.lines.join("\n")));
    }

    /// True once: the caller then has it coloured.
    pub fn needs_colours(&self) -> bool {
        !self.language.is_empty() && !self.asked.swap(true, Ordering::Relaxed)
    }
}

/// What to replace in a list of the old rows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change {
    pub start: usize,
    pub old_end: usize,
    pub new_end: usize,
}

impl Document {
    pub fn change_from(&self, old: &Self) -> Change {
        let same = |(new, old): &(&Row, &Row)| new == old;
        let start = self.rows.iter().zip(&old.rows).take_while(same).count();
        let end = self.rows[start..]
            .iter()
            .rev()
            .zip(old.rows[start..].iter().rev())
            .take_while(same)
            .count();
        Change {
            start,
            old_end: old.rows.len() - end,
            new_end: self.rows.len() - end,
        }
    }

    /// The row a line of the source is in, and how far in it, from 0 to 1.
    pub fn row_at(&self, line: f32) -> Option<(usize, f32)> {
        if self.rows.is_empty() {
            return None;
        }
        // The last row that begins there: rows of one line follow each other.
        let row = self.lines[..self.rows.len()]
            .partition_point(|start| *start as f32 <= line)
            .saturating_sub(1);
        let (start, end) = (self.lines[row] as f32, self.lines[row + 1] as f32);
        let within = if end > start {
            ((line - start) / (end - start)).clamp(0., 1.)
        } else {
            0.
        };
        Some((row, within))
    }

    pub fn line_at(&self, row: usize, within: f32) -> f32 {
        let start = self.lines.get(row).copied().unwrap_or_default() as f32;
        let end = self.lines.get(row + 1).copied().unwrap_or_default() as f32;
        start + (end - start).max(0.) * within.clamp(0., 1.)
    }
}

impl Words {
    pub fn push(&mut self, text: &str, look: Look, link: Option<&Arc<str>>) {
        if text.is_empty() {
            return;
        }
        let start = self.text.len();
        self.text.push_str(text);
        match self.looks.last_mut() {
            Some((length, last)) if *last == look => *length += text.len(),
            _ => self.looks.push((text.len(), look)),
        }
        if let Some(link) = link {
            match self.links.last_mut() {
                Some((range, last)) if range.end == start && Arc::ptr_eq(last, link) => {
                    range.end = self.text.len();
                }
                _ => self.links.push((start..self.text.len(), link.clone())),
            }
        }
    }

    pub fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }

    /// Without white space at both ends.
    pub fn trimmed(self) -> Self {
        let start = self.text.len() - self.text.trim_start().len();
        let end = self.text.trim_end().len();
        if start == 0 && end == self.text.len() {
            return self;
        }
        self.part(start..end.max(start))
    }

    pub fn part(&self, range: Range<usize>) -> Self {
        let mut part = Self {
            text: self.text[range.clone()].to_owned(),
            ..Self::default()
        };
        let mut at = 0;
        for (length, look) in &self.looks {
            let length_inside = (at + length).min(range.end).saturating_sub(at.max(range.start));
            if length_inside > 0 {
                part.looks.push((length_inside, *look));
            }
            at += length;
        }
        for (link, target) in &self.links {
            let (start, end) = (link.start.max(range.start), link.end.min(range.end));
            if start < end {
                part.links
                    .push((start - range.start..end - range.start, target.clone()));
            }
        }
        part
    }

    /// In pieces short enough to lay out in one frame. Cuts between words.
    pub fn split(self, longest: usize) -> Vec<Self> {
        if self.text.len() <= longest {
            return vec![self];
        }
        let mut parts = Vec::new();
        let mut start = 0;
        while self.text.len() - start > longest {
            let limit = (0..=start + longest)
                .rev()
                .find(|at| self.text.is_char_boundary(*at))
                .unwrap_or(start);
            let end = self.text[start..limit]
                .rfind([' ', '\n'])
                .map_or(limit, |space| start + space + 1);
            parts.push(self.part(start..end));
            start = end;
        }
        parts.push(self.part(start..self.text.len()));
        parts
    }

    /// Addresses that are written as they are become links.
    pub fn link_addresses(&mut self) {
        let mut from = 0;
        while let Some(found) = self.text[from..].find("http") {
            let start = from + found;
            from = start + 4;
            let rest = &self.text[start..];
            let Some(scheme) = ["https://", "http://"].iter().find(|s| rest.starts_with(**s)) else {
                continue;
            };
            let end = rest
                .find(|c: char| c.is_whitespace() || c.is_control() || "<>\"`\u{202f}".contains(c))
                .unwrap_or(rest.len());
            let mut address = &rest[..end];
            loop {
                let shorter = address.trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '*', '_']);
                let shorter = match shorter.strip_suffix(')') {
                    Some(inner) if inner.matches('(').count() < shorter.matches(')').count() => inner,
                    _ => shorter,
                };
                if shorter.len() == address.len() {
                    break;
                }
                address = shorter;
            }
            let range = start..start + address.len();
            let taken = self
                .links
                .iter()
                .any(|(link, _)| link.start < range.end && range.start < link.end);
            if address.len() <= scheme.len() || taken || self.look_at(start).code {
                continue;
            }
            let address: Arc<str> = address.into();
            self.mark_link(range.clone());
            self.links.push((range.clone(), address));
            from = range.end;
        }
        self.links.sort_by_key(|(range, _)| range.start);
    }

    fn look_at(&self, byte: usize) -> Look {
        let mut at = 0;
        self.looks
            .iter()
            .find(|(length, _)| {
                at += length;
                byte < at
            })
            .map_or(Look::default(), |(_, look)| *look)
    }

    fn mark_link(&mut self, range: Range<usize>) {
        let mut at = 0;
        let mut looks = Vec::with_capacity(self.looks.len() + 2);
        for (length, look) in std::mem::take(&mut self.looks) {
            let end = at + length;
            let inside = range.start.clamp(at, end)..range.end.clamp(at, end);
            let link = Look { link: true, ..look };
            for (length, look) in [
                (inside.start - at, look),
                (inside.len(), link),
                (end - inside.end, look),
            ] {
                if length > 0 {
                    looks.push((length, look));
                }
            }
            at = end;
        }
        self.looks = looks;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Words {
        let mut words = Words::default();
        words.push(text, Look::default(), None);
        words
    }

    #[test]
    fn addresses_become_links() {
        let mut words = words("see https://a.b/c_(d), or (http://e.f). https:// is none");
        words.link_addresses();
        let links: Vec<_> = words.links.iter().map(|(_, link)| link.as_ref()).collect();
        assert_eq!(links, ["https://a.b/c_(d)", "http://e.f"]);
        let total: usize = words.looks.iter().map(|(length, _)| length).sum();
        assert_eq!(total, words.text.len());
        assert!(words.look_at(5).link && !words.look_at(3).link);
    }

    #[test]
    fn long_text_is_cut_between_words() {
        let mut long = words(&"five é ".repeat(100));
        long.push("https://x.y/", Look::default(), Some(&"t".into()));
        let text = long.text.clone();
        let parts = long.split(50);
        assert!(parts.iter().all(|part| part.text.len() <= 50));
        assert_eq!(parts.iter().map(|p| p.text.as_str()).collect::<String>(), text);
        assert_eq!(parts.last().unwrap().links.len(), 1);
        let endless = words(&"é".repeat(100)).split(33);
        assert!(endless.len() > 5);
    }
}
