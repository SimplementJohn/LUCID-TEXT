//! The letters of the pages: finding words in them, and choosing a part of them.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, Mutex, PoisonError};

use super::file::Paper;
use super::scan::{Letter, Letters};
use crate::route::Rect;

/// Bytes of the letters that are kept: more than a thousand full pages.
const MOST_KEPT: usize = 64 << 20;

/// The letters of the pages that were read, for searches one after the other.
#[derive(Default)]
pub struct Shelf(Mutex<(HashMap<usize, Arc<Letters>>, usize)>);

impl Shelf {
    /// Slow the first time.
    pub fn letters(&self, paper: &Paper, page: usize) -> Arc<Letters> {
        let lock = || self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = lock().0.get(&page) {
            return known.clone();
        }
        let letters = paper.pdf.pages().get(page).map(Letters::read).unwrap_or_default();
        let letters = Arc::new(letters);
        let bytes = letters.text.len() + letters.places.len() * size_of::<Letter>();
        let mut kept = lock();
        if kept.1 + bytes > MOST_KEPT {
            *kept = (HashMap::new(), 0);
        }
        if kept.0.insert(page, letters.clone()).is_none() {
            kept.1 += bytes;
        }
        letters
    }
}

/// Between two letters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Caret {
    pub page: usize,
    /// In the text of the page.
    pub byte: usize,
}

impl Letters {
    /// The letter that is under a point of the page.
    pub fn under(&self, x: f32, y: f32) -> Option<&Letter> {
        let is_under = |letter: &&Letter| {
            let place = letter.place;
            (place.x - 1. ..=place.right() + 1.).contains(&x) && (place.y..=place.bottom()).contains(&y)
        };
        self.places.iter().find(is_under)
    }

    /// The place between two letters that is closest to a point. Another line is further than any letter of this one.
    pub fn closest(&self, x: f32, y: f32) -> usize {
        let away = |from: f32, to: f32, at: f32| (from - at).max(at - to).max(0.);
        let distance = |letter: &Letter| {
            let place = letter.place;
            away(place.y, place.bottom(), y) * 1_000. + away(place.x, place.right(), x)
        };
        let closest = self.places.iter().min_by(|a, b| distance(a).total_cmp(&distance(b)));
        closest.map_or(0, |letter| {
            let is_before = x < letter.place.center().x;
            (if is_before { letter.start } else { letter.end }) as usize
        })
    }

    pub fn word(&self, letter: &Letter) -> Range<usize> {
        let is_word = |letter: &char| letter.is_alphanumeric() || matches!(letter, '_' | '\'' | '’');
        let (start, end) = (letter.start as usize, letter.end as usize);
        let width = |letters: &mut dyn Iterator<Item = char>| -> usize {
            letters.take_while(is_word).map(char::len_utf8).sum()
        };
        let before = width(&mut self.text[..start].chars().rev());
        start - before..end + width(&mut self.text[end..].chars())
    }

    /// What is chosen, one frame for each line.
    pub fn rows(&self, range: Range<usize>) -> Vec<Rect> {
        let first = self
            .places
            .partition_point(|letter| (letter.end as usize) <= range.start);
        let letters = self.places[first..]
            .iter()
            .take_while(|letter| (letter.start as usize) < range.end);
        let mut rows: Vec<Rect> = Vec::new();
        for Letter { place, .. } in letters {
            if let Some(row) = rows.last_mut() {
                let high = row.h.min(place.h);
                let is_same = (row.center().y - place.center().y).abs() < high * 0.4;
                if is_same && place.x < row.right() + high * 2. && place.right() > row.x - high * 2. {
                    *row = row.with(*place);
                    continue;
                }
            }
            rows.push(*place);
        }
        rows
    }

    /// `wanted` comes from [`fold`]. In the text as it is written.
    pub fn find(&self, wanted: &str) -> Vec<Range<usize>> {
        if wanted.is_empty() {
            return Vec::new();
        }
        let (folded, from) = fold_with_places(&self.text);
        let found = folded.match_indices(wanted);
        found
            .map(|(at, _)| from[at].0 as usize..from[at + wanted.len() - 1].1 as usize)
            .collect()
    }
}

/// Without a difference between capital and small letters, or between kinds of spaces.
pub fn fold(text: &str) -> String {
    fold_with_places(text).0
}

/// And for each byte the letter that it comes from.
fn fold_with_places(text: &str) -> (String, Vec<(u32, u32)>) {
    let mut folded = String::with_capacity(text.len());
    let mut from = Vec::with_capacity(text.len());
    for (at, letter) in text.char_indices() {
        let before = folded.len();
        match letter {
            // Where a word may be cut, unseen.
            '\u{ad}' | '\u{200b}' => {}
            'ﬀ' => folded.push_str("ff"),
            'ﬁ' => folded.push_str("fi"),
            'ﬂ' => folded.push_str("fl"),
            'ﬃ' => folded.push_str("ffi"),
            'ﬄ' => folded.push_str("ffl"),
            '’' => folded.push('\''),
            _ if letter.is_whitespace() => {
                if !folded.ends_with(' ') {
                    folded.push(' ');
                }
            }
            _ => folded.extend(letter.to_lowercase()),
        }
        let place = (at as u32, (at + letter.len_utf8()) as u32);
        from.extend(std::iter::repeat_n(place, folded.len() - before));
    }
    (folded, from)
}

#[cfg(test)]
mod tests {
    // Not the one of GPUI.
    use core::prelude::v1::test;

    use super::*;

    /// Letters of 10 × 20, in lines.
    fn letters(text: &str) -> Letters {
        let (mut places, mut x, mut y) = (Vec::new(), 0., 0.);
        for (at, letter) in text.char_indices() {
            if letter == '\n' {
                (x, y) = (0., y + 30.);
                continue;
            }
            places.push(Letter {
                start: at as u32,
                end: (at + letter.len_utf8()) as u32,
                place: Rect { x, y, w: 10., h: 20. },
            });
            x += 10.;
        }
        Letters {
            text: text.into(),
            places,
        }
    }

    #[test]
    fn finds_words_across_lines_and_writings() {
        let page = letters("An Ofﬁce of\nÉlan\u{ad} vital");
        let found = |text: &str| -> Vec<&str> {
            let found = page.find(&fold(text));
            found.into_iter().map(|range| &page.text[range]).collect()
        };
        assert_eq!(found("office"), ["Ofﬁce"]);
        assert_eq!(found("OF ÉLAN"), ["of\nÉlan"]);
        assert_eq!(found("élan  vital"), ["Élan\u{ad} vital"]);
        assert!(found("").is_empty() && found("none").is_empty());
    }

    #[test]
    fn a_part_of_the_text_has_a_frame_for_each_line() {
        let page = letters("one two\nthree");
        assert_eq!(page.closest(24., 5.), 2);
        assert_eq!(page.closest(26., 5.), 3);
        // Far to the right of the line, and below everything.
        assert_eq!(page.closest(900., 5.), 7);
        assert_eq!(page.closest(900., 900.), 13);
        let letter = page.under(45., 10.).unwrap();
        assert_eq!(page.word(letter), 4..7);
        assert!(page.under(200., 10.).is_none());
        let rows = page.rows(4..10);
        let rows: Vec<_> = rows.iter().map(|row| (row.x, row.y, row.w)).collect();
        assert_eq!(rows, [(40., 0., 30.), (0., 30., 20.)]);
        assert!(page.rows(50..60).is_empty() && page.rows(3..3).is_empty());
    }
}
