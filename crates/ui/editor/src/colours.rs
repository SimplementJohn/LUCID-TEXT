//! The colours of code, found in the background. Until the new ones arrive the old ones move with the text.

use std::{
    ops::Range,
    time::{Duration, Instant},
};

use buffer::{Change, LF, Rope};
use gpui_kit::{AppContext as _, Context, Task};
use syntax::{Highlighted, Highlighter, Language, Span};

use crate::Editor;

/// Lines around the visible ones, to have the colours before they are scrolled to.
const MARGIN: usize = 80;
/// How long the background works before it looks whether something else is wanted.
const SLICE: Duration = Duration::from_millis(30);

/// What is known of some lines that follow each other.
#[derive(Default)]
struct Lines {
    first: usize,
    spans: Vec<Vec<Span>>,
}

pub struct Colours {
    language: Language,
    lines: Lines,
    /// Not there while the background has it.
    highlighter: Option<Highlighter>,
    /// The first line that it does not know as it is now.
    changed_from: Option<usize>,
    /// Since the background got its text.
    changes: Vec<Change>,
    /// The version of the text, and the lines, that `lines` is right for.
    right: Option<(u64, Range<usize>)>,
    wanted: Option<(Rope, u64, Range<usize>)>,
    work: Option<Task<()>>,
}

impl Colours {
    pub fn new(language: Language) -> Self {
        Self {
            highlighter: Some(Highlighter::new(language)),
            language,
            lines: Lines::default(),
            changed_from: None,
            changes: Vec::new(),
            right: None,
            wanted: None,
            work: None,
        }
    }

    pub fn language(&self) -> Language {
        self.language
    }

    pub fn of(&self, line: usize) -> &[Span] {
        let index = line.checked_sub(self.lines.first);
        index
            .and_then(|index| self.lines.spans.get(index))
            .map_or(&[], Vec::as_slice)
    }

    pub fn changed(&mut self, changes: &[Change]) {
        for change in changes {
            self.lines.shift(change);
            let line = change.start_at.line;
            self.changed_from = Some(self.changed_from.map_or(line, |from| from.min(line)));
        }
        if self.work.is_some() {
            self.changes.extend(changes);
        }
    }

    /// Asks for the colours of the visible lines. Nothing happens when they are known.
    pub fn want(&mut self, text: &Rope, version: u64, visible: Range<usize>, cx: &mut Context<Editor>) {
        if self.language == Language::plain() {
            return;
        }
        let is_right = self
            .right
            .as_ref()
            .is_some_and(|(of, lines)| *of == version && lines.start <= visible.start && visible.end <= lines.end);
        if is_right {
            self.wanted = None;
            return;
        }
        let lines = visible.start.saturating_sub(MARGIN)..(visible.end + MARGIN).min(text.len_lines(LF));
        self.wanted = Some((text.clone(), version, lines));
        self.work(cx);
    }

    fn work(&mut self, cx: &mut Context<Editor>) {
        let Some(mut highlighter) = self.highlighter.take() else {
            return;
        };
        let Some((text, version, lines)) = self.wanted.clone() else {
            self.highlighter = Some(highlighter);
            return;
        };
        let changed_from = self.changed_from.take();
        self.changes.clear();
        let asked = lines.clone();
        let found = cx.background_spawn(async move {
            if let Some(line) = changed_from {
                highlighter.changed_from(line);
            }
            let found = highlighter.lines(&text, asked, Instant::now() + SLICE);
            (highlighter, found)
        });
        self.work = Some(cx.spawn(async move |editor, cx| {
            let (highlighter, found) = found.await;
            _ = editor.update(cx, |editor, cx| {
                let colours = &mut editor.colours;
                colours.highlighter = Some(highlighter);
                if colours.found(found, version, lines) {
                    cx.notify();
                }
                colours.work(cx);
            });
        }));
    }

    /// Returns whether something looks different.
    fn found(&mut self, found: Highlighted, version: u64, lines: Range<usize>) -> bool {
        let changes = std::mem::take(&mut self.changes);
        let mut new = Lines {
            first: lines.start,
            spans: found.spans,
        };
        for change in &changes {
            new.shift(change);
        }
        if found.complete {
            if changes.is_empty() {
                self.right = Some((version, lines));
                if self.wanted.as_ref().is_some_and(|(_, wanted, _)| *wanted == version) {
                    // Another place in the same text is asked for again by the next drawing.
                    self.wanted = None;
                }
            }
        } else {
            // Not found yet, or nothing to colour: what was there stays.
            for (index, spans) in new.spans.iter_mut().enumerate() {
                if spans.is_empty() {
                    *spans = self.of(new.first + index).to_vec();
                }
            }
        }
        let is_new = self.lines.first != new.first || self.lines.spans != new.spans;
        self.lines = new;
        is_new
    }
}

