//! From cells to the screen. A piece of text is shaped once, as long as it is seen now and then.

use std::{collections::HashMap, ops::Range};

use gpui_kit::*;
use syntax::{Kind, Span};
use ui_kit::{fonts, theme};

use crate::layout::{Form, Piece};

/// Pieces that are remembered besides those of the frame.
const REMEMBERED: usize = 2000;
pub const CARET: Pixels = px(2.);

/// The size of the cells. Whole pixels of the screen, or neighbouring cells would show seams.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub text: Pixels,
    pub cell: Size<Pixels>,
}

impl Metrics {
    pub fn new(text: f32, window: &Window) -> Self {
        let (text, scale) = (px(text), window.scale_factor());
        let system = window.text_system();
        let font = system.resolve_font(&font(fonts::MONO));
        let width = system.ch_advance(font, text).unwrap_or(text * 0.55);
        let height = system.ascent(font, text) + system.descent(font, text).abs();
        let snap = |length: Pixels, round: fn(f32) -> f32| px(round(length.as_f32() * scale).max(1.) / scale);
        Self {
            text,
            cell: size(snap(width, f32::round), snap(height * 1.2, f32::ceil)),
        }
    }

    pub fn columns(&self, count: f64) -> Pixels {
        px((count * f64::from(self.cell.width.as_f32())) as f32)
    }
}

/// The colour of a kind of text, and whether it is bold or slanted.
fn look(kind: Option<Kind>) -> (Rgba, bool, bool) {
    let color = match kind {
        None => theme::text(),
        Some(Kind::Comment | Kind::Quote) => theme::code_comment(),
        Some(Kind::String | Kind::Code) => theme::code_string(),
        Some(Kind::Number | Kind::Constant) => theme::code_number(),
        Some(Kind::Keyword | Kind::Attribute) => theme::code_keyword(),
        Some(Kind::Function) => theme::code_function(),
        Some(Kind::Type | Kind::Heading) => theme::code_type(),
        Some(Kind::Operator) => theme::code_operator(),
        Some(Kind::Tag) => theme::code_tag(),
        Some(Kind::Link) => theme::code_link(),
        Some(Kind::Strong | Kind::Emphasis) => theme::text(),
    };
    let is_bold = matches!(kind, Some(Kind::Heading | Kind::Strong));
    (color, is_bold, kind == Some(Kind::Emphasis))
}

