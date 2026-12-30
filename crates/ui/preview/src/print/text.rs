//! A text or code: letters of one width, long lines broken, in colours that can be read on white.

use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::App;
use ropey::{LineType, Rope};
use syntax::{Highlighter, Kind, Language, Span};
use ui_kit::{fonts, theme};
use win::print::{Colour, Face, Mark, Pages, Paper, Sheet};

use super::rich::Ruler;
use super::{body, face, foot, ink};
use crate::render::colour_of;

const LINES: LineType = LineType::LF;
/// Ten points.
const SIZE: f32 = 40. / 3.;
const LINE_HEIGHT: f32 = 1.3;
/// Letters that a tab goes on to.
const TAB: usize = 4;
/// For the colours of one page.
const COLOUR_TIME: Duration = Duration::from_millis(1_500);
/// Lines between two looks at whether somebody still waits.
const PATIENCE: usize = 4_096;

pub fn print_text(text: Rope, language: Language, name: String, cx: &App) -> Box<dyn Pages> {
    Box::new(TextPages {
        ruler: Ruler::new(cx.text_system().clone()),
        faces: [(400, false), (700, false), (400, true)]
            .map(|(weight, italic)| face(fonts::MONO, SIZE, weight, italic)),
        colours: Highlighter::new(language),
        text,
        name,
        advance: SIZE * 0.55,
        columns: 80,
        rows: 60,
        paper: None,
        starts: Vec::new(),
        last: None,
    })
}

struct TextPages {
    ruler: Ruler,
    faces: [Arc<Face>; 3],
    colours: Highlighter,
    text: Rope,
    name: String,
    /// The width of a letter.
    advance: f32,
    columns: usize,
    rows: usize,
    paper: Option<Paper>,
    /// The line each page begins with, and how many of its rows were on the pages before.
    starts: Vec<(usize, usize)>,
    /// A very long line goes over many pages, and is only taken apart once.
    last: Option<(usize, Line)>,
}

/// A line as it is printed.
struct Line {
    /// Without tabs.
    text: String,
    rows: Vec<Range<usize>>,
    /// Where the bytes of the file are in it. Empty: at the same places.
    places: Vec<usize>,
}

/// In letters.
fn width(letter: char) -> usize {
    match letter {
        '\u{300}'..='\u{36f}' | '\u{200b}'..='\u{200f}' | '\u{fe00}'..='\u{fe0f}' => 0,
        '\u{1100}'..='\u{115f}'
        | '\u{2e80}'..='\u{a4cf}'
        | '\u{ac00}'..='\u{d7a3}'
        | '\u{f900}'..='\u{faff}'
        | '\u{fe30}'..='\u{fe4f}'
        | '\u{ff00}'..='\u{ff60}'
        | '\u{1f300}'..='\u{1f64f}'
        | '\u{1f900}'..='\u{1f9ff}'
        | '\u{20000}'..='\u{3fffd}' => 2,
        _ => 1,
    }
}

impl Line {
    fn new(line: &str, columns: usize) -> Self {
        let line = line.trim_end_matches(['\n', '\r']);
        if line.len() <= columns && line.bytes().all(|byte| (b' '..127).contains(&byte)) {
            return Self {
                text: line.to_owned(),
                rows: std::iter::once(0..line.len()).collect(),
                places: Vec::new(),
            };
        }
        let mut text = String::with_capacity(line.len());
        let mut places = Vec::with_capacity(line.len() + 1);
        let (mut rows, mut start, mut column, mut last) = (Vec::new(), 0, 0, None);
        for letter in line.chars() {
            places.extend(std::iter::repeat_n(text.len(), letter.len_utf8()));
            let wide = match letter {
                '\t' => TAB - column % TAB,
                letter => width(letter),
            };
            if column + wide > columns && !letter.is_whitespace() {
                // Between words, unless one of them is as long as a row.
                let cut = last.take().filter(|(at, _)| *at > start);
                let (cut, before) = cut.unwrap_or((text.len(), column));
                rows.push(start..cut);
                (start, column) = (cut, column - before);
            }
            match letter {
                '\t' => text.extend(std::iter::repeat_n(' ', wide)),
                letter if letter.is_control() => text.push(' '),
                letter => text.push(letter),
            }
            column += wide;
            if letter.is_whitespace() {
                last = Some((text.len(), column));
            }
        }
        rows.push(start..text.len());
        places.push(text.len());
        Self { text, rows, places }
    }

