//! What is seen: where the text is scrolled to, one frame of it, and what the mouse does there.

use std::{
    ops::Range,
    time::{Duration, Instant},
};

use buffer::{LF, Rope, Selection, Selections, motion};
use gpui_kit::*;
use ui_kit::theme;

use crate::{
    Editor, EditorEvent,
    draw::{self, CARET, DrawnLetter, Frame, Metrics},
    ink::{self, Letter, Sight},
    layout::{Form, Line, Place},
};

/// Lines for a notch of the wheel, when the system does not say.
const NOTCH: f32 = 3.;
/// Room for the scroll bar at the right, and its thickness.
const BAR: Pixels = px(12.);
const THUMB: Pixels = px(7.);
const SHORTEST_THUMB: Pixels = px(28.);
/// Cells kept beside the caret when the view goes to the side.
const SIDE: f64 = 4.;
/// Columns that are shaped together, so that a scroll to the side does not shape again.
const BLOCK: usize = 256;
/// Between two steps while the mouse selects outside of the view.
const STEP: Duration = Duration::from_millis(30);

/// Where the text is scrolled to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scroll {
    pub line: usize,
    /// Rows of this line that are above, with a part of one.
    pub row: f64,
    /// Cells that are left of the view.
    pub left: f64,
}

/// A scroll bar: the track and the thumb.
type Bar = (Bounds<Pixels>, Bounds<Pixels>);

/// How the last frame was laid out.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub metrics: Metrics,
    pub bounds: Bounds<Pixels>,
    pub gutter: Pixels,
    /// Rows that fit, with a part of one.
    pub rows: f64,
    /// Cells that fit.
    pub columns: f64,
    pub down: Option<Bar>,
    pub side: Option<Bar>,
}

impl View {
    fn text_left(&self) -> Pixels {
        self.bounds.left() + self.gutter
    }
}

/// The mouse button is down.
pub enum Held {
    Text {
        by: By,
        /// What the first click took: the selection never gets smaller.
        first: Range<usize>,
        /// Those that were there before.
        others: Vec<Selection>,
        at: Point<Pixels>,
    },
    /// From the start of the thumb.
    Down(Pixels),
    Side(Pixels),
}

#[derive(Clone, Copy, PartialEq)]
pub enum By {
    Character,
    Word,
    Line,
}

impl By {
    fn around(self, text: &Rope, offset: usize) -> Range<usize> {
        match self {
            Self::Character => offset..offset,
            Self::Word => motion::word_at(text, offset),
            Self::Line => motion::line_start(text, offset)..motion::next_line(text, offset),
        }
    }
}

/// One visible row.
struct Row {
    line: usize,
    row: usize,
    top: Pixels,
    layout: Line,
    /// Of the line, in the text.
    start: usize,
}

impl Row {
    /// The part of a range that is in this row, in cells. `goes_on`: also shows that the line break is in it.
    fn part(&self, range: &Range<usize>, goes_on: bool) -> Option<Range<usize>> {
        let row = self.layout.row_range(self.row);
        let is_last = self.row + 1 == self.layout.rows();
        let (first, last) = (self.start + row.start, self.start + row.end);
        // The line break belongs to the last row.
        if range.end <= first || range.start >= last + usize::from(is_last) {
            return None;
        }
        let column = |offset: usize| {
            if offset >= last {
                self.layout.row_width(self.row)
            } else {
                self.layout.place(offset.max(first) - self.start).1
            }
        };
        // The line break is selected too.
        let more = usize::from(goes_on && is_last && range.end > last);
        Some(column(range.start)..column(range.end) + more)
    }
}

impl Editor {
    pub(crate) fn top(&self) -> (usize, usize) {
        // Never negative.
        (self.scroll.line, self.scroll.row as usize)
    }

    pub(crate) fn scroll_rows(&mut self, by: f64) {
        let wanted = self.scroll.row + by;
        let whole = wanted.floor();
        let text = self.buffer.text();
        let row = self.scroll.row as usize;
        let (line, row, went) = self
            .layouts
            .walk(text, self.scroll.line, row, whole as isize - row as isize);
        let is_stopped = went != whole as isize - self.scroll.row as isize;
        self.scroll.line = line;
        self.scroll.row = row as f64 + if is_stopped { 0. } else { wanted - whole };
        self.keep_in_text();
    }

