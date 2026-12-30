//! A Markdown text as it is shown, on pages. Everything becomes strips as high as a line, so that a page can end anywhere.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::{SvgRenderer, TextSystem};
use ui_kit::{fonts, theme, tr};
use win::print::{Colour, Mark, Pages, Paper, Sheet};

use super::rich::{Look, Rich, Row as Line, Ruler};
use super::{block, body, face, faint, foot, ink, line, move_by, picture};
use crate::address::Address;
use crate::document::{Align, CODE_END, Code, Document, Frame, Leaf, Marker, Picture, Piece, Row, Table, Words};
use crate::pictures;
use crate::render::{CELL_PADDING, SHORT_COLUMN, alert_colour, alert_title, colour_of, heading_size};
use crate::route::Rect;

/// Eleven points.
const EM: f32 = 44. / 3.;
const LINE_HEIGHT: f32 = 1.5;
const CODE_SIZE: f32 = 0.88;

pub(crate) struct MarkdownPages {
    ruler: Ruler,
    document: Arc<Document>,
    base: Option<PathBuf>,
    svg: SvgRenderer,
    name: String,
    paper: Option<Paper>,
    strips: Vec<Strip>,
    /// The first strip of each page.
    starts: Vec<usize>,
}

/// A piece that stays whole. Its marks begin at its upper end, and at the left margin of the page.
#[derive(Default)]
struct Strip {
    height: f32,
    marks: Vec<Mark>,
    /// Read again when their page is printed: together they may be more than the memory holds.
    pictures: Vec<(PathBuf, Rect)>,
    /// Not the last one on a page: a title stays with what it is about.
    holds: bool,
    /// Only room, which no page begins with.
    is_gap: bool,
}

impl Strip {
    fn move_by(&mut self, dx: f32, dy: f32) {
        self.marks.iter_mut().for_each(|mark| move_by(mark, dx, dy));
        for (_, place) in &mut self.pictures {
            place.x += dx;
            place.y += dy;
        }
    }

    fn put_behind(&mut self, mark: Mark) {
        self.marks.insert(0, mark);
    }
}

#[derive(Clone, Copy)]
struct Style {
    size: f32,
    line_height: f32,
    colour: Colour,
    weight: u16,
    align: Align,
}

fn aligned(align: Align, room: f32, width: f32) -> f32 {
    match align {
        Align::Left => 0.,
        Align::Center => ((room - width) / 2.).max(0.),
        Align::Right => (room - width).max(0.),
    }
}

impl MarkdownPages {
    pub fn new(
        document: Arc<Document>,
        base: Option<PathBuf>,
        name: String,
        text: Arc<TextSystem>,
        svg: SvgRenderer,
    ) -> Self {
        Self {
            ruler: Ruler::new(text),
            document,
            base,
            svg,
            name,
            paper: None,
            strips: Vec::new(),
            starts: Vec::new(),
        }
    }

    fn row(&self, row: &Row, width: f32) -> Vec<Strip> {
        let mut inside = width;
        let mut lefts = Vec::new();
        for frame in &row.frames {
            let left = match frame {
                Frame::Quote(_) => EM * 1.1 + 3.,
                Frame::Item { room, .. } => EM * room,
            };
            lefts.push(left);
            inside -= left;
        }
        let is_quoted = row.frames.iter().any(|frame| matches!(frame, Frame::Quote(None)));
        let style = Style {
            size: EM,
            line_height: LINE_HEIGHT,
            colour: if is_quoted { faint() } else { ink() },
            weight: 400,
            align: row.align,
        };
        let mut strips = self.leaf(&row.leaf, style, inside.max(EM * 4.));
        if strips.is_empty() {
            strips.push(Strip::default());
        }
        for depth in (0..=row.frames.len()).rev() {
            if depth == row.shared && row.gap > 0. {
                let gap = Strip {
                    height: row.gap * EM,
                    is_gap: true,
                    ..Strip::default()
                };
                strips.insert(0, gap);
            }
            if depth == 0 {
                break;
            }
            for strip in &mut strips {
                strip.move_by(lefts[depth - 1], 0.);
            }
            match &row.frames[depth - 1] {
                Frame::Quote(alert) => {
                    let colour = alert.map_or(theme::paper_line(), |alert| theme::on_paper(alert_colour(alert)));
                    for strip in &mut strips {
                        let bar = Rect {
                            x: 0.,
                            y: 0.,
                            w: 3.,
                            h: strip.height,
                        };
                        strip.put_behind(block(bar, colour.into()));
                    }
                }
                Frame::Item {
                    marker: Some(marker),
                    room,
                } => {
                    if let Some(first) = strips.iter_mut().find(|strip| !strip.is_gap) {
                        let marks = self.marker(marker, room * EM);
                        first.marks.extend(marks);
                        first.height = first.height.max(EM * LINE_HEIGHT);
                    }
                }
                Frame::Item { .. } => {}
            }
        }
        strips
    }