    /// The part of a coloured piece that is on a row.
    fn on(&self, span: &Span, row: &Range<usize>) -> Option<Range<usize>> {
        let place = |at: usize| {
            if self.places.is_empty() {
                Some(at).filter(|at| *at <= self.text.len())
            } else {
                self.places.get(at).copied()
            }
        };
        let (from, to) = (place(span.range.start)?, place(span.range.end)?);
        let (from, to) = (from.max(row.start), to.min(row.end));
        (from < to).then_some(from..to)
    }
}

impl TextPages {
    fn line(&mut self, index: usize) -> &Line {
        if self.last.as_ref().is_none_or(|(last, _)| *last != index) {
            let line = self.text.line(index, LINES).to_string();
            self.last = Some((index, Line::new(&line, self.columns)));
        }
        &self.last.as_ref().expect("made above").1
    }
}

impl Pages for TextPages {
    fn count(&mut self, paper: Paper, stop: &dyn Fn() -> bool) -> usize {
        let body = body(paper);
        self.advance = self.ruler.width(&"0".repeat(100), &self.faces[0]) / 100.;
        self.columns = ((body.w / self.advance) as usize).max(2);
        self.rows = ((body.h / (SIZE * LINE_HEIGHT)) as usize).max(1);
        self.paper = Some(paper);
        self.starts = vec![(0, 0)];
        self.last = None;
        let mut used = 0;
        for (index, line) in self.text.lines(LINES).enumerate() {
            if index % PATIENCE == 0 && stop() {
                break;
            }
            let rows = match line.as_str() {
                Some(line) => Line::new(line, self.columns).rows.len(),
                None => Line::new(&line.to_string(), self.columns).rows.len(),
            };
            // What follows the last end of a line is no line.
            if line.len() == 0 && index > 0 && index + 1 == self.text.len_lines(LINES) {
                break;
            }
            for row in 0..rows {
                if used == self.rows {
                    self.starts.push((index, row));
                    used = 0;
                }
                used += 1;
            }
        }
        self.starts.len()
    }

    fn sheet(&mut self, index: usize) -> Option<Sheet> {
        let paper = self.paper?;
        let (first, mut skipped) = *self.starts.get(index)?;
        let body = body(paper);
        let end = (first + self.rows).min(self.text.len_lines(LINES));
        let until = Instant::now() + COLOUR_TIME;
        let coloured = self.colours.lines(&self.text, first..end, until).spans;
        let mut marks = foot(&self.ruler, paper, &self.name, index, self.starts.len());
        let mut done = 0;
        for index in first..end {
            let (faces, advance, most) = (self.faces.clone(), self.advance, self.rows);
            let line = self.line(index);
            let spans = coloured.get(index - first).map_or(&[][..], Vec::as_slice);
            for row in line.rows.iter().skip(std::mem::take(&mut skipped)) {
                if done == most {
                    break;
                }
                let base = body.y + SIZE * LINE_HEIGHT * done as f32 + SIZE;
                done += 1;
                let mut column = 0;
                let mut add = |range: Range<usize>, kind: Option<Kind>| {
                    let (face, colour) = look(&faces, kind);
                    // Wide letters come from another font, so each stretch of them begins at its own place.
                    let text = &line.text[range];
                    let mut from = 0;
                    let mut letters = text.char_indices().peekable();
                    let mut wide = 0;
                    while let Some((at, letter)) = letters.next() {
                        wide += width(letter);
                        let next = letters.peek().copied();
                        if next.is_some_and(|(_, next)| width(next) == width(letter)) {
                            continue;
                        }
                        let part = &text[from..at + letter.len_utf8()];
                        if !part.trim().is_empty() {
                            marks.push(Mark::Text {
                                x: body.x + column as f32 * advance,
                                base,
                                text: part.to_owned(),
                                face: face.clone(),
                                colour,
                            });
                        }
                        column += std::mem::take(&mut wide);
                        from = at + letter.len_utf8();
                    }
                };
                let mut at = row.start;
                for span in spans {
                    let Some(part) = line.on(span, row).filter(|part| {
                        part.start >= at
                            && line.text.is_char_boundary(part.start)
                            && line.text.is_char_boundary(part.end)
                    }) else {
                        continue;
                    };
                    add(at..part.start, None);
                    at = part.end;
                    add(part, Some(span.kind));
                }
                add(at..row.end, None);
            }
        }
        Some(Sheet {
            width: paper.width,
            height: paper.height,
            marks,
        })
    }
}

