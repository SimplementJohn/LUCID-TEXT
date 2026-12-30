//! Breaks paragraphs into lines, and puts blocks one below the other. Which page they are on is for `flow.rs`.

use std::sync::Arc;

use gpui_kit::{SharedString, TextSystem};

use super::measure::{Height, Measure};
use super::model::{
    Across, Align, Block, Break, Colour, Count, Dash, Document, Drawing, Edge, Format, From, Inline, Leading, LinkId,
    LookId, Paragraph, Part, Place, Stop, Suffix, Wrap,
};
use super::page::{Beside, Item, Lead, Strip, Text};
use super::read::{heading_mark, is_east};
use crate::route::{P, Rect};

/// Boxes in boxes.
const DEEPEST: usize = 16;
/// What a program that knows no number uses between paragraphs.
const AUTO: f32 = 14. * 96. / 72.;
/// Text is not squeezed into less, beside a picture.
const LEAST_ROOM: f32 = 48.;
/// Rounding must not break a line.
const SLACK: f32 = 0.05;

/// Something that the text goes around, with the space it leaves. From the corner of the column.
#[derive(Clone, Copy, Debug)]
pub struct Float {
    pub place: Rect,
    /// Nothing beside it.
    pub is_alone: bool,
}

pub struct Layout<'a> {
    pub document: &'a Document,
    pub measure: Measure,
    /// What the fields for them show now.
    pub page: String,
    pub pages: String,
    pub section_pages: String,
    pub depth: usize,
    /// Of one table.
    pub most_rows: usize,
}

#[derive(Clone, Debug)]
enum Kind {
    /// A part of the text of the paragraph.
    Word(usize, usize),
    Space(usize, usize),
    /// Letters that are not in it.
    Own(Arc<str>),
    /// The number of a list. It hangs to the left of its place by a share of its width.
    Marker(Arc<str>, f32),
    Tab,
    Jump(Stop),
    Drawing(Arc<Drawing>),
    Beside(Arc<Drawing>),
    Break(Break),
    Mark(Arc<str>),
    Note(usize, Arc<str>),
}

#[derive(Clone, Debug)]
struct Unit {
    kind: Kind,
    look: LookId,
    link: Option<LinkId>,
    width: f32,
    /// The line may end after it.
    ends: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Ended {
    /// There was no more room.
    Full,
    Break(Break),
    Last,
}

/// Units from `from` to `to`, of which those from `shown` on are only the space at its end.
struct Line {
    from: usize,
    to: usize,
    shown: usize,
    /// Where the last letter ends.
    end: f32,
    /// How wide each tab is.
    tabs: Vec<(usize, f32, Option<char>)>,
    ended: Ended,
}

/// The lines of one paragraph, which are asked for one after the other.
pub struct Lines<'p> {
    paragraph: &'p Paragraph,
    units: Vec<Unit>,
    pub at: usize,
    pub is_first: bool,
    /// The one above has the same edges: they are around both.
    pub joins_above: bool,
    pub joins_below: bool,
    /// Space before the next paragraph that has the ground of this one.
    pub joined_space: f32,
    ground: Option<Colour>,
    /// Some of it is written from right to left.
    is_turned: bool,
}

impl<'p> Lines<'p> {
    pub fn format(&self) -> &'p Format {
        &self.paragraph.format
    }

    pub fn is_done(&self) -> bool {
        self.at >= self.units.len() && !self.is_first
    }

    pub fn anchored(&self) -> impl Iterator<Item = (Arc<Drawing>, Option<LinkId>)> {
        self.units.iter().filter_map(|unit| match &unit.kind {
            Kind::Beside(drawing) => Some((drawing.clone(), unit.link)),
            _ => None,
        })
    }
}

/// Whether both are drawn as one box.
pub fn is_joined(a: &Format, b: &Format) -> bool {
    let has_box = a.ground.is_some() || a.edges != super::model::Edges::default();
    has_box && a.edges == b.edges && a.ground == b.ground && a.left == b.left && a.right == b.right
}

/// Between two paragraphs, or a paragraph and something else.
pub fn space(above: Option<&Format>, below: Option<&Format>) -> f32 {
    let is_same = matches!((above, below), (Some(a), Some(b)) if a.style == b.style);
    let after = above.map_or(0., |format| match (format.auto_after, format.contextual && is_same) {
        (_, true) => 0.,
        (true, _) => AUTO,
        _ => format.after,
    });
    let before = below.map_or(0., |format| match (format.auto_before, format.contextual && is_same) {
        (_, true) => 0.,
        (true, _) => AUTO,
        _ => format.before,
    });
    let is_auto = above.is_some_and(|format| format.auto_after) || below.is_some_and(|format| format.auto_before);
    if is_auto { after.max(before) } else { after + before }
}

/// A space that is there, with its width.
fn shown(edge: Option<Edge>) -> Option<Edge> {
    edge.filter(|edge| edge.width > 0.)
}

