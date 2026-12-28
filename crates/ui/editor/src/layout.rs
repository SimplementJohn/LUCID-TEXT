//! Where the characters of a line are, in cells, and where a line that is too long goes on. No pixels, no font.

use std::{collections::HashMap, ops::Range, rc::Rc};

use buffer::{LF, Rope, motion};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// Columns from one tab stop to the next.
pub const TAB: usize = 4;
/// Bytes. A longer line is not read as a whole: its characters all get the same width, and it is cut where the view
/// ends, not between words.
const LONG: usize = 10_000;
/// Lines that are remembered.
const REMEMBERED: usize = 4096;

/// A place in the view of the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    pub line: usize,
    /// Of the line, when it takes several.
    pub row: usize,
    /// In cells, from the left of the text.
    pub column: usize,
}

/// Some characters that are drawn together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub column: usize,
    /// In the line, in bytes.
    pub start: usize,
    pub text: String,
    pub form: Form,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// Characters of one cell each.
    Run,
    /// One character, which may be wide or have accents of their own.
    Alone,
    /// Stands for a character that has no form.
    Sign,
}

struct Row {
    start: usize,
    /// The column of the line at which it begins.
    column: usize,
}

struct Short {
    text: Box<str>,
    /// Byte and column of each character, and of the end. Not kept when each byte is a cell.
    cells: Option<Vec<(u32, u32)>>,
    rows: Vec<Row>,
    /// Where all rows but the first begin.
    hang: usize,
}

struct Long {
    text: Rope,
    start: usize,
    len: usize,
    /// All widths count in UTF-16 units: the rope knows them without reading the text.
    first_unit: usize,
    units: usize,
    /// Cells of one unit: two when most characters are wide ones.
    cell: usize,
    /// In one row.
    row_units: usize,
}

#[derive(Clone)]
enum Shape {
    Short(Rc<Short>),
    Long(Rc<Long>),
}

/// One line of the text. Offsets are bytes in the line.
#[derive(Clone)]
pub struct Line(Shape);

impl Short {
    fn new(text: String, wrap: Option<usize>) -> Self {
        let is_plain = text.bytes().all(|byte| (0x20..0x7f).contains(&byte));
        let cells = (!is_plain).then(|| {
            let mut column = 0;
            let mut cells = Vec::with_capacity(text.len() + 1);
            for (start, character) in text.grapheme_indices(true) {
                cells.push((start as u32, column as u32));
                column += width(character, column);
            }
            cells.push((text.len() as u32, column as u32));
            cells
        });
        let mut line = Self {
            text: text.into(),
            cells,
            rows: vec![Row { start: 0, column: 0 }],
            hang: 0,
        };
        if let Some(wrap) = wrap {
            line.wrap(wrap.max(2));
        }
        line
    }

    fn wrap(&mut self, most: usize) {
        if self.width() <= most {
            return;
        }
        let blank = self
            .text
            .bytes()
            .take_while(|byte| matches!(byte, b' ' | b'\t'))
            .count();
        let blank = self.column(blank);
        self.hang = if blank > most / 2 { 0 } else { blank };
        let mut rows = vec![Row { start: 0, column: 0 }];
        let (mut room, mut row_start) = (most, (0, 0));
        let mut stop = None;
        let mut was_blank = false;
        for (start, character) in self.text.grapheme_indices(true) {
            let column = self.column(start);
            let is_blank = matches!(character, " " | "\t");
            let is_wide = !character.is_ascii() && character.width() > 1;
            if (was_blank && !is_blank || is_wide) && start > row_start.0 {
                stop = Some((start, column));
            }
            was_blank = is_blank;
            // Blanks at the end of a row may go over it.
            if !is_blank && column + width(character, column) > row_start.1 + room && start > row_start.0 {
                row_start = stop.take().unwrap_or((start, column));
                room = most - self.hang;
                rows.push(Row {
                    start: row_start.0,
                    column: row_start.1,
                });
            }
        }
        self.rows = rows;
    }

    fn width(&self) -> usize {
        self.column(self.text.len())
    }

    fn column(&self, byte: usize) -> usize {
        let Some(cells) = &self.cells else { return byte };
        let next = cells.partition_point(|(start, _)| *start as usize <= byte);
        cells[next.saturating_sub(1)].1 as usize
    }