    /// The last row may go up to the top, but a text that fits does not move.
    pub(crate) fn keep_in_text(&mut self) {
        let text = self.buffer.text();
        let last = text.len_lines(LF) - 1;
        if self.scroll.line > last {
            self.scroll.line = last;
            self.scroll.row = 0.;
        }
        let rows = if self.layouts.wrap().is_some() {
            self.layouts.line(text, self.scroll.line).rows()
        } else {
            1
        };
        self.top_rows = rows;
        let last_row = (rows - 1) as f64;
        if self.scroll.row > last_row && (self.scroll.line == last || self.scroll.row >= last_row + 1.) {
            self.scroll.row = last_row;
        }
        if let Some(view) = self.view {
            let fits = view.rows as isize;
            self.fits = self.layouts.walk(text, 0, 0, fits).2 < fits;
            if self.fits {
                self.top_rows = 1;
                self.scroll = Scroll {
                    left: self.scroll.left,
                    ..Scroll::default()
                };
            }
        }
    }

    /// Moves the view when the main caret is out of it.
    fn show_caret(&mut self, view: &View) {
        let text = self.buffer.text();
        let caret = self.layouts.place(text, self.buffer.selections().main().head);
        let at = (caret.line, caret.row);
        let fits = (view.rows.floor() as usize).max(1);
        let top = self.top();
        if at < top || at == top && self.scroll.row.fract() > 0. {
            let is_near = self.layouts.distance(text, at, top, fits).is_some();
            let above = if is_near { 0 } else { fits / 2 };
            self.put_top(at, above);
        } else {
            match self.layouts.distance(text, top, at, fits * 2) {
                Some(rows) if rows as f64 + 1. <= view.rows + self.scroll.row.fract() => {}
                Some(_) => self.put_top(at, fits - 1),
                None => self.put_top(at, fits / 2),
            }
        }
        let column = caret.column as f64;
        if self.layouts.wrap().is_some() {
            self.scroll.left = 0.;
        } else if column < self.scroll.left {
            self.scroll.left = (column - SIDE).max(0.);
        } else if column + 1. > self.scroll.left + view.columns {
            self.scroll.left = (column + 1. + SIDE.min(view.columns / 2.) - view.columns).ceil();
        }
    }

    fn put_top(&mut self, at: (usize, usize), above: usize) {
        let (line, row, _) = self.layouts.walk(self.buffer.text(), at.0, at.1, -(above as isize));
        self.scroll.line = line;
        self.scroll.row = row as f64;
    }

    /// The work of one frame. It depends on what is visible, not on the text.
    pub(crate) fn prepare(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) -> Frame {
        let started = Instant::now();
        let metrics = Metrics::new(self.text_size, window);
        self.shaped.begin(metrics);
        let text = self.buffer.text().clone();
        let digits = text.len_lines(LF).ilog10() as usize + 1;
        let (gutter, bar) = if self.is_bare {
            (CARET, px(0.))
        } else {
            (metrics.columns(digits.max(2) as f64 + 3.), BAR)
        };
        let cell = metrics.cell;
        let columns = f64::from(((bounds.size.width - gutter - bar) / cell.width).max(1.));

        self.follow_wrap(columns, &text);
        if self.is_bare {
            self.follow_height(&text, cx);
        }
        let mut view = View {
            metrics,
            bounds,
            gutter,
            rows: f64::from((bounds.size.height / cell.height).max(1.)),
            columns,
            down: None,
            side: None,
        };
        self.view = Some(view);
        if std::mem::take(&mut self.reveals) {
            self.show_caret(&view);
        }
        self.keep_in_text();

        let mut frame = Frame {
            metrics: Some(metrics),
            text: Bounds::from_corners(point(view.text_left() - CARET, bounds.top()), bounds.bottom_right()),
            ..Frame::default()
        };
        let rows = self.visible(&view, window, &text);
        let lines = rows.first().map_or(0, |row| row.line)..rows.last().map_or(0, |row| row.line + 1);
        self.colours.want(&text, self.buffer.version(), lines.clone(), cx);
        self.draw_rows(&mut frame, &view, &rows, window);
        self.follow_ink(&mut frame, &view, &rows, window, cx);

        for row in &rows {
            let width = row.layout.row_width(row.row) as f64;
            self.widest = self.widest.max(width);
        }
        if !self.is_bare {
            (view.down, view.side) = self.bars(&view, &text);
        }
        let mouse = window.mouse_position();
        for (bar, is_held) in [
            (view.down, matches!(self.held, Some(Held::Down(_)))),
            (view.side, matches!(self.held, Some(Held::Side(_)))),
        ] {
            let Some((track, thumb)) = bar else { continue };
            let color = if is_held || track.contains(&mouse) {
                theme::scroll_thumb_active()
            } else {
                theme::scroll_thumb()
            };
            frame.thumbs.push((thumb, color));
        }
        self.view = Some(view);
        if std::mem::replace(&mut self.told_line, self.scroll.line) != self.scroll.line {
            cx.emit(EditorEvent::Scrolled);
        }
        self.preparation = started.elapsed();
        frame
    }