fn edge_room(edge: Option<Edge>) -> f32 {
    shown(edge).map_or(0., |edge| edge.width + edge.space)
}

/// Where a line of this height has room: its top, its left, its right.
fn room(floats: &[Float], mut y: f32, height: f32, left: f32, right: f32) -> (f32, f32, f32) {
    for _ in 0..100 {
        let (mut from, mut to) = (left, right);
        let mut next = f32::MAX;
        for float in floats {
            let place = float.place;
            if place.y >= y + height || place.bottom() <= y || place.x >= right || place.right() <= left {
                continue;
            }
            next = next.min(place.bottom());
            if float.is_alone {
                to = from;
            } else if place.x - from > to - place.right() {
                // The larger side.
                to = to.min(place.x);
            } else {
                from = from.max(place.right());
            }
        }
        if to - from >= LEAST_ROOM.min(right - left) || next == f32::MAX {
            return (y, from, to.max(from));
        }
        y = next + 0.01;
    }
    (y, left, right)
}

fn is_from_right(letter: char) -> bool {
    matches!(letter, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefe}')
}

/// Marks that do not begin a line in Chinese and Japanese.
fn stays(letter: char) -> bool {
    "、。，．・：；？！）］｝〉》」』】〕ー々ぁぃぅぇぉっゃゅょァィゥェォッャュョ)]},.!?;:%".contains(letter)
}

impl<'a> Layout<'a> {
    pub fn new(document: &'a Document, text: Arc<TextSystem>) -> Self {
        let pages = document.pages.max(1).to_string();
        Self {
            document,
            measure: Measure::new(text),
            page: "1".to_owned(),
            section_pages: pages.clone(),
            pages,
            depth: 0,
            most_rows: usize::MAX,
        }
    }

    fn width(&mut self, look: LookId, text: &str) -> f32 {
        self.measure.width(self.document, look, text)
    }