    /// The character over this column, and the one after it.
    fn around(&self, column: usize) -> [(usize, usize); 2] {
        let Some(cells) = &self.cells else {
            let at = column.min(self.text.len());
            let next = (at + 1).min(self.text.len());
            return [(at, at), (next, next)];
        };
        let next = cells.partition_point(|(_, start)| *start as usize <= column);
        let cell = |index: usize| {
            let (byte, column) = cells[index.min(cells.len() - 1)];
            (byte as usize, column as usize)
        };
        [cell(next.saturating_sub(1)), cell(next)]
    }
}

/// In cells.
fn width(character: &str, column: usize) -> usize {
    match character {
        "\t" => TAB - column % TAB,
        _ if character.is_ascii() => 1,
        _ => character.width().clamp(1, 2),
    }
}

impl Long {
    fn new(text: &Rope, range: Range<usize>, wrap: Option<usize>) -> Self {
        let first_unit = text.byte_to_utf16_idx(range.start);
        let units = text.byte_to_utf16_idx(range.end) - first_unit;
        // Three bytes each: the writings of the far East.
        let cell = if range.len() > units * 2 { 2 } else { 1 };
        Self {
            text: text.clone(),
            start: range.start,
            len: range.len(),
            first_unit,
            units,
            cell,
            row_units: wrap.map_or(usize::MAX, |wrap| (wrap / cell).max(1)),
        }
    }

    fn unit(&self, byte: usize) -> usize {
        self.text.byte_to_utf16_idx(self.start + byte.min(self.len)) - self.first_unit
    }

    fn byte(&self, unit: usize) -> usize {
        let unit = unit.min(self.units);
        let byte = self.text.utf16_to_byte_idx(self.first_unit + unit);
        self.text.floor_char_boundary(byte) - self.start
    }
}

impl Line {
    pub fn len(&self) -> usize {
        match &self.0 {
            Shape::Short(line) => line.text.len(),
            Shape::Long(line) => line.len,
        }
    }

    pub fn rows(&self) -> usize {
        match &self.0 {
            Shape::Short(line) => line.rows.len(),
            // The caret has room after the last character.
            Shape::Long(line) if line.row_units < usize::MAX => line.units / line.row_units + 1,
            Shape::Long(_) => 1,
        }
    }

    /// Where the text of a row begins, in cells.
    fn hang(&self, row: usize) -> usize {
        match &self.0 {
            Shape::Short(line) if row > 0 => line.hang,
            _ => 0,
        }
    }

    pub fn row_range(&self, row: usize) -> Range<usize> {
        match &self.0 {
            Shape::Short(line) => {
                let end = line.rows.get(row + 1).map_or(line.text.len(), |next| next.start);
                line.rows[row].start..end
            }
            Shape::Long(line) if line.row_units < usize::MAX => {
                line.byte(row * line.row_units)..line.byte((row + 1) * line.row_units)
            }
            Shape::Long(line) => 0..line.len,
        }
    }

    /// Row and column. Between two rows it is the start of the second one.
    pub fn place(&self, byte: usize) -> (usize, usize) {
        match &self.0 {
            Shape::Short(line) => {
                let row = line.rows.partition_point(|row| row.start <= byte) - 1;
                (row, line.column(byte) - line.rows[row].column + self.hang(row))
            }
            Shape::Long(line) => {
                let unit = line.unit(byte);
                (unit / line.row_units, unit % line.row_units * line.cell)
            }
        }
    }

    /// Where a row ends, in cells.
    pub fn row_width(&self, row: usize) -> usize {
        match &self.0 {
            Shape::Short(line) => line.column(self.row_range(row).end) - line.rows[row].column + self.hang(row),
            Shape::Long(line) => {
                (line.units - (row.saturating_mul(line.row_units)).min(line.units)).min(line.row_units) * line.cell
            }
        }
    }

