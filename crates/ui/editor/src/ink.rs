//! What is typed appears softly, what is erased goes the same way, and the caret glides between them. Only beside the
//! main caret and only after a key: a paste or another file is there at once, and a text at rest draws nothing.
//! The effect of the terminal of RUSTY RDC.

use std::time::{Duration, Instant};

use syntax::Kind;

use crate::layout::Place;

/// For a letter to come or to go.
const LETTER: Duration = Duration::from_millis(150);
const GLIDE: Duration = Duration::from_millis(90);
/// Cells. A completion or a word, not a line.
pub const MOST: usize = 40;
/// Rows that the caret glides over.
pub const MOST_ROWS: usize = 2;

#[derive(Clone, Debug)]
pub struct Letter {
    /// In cells.
    pub column: usize,
    pub text: String,
    pub kind: Option<Kind>,
}

impl Letter {
    /// Its colour may come later.
    fn is(&self, other: &Self) -> bool {
        self.column == other.column && self.text == other.text
    }
}

/// The main caret, and the letters around it in its row.
#[derive(Clone, Debug)]
pub struct Sight {
    pub caret: Place,
    pub letters: Vec<Letter>,
}

struct Change {
    letter: Letter,
    comes: bool,
    since: Instant,
}

/// One letter in one frame, in the row of the caret.
pub struct Moving<'a> {
    pub letter: &'a Letter,
    pub comes: bool,
    /// From 0, not there, to 1.
    pub there: f32,
}

#[derive(Default)]
pub struct Ink {
    /// A key was pressed since the last drawing.
    typed: bool,
    /// As last drawn.
    last: Option<Sight>,
    changes: Vec<Change>,
    /// Columns and rows from the caret to where it was seen, and since when it comes.
    glide: Option<((f32, f32), Instant)>,
}

/// Fast at first, soft at the end.
fn ease(since: Instant, lasts: Duration, now: Instant) -> f32 {
    let part = now.saturating_duration_since(since).as_secs_f32() / lasts.as_secs_f32();
    1. - (1. - part.clamp(0., 1.)).powi(3)
}

impl Ink {
    /// What changes until the next drawing comes from a key.
    pub fn key(&mut self) {
        self.typed = true;
    }

    /// What changes until the next drawing is there at once.
    pub fn at_once(&mut self) {
        self.typed = false;
        self.last = None;
    }

    /// Before each drawing. `animated`: the system and the user allow it, and somebody sees it. `rows`: how many there
    /// are from one place down to another, when they are near.
    pub fn follow(
        &mut self,
        sight: Sight,
        animated: bool,
        now: Instant,
        rows: impl FnOnce(Place, Place) -> Option<f32>,
    ) {
        let was_typed = std::mem::take(&mut self.typed);
        let to = sight.caret;
        let Some(old) = self.last.replace(sight) else {
            return self.stop();
        };
        let Some(new) = &self.last else { return };
        let from = old.caret;
        let is_same = from == to
            && old.letters.len() == new.letters.len()
            && old.letters.iter().zip(&new.letters).all(|(old, new)| old.is(new));
        if !animated || !was_typed && !is_same {
            return self.stop();
        }
        if from != to {
            let is_near = from.column.abs_diff(to.column) <= MOST;
            // From where it is seen now.
            let (columns, down) = self.offset(now);
            self.glide = rows(from, to).filter(|_| is_near).map(|rows| {
                let columns = columns + from.column as f32 - to.column as f32;
                ((columns, down - rows), now)
            });
        }
        if (from.line, from.row) != (to.line, to.row) {
            self.changes.clear();
            return;
        }
        // What has another letter by now is over.
        let is_there = |letter: &Letter| new.letters.iter().any(|other| other.is(letter));
        let has_letter = |column: usize| new.letters.iter().any(|letter| letter.column == column);
        self.changes.retain(|change| {
            let is_right = if change.comes {
                is_there(&change.letter)
            } else {
                !has_letter(change.letter.column)
            };
            is_right && now.saturating_duration_since(change.since) < LETTER
        });
        let (first, last) = (from.column.min(to.column), from.column.max(to.column));
        if last - first > MOST {
            return;
        }
        let between = |letter: &&Letter| (first..last).contains(&letter.column);
        let comes = to.column > from.column;
        let changed: Vec<_> = if comes {
            let new = new.letters.iter().filter(between);
            new.filter(|letter| !old.letters.iter().any(|old| old.is(letter)))
                .cloned()
                .collect()
        } else {
            let gone = old.letters.iter().filter(between);
            gone.filter(|letter| !has_letter(letter.column)).cloned().collect()
        };
        self.changes.extend(changed.into_iter().map(|letter| Change {
            letter,
            comes,
            since: now,
        }));
    }