fn look(faces: &[Arc<Face>; 3], kind: Option<Kind>) -> (&Arc<Face>, Colour) {
    let face = match kind {
        Some(Kind::Heading | Kind::Strong) => &faces[1],
        Some(Kind::Emphasis) => &faces[2],
        _ => &faces[0],
    };
    let colour = match kind {
        None | Some(Kind::Strong | Kind::Emphasis) => ink(),
        Some(kind) => theme::on_paper(colour_of(kind).into()).into(),
    };
    (face, colour)
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    const PAPER: Paper = Paper {
        width: 794.,
        height: 1123.,
        edge: 16.,
    };

    #[test]
    fn long_lines_are_broken_and_nothing_is_lost() {
        for (text, columns) in [
            ("one two three four five", 9),
            ("abcdefghijklmnopqrstuvwxyz", 7),
            ("\ta\tb  c", 6),
            ("日本語のテキスト and more", 8),
            ("", 5),
        ] {
            let line = Line::new(text, columns);
            assert_eq!(line.rows.first().unwrap().start, 0);
            assert_eq!(line.rows.last().unwrap().end, line.text.len());
            assert!(line.rows.windows(2).all(|two| two[0].end == two[1].start), "{text}");
            for row in &line.rows {
                let wide: usize = line.text[row.clone()].trim_end().chars().map(width).sum();
                assert!(wide <= columns, "{text}: {:?}", &line.text[row.clone()]);
            }
            let letters = |text: &str| text.chars().filter(|c| !c.is_whitespace()).collect::<String>();
            assert_eq!(letters(&line.text), letters(text));
        }
    }

    #[gpui_kit::test]
    fn each_line_is_on_one_page(cx: &mut gpui_kit::TestAppContext) {
        let text: String = (0..500)
            .map(|line| format!("let x{line} = \"{}\";\n", "word ".repeat(line % 40)))
            .collect();
        let rope = Rope::from_str(&text);
        let language = Language::named("rust").unwrap();
        let mut pages = cx.update(|cx| print_text(rope, language, "a.rs".into(), cx));
        let count = pages.count(PAPER, &|| false);
        assert!(count > 5);
        let mut printed = String::new();
        let mut colours = std::collections::HashSet::new();
        for index in 0..count {
            let sheet = pages.sheet(index).unwrap();
            for mark in sheet.marks {
                let Mark::Text { text, base, colour, .. } = mark else {
                    panic!("only text")
                };
                assert!(base < PAPER.height);
                colours.insert(colour);
                // Not the name and the number.
                if base < body(PAPER).bottom() {
                    printed += &text;
                }
            }
        }
        let letters = |text: &str| text.chars().filter(|c| !c.is_whitespace()).collect::<String>();
        assert_eq!(letters(&printed), letters(&text));
        assert!(colours.len() > 2);
        assert!(pages.sheet(count).is_none());
    }
}
