//! What is selected: one range or several, sorted, none over another.

use std::ops::Range;

/// A selection, or a caret when both ends are the same.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// Where it began.
    pub anchor: usize,
    /// The end that moves: the caret.
    pub head: usize,
    /// The column that moves up and down try to keep, in cells.
    pub goal: Option<usize>,
}

impl Selection {
    pub fn new(anchor: usize, head: usize) -> Self {
        Self {
            anchor,
            head,
            goal: None,
        }
    }

    pub fn caret(at: usize) -> Self {
        Self::new(at, at)
    }

    pub fn start(&self) -> usize {
        self.anchor.min(self.head)
    }

    pub fn end(&self) -> usize {
        self.anchor.max(self.head)
    }

    pub fn range(&self) -> Range<usize> {
        self.start()..self.end()
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    /// Moves the caret, and with `extend` keeps the other end.
    pub fn moved(self, head: usize, extend: bool) -> Self {
        Self::new(if extend { self.anchor } else { head }, head)
    }
}

/// Never empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selections {
    list: Vec<Selection>,
    main: usize,
}

impl Default for Selections {
    fn default() -> Self {
        Self::one(Selection::default())
    }
}

impl Selections {
    pub fn one(selection: Selection) -> Self {
        Self {
            list: vec![selection],
            main: 0,
        }
    }

    /// `main`: which of them the view follows. Those that touch become one, except two that only share an end and both
    /// have text, as `ab|ab`.
    pub fn new(list: Vec<Selection>, main: usize) -> Self {
        let Some(kept) = list.get(main).or(list.last()).copied() else {
            return Self::default();
        };
        let mut sorted = list;
        sorted.sort_by_key(|selection| (selection.start(), selection.end()));
        let mut list: Vec<Selection> = Vec::with_capacity(sorted.len());
        for next in sorted {
            match list.last_mut() {
                Some(last) if touches(last, &next) => {
                    let (start, end) = (last.start(), last.end().max(next.end()));
                    let forward = if last.is_empty() {
                        next.head >= next.anchor
                    } else {
                        last.head >= last.anchor
                    };
                    let goal = last.goal;
                    *last = if forward {
                        Selection::new(start, end)
                    } else {
                        Selection::new(end, start)
                    };
                    last.goal = goal;
                }
                _ => list.push(next),
            }
        }
        // The first one that ends where the main one does, or later, has it.
        let main = list.partition_point(|selection| selection.end() < kept.end());
        let main = main.min(list.len() - 1);
        Self { list, main }
    }

    pub fn all(&self) -> &[Selection] {
        &self.list
    }

    pub fn main(&self) -> Selection {
        self.list[self.main]
    }

    pub fn main_index(&self) -> usize {
        self.main
    }

    /// The ones that reach into this range, ends included.
    pub fn within(&self, range: Range<usize>) -> &[Selection] {
        let from = self.list.partition_point(|selection| selection.end() < range.start);
        let to = self.list.partition_point(|selection| selection.start() <= range.end);
        &self.list[from..to.max(from)]
    }

    pub fn map(&self, change: impl FnMut(&Selection) -> Selection) -> Self {
        Self::new(self.list.iter().map(change).collect(), self.main)
    }
}

fn touches(last: &Selection, next: &Selection) -> bool {
    next.start() < last.end() || next.start() == last.end() && (last.is_empty() || next.is_empty())
}
