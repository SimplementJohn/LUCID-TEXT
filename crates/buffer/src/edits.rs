//! What the keys do to the text, at every selection at once.

use std::ops::Range;

use ropey::Rope;

use crate::{Buffer, Kind, LF, Selection, Selections, buffer::Edit, motion, search};

/// Lines that are read to see how a text is indented.
const LOOKED_AT: usize = 2000;

/// What the Tab key writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Indent {
    Tab,
    Spaces(usize),
}

impl Default for Indent {
    fn default() -> Self {
        Self::Spaces(4)
    }
}

impl Indent {
    /// As the text does already, or four spaces.
    pub fn of(text: &Rope) -> Self {
        let (mut tabs, mut twos, mut spaces) = (0, 0, 0);
        for line in text.lines(LF).take(LOOKED_AT) {
            let blanks = line.bytes().take(64).take_while(|byte| *byte == b' ').count();
            if line.get_byte(0) == Some(b'\t') {
                tabs += 1;
            } else if blanks > 1 {
                spaces += 1;
                twos += usize::from(blanks % 4 == 2);
            }
        }
        if tabs > spaces {
            Self::Tab
        } else if twos * 4 > spaces {
            Self::Spaces(2)
        } else {
            Self::default()
        }
    }

    /// In columns, of a tab character too.
    pub fn width(self) -> usize {
        match self {
            Self::Tab => 4,
            Self::Spaces(count) => count,
        }
    }

    fn unit(self) -> String {
        match self {
            Self::Tab => "\t".into(),
            Self::Spaces(count) => " ".repeat(count),
        }
    }
}

/// For the clipboard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Copied {
    pub text: String,
    /// Nothing was selected, so whole lines were taken. They go back over a line, not in it.
    pub lines: bool,
}

/// Where the ends of selections go when text is put exactly there.
#[derive(Clone, Copy, PartialEq)]
enum Side {
    Before,
    After,
    /// The text belongs to what is selected.
    In,
}

/// Offsets have to come sorted: each edit is passed once.
struct Mover<'a> {
    edits: std::iter::Peekable<std::slice::Iter<'a, Edit>>,
    added: usize,
    removed: usize,
}

impl<'a> Mover<'a> {
    fn new(edits: &'a [Edit]) -> Self {
        Self {
            edits: edits.iter().peekable(),
            added: 0,
            removed: 0,
        }
    }

    fn to(&mut self, offset: usize, after: bool) -> usize {
        while let Some(edit) = self
            .edits
            .next_if(|edit| edit.end < offset || edit.end == offset && (edit.start < offset || after))
        {
            self.added += edit.text.len();
            self.removed += edit.end - edit.start;
        }
        let inside = self.edits.peek().filter(|edit| edit.start < offset);
        let offset = inside.map_or(offset, |edit| edit.start);
        offset + self.added - self.removed
    }
}

fn moved(selections: &Selections, edits: &[Edit], side: Side) -> Selections {
    let mut mover = Mover::new(edits);
    selections.map(|selection| {
        let start_after = side == Side::After || side == Side::In && selection.is_empty();
        let start = mover.to(selection.start(), start_after);
        let end = mover.to(selection.end(), side != Side::Before);
        if selection.head < selection.anchor {
            Selection::new(end, start)
        } else {
            Selection::new(start, end)
        }
    })
}

impl Buffer {
    /// Puts a text in place of every selection. `typed`: undone with what was typed before.
    pub fn insert(&mut self, text: &str, typed: bool) {
        let kind = if typed && text != "\n" {
            Kind::Typing
        } else {
            Kind::Other
        };
        if kind == Kind::Typing && self.begins_word(text) {
            self.end_run();
        }
        self.insert_each(|_| text.to_owned(), kind);
    }

    /// A run of typing is a word with the spaces after it.
    fn begins_word(&self, text: &str) -> bool {
        let before = self.text().chars_at(self.selections().main().head).reversed().next();
        before.is_some_and(char::is_whitespace) && !text.starts_with(char::is_whitespace)
    }