    fn marker(&self, marker: &Marker, room: f32) -> Vec<Mark> {
        let middle = EM * LINE_HEIGHT / 2.;
        let square = |right: f32, side: f32| Rect {
            x: right - side,
            y: middle - side / 2.,
            w: side,
            h: side,
        };
        let round = |place: Rect| -> Vec<(f32, f32)> {
            let center = place.center();
            let at = |step: usize| {
                let (sin, cos) = (step as f32 * std::f32::consts::TAU / 24.).sin_cos();
                (center.x + cos * place.w / 2., center.y + sin * place.w / 2.)
            };
            (0..=24).map(at).collect()
        };
        let right = room - EM * 0.6;
        match marker {
            Marker::Bullet(depth) => {
                let place = square(right, EM * 0.34);
                vec![match depth {
                    0 => Mark::Fill {
                        points: round(place),
                        colour: ink(),
                    },
                    1 => Mark::Line {
                        points: round(place),
                        width: 1.,
                        colour: ink(),
                        dash: None,
                    },
                    _ => block(place, ink()),
                }]
            }
            Marker::Number(number) => self.number(*number, right),
            Marker::Footnote(number) => self.number(*number as u64, right),
            Marker::Task(is_done) => {
                let place = square(right, EM * 0.9);
                let at = |x: f32, y: f32| (place.x + place.w * x, place.y + place.h * y);
                let frame = Mark::Line {
                    points: vec![at(0., 0.), at(1., 0.), at(1., 1.), at(0., 1.), at(0., 0.)],
                    width: 1.,
                    colour: ink(),
                    dash: None,
                };
                let check = is_done.then(|| Mark::Line {
                    points: vec![at(0.2, 0.52), at(0.42, 0.75), at(0.8, 0.25)],
                    width: 1.6,
                    colour: ink(),
                    dash: None,
                });
                [frame].into_iter().chain(check).collect()
            }
        }
    }

    fn number(&self, number: u64, right: f32) -> Vec<Mark> {
        let text = format!("{number}.");
        let look = Look::new(face(fonts::text(), EM, 400, false), ink());
        let looks = vec![(text.len(), look)];
        let rows = self.ruler.rows(&Rich { text, looks }, None);
        let place = |row: Line| {
            let left = right - row.width;
            row.placed(left, 0., EM * LINE_HEIGHT)
        };
        rows.into_iter().flat_map(place).collect()
    }

