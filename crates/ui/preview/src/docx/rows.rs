//! The layout of tables: how wide their columns are, how high their rows, and what a part of a row shows.

use super::layout::{Layout, rule};
use super::model::{Across, Align, Block, Cell, Colour, High, Inline, Paragraph, Table, Wide};
use super::page::{Item, Lead, Strip};
use crate::route::{P, Rect};

/// Cells whose words are measured to know how wide a column must be.
const MOST_MEASURED: usize = 1_500;
const LEAST_COLUMN: f32 = 4.;

#[derive(Clone)]
pub struct LaidCell<'t> {
    pub cell: &'t Cell,
    pub x: f32,
    pub width: f32,
    pub strips: Vec<Strip>,
    /// Of what is in it, without the space around.
    pub height: f32,
}

#[derive(Clone)]
pub struct LaidRow<'t> {
    pub cells: Vec<LaidCell<'t>>,
    pub height: f32,
    pub is_head: bool,
    pub is_whole: bool,
}

pub struct Laid<'t> {
    /// From the left of the text.
    pub x: f32,
    pub width: f32,
    pub rows: Vec<LaidRow<'t>>,
}

impl LaidCell<'_> {
    /// With the space around.
    pub fn needs(&self) -> f32 {
        self.height + self.cell.insets[0] + self.cell.insets[2]
    }
}