    /// Counts every row: a part of a page is short.
    fn follow_height(&mut self, text: &Rope, cx: &mut Context<Self>) {
        let rows = (0..text.len_lines(LF))
            .map(|line| self.layouts.line(text, line).rows())
            .sum();
        if std::mem::replace(&mut self.bare_rows, rows) != rows {
            cx.emit(EditorEvent::Resized);
            cx.notify();
        }
    }

    /// The same text stays at the top when the width changes.
    fn follow_wrap(&mut self, columns: f64, text: &Rope) {
        let wrap = self.wraps.then_some(columns as usize);
        if self.layouts.wrap() == wrap {
            return;
        }
        let line = self.scroll.line.min(text.len_lines(LF) - 1);
        let layout = self.layouts.line(text, line);
        let row = (self.scroll.row as usize).min(layout.rows() - 1);
        let first = layout.row_range(row).start;
        self.layouts.set_wrap(wrap);
        self.scroll.line = line;
        self.scroll.row = self.layouts.line(text, line).place(first).0 as f64;
        if wrap.is_some() {
            self.scroll.left = 0.;
        }
    }

    fn visible(&mut self, view: &View, window: &Window, text: &Rope) -> Vec<Row> {
        let height = view.metrics.cell.height;
        let count = text.len_lines(LF);
        let (mut line, mut row) = self.top();
        // On whole pixels: text between two of them is not sharp.
        let mut top = view.bounds.top() - window.pixel_snap(height * self.scroll.row.fract() as f32);
        let mut rows = Vec::new();
        while line < count && top < view.bounds.bottom() {
            let layout = self.layouts.line(text, line);
            let start = text.line_to_byte_idx(line, LF);
            let last = layout.rows();
            while row < last && top < view.bounds.bottom() {
                rows.push(Row {
                    line,
                    row,
                    top,
                    layout: layout.clone(),
                    start,
                });
                top += height;
                row += 1;
            }
            line += 1;
            row = 0;
        }
        rows
    }