    /// `ground`: what is behind the paragraph.
    pub fn lines<'p>(&mut self, paragraph: &'p Paragraph, ground: Option<Colour>) -> Lines<'p> {
        let mut units = Vec::new();
        if let Some(marker) = &paragraph.marker {
            let hangs = match marker.align {
                Align::Right => 1.,
                Align::Center => 0.5,
                _ => 0.,
            };
            let width = self.width(marker.look, &marker.text);
            let plain = |kind, width| Unit {
                kind,
                look: marker.look,
                link: None,
                width,
                ends: false,
            };
            if !marker.text.is_empty() {
                units.push(plain(
                    Kind::Marker(marker.text.clone(), width * hangs),
                    width * (1. - hangs),
                ));
            }
            match marker.suffix {
                Suffix::Tab => units.push(plain(Kind::Tab, 0.)),
                Suffix::Space => {
                    let width = self.width(marker.look, " ");
                    units.push(plain(Kind::Own(" ".into()), width));
                }
                Suffix::Nothing => {}
            }
        }
        for inline in &paragraph.inlines {
            let (kind, look, link) = match inline {
                Inline::Text { from, to, look, link } => {
                    self.words(paragraph, (*from as usize, *to as usize), *look, *link, &mut units);
                    continue;
                }
                Inline::Tab(look, link) => (Kind::Tab, *look, *link),
                Inline::Jump(stop, look) => (Kind::Jump(*stop), *look, None),
                Inline::Break(kind) => (Kind::Break(*kind), paragraph.look, None),
                Inline::Count(count, look, link) => {
                    let text = match count {
                        Count::Page => &self.page,
                        Count::Pages => &self.pages,
                        Count::SectionPages => &self.section_pages,
                    };
                    (Kind::Own(text.as_str().into()), *look, *link)
                }
                Inline::Note(index, look) => {
                    let text = self.document.notes[*index].text.as_str().into();
                    (Kind::Note(*index, text), *look, None)
                }
                Inline::Drawing(drawing, link) => {
                    // The text may end before a picture.
                    if let Some(unit) = units.last_mut() {
                        unit.ends = true;
                    }
                    (Kind::Drawing(drawing.clone()), paragraph.look, *link)
                }
                Inline::Anchored(drawing, link) => (Kind::Beside(drawing.clone()), paragraph.look, *link),
                Inline::Mark(name) => (Kind::Mark(name.clone()), paragraph.look, None),
            };
            let width = match &kind {
                Kind::Own(text) | Kind::Note(_, text) => self.width(look, text),
                Kind::Drawing(drawing) => drawing.width,
                _ => 0.,
            };
            let ends = matches!(kind, Kind::Tab | Kind::Jump(_) | Kind::Drawing(_));
            units.push(Unit {
                kind,
                look,
                link,
                width,
                ends,
            });
        }
        if let Some(heading) = paragraph.heading {
            let kind = Kind::Mark(heading_mark(heading));
            let mark = Unit {
                kind,
                look: paragraph.look,
                link: None,
                width: 0.,
                ends: false,
            };
            units.insert(0, mark);
        }
        Lines {
            paragraph,
            units,
            at: 0,
            is_first: true,
            joins_above: false,
            joins_below: false,
            joined_space: 0.,
            ground: paragraph.format.ground.or(ground),
            is_turned: paragraph.format.from_right || paragraph.text.chars().any(is_from_right),
        }
    }

    fn words(
        &mut self,
        paragraph: &Paragraph,
        (from, to): (usize, usize),
        look: LookId,
        link: Option<LinkId>,
        units: &mut Vec<Unit>,
    ) {
        let text = &paragraph.text[from..to];
        let mut letters = text.char_indices().peekable();
        let mut start = 0;
        while let Some((at, letter)) = letters.next() {
            let next = letters.peek().map(|(_, letter)| *letter);
            let end = at + letter.len_utf8();
            let is_space = letter == ' ';
            let ends = match letter {
                ' ' => next != Some(' '),
                '-' | '\u{2013}' | '\u{2014}' | '\u{200b}' | '\u{2010}' => {
                    // `-1` and `--` stay whole.
                    at > start && next.is_none_or(|next| next != '-' && next != ' ')
                }
                _ => {
                    let is_wide = is_east(letter) || next.is_some_and(is_east);
                    is_wide && next.is_none_or(|next| !stays(next)) && !"（「『【〈《［｛".contains(letter)
                }
            };
            let is_cut = ends || next.is_none() || (is_space != (next == Some(' ')));
            if !is_cut {
                continue;
            }
            let word = &text[start..end];
            let place = (from + start, from + end);
            units.push(Unit {
                kind: if is_space {
                    Kind::Space(place.0, place.1)
                } else {
                    Kind::Word(place.0, place.1)
                },
                look,
                link,
                width: self.width(look, word),
                ends: is_space || ends,
            });
            start = end;
        }
    }

    /// The next line, below `y` of the paragraph, in a column of this width. `None`: there are no more.
    pub fn next_line(&mut self, lines: &mut Lines, y: f32, column: f32, floats: &[Float]) -> Option<Strip> {
        if lines.is_done() {
            return None;
        }
        let format = &lines.paragraph.format;
        let first = if lines.is_first { format.first } else { 0. };
        let (mut left, mut right) = (format.left + first, column - format.right);
        if format.from_right {
            (left, right) = (format.right, column - format.left - first);
        }
        // A box around it needs its own room.
        let edges = &format.edges;
        let above = if lines.is_first && !lines.joins_above {
            edge_room(edges.top)
        } else if lines.is_first {
            edge_room(edges.across)
        } else {
            0.
        };
        if right - left < 8. {
            right = left + 8.;
        }
        let guess = self.measure.height(self.document, lines.paragraph.look);
        let (top, left, right) = if floats.is_empty() {
            (y, left, right)
        } else {
            room(floats, y + above, guess.above + guess.below, left, right)
        };
        let top = if floats.is_empty() { top } else { top - above };
        let line = self.cut(lines, left, right, column);
        let is_last = line.to >= lines.units.len();
        let mut strip = self.set(lines, &line, left, right, above);
        strip.top = top;
        if is_last {
            if lines.joins_below {
                strip.height += lines.joined_space;
            } else {
                strip.height += edge_room(edges.bottom);
            }
        }
        add_box(lines, &mut strip, column, is_last);
        lines.at = line.to;
        lines.is_first = false;
        Some(strip)
    }

    /// Where the line ends that begins at `lines.at`.
    fn cut(&mut self, lines: &mut Lines, left: f32, right: f32, column: f32) -> Line {
        let from = lines.at;
        let (mut x, mut end, mut shown) = (left, left, from);
        let mut limit = right;
        // The last place where it may end: the next unit, the end of its letters, and the units that are seen.
        let mut last: Option<(usize, f32, usize)> = None;
        let mut tabs = Vec::new();
        let mut at = from;
        while at < lines.units.len() {
            let unit = &lines.units[at];
            match &unit.kind {
                Kind::Break(kind) => {
                    return Line {
                        from,
                        to: at + 1,
                        shown,
                        end,
                        tabs,
                        ended: Ended::Break(*kind),
                    };
                }
                Kind::Tab | Kind::Jump(_) => {
                    let (width, stop, leader) = self.tab(lines, at, x, column);
                    limit = limit.max(stop.min(column + 200.));
                    if x + width > limit + SLACK && at > from {
                        break;
                    }
                    tabs.push((at, width, leader));
                    x += width;
                    end = x;
                    shown = at + 1;
                }
                Kind::Space(..) => {
                    x += unit.width;
                }
                Kind::Mark(_) | Kind::Beside(_) => {}
                _ => {
                    let width = unit.width;
                    if x + width > limit + SLACK {
                        // The marks and the empty things before it do not make a line.
                        if last.is_some() || end > left + SLACK {
                            break;
                        }
                        if self.part(lines, at, limit - x) {
                            continue;
                        }
                    }
                    x += width;
                    end = x;
                    shown = at + 1;
                }
            }
            at += 1;
            if lines.units[at - 1].ends {
                last = Some((at, end, shown));
            }
        }
        if at >= lines.units.len() {
            return Line {
                from,
                to: at,
                shown,
                end,
                tabs,
                ended: Ended::Last,
            };
        }
        let (to, end, shown) = match last {
            Some(last) => last,
            None => {
                // One word made of several looks.
                self.part(lines, at, limit - x);
                let more = lines.units[at].width;
                if x + more <= limit + SLACK {
                    (at + 1, x + more, at + 1)
                } else {
                    (at.max(from + 1), end, shown)
                }
            }
        };
        tabs.retain(|(index, ..)| *index < to);
        Line {
            from,
            to,
            shown,
            end,
            tabs,
            ended: Ended::Full,
        }
    }

    /// A word that is wider than a line becomes two. `false`: it stays, there is nothing to cut.
    fn part(&mut self, lines: &mut Lines, at: usize, width: f32) -> bool {
        let unit = lines.units[at].clone();
        let Kind::Word(from, to) = unit.kind else { return false };
        let text = &lines.paragraph.text[from..to];
        let mut used = 0.;
        let mut end = 0;
        for (index, letter) in text.char_indices() {
            let next = index + letter.len_utf8();
            used += self.width(unit.look, &text[index..next]);
            // At least one letter, or there would be no end.
            if used > width && end > 0 {
                break;
            }
            end = next;
        }
        if end >= text.len() {
            return false;
        }
        let first = self.width(unit.look, &text[..end]);
        // Not measured again: a text without spaces may be very long.
        let second = (unit.width - first).max(0.);
        lines.units[at] = Unit {
            kind: Kind::Word(from, from + end),
            width: first,
            ends: true,
            ..unit.clone()
        };
        let rest = Unit {
            kind: Kind::Word(from + end, to),
            width: second,
            ..unit
        };
        lines.units.insert(at + 1, rest);
        true
    }

    /// The width of a tab at `x`, where it leads, and what fills it.
    fn tab(&mut self, lines: &Lines, at: usize, x: f32, column: f32) -> (f32, f32, Option<char>) {
        let format = &lines.paragraph.format;
        let (stop, place, leader) = match lines.units[at].kind {
            Kind::Jump(stop) => {
                let place = match stop {
                    Stop::Center => column / 2.,
                    Stop::Right => column,
                    _ => 0.,
                };
                (stop, place, None)
            }
            _ => {
                let own = format
                    .tabs
                    .iter()
                    .find(|tab| tab.at > x + SLACK && tab.stop != Stop::Bar)
                    .map(|tab| (tab.stop, tab.at, tab.leader));
                // The place where the other lines begin is one as well.
                let hangs = (format.first < 0. && x < format.left - SLACK).then_some((Stop::Left, format.left, None));
                match (own, hangs) {
                    (Some(own), Some(hangs)) if hangs.1 < own.1 => hangs,
                    (Some(own), _) => own,
                    (None, Some(hangs)) => hangs,
                    (None, None) => {
                        let tab = self.document.tab;
                        (Stop::Left, ((x + SLACK) / tab).floor() * tab + tab, None)
                    }
                }
            }
        };
        let following = if stop == Stop::Left {
            0.
        } else {
            self.following(lines, at + 1, stop)
        };
        let width = place
            - x
            - if stop == Stop::Center {
                following / 2.
            } else {
                following
            };
        (width.max(0.), place, leader)
    }

    /// Of what comes after a tab, up to the next one. For a number only up to its point.
    fn following(&mut self, lines: &Lines, from: usize, stop: Stop) -> f32 {
        let mut width = 0.;
        for unit in &lines.units[from..] {
            match &unit.kind {
                Kind::Tab | Kind::Jump(_) | Kind::Break(_) => break,
                Kind::Word(from, to) if stop == Stop::Decimal => {
                    let text = &lines.paragraph.text[*from..*to];
                    if let Some(point) = text.find(['.', ',']) {
                        return width + self.width(unit.look, &text[..point]);
                    }
                    width += unit.width;
                }
                _ => width += unit.width,
            }
        }
        width
    }

    /// How high the units of a line are, above and below the line the letters stand on.
    fn high(&mut self, lines: &Lines, line: &Line, leading: Leading) -> (Height, f32) {
        let (mut text, mut last) = (Height::default(), None);
        let mut drawn = 0_f32;
        let mut is_empty = true;
        for unit in &lines.units[line.from..line.to] {
            match &unit.kind {
                Kind::Mark(_) | Kind::Beside(_) | Kind::Break(_) => continue,
                Kind::Drawing(drawing) => {
                    drawn = drawn.max(drawing.height);
                    // The end of the paragraph stands beside it.
                    if drawing.height > 0. {
                        is_empty = false;
                    }
                    continue;
                }
                _ => {}
            }
            is_empty = false;
            if last == Some(unit.look) {
                continue;
            }
            last = Some(unit.look);
            let own = self.measure.height(self.document, unit.look);
            text.above = text.above.max(own.above);
            text.below = text.below.max(own.below);
        }
        if is_empty || (last.is_none() && drawn > 0.) {
            let own = self.measure.height(self.document, lines.paragraph.look);
            if is_empty {
                text = own;
            } else {
                text.below = own.below;
            }
        }
        let natural = text.above.max(drawn) + text.below;
        match leading {
            Leading::Times(times) => {
                let more = (text.above + text.below) * (times - 1.);
                // Less than one line takes from above, more goes below.
                let above = (text.above.max(drawn) + more.min(0.)).max(1.);
                let height = Height {
                    above,
                    below: text.below + more.max(0.),
                };
                (height, above)
            }
            Leading::AtLeast(least) => {
                let above = text.above.max(drawn) + (least - natural).max(0.);
                let height = Height {
                    above,
                    below: text.below,
                };
                (height, above)
            }
            Leading::Exactly(height) => {
                let above = height - text.below;
                let height = Height {
                    above,
                    below: text.below,
                };
                (height, above)
            }
        }
    }

    /// Gives the units of a line their places.
    fn set(&mut self, lines: &Lines, line: &Line, left: f32, right: f32, above: f32) -> Strip {
        let format = &lines.paragraph.format;
        let (height, base) = self.high(lines, line, format.leading);
        let base = base + above;
        let mut strip = Strip {
            height: above + height.above + height.below,
            after: match line.ended {
                Ended::Break(kind) if kind != Break::Line => Some(kind),
                _ => None,
            },
            ..Strip::default()
        };
        let free = right - line.end;
        let last_tab = line.tabs.last().map_or(line.from, |(index, ..)| index + 1);
        let spaces = lines.units[last_tab.min(line.shown)..line.shown]
            .iter()
            .filter(|unit| matches!(unit.kind, Kind::Space(..)))
            .count();
        let is_justified = format.align == Align::Justify && line.ended == Ended::Full && spaces > 0 && free > 0.;
        let more = if is_justified { free / spaces as f32 } else { 0. };
        let x = left
            + match format.align {
                Align::Center => (free / 2.).max(0.),
                Align::Right => free.max(0.),
                Align::Justify if format.from_right && !is_justified => free.max(0.),
                _ => 0.,
            };
        let mut set = Set {
            x,
            base,
            top: above,
            bottom: strip.height,
            ground: lines.ground,
            lead: if lines.is_first { Lead::Line } else { Lead::Nothing },
            piece: None,
        };
        let begins_new = line.from > 0 && matches!(lines.units[line.from - 1].kind, Kind::Break(_));
        if begins_new {
            set.lead = Lead::Line;
        }
        for index in order(lines, line) {
            let unit = &lines.units[index];
            match &unit.kind {
                Kind::Word(from, to) => {
                    self.piece(&mut set, &mut strip, lines, unit, (*from, *to), unit.width);
                }
                Kind::Space(from, to) => {
                    let is_wide = index >= last_tab && index < line.shown;
                    let width = unit.width + if is_wide { more } else { 0. };
                    self.piece(&mut set, &mut strip, lines, unit, (*from, *to), width);
                    if more > 0. {
                        self.finish(&mut set, &mut strip, lines);
                    }
                }
                Kind::Own(text) => self.own(&mut set, &mut strip, lines, unit, text, 0.),
                Kind::Marker(text, hangs) => self.own(&mut set, &mut strip, lines, unit, text, *hangs),
                Kind::Note(note, text) => {
                    let link = self.document.links.len() + *note;
                    let unit = Unit {
                        link: Some(link as LinkId),
                        ..unit.clone()
                    };
                    self.own(&mut set, &mut strip, lines, &unit, text, 0.);
                    strip.notes.push(*note);
                }
                Kind::Tab | Kind::Jump(_) => {
                    self.finish(&mut set, &mut strip, lines);
                    let known = line.tabs.iter().find(|(tab, ..)| *tab == index);
                    let (width, leader) = known.map_or((0., None), |(_, width, leader)| (*width, *leader));
                    self.fill(&mut set, &mut strip, unit, width, leader);
                    set.x += width;
                    set.lead = Lead::Tab;
                }
                Kind::Drawing(drawing) => {
                    self.finish(&mut set, &mut strip, lines);
                    let at = P::new(set.x, base - drawing.height);
                    let width = if drawing.width >= Drawing::AS_THE_TEXT {
                        right - left
                    } else {
                        drawing.width
                    };
                    let items = self.drawing(drawing, unit.link, at, width);
                    strip.items.extend(items);
                    set.x += width;
                }
                Kind::Beside(drawing) => strip.beside.push(Beside {
                    drawing: drawing.clone(),
                    link: unit.link,
                    at: P::new(set.x, above),
                }),
                Kind::Mark(name) => strip.marks.push(name.clone()),
                Kind::Break(_) => {}
            }
        }
        self.finish(&mut set, &mut strip, lines);
        strip
    }

    /// Letters of the paragraph: they go on the piece before them if they look the same.
    fn piece(
        &mut self,
        set: &mut Set,
        strip: &mut Strip,
        lines: &Lines,
        unit: &Unit,
        part: (usize, usize),
        width: f32,
    ) {
        match &mut set.piece {
            Some(piece) if piece.look == unit.look && piece.link == unit.link && piece.part.1 == part.0 => {
                piece.part.1 = part.1;
                piece.width += width;
            }
            _ => {
                self.finish(set, strip, lines);
                set.piece = Some(Piece {
                    part,
                    look: unit.look,
                    link: unit.link,
                    x: set.x,
                    width,
                });
            }
        }
        set.x += width;
    }

    fn finish(&mut self, set: &mut Set, strip: &mut Strip, lines: &Lines) {
        if let Some(piece) = set.piece.take() {
            let text = lines.paragraph.text[piece.part.0..piece.part.1].to_owned();
            self.add(set, strip, text.into(), piece.look, piece.link, (piece.x, piece.width));
        }
    }

    fn own(&mut self, set: &mut Set, strip: &mut Strip, lines: &Lines, unit: &Unit, text: &Arc<str>, hangs: f32) {
        self.finish(set, strip, lines);
        let place = (set.x - hangs, unit.width + hangs);
        self.add(set, strip, text.to_string().into(), unit.look, unit.link, place);
        set.x += unit.width;
    }

    fn add(
        &mut self,
        set: &mut Set,
        strip: &mut Strip,
        text: SharedString,
        look: LookId,
        link: Option<LinkId>,
        (x, width): (f32, f32),
    ) {
        let own = &self.document.looks[look as usize];
        if let Some(ground) = own.ground {
            let height = self.measure.height(self.document, look);
            let place = Rect {
                x,
                y: set.base - height.above,
                w: width,
                h: height.above + height.below,
            };
            strip.items.push(Item::Ground(place, ground));
        }
        if own.framed {
            let height = self.measure.height(self.document, look);
            let place = Rect {
                x,
                y: set.base - height.above,
                w: width,
                h: height.above + height.below,
            };
            strip.items.extend(frame(place, own.colour));
        }
        strip.items.push(Item::Text(Text {
            x,
            base: set.base - own.lift(),
            width,
            text,
            look,
            link,
            ground: own.ground.or(set.ground),
            top: set.top,
            bottom: set.bottom,
            lead: std::mem::take(&mut set.lead),
            is_filling: false,
        }));
    }

    /// The dots of a tab, or the line under it.
    fn fill(&mut self, set: &mut Set, strip: &mut Strip, unit: &Unit, width: f32, leader: Option<char>) {
        let text = match leader {
            Some(leader) => {
                let one = self.width(unit.look, leader.encode_utf8(&mut [0; 4])).max(0.5);
                let count = ((width / one) as usize).min(2_000);
                leader.to_string().repeat(count.saturating_sub(1))
            }
            None if self.document.looks[unit.look as usize].underline != super::model::Underline::None => String::new(),
            None => return,
        };
        // They stand below each other in a list: from the end.
        let used = self.width(unit.look, &text);
        let place = if leader.is_some() {
            (set.x + width - used, used)
        } else {
            (set.x, width)
        };
        strip.items.push(Item::Text(Text {
            x: place.0,
            base: set.base,
            width: place.1,
            text: text.into(),
            look: unit.look,
            link: unit.link,
            ground: set.ground,
            top: set.top,
            bottom: set.bottom,
            lead: Lead::Nothing,
            is_filling: true,
        }));
    }

    /// Everything in a drawing whose corner is at `at`.
    pub fn drawing(&mut self, drawing: &Drawing, link: Option<LinkId>, at: P, width: f32) -> Vec<Item> {
        let mut items = Vec::new();
        let scale = width / drawing.width.max(0.01);
        for (place, part) in &drawing.parts {
            let place = Rect {
                x: at.x + place.x * scale,
                y: at.y + place.y,
                w: place.w * scale,
                h: place.h,
            };
            match part {
                Part::Picture { id, cut, turns } => items.push(Item::Picture {
                    place,
                    id: *id,
                    cut: *cut,
                    turns: *turns,
                }),
                Part::Letters { text, look, colour } => items.push(Item::Letters {
                    place,
                    text: text.to_string().into(),
                    look: *look,
                    colour: *colour,
                }),
                Part::Unknown(name) => items.push(Item::Unknown(place, name.clone())),
                Part::Shape {
                    outline,
                    fill,
                    line,
                    arrows,
                    text,
                } => {
                    if fill.is_some() || line.is_some() {
                        items.push(Item::Shape {
                            place,
                            outline: outline.clone(),
                            fill: *fill,
                            line: *line,
                            arrows: *arrows,
                        });
                    }
                    if let Some(text) = text {
                        let [top, right, bottom, left] = text.insets;
                        let wide = (place.w - left - right).max(8.);
                        let solid = fill.filter(|fill| fill & 0xff > 0x7f);
                        let (strips, high) = self.stack(&text.blocks, wide, solid);
                        let free = place.h - top - bottom - high;
                        let down = match text.align {
                            Across::Top => 0.,
                            Across::Middle => free / 2.,
                            Across::Bottom => free,
                        };
                        let corner = P::new(place.x + left, place.y + top + down.max(-top));
                        for strip in strips {
                            items.extend(self.loose(strip, corner, wide));
                        }
                    }
                }
            }
        }
        if let Some(link) = link {
            let place = Rect {
                x: at.x,
                y: at.y,
                w: width,
                h: drawing.height,
            };
            items.push(Item::Link(place, link));
        }
        items
    }

    /// The things of a strip that is in no page of its own: what stands beside it is placed from the strip.
    pub fn loose(&mut self, strip: Strip, corner: P, width: f32) -> Vec<Item> {
        let at = P::new(corner.x, corner.y + strip.top);
        let mut items = Vec::new();
        for beside in &strip.beside {
            let place = near(&beside.drawing, width);
            let own = P::new(at.x + place.x, at.y + beside.at.y + place.y);
            items.extend(self.drawing(&beside.drawing, beside.link, own, place.w));
        }
        for mut item in strip.items {
            item.move_by(at);
            items.push(item);
        }
        items
    }

    /// Blocks one below the other, in one piece of any height: a cell, a header, a note.
    pub fn stack(&mut self, blocks: &[Block], width: f32, ground: Option<Colour>) -> (Vec<Strip>, f32) {
        let mut strips = Vec::new();
        if self.depth >= DEEPEST {
            return (strips, 0.);
        }
        self.depth += 1;
        let mut floats: Vec<Float> = Vec::new();
        let mut y = 0.;
        let mut above: Option<&Format> = None;
        for (index, block) in blocks.iter().enumerate() {
            match block {
                Block::Paragraph(paragraph) => {
                    let format = &paragraph.format;
                    let next = next_format(blocks, index);
                    let mut lines = self.lines(paragraph, ground);
                    lines.joins_above = above.is_some_and(|above| is_joined(above, format));
                    lines.joins_below = next.is_some_and(|next| is_joined(format, next));
                    if !lines.joins_above {
                        y += space(above, Some(format));
                    }
                    lines.joined_space = space(Some(format), next);
                    for (drawing, _) in lines.anchored() {
                        floats.extend(float(&drawing, near(&drawing, width), y));
                    }
                    if let Some(count) = format.drop_lines {
                        y = self.drop(&mut lines, count, y, width, &mut floats, &mut strips);
                        above = None;
                        continue;
                    }
                    while let Some(strip) = self.next_line(&mut lines, y, width, &floats) {
                        y = strip.bottom();
                        strips.push(strip);
                    }
                    above = Some(format);
                }
                Block::Table(table) => {
                    y += space(above, None);
                    for mut strip in self.table_strips(table, width, ground) {
                        strip.top = y;
                        y = strip.bottom();
                        strips.push(strip);
                    }
                    above = None;
                }
            }
        }
        y += space(above, None);
        // Pictures beside the text need their room too.
        let low = floats.iter().map(|float| float.place.bottom()).fold(y, f32::max);
        self.depth -= 1;
        (strips, low)
    }

    /// A large first letter: the text goes around it.
    pub fn drop(
        &mut self,
        lines: &mut Lines,
        count: u8,
        y: f32,
        width: f32,
        floats: &mut Vec<Float>,
        strips: &mut Vec<Strip>,
    ) -> f32 {
        let (mut low, mut wide) = (y, 0_f32);
        while let Some(strip) = self.next_line(lines, low, width, &[]) {
            low = strip.bottom();
            for item in &strip.items {
                if let Item::Text(text) = item {
                    wide = wide.max(text.x + text.width);
                }
            }
            strips.push(strip);
        }
        // Lines of the text that follows are a little lower than what the letter takes.
        let high = (low - y) * (1. - 0.3 / f32::from(count.max(1)));
        floats.push(Float {
            place: Rect {
                x: -1_000.,
                y,
                w: 1_000. + wide + 2.,
                h: high,
            },
            is_alone: false,
        });
        y
    }
}