fn run(len: usize, kind: Option<Kind>, opacity: f32) -> TextRun {
    let (color, is_bold, is_slanted) = look(kind);
    let mut font = font(fonts::MONO);
    // Letters that join would no longer be one to a cell.
    font.features = FontFeatures::disable_ligatures();
    if is_bold {
        font.weight = FontWeight::BOLD;
    }
    if is_slanted {
        font.style = FontStyle::Italic;
    }
    TextRun {
        len,
        font,
        color: Hsla::from(color).opacity(opacity),
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

pub fn kind_at(spans: &[Span], byte: usize) -> Option<Kind> {
    let index = spans.partition_point(|span| span.range.end <= byte);
    spans
        .get(index)
        .filter(|span| span.range.start <= byte)
        .map(|span| span.kind)
}

type Runs = Vec<(usize, Option<Kind>)>;

/// Parts of a text by their colour. `start`: where the text is in its line.
fn runs(spans: &[Span], start: usize, len: usize) -> Runs {
    let (mut runs, mut at, end) = (Runs::new(), start, start + len);
    let first = spans.partition_point(|span| span.range.end <= start);
    for Span { range, kind } in &spans[first..] {
        let Range { start: from, end: to } = range.start.max(at)..range.end.min(end);
        if from >= to {
            break;
        }
        if from > at {
            runs.push((from - at, None));
        }
        runs.push((to - from, Some(*kind)));
        at = to;
    }
    if at < end {
        runs.push((end - at, None));
    }
    runs
}

#[derive(Default)]
pub struct Shaped {
    /// With the colours of that time.
    made_for: Option<(Metrics, u32)>,
    /// With the frame that used it last.
    pieces: HashMap<(String, Runs), (ShapedLine, u64)>,
    frame: u64,
}

impl Shaped {
    pub fn begin(&mut self, metrics: Metrics) {
        self.frame += 1;
        let made_for = Some((metrics, theme::generation()));
        if self.made_for != made_for {
            self.made_for = made_for;
            self.pieces.clear();
        }
        if self.pieces.len() > REMEMBERED {
            let last = self.frame - 1;
            self.pieces.retain(|_, (_, used)| *used == last);
        }
    }

    pub fn piece(&mut self, piece: Piece, spans: &[Span], metrics: Metrics, window: &Window) -> ShapedLine {
        let runs = if piece.form == Form::Sign {
            vec![(piece.text.len(), Some(Kind::Comment))]
        } else {
            runs(spans, piece.start, piece.text.len())
        };
        let frame = self.frame;
        let key = (piece.text, runs);
        if let Some((line, used)) = self.pieces.get_mut(&key) {
            *used = frame;
            return line.clone();
        }
        let shown: Vec<TextRun> = key.1.iter().map(|(len, kind)| run(*len, *kind, 1.)).collect();
        let text = SharedString::from(key.0.clone());
        let line = shape(text, &shown, metrics, window);
        self.pieces.insert(key, (line.clone(), frame));
        line
    }
}

fn shape(text: SharedString, runs: &[TextRun], metrics: Metrics, window: &Window) -> ShapedLine {
    window
        .text_system()
        .shape_line(text, metrics.text, runs, Some(metrics.cell.width))
}

pub fn letter(text: &str, kind: Option<Kind>, opacity: f32, metrics: Metrics, window: &Window) -> ShapedLine {
    shape(
        text.to_owned().into(),
        &[run(text.len(), kind, opacity)],
        metrics,
        window,
    )
}

pub fn number(number: usize, is_active: bool, metrics: Metrics, window: &Window) -> ShapedLine {
    let text = number.to_string();
    let color = if is_active {
        theme::active_number()
    } else {
        theme::faint_text()
    };
    let run = TextRun {
        color: color.into(),
        ..run(text.len(), None, 1.)
    };
    shape(text.into(), &[run], metrics, window)
}

/// A letter on its way, over the line that has it already, or no longer.
pub struct DrawnLetter {
    pub at: Point<Pixels>,
    pub line: ShapedLine,
    /// How far from its place.
    pub low: Pixels,
    /// Hides the one of the line.
    pub covers: bool,
}

/// Everything one frame needs, in places of the window.
#[derive(Default)]
pub struct Frame {
    pub metrics: Option<Metrics>,
    /// Where text is, without the gutter.
    pub text: Bounds<Pixels>,
    /// Over the whole width, under everything.
    pub lines: Vec<(Bounds<Pixels>, Rgba)>,
    pub numbers: Vec<(Point<Pixels>, ShapedLine)>,
    pub marks: Vec<(Bounds<Pixels>, Rgba)>,
    pub pieces: Vec<(Point<Pixels>, ShapedLine)>,
    pub letters: Vec<DrawnLetter>,
    /// The first one is the main one, where it is seen on its way.
    pub carets: Vec<Point<Pixels>>,
    /// Where the main caret goes, seen or not: an input method opens its window there.
    pub main: Point<Pixels>,
    pub composed: Option<ShapedLine>,
    pub thumbs: Vec<(Bounds<Pixels>, Rgba)>,
}

impl Frame {
    pub fn paint(self, window: &mut Window, cx: &mut App) {
        let Some(metrics) = self.metrics else { return };
        let height = metrics.cell.height;
        for (bounds, color) in self.lines {
            window.paint_quad(fill(bounds, color));
        }
        for (at, line) in &self.numbers {
            paint(line, *at, height, window, cx);
        }
        window.with_content_mask(Some(ContentMask { bounds: self.text }), |window| {
            for (bounds, color) in self.marks {
                window.paint_quad(fill(bounds, color));
            }
            for (at, line) in &self.pieces {
                paint(line, *at, height, window, cx);
            }
            for letter in &self.letters {
                if letter.covers {
                    // Wide characters too.
                    let size = size(letter.line.width().max(metrics.cell.width), height);
                    window.paint_quad(fill(Bounds::new(letter.at, size), theme::active_line()));
                }
                paint(&letter.line, letter.at + point(px(0.), letter.low), height, window, cx);
            }
            if let Some(line) = &self.composed {
                let back = Bounds::new(self.main, size(line.width(), height));
                window.paint_quad(fill(back, theme::active_line()));
                paint(line, self.main, height, window, cx);
                let under = point(px(0.), height - px(1.));
                let under = Bounds::new(self.main + under, size(line.width(), px(1.)));
                window.paint_quad(fill(under, theme::text()));
            }
            for at in self.carets {
                window.paint_quad(fill(Bounds::new(at, size(CARET, height)), theme::caret()));
            }
        });
        for (bounds, color) in self.thumbs {
            window.paint_quad(fill(bounds, color).corner_radii(bounds.size.width.min(bounds.size.height) / 2.));
        }
    }
}

fn paint(line: &ShapedLine, at: Point<Pixels>, height: Pixels, window: &mut Window, cx: &mut App) {
    if let Err(error) = line.paint(at, height, TextAlign::Left, None, window, cx) {
        log::warn!("a line is not drawn: {error:#}");
    }
}

#[cfg(test)]
mod tests {
    use syntax::{Kind, Span};

    use super::{kind_at, runs};

    #[test]
    fn a_text_is_cut_by_its_colours() {
        let span = |range, kind| Span { range, kind };
        let spans = [span(2..4, Kind::Keyword), span(4..9, Kind::String)];
        let (keyword, string) = (Some(Kind::Keyword), Some(Kind::String));
        assert_eq!(runs(&spans, 0, 10), [(2, None), (2, keyword), (5, string), (1, None)]);
        assert_eq!(runs(&spans, 3, 3), [(1, keyword), (2, string)]);
        assert_eq!(runs(&[], 5, 3), [(3, None)]);
        assert_eq!(kind_at(&spans, 4), string);
        assert_eq!(kind_at(&spans, 1), None);
    }
}