    fn draw_rows(&mut self, frame: &mut Frame, view: &View, rows: &[Row], window: &Window) {
        let View { metrics, bounds, .. } = *view;
        let cell = metrics.cell;
        let left = view.text_left();
        let scrolled = self.scroll.left;
        let x = |column: usize| left + metrics.columns(column as f64 - scrolled);
        // Saturates.
        let first = scrolled as usize / BLOCK * BLOCK;
        let last = ((scrolled + view.columns) as usize / BLOCK + 1) * BLOCK;
        let brackets = self.brackets();
        let main = self.buffer.selections().main();
        for row in rows {
            let row_bounds =
                |from: Pixels, to: Pixels| Bounds::from_corners(point(from, row.top), point(to, row.top + cell.height));
            let line = row.start..row.start + row.layout.len();
            let selections = self.buffer.selections().within(line.clone());
            let is_active = selections
                .iter()
                .any(|selection| (line.start..=line.end).contains(&selection.head));
            if is_active && !self.is_bare {
                let gutter = row_bounds(bounds.left(), left - cell.width);
                frame.lines.push((gutter, theme::active_gutter()));
                frame
                    .lines
                    .push((row_bounds(left - cell.width, bounds.right()), theme::active_line()));
            }
            if row.row == 0 && !self.is_bare {
                let number = draw::number(row.line + 1, is_active, metrics, window);
                let at = point(left - cell.width * 2. - number.width(), row.top);
                frame.numbers.push((at, number));
            }
            let range = row.layout.row_range(row.row);
            let range = row.start + range.start..row.start + range.end;
            for selection in self.buffer.selections().within(range.clone()) {
                if !selection.is_empty()
                    && let Some(part) = row.part(&selection.range(), true)
                {
                    let mark = row_bounds(x(part.start), x(part.end));
                    frame.marks.push((mark, theme::selection()));
                }
            }
            for found in self.found_within(range.clone()) {
                let Some(part) = row.part(found, false).filter(|part| !part.is_empty()) else {
                    continue;
                };
                let color = if *found == main.range() {
                    theme::found_current()
                } else {
                    theme::found()
                };
                frame.marks.push((row_bounds(x(part.start), x(part.end)), color));
            }
            for bracket in brackets.into_iter().flat_map(|(one, other)| [one, other]) {
                if range.contains(&bracket)
                    && let Some(part) = row.part(&(bracket..bracket + 1), false)
                {
                    let mut mark = row_bounds(x(part.start), x(part.end));
                    mark.origin.y = mark.bottom() - px(2.);
                    mark.size.height = px(2.);
                    frame.marks.push((mark, theme::bracket()));
                }
            }
            let spans = self.colours.of(row.line);
            for piece in row.layout.pieces(row.row, first..last) {
                let at = point(x(piece.column), row.top);
                let line = self.shaped.piece(piece, spans, metrics, window);
                frame.pieces.push((at, line));
            }
        }
    }

    /// The carets, and the letters that come and go beside the main one.
    fn follow_ink(&mut self, frame: &mut Frame, view: &View, rows: &[Row], window: &Window, cx: &mut Context<Self>) {
        let metrics = view.metrics;
        let cell = metrics.cell;
        let (left, scrolled) = (view.text_left(), self.scroll.left);
        let place = |column: f64, top: Pixels| point(left + metrics.columns(column - scrolled), top);
        let focused = window.is_window_active() && self.focus.is_focused(window);
        let main = self.buffer.selections().main().head;
        let caret = self.layouts.place(self.buffer.text(), main);
        let seen = rows.iter().find(|row| (row.line, row.row) == (caret.line, caret.row));

        let around = caret.column.saturating_sub(2 * ink::MOST)..caret.column + 2 * ink::MOST;
        let mut letters = Vec::new();
        if let Some(row) = seen {
            let spans = self.colours.of(row.line);
            for piece in row.layout.pieces(row.row, around) {
                let parts: Vec<String> = match piece.form {
                    Form::Run => piece.text.chars().map(String::from).collect(),
                    Form::Alone => vec![piece.text],
                    Form::Sign => continue,
                };
                let (mut column, mut byte) = (piece.column, piece.start);
                for text in parts {
                    let kind = draw::kind_at(spans, byte);
                    byte += text.len();
                    if text != " " {
                        letters.push(Letter { column, text, kind });
                    }
                    column += 1;
                }
            }
        }
        let now = Instant::now();
        let animated = focused && self.has_ink && win::window::has_animations();
        let (layouts, text) = (&mut self.layouts, self.buffer.text());
        let count = text.len_lines(LF);
        self.ink
            .follow(Sight { caret, letters }, animated, now, |from: Place, to: Place| {
                let (from, to) = ((from.line, from.row), (to.line, to.row));
                if from.0 >= count {
                    return None;
                }
                let down = layouts.distance(text, from, to, ink::MOST_ROWS);
                let mut up = || layouts.distance(text, to, from, ink::MOST_ROWS);
                down.map(|rows| rows as f32).or_else(|| up().map(|rows| -(rows as f32)))
            });
        if self.ink.is_moving(now) {
            window.request_animation_frame();
        }

        // Above or below the view, for the window of an input method.
        frame.main = place(caret.column as f64, view.bounds.top());
        if let Some(row) = seen {
            frame.main = place(caret.column as f64, row.top);
            for moving in self.ink.moving(now) {
                let Letter { column, text, kind } = moving.letter;
                frame.letters.push(DrawnLetter {
                    at: place(*column as f64, row.top),
                    line: draw::letter(text, *kind, moving.there, metrics, window),
                    low: cell.height * 0.25 * (1. - moving.there),
                    covers: moving.comes,
                });
            }
        }
        if !self.composed.is_empty() {
            frame.composed = Some(draw::letter(&self.composed, None, 1., metrics, window));
        }
        self.follow_blink(focused, main, cx);
        if !self.lit || !self.composed.is_empty() || !focused {
            return;
        }
        if seen.is_some() {
            let (columns, down) = self.ink.offset(now);
            let row = frame.main.y + cell.height * down;
            frame.carets.push(place(caret.column as f64 + f64::from(columns), row));
        }
        for row in rows {
            let range = row.layout.row_range(row.row);
            let range = row.start + range.start..row.start + range.end;
            for selection in self.buffer.selections().within(range) {
                if selection.head == main || selection.head < row.start || selection.head > row.start + row.layout.len()
                {
                    continue;
                }
                let (at, column) = row.layout.place(selection.head - row.start);
                if at == row.row {
                    frame.carets.push(place(column as f64, row.top));
                }
            }
        }
    }