    /// `text`: for the selection with this index.
    fn insert_each(&mut self, mut text: impl FnMut(usize) -> String, kind: Kind) {
        let all = self.selections().all();
        let edits = all.iter().enumerate().map(|(index, selection)| Edit {
            start: selection.start(),
            end: selection.end(),
            text: text(index),
        });
        self.put(edits.collect(), kind);
    }

    /// Each selection has its edit, and becomes a caret after it.
    fn put(&mut self, edits: Vec<Edit>, kind: Kind) {
        let mut delta = 0isize;
        let carets = edits.iter().map(|edit| {
            let at = edit.start.wrapping_add_signed(delta) + edit.text.len();
            delta += edit.text.len() as isize - (edit.end - edit.start) as isize;
            Selection::caret(at)
        });
        let selections = Selections::new(carets.collect(), self.selections().main_index());
        self.apply(&edits, selections, kind);
    }

    /// A line for each selection when there are as many, as they were copied.
    pub fn paste(&mut self, text: &str, lines: bool) {
        let count = self.selections().all().len();
        if lines && self.selections().all().iter().all(Selection::is_empty) {
            let mut at: Vec<usize> = self.selections().all().iter().map(|one| one.head).collect();
            at.iter_mut()
                .for_each(|head| *head = motion::line_start(self.text(), *head));
            at.dedup();
            let edits: Vec<_> = at
                .into_iter()
                .map(|start| Edit {
                    start,
                    end: start,
                    text: text.to_owned(),
                })
                .collect();
            let selections = moved(self.selections(), &edits, Side::After);
            return self.apply(&edits, selections, Kind::Other);
        }
        let parts: Vec<&str> = text.strip_suffix('\n').unwrap_or(text).split('\n').collect();
        if count > 1 && parts.len() == count {
            self.insert_each(|index| parts[index].to_owned(), Kind::Other);
        } else {
            self.insert_each(|_| text.to_owned(), Kind::Other);
        }
    }

    /// Enter: a new line that begins as this one does.
    pub fn new_line(&mut self) {
        let text = self.text().clone();
        let starts: Vec<usize> = self.selections().all().iter().map(Selection::start).collect();
        self.insert_each(
            |index| {
                let start = motion::line_start(&text, starts[index]);
                let blank = motion::first_non_blank(&text, start).min(starts[index]);
                format!("\n{}", text.slice(start..blank))
            },
            Kind::Other,
        );
    }

    /// Erases what is selected, and from each caret to where `reach` says.
    pub fn erase(&mut self, reach: impl Fn(&Rope, usize) -> usize) {
        let text = self.text();
        let ranges = self.selections().map(|selection| match selection.is_empty() {
            true => Selection::new(selection.head, reach(text, selection.head)),
            false => *selection,
        });
        let edits = ranges.all().iter().map(|range| Edit {
            start: range.start(),
            end: range.end(),
            text: String::new(),
        });
        let edits: Vec<_> = edits.collect();
        let selections = moved(self.selections(), &edits, Side::After);
        self.apply(&edits, selections, Kind::Erasing);
    }

    /// Backspace: a character, or in the blank before the text of a line up to the last tab stop.
    pub fn erase_back(&mut self, indent: Indent) {
        self.erase(|text, caret| {
            let start = motion::line_start(text, caret);
            let blanks = caret - start;
            let width = indent.width();
            let is_blank = blanks > 0 && text.bytes_at(start).take(blanks.min(1024)).all(|byte| byte == b' ');
            match indent {
                Indent::Spaces(_) if is_blank && blanks <= 1024 => start + (blanks - 1) / width * width,
                _ => motion::previous_character(text, caret),
            }
        });
    }

    /// The lines that the selections reach, those that follow each other together. Not the line where a selection
    /// only ends.
    fn blocks(&self) -> Vec<Range<usize>> {
        let mut blocks: Vec<Range<usize>> = Vec::new();
        for selection in self.selections().all() {
            let first = self.position(selection.start()).line;
            let end = self.position(selection.end());
            let last = end.line - usize::from(end.column == 0 && end.line > first);
            match blocks.last_mut() {
                Some(block) if first <= block.end => block.end = block.end.max(last + 1),
                _ => blocks.push(first..last + 1),
            }
        }
        blocks
    }