    /// The place between two characters that is nearest.
    pub fn byte_at(&self, row: usize, column: f64) -> usize {
        let row = row.min(self.rows() - 1);
        let column = (column - self.hang(row) as f64).max(0.);
        match &self.0 {
            Shape::Short(line) => {
                let first = line.rows[row].column;
                let wanted = first as f64 + column;
                // Saturates.
                let [before, after] = line.around(wanted as usize);
                let is_after = wanted - before.1 as f64 > (after.1 - before.1) as f64 / 2.;
                let byte = if is_after { after.0 } else { before.0 };
                let end = self.row_range(row).end;
                if byte < end || row + 1 == line.rows.len() {
                    byte
                } else {
                    // The end of the row is the start of the next one.
                    line.around(line.column(end) - 1)[0].0.max(line.rows[row].start)
                }
            }
            Shape::Long(line) => {
                let unit = ((column / line.cell as f64).round() as usize).min(line.row_units - 1);
                line.byte((row.saturating_mul(line.row_units)).saturating_add(unit))
            }
        }
    }

    /// What there is to draw in these columns of a row.
    pub fn pieces(&self, row: usize, columns: Range<usize>) -> Vec<Piece> {
        let range = self.row_range(row);
        let hang = self.hang(row);
        let columns = columns.start.saturating_sub(hang)..columns.end.saturating_sub(hang);
        match &self.0 {
            Shape::Short(line) => {
                let first = line.rows[row].column;
                let start = line.around(first + columns.start)[0].0.max(range.start);
                let end = line.around(first + columns.end)[1].0.min(range.end);
                let text = line.text.get(start..end).unwrap_or_default();
                let place = |byte: usize| line.column(byte) - first + hang;
                pieces(text, start, line.cells.is_none(), place)
            }
            Shape::Long(line) => {
                let first = row.saturating_mul(line.row_units);
                let unit = |column: usize| first.saturating_add(column / line.cell);
                let start = line.byte(unit(columns.start)).max(range.start);
                let end = line.byte(unit(columns.end) + 1).min(range.end);
                if start >= end {
                    return Vec::new();
                }
                let text = line.text.slice(line.start + start..line.start + end).to_string();
                let place = |byte: usize| (line.unit(byte) - first) * line.cell;
                pieces(&text, start, false, place)
            }
        }
    }
}

/// Characters of one cell are drawn together, each other one alone: its font may give it another width.
fn pieces(text: &str, start: usize, is_plain: bool, place: impl Fn(usize) -> usize) -> Vec<Piece> {
    let piece = |at: usize, text: &str, form: Form| Piece {
        column: place(start + at),
        start: start + at,
        text: text.to_owned(),
        form,
    };
    if is_plain {
        return (!text.is_empty())
            .then(|| piece(0, text, Form::Run))
            .into_iter()
            .collect();
    }
    let mut pieces: Vec<Piece> = Vec::new();
    let mut together = false;
    for (at, character) in text.grapheme_indices(true) {
        let mut parts = character.chars();
        let (first, is_one) = (parts.next().unwrap_or_default(), parts.next().is_none());
        if first == '\t' {
            together = false;
        } else if first.is_control() {
            let sign = match u32::from(first) {
                code @ 0..0x20 => char::from_u32(0x2400 + code),
                0x7f => Some('\u{2421}'),
                _ => Some('\u{fffd}'),
            };
            pieces.push(piece(at, &sign.unwrap_or(' ').to_string(), Form::Sign));
            together = false;
        } else if is_one && (first.is_ascii() || character.width() == 1) {
            match pieces.last_mut().filter(|_| together) {
                Some(last) => last.text.push(first),
                None => pieces.push(piece(at, character, Form::Run)),
            }
            together = true;
        } else {
            pieces.push(piece(at, character, Form::Alone));
            together = false;
        }
    }
    pieces
}

/// The lines of the text as they are shown.
#[derive(Default)]
pub struct Layouts {
    /// Cells in a row. Lines are not cut without it.
    wrap: Option<usize>,
    lines: HashMap<Box<str>, Line>,
}

impl Layouts {
    pub fn wrap(&self) -> Option<usize> {
        self.wrap
    }

    pub fn set_wrap(&mut self, wrap: Option<usize>) {
        if std::mem::replace(&mut self.wrap, wrap) != wrap {
            self.lines.clear();
        }
    }