    /// Both scroll bars, where there is something to scroll.
    fn bars(&self, view: &View, text: &Rope) -> (Option<Bar>, Option<Bar>) {
        let bounds = view.bounds;
        let edge = (BAR - THUMB) / 2.;
        let all = self.layouts.estimate(text, text.len_lines(LF));
        let down = (!self.fits).then(|| {
            let above = self.rows_above(text);
            let track = Bounds::from_corners(point(bounds.right() - BAR, bounds.top()), bounds.bottom_right());
            let (start, length) = // The last row can go to the top.
                thumb(track.size.height, view.rows, above, all - 1.);
            let at = track.origin + point(edge, start);
            (track, Bounds::new(at, size(THUMB, length)))
        });
        let hidden = self.widest + SIDE - view.columns;
        let side = (self.layouts.wrap().is_none() && (hidden > SIDE || self.scroll.left > 0.)).then(|| {
            let left = view.text_left();
            let track = Bounds::from_corners(
                point(left, bounds.bottom() - BAR),
                point(bounds.right() - BAR, bounds.bottom()),
            );
            let hidden = hidden.max(self.scroll.left);
            let (start, length) = thumb(track.size.width, view.columns, self.scroll.left, hidden);
            let at = track.origin + point(start, edge);
            (track, Bounds::new(at, size(length, THUMB)))
        });
        (down, side)
    }

    /// About how many there are, when lines take several.
    fn rows_above(&self, text: &Rope) -> f64 {
        let line = self.scroll.line;
        let (start, end) = (self.layouts.estimate(text, line), self.layouts.estimate(text, line + 1));
        start + (end - start) * self.part_of_line()
    }

    /// How far the top of the view is in its line, from 0 to 1.
    pub(crate) fn part_of_line(&self) -> f64 {
        (self.scroll.row / self.top_rows as f64).clamp(0., 1.)
    }

    // The mouse.

    /// The nearest place in the text.
    fn offset_at(&mut self, position: Point<Pixels>) -> usize {
        let Some(view) = self.view else { return 0 };
        let cell = view.metrics.cell;
        let down = f64::from((position.y - view.bounds.top()) / cell.height) + self.scroll.row.fract();
        let (line, row) = self.top();
        let text = self.buffer.text();
        let (line, row, went) = self.layouts.walk(text, line, row, down.floor() as isize);
        if went < down.floor() as isize {
            return text.len();
        }
        let column = f64::from((position.x - view.text_left()) / cell.width) + self.scroll.left;
        self.layouts.offset(text, line, row, column)
    }