/// The format of the paragraph after this one.
pub fn next_format(blocks: &[Block], index: usize) -> Option<&Format> {
    match blocks.get(index + 1) {
        Some(Block::Paragraph(next)) => Some(&next.format),
        _ => None,
    }
}

/// Where a drawing is that is measured from its paragraph, whatever it says about the page.
fn near(drawing: &Drawing, width: f32) -> Rect {
    let (across, down) = drawing.anchor.map_or((Place::Start, Place::Start), |anchor| {
        // A place on the page says nothing in here.
        let down = match anchor.down {
            (From::Text, place) => place,
            _ => Place::Start,
        };
        (anchor.across.1, down)
    });
    let wide = drawing.width.min(width.max(8.) * 4.);
    Rect {
        x: match across {
            Place::At(at) => at,
            Place::Share(share) => share * width,
            Place::Start => 0.,
            Place::Center => (width - wide) / 2.,
            Place::End => width - wide,
        },
        y: match down {
            Place::At(at) => at,
            _ => 0.,
        },
        w: wide,
        h: drawing.height,
    }
}

/// What the text goes around, for a drawing at this place, `y` below the corner. `None`: the text does not care.
pub fn float(drawing: &Drawing, place: Rect, y: f32) -> Option<Float> {
    let anchor = drawing.anchor?;
    if anchor.wrap == Wrap::None {
        return None;
    }
    let [top, right, bottom, left] = anchor.away;
    Some(Float {
        place: Rect {
            x: place.x - left,
            y: y + place.y - top,
            w: place.w + left + right,
            h: place.h + top + bottom,
        },
        is_alone: anchor.wrap == Wrap::Below,
    })
}

