//! The text with its selections, its past and its version.

use std::ops::Range;

use ropey::Rope;

use crate::{LF, Selection, Selections};

/// More changes than that are told as a single one around them.
const MOST_CHANGES: usize = 256;
/// How far a text that replaces another is compared with it, at each end.
const COMPARED: usize = 1 << 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position {
    pub line: usize,
    /// In bytes.
    pub column: usize,
}

/// One replaced range. Several are given in order, each one in the text that the one before left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub start: usize,
    pub old_end: usize,
    pub new_end: usize,
    pub start_at: Position,
    pub old_end_at: Position,
    pub new_end_at: Position,
}

impl Change {
    fn inverse(self) -> Self {
        Self {
            old_end: self.new_end,
            new_end: self.old_end,
            old_end_at: self.new_end_at,
            new_end_at: self.old_end_at,
            ..self
        }
    }

    /// Where an offset of the old text is now.
    pub fn map(&self, offset: usize) -> usize {
        if offset <= self.start {
            offset
        } else if offset >= self.old_end {
            offset - self.old_end + self.new_end
        } else {
            offset.min(self.new_end)
        }
    }
}

/// What an edit is, to know which ones are undone together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Typing,
    Erasing,
    /// Always undone alone.
    Other,
}

/// Ropes share what they have in common: a state costs little.
#[derive(Clone, Debug)]
struct State {
    text: Rope,
    selections: Selections,
    version: u64,
}

#[derive(Debug)]
struct Step {
    before: State,
    after: State,
    changes: Vec<Change>,
    kind: Kind,
}

/// Replaces a range by a text.
#[derive(Clone, Debug)]
pub(crate) struct Edit {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

#[derive(Debug)]
pub struct Buffer {
    now: State,
    last_version: u64,
    saved: Option<u64>,
    past: Vec<Step>,
    future: Vec<Step>,
    /// The last step may still grow.
    open: bool,
    changes: Vec<Change>,
}

impl Buffer {
    /// Counts as saved.
    pub fn new(text: Rope) -> Self {
        Self {
            now: State {
                text,
                selections: Selections::default(),
                version: 0,
            },
            last_version: 0,
            saved: Some(0),
            past: Vec::new(),
            future: Vec::new(),
            open: false,
            changes: Vec::new(),
        }
    }

    pub fn text(&self) -> &Rope {
        &self.now.text
    }

    pub fn selections(&self) -> &Selections {
        &self.now.selections
    }

    /// Every text has its own: undo gives back the version it had.
    pub fn version(&self) -> u64 {
        self.now.version
    }

    pub fn is_modified(&self) -> bool {
        self.saved != Some(self.now.version)
    }

    /// The version that was written, which may be older than the text.
    pub fn mark_saved(&mut self, version: u64) {
        self.saved = Some(version);
        // Undo has to come back to this very text.
        self.open &= version != self.now.version;
    }

