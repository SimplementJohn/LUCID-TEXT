//! Text in several looks, cut into rows that fit.

use std::ops::Range;
use std::sync::Arc;

use gpui_kit::{Font, FontStyle, FontWeight, TextRun, TextSystem, WindowTextSystem, font, px, transparent_black};
use win::print::{Colour, Face, Mark};

use super::{block, line, move_by};
use crate::route::Rect;

#[derive(Clone)]
pub struct Look {
    pub face: Arc<Face>,
    pub colour: Colour,
    pub ground: Option<Colour>,
    pub is_struck: bool,
    pub is_underlined: bool,
}

impl Look {
    pub fn new(face: Arc<Face>, colour: Colour) -> Self {
        Self {
            face,
            colour,
            ground: None,
            is_struck: false,
            is_underlined: false,
        }
    }
}

/// All its letters have one size.
#[derive(Clone)]
pub struct Rich {
    pub text: String,
    /// Lengths in bytes, together the whole text.
    pub looks: Vec<(usize, Look)>,
}

/// One line. Its marks begin at 0, and its letters stand on 0.
pub struct Row {
    pub marks: Vec<Mark>,
    pub width: f32,
    pub above: f32,
    pub below: f32,
}

impl Row {
    /// The marks of a line that begins there and is so high.
    pub fn placed(mut self, x: f32, top: f32, height: f32) -> Vec<Mark> {
        let base = top + (height - self.above - self.below) / 2. + self.above;
        for mark in &mut self.marks {
            move_by(mark, x, base);
        }
        self.marks
    }
}

pub struct Ruler {
    lines: WindowTextSystem,
}

fn font_of(face: &Face) -> Font {
    Font {
        weight: FontWeight(f32::from(face.weight)),
        style: if face.is_italic {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        },
        ..font(face.family.to_string())
    }
}

/// Whether a line may end after this letter. Chinese and Japanese have no spaces.
fn may_break(letter: char) -> bool {
    letter.is_whitespace() && !matches!(letter, '\u{a0}' | '\u{202f}')
        || matches!(letter, '-' | '\u{200b}' | '\u{2e80}'..='\u{9fff}' | '\u{ff00}'..='\u{ff60}')
}

impl Ruler {
    pub fn new(text: Arc<TextSystem>) -> Self {
        Self {
            lines: WindowTextSystem::new(text),
        }
    }

    pub fn width(&self, text: &str, face: &Face) -> f32 {
        self.shape(text, face.size, &[(text.len(), face)]).0
    }

    /// How wide and high it is, above and below what the letters stand on, and where each byte begins.
    fn shape(&self, text: &str, size: f32, faces: &[(usize, &Face)]) -> (f32, f32, f32, Vec<f32>) {
        let runs = faces.iter().filter(|(length, _)| *length > 0);
        let runs: Vec<TextRun> = runs
            .map(|(length, face)| TextRun {
                len: *length,
                font: font_of(face),
                color: transparent_black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            })
            .collect();
        let line = self.lines.layout_line(text, px(size), &runs, None);
        let width = f32::from(line.width);
        let mut starts = vec![f32::NAN; text.len() + 1];
        starts[text.len()] = width;
        for glyph in line.runs.iter().flat_map(|run| &run.glyphs) {
            if let Some(start) = starts.get_mut(glyph.index) {
                *start = start.min(f32::from(glyph.position.x));
            }
        }
        // Letters that have no form of their own begin where the next one does.
        let mut next = width;
        for start in starts.iter_mut().rev() {
            if start.is_nan() {
                *start = next;
            }
            next = *start;
        }
        (width, f32::from(line.ascent), f32::from(line.descent).abs(), starts)
    }

    /// `width`: `None` for one row for each line of the text.
    pub fn rows(&self, rich: &Rich, width: Option<f32>) -> Vec<Row> {
        let mut rows = Vec::new();
        let mut from = 0;
        for text in rich.text.split('\n') {
            self.paragraph(rich, from..from + text.len(), width, &mut rows);
            from += text.len() + 1;
        }
        rows
    }

    fn paragraph(&self, rich: &Rich, range: Range<usize>, width: Option<f32>, rows: &mut Vec<Row>) {
        let text = &rich.text[range.clone()];
        let mut looks = Vec::new();
        let mut at = 0;
        for (length, look) in &rich.looks {
            let (start, end) = (at.max(range.start), (at + length).min(range.end));
            if start < end {
                looks.push((start - range.start..end - range.start, look));
            }
            at += length;
        }
        let first = rich.looks.first().map(|(_, look)| look);
        let Some(size) = first.map(|look| look.face.size) else {
            return;
        };
        // An empty line is as high as one with letters.
        let (_, above, below, starts) = if text.is_empty() {
            let face = &*first.expect("there is one").face;
            let (_, above, below, _) = self.shape("x", size, &[(1, face)]);
            (0., above, below, vec![0.])
        } else {
            let faces: Vec<_> = looks.iter().map(|(range, look)| (range.len(), &*look.face)).collect();
            self.shape(text, size, &faces)
        };
        let mut add = |range: Range<usize>| {
            let left = starts[range.start];
            let shown = range.start + text[range.clone()].trim_end().len();
            let mut row = Row {
                marks: Vec::new(),
                width: starts[shown] - left,
                above,
                below,
            };
            for (own, look) in &looks {
                let (start, end) = (own.start.max(range.start), own.end.min(shown));
                if start >= end {
                    continue;
                }
                let (from, to) = (starts[start] - left, starts[end] - left);
                if let Some(ground) = look.ground {
                    let place = Rect {
                        x: from,
                        y: -above,
                        w: to - from,
                        h: above + below,
                    };
                    row.marks.push(block(place, ground));
                }
                row.marks.push(Mark::Text {
                    x: from,
                    base: 0.,
                    text: text[start..end].to_owned(),
                    face: look.face.clone(),
                    colour: look.colour,
                });
                let thick = (size / 15.).max(0.5);
                for y in [
                    look.is_struck.then_some(-size * 0.29),
                    look.is_underlined.then_some(size * 0.12),
                ] {
                    row.marks
                        .extend(y.map(|y| line((from, y), (to, y), thick, look.colour)));
                }
            }
            rows.push(row);
        };
        let Some(width) = width else { return add(0..text.len()) };
        let (mut start, mut last) = (0, None);
        for (at, letter) in text.char_indices() {
            let end = at + letter.len_utf8();
            while at > start && !letter.is_whitespace() && starts[end] - starts[start] > width + 0.1 {
                let cut = last.take().unwrap_or(at);
                add(start..cut);
                start = cut;
            }
            if may_break(letter) {
                last = Some(end);
            }
        }
        add(start..text.len());
    }
}