    fn leaf(&self, leaf: &Leaf, style: Style, width: f32) -> Vec<Strip> {
        let plain = |text: &str, size: f32, weight: u16, colour: Colour| {
            let look = Look::new(face(fonts::text(), size, weight, false), colour);
            let rich = Rich {
                text: text.to_owned(),
                looks: vec![(text.len(), look)],
            };
            self.lines(&rich, size * style.line_height, Align::Left, width)
        };
        match leaf {
            Leaf::Text(pieces) => self.pieces(pieces, style, width),
            Leaf::Heading { level, pieces } => {
                let style = Style {
                    size: EM * heading_size(*level),
                    line_height: 1.3,
                    weight: 600,
                    colour: if *level > 5 { faint() } else { ink() },
                    ..style
                };
                let mut strips = self.pieces(pieces, style, width);
                if *level <= 2 {
                    let y = EM * 0.3;
                    strips.push(Strip {
                        height: y + 1.,
                        marks: vec![line((0., y), (width, y), 1., theme::paper_line().into())],
                        ..Strip::default()
                    });
                }
                strips.iter_mut().for_each(|strip| strip.holds = true);
                strips
            }
            Leaf::AlertTitle(alert) => {
                let colour = theme::on_paper(alert_colour(*alert)).into();
                let mut strips = plain(alert_title(*alert), EM, 600, colour);
                strips.iter_mut().for_each(|strip| strip.holds = true);
                strips
            }
            Leaf::Code { code, lines } => self.code(code, lines.clone(), width),
            Leaf::Cells {
                table,
                index,
                cells,
                last,
            } => self.cells(table, *index, cells, *last, style, width),
            Leaf::FrontMatter(text) => {
                let size = EM * 0.82;
                let look = Look::new(face(fonts::MONO, size, 400, false), faint());
                let rich = Rich {
                    text: text.trim_end().to_owned(),
                    looks: vec![(text.trim_end().len(), look)],
                };
                self.lines(&rich, size * 1.4, Align::Left, width)
            }
            Leaf::Rule => vec![Strip {
                height: 2.,
                marks: vec![line((0., 1.), (width, 1.), 1.5, theme::paper_line().into())],
                ..Strip::default()
            }],
            Leaf::Cut => plain(
                tr(
                    "Le texte est très long : l’aperçu s’arrête ici.",
                    "The text is very long: the preview ends here.",
                ),
                EM * 0.9,
                400,
                faint(),
            ),
        }
    }

    fn lines(&self, rich: &Rich, height: f32, align: Align, width: f32) -> Vec<Strip> {
        let rows = self.ruler.rows(rich, Some(width)).into_iter();
        rows.map(|row| {
            let x = aligned(align, width, row.width);
            Strip {
                height,
                marks: row.placed(x, 0., height),
                ..Strip::default()
            }
        })
        .collect()
    }

    fn rich(words: &Words, style: Style) -> Rich {
        let mut looks = Vec::with_capacity(words.looks.len());
        for (length, own) in &words.looks {
            let weight = if own.strong { 700 } else { style.weight };
            let make = |family: &str| Look {
                ground: (own.code || own.key).then(|| theme::paper_ground().into()),
                is_struck: own.strike,
                ..Look::new(
                    face(family, style.size, weight, own.emphasis),
                    if own.link {
                        theme::on_paper(theme::code_link()).into()
                    } else {
                        style.colour
                    },
                )
            };
            // The narrow space at both ends of code is only narrow in the font of the text.
            let end = CODE_END.len();
            if own.code && *length > 2 * end {
                looks.push((end, make(fonts::text())));
                looks.push((length - 2 * end, make(fonts::MONO)));
                looks.push((end, make(fonts::text())));
            } else {
                looks.push((*length, make(fonts::text())));
            }
        }
        Rich {
            text: words.text.clone(),
            looks,
        }
    }