    /// Tab: the lines when several are selected, else blank up to the next stop.
    pub fn tab(&mut self, indent: Indent) {
        let all = self.selections().all();
        if all
            .iter()
            .any(|selection| self.position(selection.start()).line != self.position(selection.end()).line)
        {
            return self.indent(indent);
        }
        let blanks: Vec<String> = all
            .iter()
            .map(|selection| match indent {
                Indent::Tab => indent.unit(),
                Indent::Spaces(width) => {
                    let start = motion::line_start(self.text(), selection.start());
                    let before = self.text().slice(start..selection.start());
                    let column = before.chars().fold(0, |column, c| match c {
                        '\t' => (column / width + 1) * width,
                        _ => column + 1,
                    });
                    " ".repeat(width - column % width)
                }
            })
            .collect();
        self.insert_each(|index| blanks[index].clone(), Kind::Other);
    }

    pub fn indent(&mut self, indent: Indent) {
        let text = self.text();
        let lines = self.blocks().into_iter().flatten();
        let starts = lines
            .map(|line| text.line_to_byte_idx(line, LF))
            .filter(|start| text.get_byte(*start).is_some_and(|byte| byte != b'\n'));
        let edits: Vec<_> = starts
            .map(|start| Edit {
                start,
                end: start,
                text: indent.unit(),
            })
            .collect();
        let selections = moved(self.selections(), &edits, Side::In);
        self.apply(&edits, selections, Kind::Other);
    }

    pub fn outdent(&mut self, indent: Indent) {
        let text = self.text();
        let edits: Vec<_> = self
            .blocks()
            .into_iter()
            .flatten()
            .map(|line| {
                let start = text.line_to_byte_idx(line, LF);
                let end = match text.get_byte(start) {
                    Some(b'\t') => start + 1,
                    _ => {
                        let spaces = text.bytes_at(start).take(indent.width());
                        start + spaces.take_while(|byte| *byte == b' ').count()
                    }
                };
                Edit {
                    start,
                    end,
                    text: String::new(),
                }
            })
            .filter(|edit| edit.start < edit.end)
            .collect();
        let selections = moved(self.selections(), &edits, Side::After);
        self.apply(&edits, selections, Kind::Other);
    }

    /// Up or down by one line. Nothing moves when one of them has no room.
    pub fn move_lines(&mut self, up: bool) {
        let (text, blocks) = (self.text(), self.blocks());
        let count = text.len_lines(LF);
        let has_room = |block: &Range<usize>| if up { block.start > 0 } else { block.end < count };
        if !blocks.iter().all(has_room) {
            return;
        }
        let start = |line: usize| text.line_to_byte_idx(line, LF);
        let end = |line: usize| motion::end_of_line(text, line);
        let mut edits = Vec::with_capacity(blocks.len() * 2);
        for block in blocks {
            let last = block.end - 1;
            let other = if up { block.start - 1 } else { block.end };
            let line = text.slice(start(other)..end(other)).to_string();
            // The line on the other side goes around the block.
            if up {
                edits.push(Edit {
                    start: start(other),
                    end: start(block.start),
                    text: String::new(),
                });
                edits.push(Edit {
                    start: end(last),
                    end: end(last),
                    text: format!("\n{line}"),
                });
            } else {
                edits.push(Edit {
                    start: start(block.start),
                    end: start(block.start),
                    text: format!("{line}\n"),
                });
                edits.push(Edit {
                    start: end(last),
                    end: end(other),
                    text: String::new(),
                });
            }
        }
        // A selection may end at the start of the line after its block.
        let side = if up { Side::Before } else { Side::After };
        let selections = moved(self.selections(), &edits, side);
        self.apply(&edits, selections, Kind::Other);
    }

