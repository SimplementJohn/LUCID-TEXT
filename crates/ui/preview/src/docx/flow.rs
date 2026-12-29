//! Puts the blocks of a document on its pages: columns, notes at the foot, tables that go on, headers and footers.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use gpui_kit::TextSystem;

use super::layout::{Float, Layout, Lines, float, is_joined, next_format, space};
use super::model::{
    Across, Anchor, Block, Break, Cell, Count, Document, Drawing, Format, From, Inline, LinkId, Paragraph, Part, Place,
    Section, Start, Table, numeral,
};
use super::page::{Beside, Item, Page, Pages, Strip};
use super::rows::{LaidRow, down};
use crate::route::{P, Rect};

/// A file that asks for more is wrong, or wants to be.
const MOST_PAGES: usize = 20_000;
const MOST_FLOATS: usize = 400;
/// Rows of one table that are laid out for the first pages.
const FIRST_ROWS: usize = 150;
/// Headings one after the other, that stay with what follows them.
const LONGEST_CHAIN: usize = 12;
/// Around the line above the notes.
const ABOVE_NOTES: f32 = 12.;
const SLACK: f32 = 0.5;

/// Where the number of a note leads.
pub fn note_mark(index: usize) -> Arc<str> {
    format!("note {index}").into()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stop {
    /// The pages that were asked for are there.
    Enough,
    /// The columns are too short for the text.
    Over,
}

type Goes = Result<(), Stop>;

/// What was there before a try.
struct Before {
    pages: usize,
    items: [usize; 3],
    y: f32,
    column: usize,
    column_top: f32,
    is_empty: bool,
    keeps_space: bool,
    floats: usize,
    notes: usize,
    notes_high: f32,
    ends: usize,
}

/// Of each page.
struct About {
    section: usize,
    number: String,
    /// Of its section: 0 for the first page.
    turn: usize,
    /// Even pages may have headers of their own.
    is_even: bool,
}

struct Flow<'a> {
    layout: Layout<'a>,
    out: Pages,
    abouts: Vec<About>,
    most: usize,
    section: usize,
    number: usize,
    turn: usize,
    column: usize,
    column_top: f32,
    top: f32,
    bottom: f32,
    /// The columns end here, for a try.
    limit: Option<f32>,
    y: f32,
    /// How far down each column goes.
    filled: Vec<f32>,
    /// Nothing is in this column yet.
    is_empty: bool,
    /// Space above the first paragraph is shown: the user began the page, not the text.
    keeps_space: bool,
    /// From the corner of the page.
    floats: Vec<Float>,
    notes: Vec<Strip>,
    notes_high: f32,
    /// Notes that had no room on their page.
    carried: Vec<Strip>,
    ends: Vec<usize>,
    bands: HashMap<(usize, u32), f32>,
}

/// The first pages, or all of them. Slow.
pub fn lay(document: &Document, text: Arc<TextSystem>, most: Option<usize>) -> Pages {
    let mut layout = Layout::new(document, text);
    if most.is_some() {
        layout.most_rows = FIRST_ROWS;
    }
    if document.pages == 0 {
        // Not known before the end.
        layout.pages = "…".to_owned();
    }
    let mut flow = Flow {
        layout,
        out: Pages {
            headings: vec![None; document.headings.len()],
            ..Pages::default()
        },
        abouts: Vec::new(),
        most: most.unwrap_or(MOST_PAGES),
        section: 0,
        number: 0,
        turn: 0,
        column: 0,
        column_top: 0.,
        top: 0.,
        bottom: 0.,
        limit: None,
        y: 0.,
        filled: Vec::new(),
        is_empty: true,
        keeps_space: true,
        floats: Vec::new(),
        notes: Vec::new(),
        notes_high: 0.,
        carried: Vec::new(),
        ends: Vec::new(),
        bands: HashMap::new(),
    };
    let went = flow.sections();
    flow.close_page();
    flow.out.is_whole = went.is_ok();
    if went.is_ok() || most.is_none() {
        flow.layout.pages = flow.out.pages.len().to_string();
    }
    flow.dress();
    let looks = 0..document.looks.len();
    let layout = &mut flow.layout;
    flow.out.fonts = looks.map(|look| layout.measure.font(document, look as u32)).collect();
    for (name, place) in &flow.out.marks {
        let heading = name
            .strip_prefix("heading ")
            .and_then(|index| index.parse::<usize>().ok());
        if let Some(heading) = heading.and_then(|index| flow.out.headings.get_mut(index)) {
            *heading = Some(*place);
        }
    }
    flow.out
}