    fn pieces(&self, pieces: &[Piece], style: Style, width: f32) -> Vec<Strip> {
        let height = style.size * style.line_height;
        if let [Piece::Words(words)] = pieces {
            return self.lines(&Self::rich(words, style), height, style.align, width);
        }
        // Side by side as long as there is room.
        let gap = style.size * 0.4;
        let mut strips = Vec::new();
        let (mut held, mut used): (Vec<(Strip, f32)>, f32) = (Vec::new(), 0.);
        let mut flush = |held: &mut Vec<(Strip, f32)>, used: &mut f32| {
            let high = held.iter().map(|(strip, _)| strip.height).fold(0., f32::max);
            let mut all = Strip {
                height: high + if strips.is_empty() { 0. } else { gap },
                ..Strip::default()
            };
            let above = all.height - high;
            let mut x = aligned(style.align, width, *used);
            for (mut strip, wide) in held.drain(..) {
                strip.move_by(x, above + (high - strip.height) / 2.);
                all.marks.append(&mut strip.marks);
                all.pictures.append(&mut strip.pictures);
                x += wide + gap;
            }
            *used = 0.;
            if all.height > 0. {
                strips.push(all);
            }
        };
        for piece in pieces {
            let parts: Vec<(Strip, f32)> = match piece {
                Piece::Words(words) if words.is_blank() => continue,
                Piece::Words(words) => {
                    let rows = self.ruler.rows(&Self::rich(words, style), Some(width));
                    let place = |row: Line| {
                        let wide = row.width;
                        let strip = Strip {
                            height,
                            marks: row.placed(0., 0., height),
                            ..Strip::default()
                        };
                        (strip, wide)
                    };
                    rows.into_iter().map(place).collect()
                }
                Piece::Picture(picture) => vec![self.picture(picture, style, width)],
            };
            // Several rows of words stand alone.
            let is_alone = parts.len() > 1;
            for (strip, wide) in parts {
                if !held.is_empty() && (is_alone || used + gap + wide > width) {
                    flush(&mut held, &mut used);
                }
                used += wide + if held.is_empty() { 0. } else { gap };
                held.push((strip, wide));
            }
            if is_alone {
                flush(&mut held, &mut used);
            }
        }
        if !held.is_empty() {
            flush(&mut held, &mut used);
        }
        strips
    }

    fn load(&self, path: &std::path::Path) -> Option<pictures::Loaded> {
        catch_unwind(AssertUnwindSafe(|| pictures::load(path, self.svg.clone())))
            .ok()
            .flatten()
    }

    fn picture(&self, own: &Picture, style: Style, width: f32) -> (Strip, f32) {
        let path = match Address::new(&own.address, self.base.as_deref()) {
            Address::File(path) if self.base.is_some() || path.is_absolute() => Some(path),
            _ => None,
        };
        let found = path.and_then(|path| Some((self.load(&path)?, path)));
        let Some((loaded, path)) = found else {
            let alt = own.alt.trim();
            let text = format!("[{}]", if alt.is_empty() { &own.address } else { alt });
            let look = Look::new(face(fonts::text(), style.size * 0.9, 400, true), faint());
            let looks = vec![(text.len(), look)];
            let row = self.ruler.rows(&Rich { text, looks }, Some(width)).into_iter().next();
            let height = style.size * style.line_height;
            let wide = row.as_ref().map_or(0., |row| row.width);
            let marks = row.map_or_else(Vec::new, |row| row.placed(0., 0., height));
            let strip = Strip {
                height,
                marks,
                ..Strip::default()
            };
            return (strip, wide);
        };
        let tallest = self.paper.map_or(f32::MAX, |paper| body(paper).h * 0.95);
        let mut wide = own.width.unwrap_or(loaded.width).min(width);
        let mut high = wide * loaded.height / loaded.width;
        if high > tallest {
            (wide, high) = (wide * tallest / high, tallest);
        }
        let place = Rect {
            x: 0.,
            y: 0.,
            w: wide,
            h: high,
        };
        let strip = Strip {
            height: high,
            pictures: vec![(path, place)],
            ..Strip::default()
        };
        (strip, wide)
    }