impl Lines {
    fn shift(&mut self, change: &Change) {
        let (start, old_end, new_end) = (change.start_at, change.old_end_at, change.new_end_at);
        let after = (old_end.line + 1).saturating_sub(self.first).min(self.spans.len());
        let Some(at) = start.line.checked_sub(self.first) else {
            self.spans.drain(..after);
            self.first = if after == 0 && self.first > old_end.line {
                self.first - old_end.line + new_end.line
            } else {
                new_end.line + 1
            };
            return;
        };
        if at >= self.spans.len() {
            return;
        }
        let is_one_line = start.line == new_end.line;
        let mut before = Vec::new();
        for span in &self.spans[at] {
            let range = &span.range;
            if range.start >= start.column {
                break;
            }
            // What is typed at the end of a word has its colour.
            let end = if range.end < start.column {
                range.end
            } else if is_one_line {
                new_end.column
            } else {
                start.column
            };
            before.push(Span {
                range: range.start..end,
                kind: span.kind,
            });
        }
        let last = self.spans.get(old_end.line - self.first);
        let behind = last.into_iter().flatten();
        let behind = behind.filter(|span| span.range.end > old_end.column).map(|span| {
            let moved = |column: usize| column.max(old_end.column) - old_end.column + new_end.column;
            Span {
                range: moved(span.range.start)..moved(span.range.end),
                kind: span.kind,
            }
        });
        let added = new_end.line - start.line;
        if is_one_line {
            for span in behind {
                match before.last_mut() {
                    Some(last) if last.range.end >= span.range.start => {
                        last.range.end = last.range.end.max(span.range.end)
                    }
                    _ => before.push(span),
                }
            }
            self.spans.splice(at..after, [before]);
        } else if added > 4 * MARGIN {
            // A big paste: the rest of the lines is far away now.
            self.spans.truncate(at);
            self.spans.push(before);
        } else {
            let behind = behind.collect();
            let mut new = vec![Vec::new(); added + 1];
            new[0] = before;
            new[added] = behind;
            self.spans.splice(at..after, new);
        }
    }
}

#[cfg(test)]
mod tests {
    use buffer::{Buffer, Selection, Selections};
    use syntax::Kind;

    use super::*;

    /// Letters stand for their colour, `.` for none.
    fn lines(first: usize, shown: &[&str]) -> Lines {
        let spans = shown.iter().map(|line| {
            let mut spans: Vec<Span> = Vec::new();
            for (at, c) in line.char_indices() {
                let kind = match c {
                    'k' => Kind::Keyword,
                    's' => Kind::String,
                    _ => continue,
                };
                match spans.last_mut() {
                    Some(last) if last.kind == kind && last.range.end == at => last.range.end += 1,
                    _ => spans.push(Span {
                        range: at..at + 1,
                        kind,
                    }),
                }
            }
            spans
        });
        Lines {
            first,
            spans: spans.collect(),
        }
    }

    fn after(shown: &[&str], range: Range<usize>, text: &str) -> Lines {
        let mut lines = lines(0, shown);
        let mut buffer = Buffer::new(Rope::from_str(&shown.join("\n")));
        buffer.select(Selections::one(Selection::new(range.start, range.end)));
        buffer.insert(text, false);
        for change in buffer.take_changes() {
            lines.shift(&change);
        }
        lines
    }

    #[test]
    fn old_colours_move_with_the_text() {
        let check = |shown: &[&str], range, text, wanted: &[&str]| {
            assert_eq!(after(shown, range, text).spans, lines(0, wanted).spans);
        };
        check(&["kk.ss"], 2..2, "x", &["kkk.ss"]);
        check(&["kk.ss"], 0..0, "x", &[".kk.ss"]);
        check(&["ssss"], 2..2, "xy", &["ssssss"]);
        check(&["kk.ss"], 0..3, "", &["ss"]);
        check(&["kk.ss", "k"], 3..3, "\n", &["kk.", "ss", "k"]);
        check(&["kk", ".ss", "k"], 2..3, "", &["kk.ss", "k"]);
        check(&["k", "s", "k"], 0..4, "", &["k"]);
    }

    #[test]
    fn lines_before_the_known_ones_move_them() {
        let mut buffer = Buffer::new(Rope::from_str("0\n1\n2\nk\ns"));
        let mut known = lines(3, &["k", "s"]);
        buffer.select(Selections::one(Selection::new(0, 4)));
        buffer.insert("", false);
        known.shift(&buffer.take_changes()[0]);
        assert_eq!((known.first, known.spans.len()), (1, 2));
        // Into the first known line: that one has to be found again.
        buffer.select(Selections::one(Selection::new(0, 2)));
        buffer.insert("a\nb", false);
        known.shift(&buffer.take_changes()[0]);
        assert_eq!((known.first, known.spans.len()), (2, 1));
    }
}