    pub fn line(&mut self, text: &Rope, line: usize) -> Line {
        let start = text.line_to_byte_idx(line, LF);
        let end = motion::end_of_line(text, line);
        if end - start > LONG {
            return Line(Shape::Long(Rc::new(Long::new(text, start..end, self.wrap))));
        }
        let slice = text.slice(start..end);
        let content = slice
            .as_str()
            .map_or_else(|| slice.to_string().into(), std::borrow::Cow::Borrowed);
        if let Some(line) = self.lines.get(&*content) {
            return line.clone();
        }
        if self.lines.len() >= REMEMBERED {
            self.lines.clear();
        }
        let line = Line(Shape::Short(Rc::new(Short::new(
            content.clone().into_owned(),
            self.wrap,
        ))));
        self.lines.insert(content.into(), line.clone());
        line
    }

    pub fn place(&mut self, text: &Rope, offset: usize) -> Place {
        let at = text.byte_to_line_idx(offset, LF);
        let start = text.line_to_byte_idx(at, LF);
        let end = motion::end_of_line(text, at);
        let (row, column) = self.line(text, at).place(offset.min(end) - start);
        Place { line: at, row, column }
    }

    pub fn offset(&mut self, text: &Rope, line: usize, row: usize, column: f64) -> usize {
        text.line_to_byte_idx(line, LF) + self.line(text, line).byte_at(row, column)
    }

    fn rows(&mut self, text: &Rope, line: usize) -> usize {
        match self.wrap {
            Some(_) => self.line(text, line).rows(),
            None => 1,
        }
    }

    /// Goes some rows up or down, and stops at the first and at the last one. Also says how many rows it went.
    pub fn walk(&mut self, text: &Rope, line: usize, row: usize, by: isize) -> (usize, usize, isize) {
        let last = text.len_lines(LF) - 1;
        if self.wrap.is_none() {
            let to = line.saturating_add_signed(by).min(last);
            return (to, 0, to as isize - line as isize);
        }
        let (mut line, mut row, mut left) = (line, row, by.unsigned_abs());
        loop {
            let room = if by < 0 { row } else { self.rows(text, line) - 1 - row };
            if left <= room {
                row = if by < 0 { row - left } else { row + left };
                return (line, row, by);
            }
            if by < 0 && line == 0 || by >= 0 && line == last {
                row = if by < 0 { 0 } else { row + room };
                return (line, row, by.signum() * (by.unsigned_abs() - left + room) as isize);
            }
            left -= room + 1;
            if by < 0 {
                line -= 1;
                row = self.rows(text, line) - 1;
            } else {
                line += 1;
                row = 0;
            }
        }
    }

    /// Rows from one place down to another one, `None` when there are more than `most`.
    pub fn distance(&mut self, text: &Rope, from: (usize, usize), to: (usize, usize), most: usize) -> Option<usize> {
        if to < from {
            return None;
        }
        if self.wrap.is_none() {
            return Some(to.0 - from.0).filter(|rows| *rows <= most);
        }
        let mut rows = to.1;
        for line in from.0..to.0 {
            rows += self.rows(text, line);
            if rows > most + from.1 {
                return None;
            }
        }
        Some(rows - from.1).filter(|rows| *rows <= most)
    }

    /// About how many rows there are above a line, without reading them.
    pub fn estimate(&self, text: &Rope, line: usize) -> f64 {
        match self.wrap {
            Some(wrap) if line < text.len_lines(LF) => {
                line as f64 + text.line_to_byte_idx(line, LF) as f64 / wrap as f64
            }
            Some(wrap) => line as f64 + text.len() as f64 / wrap as f64,
            None => line as f64,
        }
    }

    /// The line for an estimate, and how far in it, from 0 to 1.
    pub fn at_estimate(&self, text: &Rope, rows: f64) -> (usize, f64) {
        let count = text.len_lines(LF);
        let (mut low, mut high) = (0, count);
        while low + 1 < high {
            let middle = low.midpoint(high);
            if self.estimate(text, middle) <= rows {
                low = middle;
            } else {
                high = middle;
            }
        }
        let (start, end) = (self.estimate(text, low), self.estimate(text, low + 1));
        (low, ((rows - start) / (end - start)).clamp(0., 1.))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, wrap: Option<usize>) -> Line {
        let mut layouts = Layouts::default();
        layouts.set_wrap(wrap);
        layouts.line(&Rope::from_str(text), 0)
    }

    fn rows(text: &str, wrap: usize) -> Vec<String> {
        let line = line(text, Some(wrap));
        (0..line.rows())
            .map(|row| text[line.row_range(row)].to_owned())
            .collect()
    }