    fn code(&self, code: &Code, lines: std::ops::Range<usize>, width: f32) -> Vec<Strip> {
        code.colour();
        let size = EM * CODE_SIZE;
        let own = face(fonts::MONO, size, 400, false);
        let ground: Colour = theme::paper_ground().into();
        let (is_first, is_last) = (lines.start == 0, lines.end == code.lines.len());
        let mut strips = Vec::new();
        for index in lines {
            let text = &code.lines[index];
            let mut looks = Vec::new();
            let mut at = 0;
            let mut add = |length: usize, colour: Colour| {
                if length > 0 || text.is_empty() {
                    looks.push((length, Look::new(own.clone(), colour)));
                }
            };
            let spans = code.colours().and_then(|colours| colours.get(index));
            for span in spans.into_iter().flatten() {
                if span.range.start < at || text.get(span.range.clone()).is_none() {
                    continue;
                }
                add(span.range.start - at, ink());
                add(span.range.len(), theme::on_paper(colour_of(span.kind).into()).into());
                at = span.range.end;
            }
            add(text.len() - at, ink());
            let rich = Rich {
                text: text.clone(),
                looks,
            };
            strips.extend(self.lines(&rich, size * 1.4, Align::Left, width - 2. * EM * 0.8));
        }
        let air = |strips: &[Strip]| Strip {
            height: if strips.is_empty() { 0. } else { EM * 0.5 },
            ..Strip::default()
        };
        if is_first {
            let above = Strip {
                holds: true,
                ..air(&strips)
            };
            strips.insert(0, above);
        }
        if is_last {
            if let Some(last) = strips.last_mut() {
                last.holds = true;
            }
            strips.push(air(&strips));
        }
        for strip in &mut strips {
            strip.move_by(EM * 0.8, 0.);
            // A little over the next one, so that no white line is between them.
            let behind = Rect {
                x: 0.,
                y: 0.,
                w: width,
                h: strip.height + 0.3,
            };
            strip.put_behind(block(behind, ground));
        }
        strips
    }

    fn cells(
        &self,
        table: &Table,
        index: usize,
        cells: &[Words],
        is_last: bool,
        style: Style,
        width: f32,
    ) -> Vec<Strip> {
        let is_head = index == 0;
        let widths = columns(&table.widths, cells.len(), width);
        let whole: f32 = widths.iter().sum();
        let left = aligned(style.align, width, whole);
        let height = EM * 1.4;
        let padding = CELL_PADDING * EM;
        let rows: Vec<Vec<Strip>> = cells
            .iter()
            .zip(&widths)
            .enumerate()
            .map(|(column, (words, width))| {
                let style = Style {
                    weight: if is_head { 600 } else { style.weight },
                    ..style
                };
                let align = table.aligns.get(column).copied().unwrap_or_default();
                self.lines(&Self::rich(words, style), height, align, (width - 2. * padding).max(EM))
            })
            .collect();
        let count = rows.iter().map(Vec::len).max().unwrap_or(0).max(1);
        let edge: Colour = theme::paper_line().into();
        let air = EM * 0.3;
        let mut rows: Vec<_> = rows.into_iter().map(Vec::into_iter).collect();
        (0..count)
            .map(|index| {
                let (is_first, ends) = (index == 0, index + 1 == count);
                let above = if is_first { air } else { 0. };
                let mut strip = Strip {
                    height: above + height + if ends { air } else { 0. },
                    // The head stays with the first row, and rows of a few lines stay whole.
                    holds: is_head || !ends && count < 8,
                    ..Strip::default()
                };
                let bottom = strip.height;
                if is_head {
                    let behind = Rect {
                        x: left,
                        y: 0.,
                        w: whole,
                        h: bottom + 0.3,
                    };
                    strip.marks.push(block(behind, theme::paper_ground().into()));
                }
                let mut x = left;
                strip.marks.push(line((x, 0.), (x, bottom), 1., edge));
                for (cell, width) in rows.iter_mut().zip(&widths) {
                    if let Some(mut part) = cell.next() {
                        part.move_by(x + padding, above);
                        strip.marks.append(&mut part.marks);
                    }
                    x += width;
                    strip.marks.push(line((x, 0.), (x, bottom), 1., edge));
                }
                // Also when the row above has the same line: that one may be on the page before.
                if is_first {
                    strip.marks.push(line((left, 0.), (x, 0.), 1., edge));
                }
                if ends {
                    strip.marks.push(line((left, bottom), (x, bottom), 1., edge));
                }
                strip.holds &= !(is_last && ends);
                strip
            })
            .collect()
    }
}