    fn stop(&mut self) {
        self.changes.clear();
        self.glide = None;
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        let lasts = |since: Instant, lasts: Duration| now.saturating_duration_since(since) < lasts;
        self.glide.is_some_and(|(_, since)| lasts(since, GLIDE))
            || self.changes.iter().any(|change| lasts(change.since, LETTER))
    }

    pub fn moving(&self, now: Instant) -> impl Iterator<Item = Moving<'_>> {
        let letters = self.last.as_ref().map_or(&[][..], |sight| &sight.letters);
        self.changes.iter().filter_map(move |change| {
            let part = ease(change.since, LETTER, now);
            // The one of the line may have its colour by now.
            let current = letters.iter().find(|letter| change.comes && letter.is(&change.letter));
            (part < 1.).then_some(Moving {
                letter: current.unwrap_or(&change.letter),
                comes: change.comes,
                there: if change.comes { part } else { 1. - part },
            })
        })
    }

    /// Columns and rows from the caret to where it is seen.
    pub fn offset(&self, now: Instant) -> (f32, f32) {
        let Some(((columns, rows), since)) = self.glide else {
            return (0., 0.);
        };
        let left = 1. - ease(since, GLIDE, now);
        (columns * left, rows * left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Bench {
        ink: Ink,
        now: Instant,
    }

    impl Bench {
        fn new(text: &str) -> Self {
            let mut bench = Self {
                ink: Ink::default(),
                now: Instant::now(),
            };
            bench.show(0, text, 0);
            bench
        }

        /// The caret is at the end of the text. After so many milliseconds.
        fn show(&mut self, line: usize, text: &str, after: u64) {
            self.now += Duration::from_millis(after);
            let letters = text.chars().enumerate().filter(|(_, c)| *c != ' ');
            let sight = Sight {
                caret: Place {
                    line,
                    row: 0,
                    column: text.len(),
                },
                letters: letters
                    .map(|(column, c)| Letter {
                        column,
                        text: c.into(),
                        kind: None,
                    })
                    .collect(),
            };
            self.ink.follow(sight, true, self.now, |from, to| {
                let rows = to.line as f32 - from.line as f32;
                (rows.abs() <= MOST_ROWS as f32).then_some(rows)
            });
        }

        fn typed(&mut self, line: usize, text: &str, after: u64) {
            self.ink.key();
            self.show(line, text, after);
        }

        fn moving(&self) -> Vec<(&str, bool)> {
            let moving = self.ink.moving(self.now);
            moving
                .map(|letter| (letter.letter.text.as_str(), letter.comes))
                .collect()
        }
    }

    #[test]
    fn typed_letters_come_and_erased_ones_go() {
        let mut bench = Bench::new("$ ");
        bench.typed(0, "$ l", 20);
        bench.typed(0, "$ ls", 40);
        assert_eq!(bench.moving(), [("l", true), ("s", true)]);
        // Between the last place and the new one.
        let (columns, rows) = bench.ink.offset(bench.now);
        assert!((-2. ..0.).contains(&columns) && rows == 0., "{columns}");
        // The next frames, without a key.
        bench.show(0, "$ ls", 16);
        assert_eq!(bench.moving().len(), 2);
        bench.show(0, "$ ls", 200);
        assert!(bench.moving().is_empty() && !bench.ink.is_moving(bench.now));
        assert_eq!(bench.ink.offset(bench.now), (0., 0.));

        bench.typed(0, "$ l", 20);
        assert_eq!(bench.moving(), [("s", false)]);
        // Another letter in its place.
        bench.typed(0, "$ lx", 20);
        assert_eq!(bench.moving(), [("x", true)]);
    }

    #[test]
    fn the_rest_is_there_at_once() {
        let mut bench = Bench::new("");
        bench.show(0, "hello", 0);
        assert!(!bench.ink.is_moving(bench.now), "no key");
        bench.typed(5, "file", 20);
        assert!(!bench.ink.is_moving(bench.now), "far away");
        bench.typed(5, &"x".repeat(MOST + 5), 20);
        assert!(bench.moving().is_empty(), "too much for a key");
        bench.typed(5, "", 20);
        bench.ink.key();
        bench.ink.at_once();
        bench.show(5, "pasted", 20);
        assert!(!bench.ink.is_moving(bench.now), "pasted");
        bench.typed(6, "", 20);
        assert!(bench.moving().is_empty());
        assert_eq!(bench.ink.offset(bench.now), (6., -1.));
    }
}