struct Piece {
    part: (usize, usize),
    look: LookId,
    link: Option<LinkId>,
    x: f32,
    width: f32,
}

/// The place in a line, while its units are set.
struct Set {
    x: f32,
    base: f32,
    top: f32,
    bottom: f32,
    ground: Option<Colour>,
    lead: Lead,
    piece: Option<Piece>,
}

/// The units of a line from left to right.
fn order(lines: &Lines, line: &Line) -> Vec<usize> {
    let mut order: Vec<usize> = (line.from..line.to).collect();
    let text = &lines.paragraph.text;
    let turned = |index: &usize| match &lines.units[*index].kind {
        Kind::Word(from, to) => Some(text[*from..*to].chars().any(is_from_right)),
        Kind::Space(..) => None,
        _ => Some(lines.paragraph.format.from_right),
    };
    if !lines.is_turned {
        return order;
    }
    let base = lines.paragraph.format.from_right;
    if base {
        order.reverse();
    }
    // Runs of the other direction are turned once more, with the spaces between their words.
    let mut at = 0;
    while at < order.len() {
        if turned(&order[at]).is_none_or(|own| own == base) {
            at += 1;
            continue;
        }
        let mut end = at + 1;
        for (next, piece) in order.iter().enumerate().skip(at + 1) {
            match turned(piece) {
                Some(own) if own != base => end = next + 1,
                Some(_) => break,
                None => {}
            }
        }
        order[at..end].reverse();
        at = end;
    }
    order
}