/// How wide the columns are. When there is no room for all, the long ones give way.
fn columns(wanted: &[f32], count: usize, room: f32) -> Vec<f32> {
    let mut widths: Vec<f32> = (0..count)
        .map(|column| wanted.get(column).unwrap_or(&1.) * EM)
        .collect();
    let has_long = widths.iter().any(|width| *width > SHORT_COLUMN * EM);
    let over = widths.iter().sum::<f32>() - room;
    if over > 0. {
        let weight = |width: f32| {
            let is_short = has_long && width <= SHORT_COLUMN * EM;
            width * if is_short { 0.05 } else { 1. }
        };
        let all: f32 = widths.iter().map(|width| weight(*width)).sum();
        for width in &mut widths {
            *width = (*width - over * weight(*width) / all).max(EM * 2.5);
        }
        // Too many columns for any paper: all of them smaller.
        let share = (room / widths.iter().sum::<f32>()).min(1.);
        widths.iter_mut().for_each(|width| *width *= share);
    }
    widths
}

impl Pages for MarkdownPages {
    fn count(&mut self, paper: Paper, stop: &dyn Fn() -> bool) -> usize {
        self.paper = Some(paper);
        let body = body(paper);
        let document = self.document.clone();
        self.strips.clear();
        for row in &document.rows {
            if stop() {
                return 0;
            }
            let strips = self.row(row, body.w);
            self.strips.extend(strips);
        }
        self.starts = pages(&self.strips, body.h);
        self.starts.len()
    }

    fn sheet(&mut self, index: usize) -> Option<Sheet> {
        let paper = self.paper?;
        let body = body(paper);
        let from = *self.starts.get(index)?;
        let to = self.starts.get(index + 1).copied().unwrap_or(self.strips.len());
        let mut sheet = Sheet {
            width: paper.width,
            height: paper.height,
            marks: Vec::new(),
        };
        let mut top = body.y;
        for strip in &self.strips[from..to] {
            if strip.is_gap && top == body.y {
                continue;
            }
            let mut marks = strip.marks.clone();
            for (path, place) in &strip.pictures {
                marks.extend(self.load(path).map(|loaded| picture(&loaded, *place, *place)));
            }
            marks.iter_mut().for_each(|mark| move_by(mark, body.x, top));
            sheet.marks.append(&mut marks);
            top += strip.height;
        }
        sheet
            .marks
            .extend(foot(&self.ruler, paper, &self.name, index, self.starts.len()));
        Some(sheet)
    }
}

/// The first strip of each page.
fn pages(strips: &[Strip], room: f32) -> Vec<usize> {
    let mut starts = vec![0];
    let mut used = 0.;
    let mut index = 0;
    while index < strips.len() {
        if strips[index].is_gap && used == 0. {
            index += 1;
            continue;
        }
        // With those it does not want to leave.
        let mut end = index + 1;
        while end < strips.len() && (strips[end - 1].holds || strips[end - 1].is_gap) {
            end += 1;
        }
        let high: f32 = strips[index..end].iter().map(|strip| strip.height).sum();
        // Together they need more than a page: each for itself.
        let (end, high) = if high > room * 0.6 {
            (index + 1, strips[index].height)
        } else {
            (end, high)
        };
        if used > 0. && used + high > room {
            starts.push(index);
            used = 0.;
            continue;
        }
        used += high;
        index = end;
    }
    starts
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    fn strip(height: f32, holds: bool, is_gap: bool) -> Strip {
        Strip {
            height,
            holds,
            is_gap,
            ..Strip::default()
        }
    }

    #[test]
    fn a_title_goes_with_what_follows() {
        let mut strips: Vec<_> = (0..9).map(|_| strip(10., false, false)).collect();
        strips.push(strip(5., false, true));
        strips.push(strip(8., true, false));
        strips.push(strip(10., false, false));
        assert_eq!(pages(&strips, 105.), [0, 9]);
        // One that is higher than the page still comes on one.
        assert_eq!(
            pages(&[strip(10., false, false), strip(300., false, false)], 100.),
            [0, 1]
        );
        assert_eq!(pages(&[], 100.), [0]);
    }

    #[test]
    fn columns_fit_the_paper() {
        assert_eq!(columns(&[5., 5.], 2, 600.), [5. * EM, 5. * EM]);
        for widths in [&[5., 80.][..], &[40.; 30], &[80., 90., 4.]] {
            let sum: f32 = columns(widths, widths.len(), 600.).iter().sum();
            assert!(sum <= 600.5, "{sum}");
        }
    }
}