impl Layout<'_> {
    /// The widths that the words of a paragraph need: the longest one, and all of them on one line.
    fn needs(&mut self, paragraph: &Paragraph) -> (f32, f32) {
        let (mut longest, mut line, mut whole) = (0_f32, 0., 0_f32);
        for inline in &paragraph.inlines {
            match inline {
                Inline::Text { from, to, look, .. } => {
                    let text = &paragraph.text[*from as usize..*to as usize];
                    for word in text.split(' ').take(400) {
                        longest = longest.max(self.measure.width(self.document, *look, word));
                    }
                    line += self.measure.width(self.document, *look, text);
                }
                Inline::Drawing(drawing, _) if drawing.width < super::model::Drawing::AS_THE_TEXT => {
                    longest = longest.max(drawing.width);
                    line += drawing.width;
                }
                Inline::Tab(..) => line += self.document.tab,
                Inline::Break(_) => line = 0.,
                _ => {}
            }
            whole = whole.max(line);
        }
        let format = &paragraph.format;
        let beside = format.left.max(0.) + format.right.max(0.);
        (longest + beside, whole + beside)
    }

    fn cell_needs(&mut self, cell: &Cell) -> (f32, f32) {
        let (mut longest, mut whole) = (0_f32, 0_f32);
        for block in &cell.blocks {
            let (own, all) = match block {
                Block::Paragraph(paragraph) => self.needs(paragraph),
                Block::Table(table) => {
                    let width = table.columns.iter().sum::<f32>();
                    (width, width)
                }
            };
            longest = longest.max(own);
            whole = whole.max(all);
        }
        // A little more, for the edges.
        let beside = cell.insets[1] + cell.insets[3] + 1.;
        (longest + beside, whole + beside)
    }

    fn columns(&mut self, table: &Table, room: f32) -> Vec<f32> {
        let count = table.columns.len();
        let target = table.width.map(|width| match width {
            Wide::Pixels(width) => width,
            Wide::Share(share) => room * share,
        });
        let mut wanted: Vec<Option<f32>> = vec![None; count];
        for cell in table
            .rows
            .iter()
            .flat_map(|row| &row.cells)
            .filter(|cell| cell.span == 1)
        {
            let width = match cell.width {
                Some(Wide::Pixels(width)) => width,
                Some(Wide::Share(share)) => share * target.unwrap_or(room),
                None => continue,
            };
            let place = &mut wanted[cell.column];
            *place = Some(place.map_or(width, |known| known.max(width)));
        }
        let is_known = wanted.iter().all(Option::is_some);
        let mut columns: Vec<f32> = if is_known && !table.is_fixed {
            wanted.iter().flatten().copied().collect()
        } else {
            let own = table.columns.iter().zip(&wanted);
            own.map(|(width, wanted)| if *width > 0. { *width } else { wanted.unwrap_or(0.) })
                .collect()
        };
        let cells = table.rows.iter().map(|row| row.cells.len()).sum::<usize>();
        let says_nothing = target.is_none() && wanted.iter().all(Option::is_none);
        if !table.is_fixed && cells <= MOST_MEASURED {
            let (mut least, mut most) = (vec![LEAST_COLUMN; count], vec![LEAST_COLUMN; count]);
            for cell in table.rows.iter().flat_map(|row| &row.cells) {
                let (longest, whole) = self.cell_needs(cell);
                let places = cell.column..cell.column + cell.span;
                for (all, needs) in [(&mut least, longest), (&mut most, whole)] {
                    let has: f32 = all[places.clone()].iter().sum();
                    if needs > has {
                        // Those that it goes over share what is missing.
                        let more = (needs - has) / cell.span as f32;
                        all[places.clone()].iter_mut().for_each(|width| *width += more);
                    }
                }
            }
            if says_nothing || columns.iter().sum::<f32>() <= 0. {
                columns = between(&least, &most, target.unwrap_or(room), target.is_some());
            } else {
                widen(&mut columns, &least, target.unwrap_or(room).max(room));
            }
        }
        for width in &mut columns {
            *width = width.max(LEAST_COLUMN);
        }
        let sum: f32 = columns.iter().sum();
        match target {
            Some(target) if !table.is_fixed && target > 0. => {
                columns.iter_mut().for_each(|width| *width *= target / sum);
            }
            // Something is wrong in a file with such a table.
            _ if sum > room * 4. => columns.iter_mut().for_each(|width| *width *= room * 4. / sum),
            _ => {}
        }
        columns
    }

    pub fn table<'t>(&mut self, table: &'t Table, room: f32, ground: Option<Colour>) -> Laid<'t> {
        let columns = self.columns(table, room);
        let mut places = vec![0.];
        for width in &columns {
            places.push(places[places.len() - 1] + width);
        }
        let width = places[columns.len()];
        let mut rows: Vec<LaidRow> = Vec::with_capacity(table.rows.len());
        for row in table.rows.iter().take(self.most_rows) {
            let mut height = 0_f32;
            let mut cells = Vec::with_capacity(row.cells.len());
            for cell in &row.cells {
                let x = places[cell.column];
                let wide = places[cell.column + cell.span] - x;
                let inner = (wide - cell.insets[1] - cell.insets[3]).max(4.);
                let (mut strips, high) = self.stack(&cell.blocks, inner, cell.ground.or(ground));
                if !cells.is_empty() {
                    begin_with_tab(&mut strips);
                }
                let laid = LaidCell {
                    cell,
                    x,
                    width: wide,
                    strips,
                    height: high,
                };
                if cell.rows == 1 {
                    height = height.max(laid.needs());
                }
                cells.push(laid);
            }
            height = match row.height {
                Some(High::Exactly(own)) => own,
                Some(High::AtLeast(own)) => height.max(own),
                None => height,
            };
            // The lines between rows take their own place.
            let line = row
                .cells
                .iter()
                .filter_map(|cell| cell.edges.top)
                .map(|edge| edge.width);
            height += line.fold(0., f32::max).min(8.);
            rows.push(LaidRow {
                cells,
                height,
                is_head: row.is_head,
                is_whole: row.is_whole || matches!(row.height, Some(High::Exactly(_))),
            });
        }
        // A cell over many rows makes the last one higher.
        for index in 0..rows.len() {
            for cell in 0..rows[index].cells.len() {
                let laid = &rows[index].cells[cell];
                let last = (index + laid.cell.rows - 1).min(rows.len() - 1);
                if last > index {
                    let needs = laid.needs();
                    let has: f32 = rows[index..=last].iter().map(|row| row.height).sum();
                    rows[last].height += (needs - has).max(0.);
                }
            }
        }
        let inset = table
            .rows
            .iter()
            .flat_map(|row| &row.cells)
            .next()
            .map_or(0., |cell| cell.insets[3]);
        let x = match table.align {
            Align::Center => (room - width) / 2.,
            Align::Right => room - width,
            _ if self.document.old_tables => table.indent - inset,
            _ => table.indent,
        };
        Laid { x, width, rows }
    }

    /// A table in a cell: each row in one piece.
    pub fn table_strips(&mut self, table: &Table, room: f32, ground: Option<Colour>) -> Vec<Strip> {
        let laid = self.table(table, room, ground);
        let heights: Vec<f32> = laid.rows.iter().map(|row| row.height).collect();
        let mut strips = Vec::with_capacity(laid.rows.len());
        for (index, row) in laid.rows.into_iter().enumerate() {
            let mut strip = Strip {
                height: row.height,
                ..Strip::default()
            };
            for laid_cell in row.cells {
                let last = (index + laid_cell.cell.rows).min(heights.len());
                let place = Rect {
                    x: laid.x + laid_cell.x,
                    y: 0.,
                    w: laid_cell.width,
                    h: heights[index..last].iter().sum(),
                };
                let down = down(laid_cell.cell, place.h, laid_cell.height);
                let (cell, strips) = (laid_cell.cell, laid_cell.strips);
                self.cell(cell, place, strips, down, &mut strip);
            }
            strips.push(strip);
        }
        strips
    }

    /// Draws a cell, or the part of it that has these lines. `down`: from its top to the corner of its lines.
    pub fn cell(&mut self, cell: &Cell, place: Rect, strips: Vec<Strip>, down: f32, into: &mut Strip) {
        if let Some(ground) = cell.ground {
            into.items.push(Item::Ground(place, ground));
        }
        let corner = P::new(place.x + cell.insets[3], place.y + down);
        let inner = place.w - cell.insets[1] - cell.insets[3];
        for mut strip in strips {
            into.notes.append(&mut strip.notes);
            into.marks.append(&mut strip.marks);
            into.items.extend(self.loose(strip, corner, inner));
        }
        let (a, b) = (P::new(place.x, place.y), P::new(place.right(), place.y));
        let (c, d) = (P::new(place.x, place.bottom()), P::new(place.right(), place.bottom()));
        let edges = &cell.edges;
        for (edge, from, to) in [
            (edges.top, a, b),
            (edges.bottom, c, d),
            (edges.left, a, c),
            (edges.right, b, d),
        ] {
            if let Some(edge) = edge.filter(|edge| edge.width > 0.) {
                into.items.push(rule(from, to, edge));
            }
        }
    }
}