    #[test]
    fn tabs_and_wide_characters_take_their_cells() {
        let text = "a\tb\t漢é👨‍👩‍👧x";
        let line = line(text, None);
        let at = |part: &str| line.place(text.find(part).unwrap()).1;
        assert_eq!([at("b"), at("漢"), at("é"), at("👨"), at("x")], [4, 8, 10, 11, 13]);
        assert_eq!(line.byte_at(0, 2.), 1);
        assert_eq!(line.byte_at(0, 3.), 2);
        assert_eq!(line.byte_at(0, 99.), text.len());
        let pieces = line.pieces(0, 0..100);
        let shown: Vec<_> = pieces.iter().map(|piece| (piece.column, piece.text.as_str())).collect();
        assert_eq!(shown, [(0, "a"), (4, "b"), (8, "漢"), (10, "é"), (11, "👨‍👩‍👧"), (13, "x")]);
        assert_eq!(
            super::Layouts::default()
                .line(&Rope::from_str("a\0b"), 0)
                .pieces(0, 0..9)[1]
                .text,
            "␀"
        );
    }

    #[test]
    fn lines_are_cut_between_words() {
        assert_eq!(rows("one two three", 8), ["one two ", "three"]);
        assert_eq!(rows("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(rows("ab cdefghij", 4), ["ab ", "cdef", "ghij"]);
        assert_eq!(rows("  one two", 6), ["  one ", "two"]);
        assert_eq!(rows("漢漢漢", 4), ["漢漢", "漢"]);
        let line = line("  one two", Some(6));
        // Under the first word, not under the blank.
        assert_eq!(line.place(6), (1, 2));
        assert_eq!(line.byte_at(1, 0.), 6);
        // The end of a row is a place before its last blank.
        assert_eq!(line.byte_at(0, 50.), 5);
    }

    #[test]
    fn a_line_of_a_megabyte_is_not_read() {
        let text = Rope::from_str(&"0123456789".repeat(100_000));
        let mut layouts = Layouts::default();
        let whole = layouts.line(&text, 0);
        assert_eq!(whole.place(500_007), (0, 500_007));
        let pieces = whole.pieces(0, 500_000..500_010);
        assert_eq!((pieces.len(), pieces[0].column), (1, 500_000));
        assert!(pieces[0].text.len() < 20);
        layouts.set_wrap(Some(80));
        let cut = layouts.line(&text, 0);
        assert_eq!(cut.rows(), 12_501);
        assert_eq!(cut.place(161), (2, 1));
        assert_eq!(cut.byte_at(2, 1.2), 161);
        assert_eq!(cut.pieces(2, 0..100)[0].text.len(), 80);
        let wide = Rope::from_str(&"漢é".repeat(10_000));
        let line = layouts.line(&wide, 0);
        let (row, column) = line.place(50_000);
        assert_eq!(line.byte_at(row, column as f64), 50_000);
    }

    #[test]
    fn walks_over_rows() {
        let text = Rope::from_str("aaaa bbbb cccc\nd\neeee ffff");
        let mut layouts = Layouts::default();
        assert_eq!(layouts.walk(&text, 0, 0, 5), (2, 0, 2));
        layouts.set_wrap(Some(5));
        assert_eq!(layouts.walk(&text, 0, 1, 2), (1, 0, 2));
        assert_eq!(layouts.walk(&text, 2, 1, -3), (0, 2, -3));
        assert_eq!(layouts.walk(&text, 0, 1, -9), (0, 0, -1));
        assert_eq!(layouts.walk(&text, 0, 2, 9), (2, 1, 3));
        assert_eq!(layouts.distance(&text, (0, 1), (2, 1), 50), Some(4));
        assert_eq!(layouts.distance(&text, (0, 1), (2, 1), 3), None);
    }

    #[test]
    fn the_estimate_goes_both_ways() {
        let text = Rope::from_str(&format!("a\n{}\nb\n", "x".repeat(5000)));
        let mut layouts = Layouts::default();
        layouts.set_wrap(Some(100));
        let (line, part) = layouts.at_estimate(&text, layouts.estimate(&text, 1) + 25.);
        assert!(line == 1 && (0.45..0.55).contains(&part), "{line} {part}");
        assert_eq!(layouts.at_estimate(&text, 1e9).0, 3);
    }
}