    /// The line of each caret, or what is selected.
    pub fn duplicate(&mut self) {
        let text = self.text();
        let mut edits: Vec<Edit> = Vec::new();
        for selection in self.selections().all() {
            let (start, copy) = if selection.is_empty() {
                let start = motion::line_start(text, selection.head);
                let line = text.slice(start..motion::line_end(text, selection.head));
                (start, format!("{line}\n"))
            } else {
                (selection.start(), text.slice(selection.range()).to_string())
            };
            if edits.last().is_none_or(|last| last.start < start) {
                edits.push(Edit {
                    start,
                    end: start,
                    text: copy,
                });
            }
        }
        let selections = moved(self.selections(), &edits, Side::After);
        self.apply(&edits, selections, Kind::Other);
    }

    pub fn delete_lines(&mut self) {
        let text = self.text();
        let count = text.len_lines(LF);
        let mut edits: Vec<Edit> = Vec::new();
        for block in self.blocks() {
            let (mut start, mut end) = (text.line_to_byte_idx(block.start, LF), text.len());
            if block.end < count {
                end = text.line_to_byte_idx(block.end, LF);
            } else if block.start > 0 {
                // The last line has no break of its own.
                start -= 1;
            }
            edits.push(Edit {
                start,
                end,
                text: String::new(),
            });
        }
        let selections = moved(self.selections(), &edits, Side::After);
        self.apply(&edits, selections, Kind::Other);
    }

    pub fn copy(&self) -> Copied {
        let text = self.text();
        let all = self.selections().all();
        if all.iter().all(Selection::is_empty) {
            let mut starts: Vec<usize> = all.iter().map(|one| motion::line_start(text, one.head)).collect();
            starts.dedup();
            let lines = starts
                .iter()
                .map(|start| format!("{}\n", text.slice(*start..motion::line_end(text, *start))));
            return Copied {
                text: lines.collect(),
                lines: true,
            };
        }
        let parts = all.iter().filter(|selection| !selection.is_empty());
        let parts: Vec<String> = parts
            .map(|selection| text.slice(selection.range()).to_string())
            .collect();
        Copied {
            text: parts.join("\n"),
            lines: false,
        }
    }

    /// After a copy.
    pub fn cut(&mut self) {
        if self.selections().all().iter().all(Selection::is_empty) {
            return self.delete_lines();
        }
        self.end_run();
        self.erase(|_, caret| caret);
        self.end_run();
    }

    pub fn select_all(&mut self) {
        let end = self.text().len();
        self.select(Selections::one(Selection::new(0, end)));
    }

    /// Whole lines with their break. Once more: the next line too.
    pub fn select_lines(&mut self) {
        let text = self.text();
        let selections = self.selections().map(|selection| {
            let start = motion::line_start(text, selection.start());
            let end = (motion::line_end(text, selection.end()) + 1).min(text.len());
            Selection::new(start, end)
        });
        self.select(selections);
    }

    /// The word at each caret first, then the next place with the text of the main selection.
    pub fn select_next(&mut self) {
        let text = self.text();
        let selections = self.selections();
        if selections.all().iter().any(Selection::is_empty) {
            let words = selections.map(|selection| match selection.is_empty() {
                true => {
                    let word = motion::word_at(text, selection.head);
                    Selection::new(word.start, word.end)
                }
                false => *selection,
            });
            return self.select(words);
        }
        let main = selections.main();
        let wanted = text.slice(main.range()).to_string();
        let mut from = main.end();
        for _ in 0..=selections.all().len() {
            let Some(next) = search::next_same(text, &wanted, from) else {
                return;
            };
            if selections.all().iter().all(|one| one.range() != next) {
                let mut list = selections.all().to_vec();
                list.push(Selection::new(next.start, next.end));
                let main = list.len() - 1;
                return self.select(Selections::new(list, main));
            }
            from = next.end;
        }
    }

    /// Of the selections that have any, in characters.
    pub fn selected_characters(&self) -> usize {
        let text = self.text();
        let parts = self.selections().all().iter().filter(|selection| !selection.is_empty());
        parts.map(|selection| characters(text, selection.range())).sum()
    }
}

/// How many characters there are. Text of one byte each, the usual one, is not read for that.
pub fn characters(text: &Rope, range: Range<usize>) -> usize {
    let units = text.byte_to_utf16_idx(range.end) - text.byte_to_utf16_idx(range.start);
    if units == range.len() {
        units
    } else {
        text.slice(range).chars().count()
    }
}