/// Four lines around a place.
fn frame(place: Rect, colour: Option<Colour>) -> [Item; 4] {
    let (a, b) = (P::new(place.x, place.y), P::new(place.right(), place.y));
    let (c, d) = (P::new(place.x, place.bottom()), P::new(place.right(), place.bottom()));
    [(a, b), (c, d), (a, c), (b, d)].map(|(from, to)| Item::Rule {
        from,
        to,
        width: 0.8,
        dash: Dash::Solid,
        colour,
    })
}

pub fn rule(from: P, to: P, edge: Edge) -> Item {
    Item::Rule {
        from,
        to,
        width: edge.width,
        dash: edge.dash,
        colour: edge.colour,
    }
}

/// The ground and the edges of a paragraph, behind one of its lines.
fn add_box(lines: &Lines, strip: &mut Strip, column: f32, is_last: bool) {
    let format = &lines.paragraph.format;
    let edges = &format.edges;
    let (left, right) = if format.from_right {
        (format.right, column - format.left)
    } else {
        (format.left + format.first.min(0.), column - format.right)
    };
    let room = |edge: Option<Edge>| shown(edge).map_or(0., |edge| edge.space + edge.width / 2.);
    let place = Rect {
        x: left - room(edges.left),
        y: 0.,
        w: right - left + room(edges.left) + room(edges.right),
        h: strip.height,
    };
    let mut items = Vec::new();
    if let Some(ground) = format.ground {
        items.push(Item::Ground(place, ground));
    }
    let (a, b) = (P::new(place.x, 0.), P::new(place.right(), 0.));
    let (c, d) = (P::new(place.x, place.h), P::new(place.right(), place.h));
    let top = if lines.joins_above { edges.across } else { edges.top };
    if let Some(edge) = shown(top).filter(|_| lines.is_first) {
        items.push(rule(a, b, edge));
    }
    if let Some(edge) = shown(edges.bottom).filter(|_| is_last && !lines.joins_below) {
        items.push(rule(c, d, edge));
    }
    if let Some(edge) = shown(edges.left) {
        items.push(rule(a, c, edge));
    }
    if let Some(edge) = shown(edges.right) {
        items.push(rule(b, d, edge));
    }
    if !items.is_empty() {
        items.append(&mut strip.items);
        strip.items = items;
    }
}