impl<'a> Flow<'a> {
    fn section(&self) -> &'a Section {
        &self.layout.document.sections[self.section]
    }

    fn sections(&mut self) -> Goes {
        let sections = &self.layout.document.sections;
        for (index, section) in sections.iter().enumerate() {
            self.begin(index)?;
            let is_balanced =
                section.columns.len() > 1 && sections.get(index + 1).is_some_and(|next| next.start == Start::Here);
            if !is_balanced || !self.balanced(&section.blocks)? {
                self.blocks(&section.blocks)?;
            }
        }
        if !self.ends.is_empty() {
            // The notes at the end, below a line.
            self.y += ABOVE_NOTES;
            let (x, _) = self.place();
            let line = notes_line(P::new(x, self.y));
            self.page().items.push(line);
            self.y += ABOVE_NOTES;
            for note in std::mem::take(&mut self.ends) {
                let place = (self.out.pages.len() - 1, self.y);
                self.out.marks.insert(note_mark(note), place);
                self.blocks(&self.layout.document.notes[note].blocks)?;
            }
        }
        if !self.carried.is_empty() {
            self.new_page(false)?;
        }
        Ok(())
    }

    /// The columns of a section that ends on the page are as long as each other. `false`: it goes over more pages.
    fn balanced(&mut self, blocks: &'a [Block]) -> Result<bool, Stop> {
        let before = self.before();
        let most = std::mem::replace(&mut self.most, self.out.pages.len());
        let went = self.blocks(blocks);
        self.most = most;
        let used: f32 = self.filled.iter().map(|low| (low - self.column_top).max(0.)).sum();
        self.back(&before);
        if went.is_err() {
            return Ok(false);
        }
        let mut high = used / self.section().columns.len() as f32;
        for _ in 0..60 {
            self.limit = Some(self.column_top + high + 1.);
            let went = self.blocks(blocks);
            self.limit = None;
            if went.is_ok() {
                return Ok(true);
            }
            self.back(&before);
            high += 8.;
        }
        Ok(false)
    }

    fn before(&mut self) -> Before {
        let page = self.page();
        let items = [page.behind.len(), page.items.len(), page.front.len()];
        Before {
            pages: self.out.pages.len(),
            items,
            y: self.y,
            column: self.column,
            column_top: self.column_top,
            is_empty: self.is_empty,
            keeps_space: self.keeps_space,
            floats: self.floats.len(),
            notes: self.notes.len(),
            notes_high: self.notes_high,
            ends: self.ends.len(),
        }
    }

    fn back(&mut self, before: &Before) {
        self.out.pages.truncate(before.pages);
        self.abouts.truncate(before.pages);
        let page = self.page();
        page.behind.truncate(before.items[0]);
        page.items.truncate(before.items[1]);
        page.front.truncate(before.items[2]);
        self.y = before.y;
        self.column = before.column;
        self.column_top = before.column_top;
        self.is_empty = before.is_empty;
        self.keeps_space = before.keeps_space;
        self.floats.truncate(before.floats);
        self.notes.truncate(before.notes);
        self.notes_high = before.notes_high;
        self.ends.truncate(before.ends);
        self.carried.clear();
        self.filled = vec![self.column_top; self.section().columns.len()];
    }

    fn begin(&mut self, index: usize) -> Goes {
        let sections = &self.layout.document.sections;
        let section = &sections[index];
        let last = (index > 0).then(|| &sections[index - 1]);
        let is_alike = last.is_some_and(|last| last.width == section.width && last.height == section.height);
        if is_alike && matches!(section.start, Start::Here | Start::Column) {
            if section.start == Start::Column && self.column + 1 < self.section().columns.len() {
                self.section = index;
                return self.next_column(true);
            }
            if section.start == Start::Here {
                self.part_columns();
                // Below the longest of the columns.
                let low = self.filled.iter().copied().fold(self.y, f32::max);
                self.section = index;
                self.column = 0;
                self.y = low;
                self.column_top = low;
                self.filled = vec![low; section.columns.len()];
                if let Some(first) = section.first_number {
                    self.number = first;
                }
                self.turn = 0;
                return Ok(());
            }
        }
        if index > 0 {
            self.part_columns();
        }
        self.section = index;
        self.turn = 0;
        // The new page adds one.
        if let Some(first) = section.first_number {
            self.number = first.wrapping_sub(1);
        }
        let next = self.number.wrapping_add(1);
        let is_wrong = match section.start {
            Start::Odd => next.is_multiple_of(2),
            Start::Even => !next.is_multiple_of(2),
            _ => false,
        };
        if is_wrong && index > 0 {
            self.new_page(true)?;
        }
        self.new_page(true)
    }

    fn page(&mut self) -> &mut Page {
        if self.out.pages.is_empty() {
            self.out.pages.push(Page::default());
            self.abouts.push(About {
                section: 0,
                number: String::new(),
                turn: 0,
                is_even: false,
            });
        }
        let last = self.out.pages.len() - 1;
        &mut self.out.pages[last]
    }

    /// The left of this column and its width.
    fn place(&self) -> (f32, f32) {
        let section = self.section();
        let (x, width) = section.columns[self.column.min(section.columns.len() - 1)];
        (section.margins[3] + x, width)
    }

    /// Where the text ends.
    fn low(&self) -> f32 {
        let notes = if self.notes.is_empty() {
            0.
        } else {
            self.notes_high + ABOVE_NOTES
        };
        self.limit.unwrap_or(f32::MAX).min(self.bottom - notes)
    }

    fn new_page(&mut self, is_wanted: bool) -> Goes {
        if self.limit.is_some() {
            return Err(Stop::Over);
        }
        self.close_page();
        if self.out.pages.len() >= self.most.min(MOST_PAGES) {
            return Err(Stop::Enough);
        }
        let section = self.section();
        self.number = self.number.wrapping_add(1);
        let number = numeral(self.number, section.numbers);
        let about = About {
            section: self.section,
            number: number.clone(),
            turn: self.turn,
            is_even: self.number.is_multiple_of(2),
        };
        self.turn += 1;
        self.layout.page = number;
        let (header, footer) = bands(self.layout.document, section, &about);
        let wide = section.width - section.margins[1] - section.margins[3];
        let above = header.map_or(0., |blocks| self.band_height(blocks, wide) + section.header);
        let below = footer.map_or(0., |blocks| self.band_height(blocks, wide) + section.footer);
        let [top, _, bottom, _] = section.margins;
        // A header that is too high moves the text, unless its place was fixed by a number below zero.
        self.top = if top < 0. { -top } else { top.max(above) };
        self.bottom = section.height - if bottom < 0. { -bottom } else { bottom.max(below) };
        if self.bottom - self.top < 60. {
            // There must be room for a line, or there would be no end.
            self.top = top.abs().min(section.height / 3.);
            self.bottom = section.height - bottom.abs().min(section.height / 3.);
        }
        self.abouts.push(about);
        self.out.pages.push(Page {
            width: section.width,
            height: section.height,
            ..Page::default()
        });
        self.column = 0;
        self.column_top = self.top;
        self.y = self.top;
        self.filled = vec![self.top; section.columns.len()];
        self.is_empty = true;
        self.keeps_space = is_wanted;
        let carried = std::mem::take(&mut self.carried);
        self.add_note(carried);
        Ok(())
    }

    fn next_column(&mut self, is_wanted: bool) -> Goes {
        if self.column + 1 >= self.section().columns.len() {
            return self.new_page(is_wanted);
        }
        self.column += 1;
        self.y = self.column_top;
        self.is_empty = true;
        self.keeps_space = is_wanted;
        Ok(())
    }

    /// The lines between the columns, once it is known how long they are.
    fn part_columns(&mut self) {
        let section = self.section();
        let used = self.filled.iter().filter(|low| **low > self.column_top).count();
        if !section.is_parted || used < 2 {
            return;
        }
        let low = self.filled.iter().copied().fold(0., f32::max);
        let top = self.column_top;
        let lines: Vec<Item> = section
            .columns
            .windows(2)
            .map(|pair| {
                let x = section.margins[3] + (pair[0].0 + pair[0].1 + pair[1].0) / 2.;
                plain_line(P::new(x, top), P::new(x, low))
            })
            .collect();
        self.page().items.extend(lines);
    }

    /// The notes go to the foot of the page.
    fn close_page(&mut self) {
        if self.out.pages.is_empty() {
            return;
        }
        self.part_columns();
        self.filled.clear();
        let section = self.section();
        let free = self.bottom - self.y - self.notes_high;
        let is_alone = self.abouts.last().is_some_and(|about| about.section == self.section);
        if section.align != Across::Top && section.columns.len() == 1 && free > 0. && is_alone {
            let down = if section.align == Across::Middle {
                free / 2.
            } else {
                free
            };
            for item in &mut self.page().items {
                item.move_by(P::new(0., down));
            }
            let page = self.out.pages.len() - 1;
            for (at, y) in self.out.marks.values_mut() {
                if *at == page {
                    *y += down;
                }
            }
        }
        if !self.notes.is_empty() {
            let x = section.margins[3];
            let mut y = self.bottom - self.notes_high;
            let line = notes_line(P::new(x, y - ABOVE_NOTES / 2.));
            self.page().items.push(line);
            for strip in std::mem::take(&mut self.notes) {
                let height = strip.height;
                self.put(strip, P::new(x, y));
                y += height;
            }
        }
        self.notes_high = 0.;
        self.floats.clear();
        self.is_empty = true;
    }

    /// The things of a strip, whose corner is here on this page.
    fn put(&mut self, strip: Strip, at: P) {
        let page = self.out.pages.len().saturating_sub(1);
        for name in strip.marks {
            self.out.marks.insert(name, (page, at.y));
        }
        let into = self.page();
        into.items.extend(strip.items.into_iter().map(|mut item| {
            item.move_by(at);
            item
        }));
    }

    /// Lines of a note, as many as there is room for.
    fn add_note(&mut self, strips: Vec<Strip>) {
        // The text keeps a part of the page, whatever there is to note.
        let most = (self.bottom - self.top) * 0.7;
        let mut strips = strips.into_iter();
        for strip in strips.by_ref() {
            let is_over = self.notes_high + strip.height > most
                || self.y + self.notes_high + strip.height + ABOVE_NOTES > self.bottom + SLACK;
            if is_over && !(self.notes.is_empty() && self.is_empty) {
                self.carried.push(strip);
                break;
            }
            self.notes_high += strip.height;
            self.notes.push(strip);
        }
        self.carried.extend(strips);
    }

    fn note(&mut self, index: usize) -> Vec<Strip> {
        let section = self.section();
        let width = section.width - section.margins[1] - section.margins[3];
        let note = &self.layout.document.notes[index];
        let mut strips = self.layout.stack(&note.blocks, width, None).0;
        if let Some(first) = strips.first_mut() {
            first.marks.push(note_mark(index));
        }
        strips
    }

    /// The notes of a line, and how high they are.
    fn notes_of(&mut self, strip: &Strip) -> (Vec<Strip>, f32) {
        let mut strips = Vec::new();
        for index in &strip.notes {
            if !self.layout.document.notes[*index].is_end {
                strips.extend(self.note(*index));
            }
        }
        let height: f32 = strips.iter().map(|strip| strip.height).sum();
        let first = if self.notes.is_empty() && !strips.is_empty() {
            ABOVE_NOTES
        } else {
            0.
        };
        // A long one goes on at the next page.
        (strips, height.min((self.bottom - self.top) * 0.3) + first)
    }

    fn put_notes(&mut self, strip: &Strip) {
        let ends = strip.notes.iter().copied();
        let ends: Vec<usize> = ends.filter(|note| self.layout.document.notes[*note].is_end).collect();
        self.ends.extend(ends);
        let (notes, _) = self.notes_of(strip);
        self.add_note(notes);
    }

    fn blocks(&mut self, blocks: &'a [Block]) -> Goes {
        let mut above: Option<&Format> = None;
        for (index, block) in blocks.iter().enumerate() {
            match block {
                Block::Paragraph(paragraph) => {
                    let format = &paragraph.format;
                    let keeps = |block: Option<&Block>| match block {
                        Some(Block::Paragraph(paragraph)) => paragraph.format.keep_next,
                        _ => false,
                    };
                    let is_next = index > 0 && keeps(blocks.get(index - 1));
                    if format.keep_next && !is_next && !self.is_empty {
                        let needs = space(above, Some(format)) + self.chain(&blocks[index..]);
                        if self.y + needs > self.low() && needs < self.low() - self.column_top {
                            self.next_column(false)?;
                        }
                    }
                    self.paragraph(paragraph, above, next_format(blocks, index))?;
                    above = format.drop_lines.is_none().then_some(format);
                }
                Block::Table(table) => {
                    self.y += space(above, None);
                    self.table(table)?;
                    above = None;
                }
            }
        }
        self.y += space(above, None);
        Ok(())
    }

    /// What must stay on one page with a heading.
    fn chain(&mut self, blocks: &[Block]) -> f32 {
        let (_, width) = self.place();
        let mut height = 0.;
        let mut above: Option<&Format> = None;
        for block in blocks.iter().take(LONGEST_CHAIN) {
            let Block::Paragraph(paragraph) = block else {
                // About a row.
                return height + 28.;
            };
            let format = &paragraph.format;
            if above.is_some() {
                height += space(above, Some(format));
            }
            let mut lines = self.layout.lines(paragraph, None);
            let mut low = 0.;
            let mut count = 0;
            while let Some(strip) = self.layout.next_line(&mut lines, low, width, &[]) {
                low = strip.bottom();
                count += 1;
                // Two lines of the text after it are enough.
                if !format.keep_next && count == 2 {
                    break;
                }
            }
            height += low;
            if !format.keep_next {
                break;
            }
            above = Some(format);
        }
        height
    }

    fn paragraph(&mut self, paragraph: &'a Paragraph, above: Option<&Format>, next: Option<&Format>) -> Goes {
        let format = &paragraph.format;
        if format.page_before && !self.is_empty {
            self.new_page(true)?;
        }
        let mut lines = self.layout.lines(paragraph, None);
        lines.joins_above = above.is_some_and(|above| is_joined(above, format)) && !self.is_empty;
        lines.joins_below = next.is_some_and(|next| is_joined(format, next));
        lines.joined_space = space(Some(format), next);
        let line = self.layout.measure.height(self.layout.document, paragraph.look);
        let before = if lines.joins_above {
            0.
        } else {
            space(above, Some(format))
        };
        let is_over = |flow: &Self| flow.y + before + line.above + line.below > flow.low() + SLACK;
        if !self.is_empty && is_over(self) {
            self.next_column(false)?;
        }
        // Space is not wanted where the text only goes on.
        if !self.is_empty {
            self.y += before;
        } else if self.keeps_space {
            self.y += space(None, Some(format));
        }
        for (drawing, link) in lines.anchored().collect::<Vec<_>>() {
            self.beside(&drawing, link);
        }
        if let Some(count) = format.drop_lines {
            return self.large_letter(&mut lines, count);
        }
        let (x, width) = self.place();
        let is_around =
            |float: &Float, y: f32| float.place.bottom() > y && float.place.x < x + width && float.place.right() > x;
        if self.floats.iter().any(|float| is_around(float, self.y)) {
            self.around(&mut lines)?;
        }
        self.plain(&mut lines)
    }

    /// Lines beside something, one after the other, until there is nothing beside them.
    fn around(&mut self, lines: &mut Lines) -> Goes {
        while !lines.is_done() {
            let (x, width) = self.place();
            let floats: Vec<Float> = self
                .floats
                .iter()
                .filter(|float| float.place.bottom() > self.y)
                .map(|float| Float {
                    place: Rect {
                        x: float.place.x - x,
                        ..float.place
                    },
                    ..*float
                })
                .collect();
            if floats.is_empty() {
                return Ok(());
            }
            let (at, is_first) = (lines.at, lines.is_first);
            let Some(strip) = self.layout.next_line(lines, self.y, width, &floats) else {
                return Ok(());
            };
            let (_, notes) = self.notes_of(&strip);
            if strip.bottom() + notes > self.low() + SLACK && !self.is_empty {
                (lines.at, lines.is_first) = (at, is_first);
                self.next_column(false)?;
                continue;
            }
            self.set_strip(strip.top, strip, x)?;
        }
        Ok(())
    }

    /// Puts a line at this height. What it asks for after it is done.
    fn set_strip(&mut self, top: f32, strip: Strip, x: f32) -> Goes {
        self.y = top + strip.height;
        self.is_empty = false;
        self.fill();
        if !strip.notes.is_empty() {
            self.put_notes(&strip);
        }
        let after = strip.after;
        self.put(strip, P::new(x, top));
        match after {
            Some(Break::Page) => self.new_page(true),
            Some(Break::Column) => self.next_column(true),
            _ => Ok(()),
        }
    }

    fn fill(&mut self) {
        if let Some(low) = self.filled.get_mut(self.column) {
            *low = low.max(self.y);
        }
    }

    /// Lines with nothing beside them. All of them are known, so that none is left alone on a page.
    fn plain(&mut self, lines: &mut Lines) -> Goes {
        let format = lines.format();
        while !lines.is_done() {
            let (x, width) = self.place();
            // Each with the unit where it begins, for a column of another width.
            let mut strips = VecDeque::new();
            let mut low = 0.;
            loop {
                let start = (lines.at, lines.is_first);
                let Some(strip) = self.layout.next_line(lines, low, width, &[]) else {
                    break;
                };
                low = strip.bottom();
                strips.push_back((strip, start));
            }
            let count = strips.len();
            while let Some((first, _)) = strips.front() {
                let base = first.top;
                let is_begin = strips.len() == count;
                // How many have room here.
                let mut fits = 0;
                let mut notes = 0.;
                let mut has_break = false;
                for (strip, _) in &strips {
                    if !strip.notes.is_empty() {
                        notes += self.notes_of(strip).1;
                    }
                    if self.y + strip.bottom() - base + notes > self.low() + SLACK {
                        break;
                    }
                    fits += 1;
                    if strip.after.is_some() {
                        has_break = true;
                        break;
                    }
                }
                let rest = strips.len() - fits;
                let mut takes = fits;
                if rest > 0 && !has_break {
                    if format.keep_lines && is_begin {
                        takes = 0;
                    } else if format.widow {
                        if rest == 1 && count > 2 {
                            takes = fits.saturating_sub(1);
                        }
                        if takes == 1 && is_begin {
                            takes = 0;
                        }
                    }
                }
                if takes == 0 && self.is_empty {
                    takes = fits.max(1);
                }
                let top = self.y;
                for (strip, _) in strips.drain(..takes) {
                    let at = top + strip.top - base;
                    self.set_strip(at, strip, x)?;
                }
                if strips.is_empty() {
                    return Ok(());
                }
                if !has_break {
                    self.next_column(false)?;
                }
                let (next, wide) = self.place();
                if (next, wide) != (x, width) {
                    if let Some((_, start)) = strips.front() {
                        (lines.at, lines.is_first) = *start;
                    }
                    break;
                }
            }
        }
        Ok(())
    }

    fn large_letter(&mut self, lines: &mut Lines, count: u8) -> Goes {
        let (x, width) = self.place();
        let (mut floats, mut strips) = (Vec::new(), Vec::new());
        self.layout.drop(lines, count, 0., width, &mut floats, &mut strips);
        let high = strips.last().map_or(0., Strip::bottom);
        if self.y + high > self.low() && !self.is_empty {
            self.next_column(false)?;
        }
        for mut float in floats {
            float.place.x += x;
            float.place.y += self.y;
            self.floats.push(float);
        }
        for strip in strips {
            let at = P::new(x, self.y + strip.top);
            self.put(strip, at);
        }
        self.is_empty = false;
        Ok(())
    }

    /// Where something is that says its place on the page.
    fn anchored(&self, anchor: &Anchor, size: (f32, f32), y: f32) -> Rect {
        place_in(self.section(), self.place(), anchor, size, y)
    }

    fn beside(&mut self, drawing: &Drawing, link: Option<LinkId>) {
        let Some(anchor) = drawing.anchor else { return };
        let width = if drawing.width >= Drawing::AS_THE_TEXT {
            self.place().1
        } else {
            drawing.width
        };
        let place = self.anchored(&anchor, (width, drawing.height), self.y);
        if self.floats.len() < MOST_FLOATS {
            self.floats.extend(float(drawing, place, 0.));
        }
        let items = self.layout.drawing(drawing, link, P::new(place.x, place.y), width);
        let page = self.page();
        if anchor.is_behind {
            page.behind.extend(items);
        } else {
            page.front.extend(items);
        }
    }

    fn table(&mut self, table: &'a Table) -> Goes {
        let (x, width) = self.place();
        let laid = self.layout.table(table, width, None);
        let whole: f32 = laid.rows.iter().map(|row| row.height).sum();
        let count = laid.rows.len();
        if let Some(anchor) = table.anchor
            && whole < (self.bottom - self.top) * 0.9
        {
            if self.y + whole > self.low() && !self.is_empty && anchor.down.0 == From::Text {
                self.next_column(false)?;
            }
            let place = self.anchored(&anchor, (laid.width, whole), self.y);
            let [top, right, bottom, left] = anchor.away;
            if self.floats.len() < MOST_FLOATS {
                self.floats.push(Float {
                    place: Rect {
                        x: place.x - left,
                        y: place.y - top,
                        w: place.w + left + right,
                        h: place.h + top + bottom,
                    },
                    is_alone: false,
                });
            }
            let mut y = place.y;
            for strip in self.layout.table_strips(table, width, None) {
                let height = strip.height;
                // Its own place across is told by the anchor.
                self.put(strip, P::new(place.x - laid.x, y));
                y += height;
            }
            self.is_empty = false;
            return Ok(());
        }
        let heads: Vec<LaidRow> = laid.rows.iter().take_while(|row| row.is_head).cloned().collect();
        let high: f32 = heads.iter().map(|row| row.height).sum();
        let heads = if heads.len() < laid.rows.len() && high < (self.bottom - self.top) / 2. {
            heads
        } else {
            Vec::new()
        };
        let mut body = Body {
            x: x + laid.x,
            heads,
            open: Vec::new(),
        };
        for (index, row) in laid.rows.into_iter().enumerate() {
            self.row(row, index, &mut body)?;
        }
        if count < table.rows.len() {
            return Err(Stop::Enough);
        }
        Ok(())
    }

    /// The next page, with the heads of the table again.
    fn go_on(&mut self, body: &mut Body) -> Goes {
        let low = self.y;
        for open in &mut body.open {
            // As much of it as there was room for.
            let room = low - open.y - open.cell.insets[2];
            let top = open.cell.insets[0];
            let fits = open
                .strips
                .iter()
                .take_while(|strip| strip.bottom() - open.base + top <= room + SLACK);
            let fits = fits.count();
            let rest = open.strips.split_off(fits);
            let strips = std::mem::replace(&mut open.strips, rest);
            let down = top - open.base;
            let place = Rect {
                x: open.x,
                y: 0.,
                w: open.width,
                h: low - open.y,
            };
            let mut strip = Strip::default();
            self.layout.cell(open.cell, place, strips, down, &mut strip);
            let at = P::new(body.x, open.y);
            self.set_cells(strip, at);
            open.base = open.strips.first().map_or(open.base, |strip| strip.top);
            open.is_cut = true;
        }
        let before = self.place().0;
        self.next_column(false)?;
        body.x += self.place().0 - before;
        for head in body.heads.clone() {
            let height = head.height;
            let mut strip = Strip::default();
            for laid in head.cells {
                let place = Rect {
                    x: laid.x,
                    y: 0.,
                    w: laid.width,
                    h: height,
                };
                let down = down(laid.cell, height, laid.height);
                self.layout.cell(laid.cell, place, laid.strips, down, &mut strip);
            }
            // Marks lead to the first one, and notes are there already.
            strip.marks.clear();
            strip.notes.clear();
            let at = P::new(body.x, self.y);
            self.put(strip, at);
            self.y += height;
        }
        for open in &mut body.open {
            open.y = self.y;
        }
        Ok(())
    }

    fn set_cells(&mut self, strip: Strip, at: P) {
        if !strip.notes.is_empty() {
            self.put_notes(&strip);
        }
        self.put(strip, at);
    }

    fn row(&mut self, row: LaidRow<'a>, index: usize, body: &mut Body<'a>) -> Goes {
        let mut cells = Vec::new();
        for laid in row.cells {
            let part = Open {
                cell: laid.cell,
                x: laid.x,
                width: laid.width,
                strips: laid.strips,
                content: laid.height,
                base: 0.,
                y: self.y,
                last: index + laid.cell.rows - 1,
                is_cut: false,
            };
            if laid.cell.rows > 1 {
                body.open.push(part);
            } else {
                cells.push(part);
            }
        }
        let mut height = row.height;
        // Nothing but the heads is above it.
        let mut is_fresh = self.is_empty;
        loop {
            let mut notes = 0.;
            for strip in cells
                .iter()
                .flat_map(|part| &part.strips)
                .filter(|strip| !strip.notes.is_empty())
            {
                notes += self.notes_of(strip).1;
            }
            let room = self.low() - self.y;
            if height + notes <= room + SLACK {
                break;
            }
            // The lines of each cell that have room.
            let fitting = |part: &Open| {
                let [top, _, bottom, _] = part.cell.insets;
                let strips = part.strips.iter();
                strips
                    .take_while(|strip| strip.bottom() - part.base + top + bottom <= room + SLACK)
                    .count()
            };
            let has_all = cells.iter().all(|part| part.strips.is_empty() || fitting(part) > 0);
            let is_cut = has_all && cells.iter().any(|part| fitting(part) < part.strips.len());
            if (row.is_whole && !is_fresh) || !is_cut {
                if is_fresh {
                    // It is higher than a page, and in one piece.
                    break;
                }
                self.go_on(body)?;
                for open in body.open.iter_mut().filter(|open| !open.is_cut && open.last >= index) {
                    open.y = self.y;
                }
                is_fresh = true;
                continue;
            }
            let mut strip = Strip::default();
            let mut taken = 0_f32;
            let parts: Vec<Vec<Strip>> = cells
                .iter_mut()
                .map(|part| {
                    let rest = part.strips.split_off(fitting(part));
                    let strips = std::mem::replace(&mut part.strips, rest);
                    let low = strips.last().map_or(part.base, Strip::bottom);
                    let [top, _, bottom, _] = part.cell.insets;
                    taken = taken.max(low - part.base + top + bottom);
                    strips
                })
                .collect();
            for (part, strips) in cells.iter_mut().zip(parts) {
                let place = Rect {
                    x: part.x,
                    y: 0.,
                    w: part.width,
                    h: taken,
                };
                let down = part.cell.insets[0] - part.base;
                self.layout.cell(part.cell, place, strips, down, &mut strip);
                part.base = part.strips.first().map_or(part.content, |strip| strip.top);
                part.is_cut = true;
            }
            let at = P::new(body.x, self.y);
            self.set_cells(strip, at);
            self.y += taken;
            self.go_on(body)?;
            is_fresh = true;
            let needs = |part: &Open| part.content - part.base + part.cell.insets[0] + part.cell.insets[2];
            height = cells.iter().map(needs).fold(0., f32::max);
        }
        let mut strip = Strip::default();
        for part in cells {
            self.part(part, height, &mut strip);
        }
        let at = P::new(body.x, self.y);
        self.set_cells(strip, at);
        self.y += height;
        self.is_empty = false;
        self.fill();
        // Cells over many rows end with the last of them.
        let (done, open) = std::mem::take(&mut body.open)
            .into_iter()
            .partition(|open: &Open| open.last <= index);
        body.open = open;
        let done: Vec<Open> = done;
        for part in done {
            let (y, height) = (part.y, self.y - part.y);
            let mut strip = Strip::default();
            self.part(part, height, &mut strip);
            self.set_cells(strip, P::new(body.x, y));
        }
        Ok(())
    }

    /// The rest of a cell.
    fn part(&mut self, part: Open, height: f32, into: &mut Strip) {
        let place = Rect {
            x: part.x,
            y: 0.,
            w: part.width,
            h: height,
        };
        let down = if part.is_cut {
            part.cell.insets[0] - part.base
        } else {
            down(part.cell, height, part.content)
        };
        self.layout.cell(part.cell, place, part.strips, down, into);
    }

    fn band_height(&mut self, blocks: &'a Arc<Vec<Block>>, width: f32) -> f32 {
        let key = (Arc::as_ptr(blocks) as usize, width.to_bits());
        if let Some(height) = self.bands.get(&key) {
            return *height;
        }
        let (_, height) = self.layout.stack(blocks, width, None);
        self.bands.insert(key, height);
        height
    }

    /// Headers, footers and frames, when it is known how many pages there are.
    fn dress(&mut self) {
        let mut counts = HashMap::new();
        for about in &self.abouts {
            *counts.entry(about.section).or_insert(0_usize) += 1;
        }
        // Those without a number are the same on every page.
        let mut known: HashMap<(usize, usize, bool), [Vec<Item>; 3]> = HashMap::new();
        for index in 0..self.out.pages.len() {
            let about = &self.abouts[index];
            self.section = about.section;
            self.column = 0;
            let section = self.section();
            let (header, footer) = bands(self.layout.document, section, about);
            self.layout.page.clone_from(&about.number);
            self.layout.section_pages = counts[&about.section].to_string();
            let number = about.section;
            for (blocks, is_foot) in [(header, false), (footer, true)] {
                let Some(blocks) = blocks else { continue };
                let key = (Arc::as_ptr(blocks) as usize, number, is_foot);
                let items = match known.get(&key) {
                    Some(items) => items.clone(),
                    None => {
                        let items = self.band(blocks, is_foot);
                        if !has_count(blocks, 0) {
                            known.insert(key, items.clone());
                        }
                        items
                    }
                };
                let page = &mut self.out.pages[index];
                // Under what the page itself shows.
                let [behind, mut own, front] = items;
                let mut under = behind;
                under.append(&mut own);
                under.extend(front);
                under.append(&mut page.behind);
                page.behind = under;
            }
            let edges = self.edges();
            self.out.pages[index].items.extend(edges);
        }
    }

    fn band(&mut self, blocks: &'a [Block], is_foot: bool) -> [Vec<Item>; 3] {
        let section = self.section();
        let x = section.margins[3];
        let width = section.width - x - section.margins[1];
        let (strips, height) = self.layout.stack(blocks, width, None);
        let top = if is_foot {
            section.height - section.footer - height
        } else {
            section.header
        };
        let mut all = [Vec::new(), Vec::new(), Vec::new()];
        for strip in strips {
            let y = top + strip.top;
            for Beside { drawing, link, at } in strip.beside {
                let Some(anchor) = drawing.anchor else { continue };
                let wide = drawing.width.min(section.width * 2.);
                let place = place_in(section, (x, width), &anchor, (wide, drawing.height), y + at.y);
                let items = self.layout.drawing(&drawing, link, P::new(place.x, place.y), wide);
                all[if anchor.is_behind { 0 } else { 2 }].extend(items);
            }
            for mut item in strip.items {
                item.move_by(P::new(x, y));
                all[1].push(item);
            }
        }
        all
    }

    /// Around the page.
    fn edges(&self) -> Vec<Item> {
        let section = self.section();
        let Some((edges, is_from_text)) = section.edges else {
            return Vec::new();
        };
        let [top, right, bottom, left] = section.margins.map(f32::abs);
        let away = |edge: Option<super::model::Edge>, margin: f32| {
            let space = edge.map_or(0., |edge| edge.space);
            if is_from_text { margin - space } else { space }
        };
        let (x, y) = (away(edges.left, left), away(edges.top, top));
        let (to_x, to_y) = (
            section.width - away(edges.right, right),
            section.height - away(edges.bottom, bottom),
        );
        let (a, b, c, d) = (P::new(x, y), P::new(to_x, y), P::new(x, to_y), P::new(to_x, to_y));
        [
            (edges.top, a, b),
            (edges.bottom, c, d),
            (edges.left, a, c),
            (edges.right, b, d),
        ]
        .into_iter()
        .filter_map(|(edge, from, to)| Some(super::layout::rule(from, to, edge.filter(|edge| edge.width > 0.)?)))
        .collect()
    }
}