/// From the top of a cell of this height to what is in it.
pub fn down(cell: &Cell, height: f32, content: f32) -> f32 {
    let [top, _, bottom, _] = cell.insets;
    let free = (height - top - bottom - content).max(0.);
    top + match cell.align {
        Across::Top => 0.,
        Across::Middle => free / 2.,
        Across::Bottom => free,
    }
}

/// A cell is copied after a tab, as in a text of columns.
fn begin_with_tab(strips: &mut [Strip]) {
    let texts = strips.iter_mut().flat_map(|strip| &mut strip.items);
    let first = texts.filter_map(|item| match item {
        Item::Text(text) => Some(text),
        _ => None,
    });
    if let Some(text) = first.into_iter().next() {
        text.lead = Lead::Tab;
    }
}

/// Columns as wide as their texts, if there is room for them.
fn between(least: &[f32], most: &[f32], room: f32, is_filled: bool) -> Vec<f32> {
    let (small, large): (f32, f32) = (least.iter().sum(), most.iter().sum());
    if large <= room {
        let scale = if is_filled { room / large } else { 1. };
        return most.iter().map(|width| width * scale).collect();
    }
    let share = ((room - small) / (large - small).max(0.01)).clamp(0., 1.);
    let widths = least.iter().zip(most);
    widths.map(|(least, most)| least + (most - least) * share).collect()
}

/// No word is cut while another column has room to give.
fn widen(columns: &mut [f32], least: &[f32], room: f32) {
    let sum: f32 = columns.iter().sum();
    let missing: f32 = columns
        .iter()
        .zip(least)
        .map(|(own, least)| (least - own).max(0.))
        .sum();
    if missing <= 0.5 {
        return;
    }
    let spare: f32 = columns
        .iter()
        .zip(least)
        .map(|(own, least)| (own - least).max(0.))
        .sum();
    let grown = (room - sum).clamp(0., missing);
    let taken = (missing - grown).min(spare);
    let given = (grown + taken) / missing;
    for (own, least) in columns.iter_mut().zip(least) {
        if *own < *least {
            *own += (*least - *own) * given;
        } else if spare > 0. {
            *own -= (*own - *least) * taken / spare;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_share_what_there_is() {
        assert_eq!(between(&[10., 10.], &[30., 50.], 100., false), [30., 50.]);
        assert_eq!(between(&[10., 10.], &[30., 50.], 160., true), [60., 100.]);
        assert_eq!(between(&[10., 10.], &[30., 50.], 50., false), [20., 30.]);
        let mut columns = [20., 80.];
        widen(&mut columns, &[40., 10.], 100.);
        assert_eq!(columns, [40., 60.]);
        let mut columns = [20., 30.];
        widen(&mut columns, &[40., 10.], 100.);
        assert_eq!(columns, [40., 30.]);
    }
}