    pub fn mark_modified(&mut self) {
        self.saved = None;
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    /// What changed since the last call, for those who keep something about the text.
    pub fn take_changes(&mut self) -> Vec<Change> {
        std::mem::take(&mut self.changes)
    }

    pub fn select(&mut self, selections: Selections) {
        let text = &self.now.text;
        let inside = |offset: usize| text.floor_char_boundary(offset.min(text.len()));
        let selections = selections.map(|selection| Selection {
            anchor: inside(selection.anchor),
            head: inside(selection.head),
            goal: selection.goal,
        });
        let place = |all: &Selections| -> Vec<_> { all.all().iter().map(|one| (one.anchor, one.head)).collect() };
        if self.open && place(&selections) != place(&self.now.selections) {
            self.open = false;
        }
        self.now.selections = selections;
    }

    pub fn undo(&mut self) -> bool {
        let Some(step) = self.past.pop() else { return false };
        self.changes
            .extend(step.changes.iter().rev().map(|change| change.inverse()));
        self.now = step.before.clone();
        self.future.push(step);
        self.settle();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(step) = self.future.pop() else { return false };
        self.changes.extend(&step.changes);
        self.now = step.after.clone();
        self.past.push(step);
        self.settle();
        true
    }

    fn settle(&mut self) {
        self.open = false;
    }

    /// Another text in place of this one, as one step. The caret stays on its line and column.
    pub fn replace_text(&mut self, text: Rope) {
        let caret = self.position(self.now.selections.main().head);
        let change = difference(&self.now.text, &text);
        let line = caret.line.min(text.len_lines(LF) - 1);
        let start = text.line_to_byte_idx(line, LF);
        let end = crate::motion::line_end(&text, start);
        let caret = text.floor_char_boundary((start + caret.column).min(end));
        let selections = Selections::one(Selection::caret(caret));
        self.record(text, selections, vec![change], Kind::Other);
    }

    /// Another text in place of a part, written in another view. Undone together with the ones right before.
    pub fn replace_range(&mut self, range: Range<usize>, text: &str) {
        let inside = |offset: usize| self.now.text.floor_char_boundary(offset.min(self.now.text.len()));
        let (start, end) = (inside(range.start), inside(range.end.max(range.start)));
        let edit = Edit {
            start,
            end,
            text: text.to_owned(),
        };
        let caret = Selections::one(Selection::caret(start + text.len()));
        self.apply(&[edit], caret, Kind::Typing);
    }

    pub fn position(&self, offset: usize) -> Position {
        position(&self.now.text, offset)
    }

    /// Sorted, none over another.
    pub(crate) fn apply(&mut self, edits: &[Edit], selections: Selections, kind: Kind) {
        let mut text = self.now.text.clone();
        let mut changes = Vec::with_capacity(edits.len());
        // From the last one: the offsets of the others stay right.
        for edit in edits.iter().rev() {
            if edit.start == edit.end && edit.text.is_empty() {
                continue;
            }
            let start_at = position(&text, edit.start);
            let old_end_at = position(&text, edit.end);
            text.remove(edit.start..edit.end);
            text.insert(edit.start, &edit.text);
            let new_end = edit.start + edit.text.len();
            changes.push(Change {
                start: edit.start,
                old_end: edit.end,
                new_end,
                start_at,
                old_end_at,
                new_end_at: position(&text, new_end),
            });
        }
        if changes.is_empty() {
            return self.select(selections);
        }
        self.record(text, selections, changes, kind);
    }

    fn record(&mut self, text: Rope, selections: Selections, changes: Vec<Change>, kind: Kind) {
        self.last_version += 1;
        let after = State {
            text,
            selections,
            version: self.last_version,
        };
        let before = std::mem::replace(&mut self.now, after.clone());
        self.future.clear();
        let changes = collapse(changes, &before.text, &after.text);
        self.changes.extend(&changes);
        if self.open
            && kind != Kind::Other
            && let Some(step) = self.past.last_mut().filter(|step| step.kind == kind)
        {
            step.changes.extend(changes);
            let all = std::mem::take(&mut step.changes);
            step.changes = collapse(all, &step.before.text, &after.text);
            step.after = after;
            return;
        }
        self.past.push(Step {
            before,
            after,
            changes,
            kind,
        });
        self.open = kind != Kind::Other;
    }

    /// The next edit begins a step of its own.
    pub fn end_run(&mut self) {
        self.open = false;
    }
}

pub(crate) fn position(text: &Rope, offset: usize) -> Position {
    let line = text.byte_to_line_idx(offset, LF);
    Position {
        line,
        column: offset - text.line_to_byte_idx(line, LF),
    }
}

fn between(before: &Rope, after: &Rope, start: usize, old_end: usize, new_end: usize) -> Change {
    Change {
        start,
        old_end,
        new_end,
        start_at: position(before, start),
        old_end_at: position(before, old_end),
        new_end_at: position(after, new_end),
    }
}

fn collapse(changes: Vec<Change>, before: &Rope, after: &Rope) -> Vec<Change> {
    if changes.len() <= MOST_CHANGES {
        return changes;
    }
    let first = (changes[0].start, changes[0].old_end, changes[0].new_end);
    let (start, old_end, new_end) = changes[1..].iter().fold(first, |(start, old_end, new_end), next| {
        (
            start.min(next.start),
            old_end + next.old_end.saturating_sub(new_end),
            new_end.max(next.old_end) - next.old_end + next.new_end,
        )
    });
    vec![between(before, after, start, old_end, new_end)]
}

/// Around what is different. More than needed in a big text: it is not compared as a whole.
fn difference(before: &Rope, after: &Rope) -> Change {
    let most = before.len().min(after.len());
    let same = before.bytes().zip(after.bytes()).take(most.min(COMPARED));
    let start = same.take_while(|(old, new)| old == new).count();
    let start = before.floor_char_boundary(start).min(after.floor_char_boundary(start));
    let (old, new) = (before.bytes_at(before.len()), after.bytes_at(after.len()));
    let same = old.reversed().zip(new.reversed()).take((most - start).min(COMPARED));
    let mut end = same.take_while(|(old, new)| old == new).count();
    while !before.is_char_boundary(before.len() - end) || !after.is_char_boundary(after.len() - end) {
        end -= 1;
    }
    between(before, after, start, before.len() - end, after.len() - end)
}