/// Where something is that says its place on the page. `x`, `wide`: of its column. `y`: of its paragraph.
fn place_in(section: &Section, (x, wide): (f32, f32), anchor: &Anchor, (width, height): (f32, f32), y: f32) -> Rect {
    let [top, right, bottom, left] = section.margins;
    let (top, bottom) = (top.abs(), bottom.abs());
    let across = match anchor.across.0 {
        From::Page => (0., section.width),
        From::Margin => (left, section.width - left - right),
        From::Text => (x, wide),
        From::Before => (0., left),
        From::After => (section.width - right, right),
    };
    let down = match anchor.down.0 {
        From::Page => (0., section.height),
        From::Margin => (top, section.height - top - bottom),
        From::Text => (y, 0.),
        From::Before => (0., top),
        From::After => (section.height - bottom, bottom),
    };
    let at = |(from, room): (f32, f32), place: Place, size: f32| match place {
        Place::At(at) => from + at,
        Place::Share(share) => from + room * share,
        Place::Start => from,
        Place::Center => from + (room - size) / 2.,
        Place::End => from + room - size,
    };
    let mut place = Rect {
        x: at(across, anchor.across.1, width),
        y: at(down, anchor.down.1, height),
        w: width,
        h: height,
    };
    // Word does not let it leave the page below.
    if anchor.down.0 == From::Text && place.bottom() > section.height {
        place.y = (section.height - height).max(0.);
    }
    place
}