    pub(crate) fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        let Some(view) = self.view.filter(|_| event.button == MouseButton::Left) else {
            return;
        };
        let at = event.position;
        if let Some((track, thumb)) = view.down.filter(|(track, _)| track.contains(&at)) {
            let grab = if thumb.contains(&point(thumb.center().x, at.y)) {
                at.y - thumb.top()
            } else {
                thumb.size.height / 2.
            };
            self.held = Some(Held::Down(grab));
            self.drag_down(at.y - track.top() - grab, cx);
            return;
        }
        if let Some((track, thumb)) = view.side.filter(|(track, _)| track.contains(&at)) {
            let grab = if thumb.contains(&point(at.x, thumb.center().y)) {
                at.x - thumb.left()
            } else {
                thumb.size.width / 2.
            };
            self.held = Some(Held::Side(grab));
            self.drag_side(at.x - track.left() - grab, cx);
            return;
        }
        let offset = self.offset_at(at);
        let text = self.buffer.text();
        let is_gutter = at.x < view.text_left() - view.metrics.cell.width;
        let by = match event.click_count {
            _ if is_gutter => By::Line,
            0 | 1 => By::Character,
            2 => By::Word,
            _ => By::Line,
        };
        let all = self.buffer.selections();
        let main = all.main();
        let (first, others) = if event.modifiers.shift {
            let mut others = all.all().to_vec();
            others.remove(all.main_index());
            (main.anchor..main.anchor, others)
        } else if event.modifiers.control {
            // Of a double click: the caret of its first click goes.
            let mut others = all.all().to_vec();
            if event.click_count > 1 {
                others.remove(all.main_index());
            }
            (by.around(text, offset), others)
        } else {
            (by.around(text, offset), Vec::new())
        };
        self.held = Some(Held::Text { by, first, others, at });
        self.ink.at_once();
        self.drag_text(cx);
    }

    /// Selects up to the mouse.
    fn drag_text(&mut self, cx: &mut Context<Self>) {
        let Some(Held::Text { at, .. }) = &self.held else {
            return;
        };
        let offset = self.offset_at(*at);
        let Some(Held::Text { by, first, others, .. }) = &self.held else {
            return;
        };
        let there = by.around(self.buffer.text(), offset);
        let new = if there.start < first.start {
            Selection::new(first.end, there.start)
        } else {
            Selection::new(first.start, there.end.max(first.end))
        };
        let mut list = others.clone();
        list.push(new);
        let main = list.len() - 1;
        self.set_selections(Selections::new(list, main), false, cx);
    }

    pub(crate) fn mouse_moved(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(view) = self.view else { return };
        if self.held.is_none() {
            // The bars get brighter under the mouse.
            let over = |bar: Option<Bar>| bar.is_some_and(|(track, _)| track.contains(&event.position));
            let is_over = over(view.down) || over(view.side);
            if std::mem::replace(&mut self.over_bar, is_over) != is_over {
                cx.notify();
            }
            return;
        }
        // The release may have gone to another program.
        if event.pressed_button != Some(MouseButton::Left) {
            self.mouse_up(cx);
            return;
        }
        match &mut self.held {
            Some(Held::Down(grab)) => {
                let to = event.position.y - view.bounds.top() - *grab;
                self.drag_down(to, cx);
            }
            Some(Held::Side(grab)) => {
                let to = event.position.x - view.text_left() - *grab;
                self.drag_side(to, cx);
            }
            Some(Held::Text { at, .. }) => {
                *at = event.position;
                self.drag_text(cx);
                self.scroll_outside(cx);
            }
            None => {}
        }
    }

    pub(crate) fn mouse_up(&mut self, cx: &mut Context<Self>) {
        self.outside = None;
        if self.held.take().is_some() {
            cx.notify();
        }
    }

    /// While the mouse selects above or below the view, the text comes to it.
    fn scroll_outside(&mut self, cx: &mut Context<Self>) {
        if self.outside.is_some() || self.rows_outside() == (0., 0.) {
            return;
        }
        self.outside = Some(cx.spawn(async move |editor, cx| {
            loop {
                let goes_on = editor.update(cx, |editor, cx| {
                    let (down, side) = editor.rows_outside();
                    if (down, side) == (0., 0.) {
                        editor.outside = None;
                        return false;
                    }
                    editor.scroll_rows(down);
                    if editor.layouts.wrap().is_none() {
                        editor.scroll.left = (editor.scroll.left + side).clamp(0., editor.widest);
                    }
                    editor.drag_text(cx);
                    cx.notify();
                    true
                });
                if !matches!(goes_on, Ok(true)) {
                    break;
                }
                cx.background_executor().timer(STEP).await;
            }
        }));
    }

    /// What to scroll in one step: faster the farther the mouse is.
    fn rows_outside(&self) -> (f64, f64) {
        let (Some(Held::Text { at, .. }), Some(view)) = (&self.held, &self.view) else {
            return (0., 0.);
        };
        let outside = |at: Pixels, first: Pixels, last: Pixels, cell: Pixels| {
            let far = if at < first {
                at - first
            } else if at > last {
                at - last
            } else {
                return 0.;
            };
            f64::from(far / cell / 2.).clamp(-20., 20.)
        };
        let (bounds, cell) = (view.bounds, view.metrics.cell);
        (
            outside(at.y, bounds.top(), bounds.bottom(), cell.height),
            outside(at.x, bounds.left(), bounds.right(), cell.width),
        )
    }

    fn drag_down(&mut self, to: Pixels, cx: &mut Context<Self>) {
        let Some((track, thumb)) = self.view.and_then(|view| view.down) else {
            return;
        };
        let room = (track.size.height - thumb.size.height).max(px(1.));
        let part = f64::from(to / room).clamp(0., 1.);
        let text = self.buffer.text();
        let all = self.layouts.estimate(text, text.len_lines(LF)) - 1.;
        let (line, inside) = self.layouts.at_estimate(text, part * all);
        let rows = match self.layouts.wrap() {
            Some(_) => self.layouts.line(text, line).rows(),
            None => 1,
        };
        self.scroll.line = line;
        self.scroll.row = inside * rows as f64;
        self.keep_in_text();
        cx.notify();
    }

    fn drag_side(&mut self, to: Pixels, cx: &mut Context<Self>) {
        let Some((view, (track, thumb))) = self.view.and_then(|view| Some((view, view.side?))) else {
            return;
        };
        let room = (track.size.width - thumb.size.width).max(px(1.));
        let part = f64::from(to / room).clamp(0., 1.);
        self.scroll.left = (part * (self.widest + SIDE - view.columns).max(0.)).round();
        cx.notify();
    }

    pub(crate) fn wheel(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        // With Control the size of the text changes, which the program keeps.
        let Some(view) = self.view.filter(|_| !event.modifiers.control) else {
            return;
        };
        let cell = view.metrics.cell;
        let (mut side, mut down) = match event.delta {
            ScrollDelta::Lines(lines) => {
                // Windows says how many lines the user chose for a notch.
                let whole = |lines: f32| if lines.abs() <= 1. { lines * NOTCH } else { lines };
                (whole(lines.x), whole(lines.y))
            }
            ScrollDelta::Pixels(pixels) => (pixels.x / cell.width, pixels.y / cell.height),
        };
        if event.modifiers.shift && side == 0. {
            (side, down) = (down * 2., 0.);
        }
        if down != 0. {
            self.scroll_rows(f64::from(-down));
        }
        if side != 0. && self.layouts.wrap().is_none() {
            let most = (self.widest + SIDE - view.columns).max(self.scroll.left).max(0.);
            self.scroll.left = (self.scroll.left - f64::from(side)).clamp(0., most);
        }
        cx.stop_propagation();
        cx.notify();
    }
}

/// Where the thumb begins, and its length. `most`: what can be above the view.
fn thumb(track: Pixels, seen: f64, above: f64, most: f64) -> (Pixels, Pixels) {
    let part = seen / (most + seen);
    let length = (track * part as f32).max(SHORTEST_THUMB).min(track);
    ((track - length) * (above / most.max(1.)).clamp(0., 1.) as f32, length)
}