/// A table while its rows are put on pages.
struct Body<'t> {
    x: f32,
    heads: Vec<LaidRow<'t>>,
    /// Cells that go over rows that are still to come.
    open: Vec<Open<'t>>,
}

/// A cell, or what is left of it.
struct Open<'t> {
    cell: &'t Cell,
    x: f32,
    width: f32,
    strips: Vec<Strip>,
    content: f32,
    /// How much of its content is on the pages before.
    base: f32,
    y: f32,
    /// The last row it is in.
    last: usize,
    is_cut: bool,
}

type Band<'a> = Option<&'a Arc<Vec<Block>>>;

/// The header and the footer of a page.
fn bands<'a>(document: &'a Document, section: &'a Section, about: &About) -> (Band<'a>, Band<'a>) {
    let of = |bands: &'a super::model::Bands| {
        if section.has_first && about.turn == 0 {
            bands.first.as_ref()
        } else if document.has_even && about.is_even {
            bands.even.as_ref()
        } else {
            bands.other.as_ref()
        }
    };
    (of(&section.headers), of(&section.footers))
}

fn has_count(blocks: &[Block], depth: usize) -> bool {
    let in_drawing = |drawing: &Drawing| {
        drawing.parts.iter().any(|(_, part)| match part {
            Part::Shape { text: Some(text), .. } => has_count(&text.blocks, depth + 1),
            _ => false,
        })
    };
    depth < 20
        && blocks.iter().any(|block| match block {
            Block::Paragraph(paragraph) => paragraph.inlines.iter().any(|inline| match inline {
                Inline::Count(count, ..) => matches!(count, Count::Page | Count::Pages | Count::SectionPages),
                Inline::Drawing(drawing, _) | Inline::Anchored(drawing, _) => in_drawing(drawing),
                _ => false,
            }),
            Block::Table(table) => {
                let mut cells = table.rows.iter().flat_map(|row| &row.cells);
                cells.any(|cell| has_count(&cell.blocks, depth + 1))
            }
        })
}

fn plain_line(from: P, to: P) -> Item {
    Item::Rule {
        from,
        to,
        width: 0.8,
        dash: super::model::Dash::Solid,
        colour: None,
    }
}

/// Above the notes, two inches long.
fn notes_line(at: P) -> Item {
    plain_line(at, P::new(at.x + 192., at.y))
}
