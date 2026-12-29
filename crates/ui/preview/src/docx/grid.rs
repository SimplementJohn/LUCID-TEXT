//! Reads the tables of a document, with what their styles say about each cell.

use std::collections::HashMap;
use std::rc::Rc;

use roxmltree::Node;

use super::model::{
    Across, Align, Anchor, Cell, Colour, Edge, Edges, From, High, Insets, Place, Row, Table, Wide, Wrap,
};
use super::read::{DEEPEST, Reader, across, add_insets};
use super::styles::{CellStyle, add_edges};
use super::xml::{attr, child, child_val, elements, flag, is_on, name, number, twips, val};

const MOST_COLUMNS: usize = 300;

/// The parts of a table that its style knows, those that win last.
const PARTS: [&str; 12] = [
    "band1Vert",
    "band2Vert",
    "band1Horz",
    "band2Horz",
    "firstCol",
    "lastCol",
    "firstRow",
    "lastRow",
    "nwCell",
    "neCell",
    "swCell",
    "seCell",
];

#[derive(Clone, Copy, Default)]
struct Shown {
    first_row: bool,
    last_row: bool,
    first_column: bool,
    last_column: bool,
    row_bands: bool,
    column_bands: bool,
}

impl Shown {
    fn new(look: Option<Node>) -> Self {
        let Some(look) = look else {
            return Self {
                first_row: true,
                first_column: true,
                row_bands: true,
                ..Self::default()
            };
        };
        let bits = val(look)
            .and_then(|bits| u32::from_str_radix(bits, 16).ok())
            .unwrap_or(0);
        let is = |name: &str, bit: u32| attr(look, name).map_or(bits & bit != 0, is_on);
        Self {
            first_row: is("firstRow", 0x20),
            last_row: is("lastRow", 0x40),
            first_column: is("firstColumn", 0x80),
            last_column: is("lastColumn", 0x100),
            row_bands: !is("noHBand", 0x200),
            column_bands: !is("noVBand", 0x400),
        }
    }
}

/// Where a cell is.
#[derive(Clone, Copy)]
struct Spot {
    row: usize,
    rows: usize,
    column: usize,
    span: usize,
    columns: usize,
    /// Rows and columns of one band.
    bands: (usize, usize),
}

impl Spot {
    /// The parts it is in, as bits.
    fn parts(self, shown: Shown) -> u32 {
        let is_top = shown.first_row && self.row == 0;
        let is_bottom = shown.last_row && self.row + 1 == self.rows && self.row > 0;
        let is_left = shown.first_column && self.column == 0;
        let is_right = shown.last_column && self.column + self.span >= self.columns && self.column > 0;
        let mut parts = 0;
        let mut add = |index: usize, is_in: bool| parts |= u32::from(is_in) << index;
        if shown.column_bands && !is_left && !is_right {
            let band = (self.column - usize::from(shown.first_column)) / self.bands.1;
            add(band % 2, true);
        }
        if shown.row_bands && !is_top && !is_bottom {
            let band = (self.row - usize::from(shown.first_row)) / self.bands.0;
            add(2 + band % 2, true);
        }
        for (index, is_in) in [
            is_left,
            is_right,
            is_top,
            is_bottom,
            is_top && is_left,
            is_top && is_right,
            is_bottom && is_left,
            is_bottom && is_right,
        ]
        .into_iter()
        .enumerate()
        {
            add(4 + index, is_in);
        }
        parts
    }

    /// Whether it is at the top, the right, the bottom, the left of a part.
    fn sides(self, part: usize, shown: Shown) -> [bool; 4] {
        let table = [
            self.row == 0,
            self.column + self.span >= self.columns,
            self.row + 1 == self.rows,
            self.column == 0,
        ];
        let band = |at: usize, skipped: bool, size: usize| {
            let at = at - usize::from(skipped);
            (at.is_multiple_of(size), (at + 1).is_multiple_of(size))
        };
        match part {
            0 | 1 => {
                let (first, last) = band(self.column, shown.first_column, self.bands.1);
                [table[0], last, table[2], first]
            }
            2 | 3 => {
                let (first, last) = band(self.row, shown.first_row, self.bands.0);
                [first, table[1], last, table[3]]
            }
            4 | 5 => [table[0], true, table[2], true],
            6 | 7 => [true, table[1], true, table[3]],
            _ => [true; 4],
        }
    }
}

fn add_sides(edges: &mut Edges, own: &Edges, sides: [bool; 4]) {
    let pick = |is_side: bool, side: Option<Edge>, inner: Option<Edge>| if is_side { side } else { inner };
    edges.top = pick(sides[0], own.top, own.across).or(edges.top);
    edges.right = pick(sides[1], own.right, own.down).or(edges.right);
    edges.bottom = pick(sides[2], own.bottom, own.across).or(edges.bottom);
    edges.left = pick(sides[3], own.left, own.down).or(edges.left);
}

fn wide(node: Node) -> Option<Wide> {
    match attr(node, "type") {
        Some("auto" | "nil") => None,
        Some("pct") => {
            let value = attr(node, "w")?;
            // Fiftieths of a percent, or a percent with its sign.
            let share = match value.strip_suffix('%') {
                Some(percent) => percent.parse::<f32>().ok()? / 100.,
                None => value.parse::<f32>().ok()? / 5_000.,
            };
            (share > 0.).then_some(Wide::Share(share.min(3.)))
        }
        _ => twips(node, "w").filter(|width| *width > 0.).map(Wide::Pixels),
    }
}

/// The rows, whatever is around them. Those that were deleted are not there.
fn rows<'a, 'i>(parent: Node<'a, 'i>, wanted: &str, found: &mut Vec<Node<'a, 'i>>) {
    for node in elements(parent) {
        match name(node) {
            "sdt" => {
                if let Some(content) = child(node, "sdtContent") {
                    rows(content, wanted, found);
                }
            }
            "customXml" | "ins" | "moveTo" => rows(node, wanted, found),
            own if own == wanted => {
                let gone = child(node, "trPr").and_then(|about| child(about, "del"));
                if gone.is_none() {
                    found.push(node);
                }
            }
            _ => {}
        }
    }
}

/// What the whole table says, first its styles.
#[derive(Default)]
struct About {
    edges: Edges,
    insets: Insets,
    ground: Option<Colour>,
    align: Option<Across>,
    /// Rows and columns of a band.
    bands: (usize, usize),
}

impl<'a, 'i> Reader<'_, 'a, 'i> {
    fn table_about(&self, about: &mut About, node: Node) {
        if let Some(edges) = child(node, "tblBorders") {
            add_edges(&self.styles.theme, &mut about.edges, edges);
        }
        if let Some(insets) = child(node, "tblCellMar") {
            add_insets(&mut about.insets, insets);
        }
        let size = |name| child(node, name).and_then(|size| number::<usize>(size, "val"));
        if let Some(size) = size("tblStyleRowBandSize") {
            about.bands.0 = size.max(1);
        }
        if let Some(size) = size("tblStyleColBandSize") {
            about.bands.1 = size.max(1);
        }
    }

    pub fn table(&mut self, node: Node) -> Option<Table> {
        if self.depth >= DEEPEST {
            return None;
        }
        let own = child(node, "tblPr");
        let style = own.and_then(|own| child_val(own, "tblStyle"));
        let style = style
            .filter(|id| self.styles.style(id).is_some())
            .or(self.styles.usual_table)
            .unwrap_or_default()
            .to_owned();
        let chain = self.styles.chain(&style);
        let mut about = About {
            // Of a table without any style.
            insets: [0., 7.2, 0., 7.2],
            bands: (1, 1),
            ..About::default()
        };
        for style in &chain {
            if let Some(own) = child(*style, "tblPr") {
                self.table_about(&mut about, own);
            }
            if let Some(own) = child(*style, "tcPr") {
                about.ground = child(own, "shd")
                    .and_then(|ground| self.styles.theme.ground(ground))
                    .or(about.ground);
                about.align = child(own, "vAlign").map(|align| across(val(align))).or(about.align);
            }
        }
        if let Some(own) = own {
            self.table_about(&mut about, own);
        }
        let shown = Shown::new(own.and_then(|own| child(own, "tblLook")));

        let mut columns: Vec<f32> = child(node, "tblGrid")
            .into_iter()
            .flat_map(elements)
            .filter(|column| name(*column) == "gridCol")
            .take(MOST_COLUMNS)
            .map(|column| twips(column, "w").unwrap_or(0.).max(0.))
            .collect();
        let mut lines = Vec::new();
        rows(node, "tr", &mut lines);
        // How many columns there are is told by the longest row.
        let lines: Vec<(_, Vec<_>)> = lines
            .into_iter()
            .map(|line| {
                let mut cells = Vec::new();
                rows(line, "tc", &mut cells);
                let skipped = child(line, "trPr").and_then(|about| child(about, "gridBefore"));
                let mut column = skipped.and_then(|skipped| number(skipped, "val")).unwrap_or(0_usize);
                let cells = cells.into_iter().map_while(|cell| {
                    let span = child(cell, "tcPr").and_then(|own| child(own, "gridSpan"));
                    let span = span
                        .and_then(|span| number(span, "val"))
                        .unwrap_or(1_usize)
                        .clamp(1, MOST_COLUMNS);
                    let at = column;
                    column = column.saturating_add(span);
                    (column <= MOST_COLUMNS).then_some((cell, at, span))
                });
                (line, cells.collect())
            })
            .collect();
        let count = lines
            .iter()
            .filter_map(|(_, cells)| cells.last().map(|(_, at, span)| at + span));
        let count = count.max()?;
        columns.resize(columns.len().max(count), 0.);
        let count = columns.len();

        // The cells of each column that go on in the next row: the row and the index of the first one.
        let mut open: HashMap<usize, (usize, usize)> = HashMap::new();
        let mut all: Vec<Row> = Vec::with_capacity(lines.len());
        let row_count = lines.len();
        let outer = self.cell.clone();
        for (index, (line, cells)) in lines.into_iter().enumerate() {
            let own = child(line, "trPr");
            let mut row = Row {
                cells: Vec::with_capacity(cells.len()),
                height: own.and_then(|own| child(own, "trHeight")).and_then(|height| {
                    let pixels = twips(height, "val")?.max(0.);
                    Some(match attr(height, "hRule") {
                        Some("exact") => High::Exactly(pixels.max(1.)),
                        _ => High::AtLeast(pixels),
                    })
                }),
                is_head: own.and_then(|own| child(own, "tblHeader")).is_some_and(flag),
                is_whole: own.and_then(|own| child(own, "cantSplit")).is_some_and(flag),
            };
            for (cell, column, span) in cells {
                let own = child(cell, "tcPr");
                let spot = Spot {
                    row: index,
                    rows: row_count,
                    column,
                    span,
                    columns: count,
                    bands: about.bands,
                };
                let merged = own.and_then(|own| child(own, "vMerge"));
                let goes_on = merged.is_some_and(|merged| val(merged) != Some("restart"));
                let mut read = self.cell_about(&style, &chain, &about, spot, shown, own);
                if goes_on && let Some((from, at)) = open.get(&column).copied() {
                    let first = &mut all[from].cells[at];
                    first.rows = index - from + 1;
                    first.edges.bottom = read.edges.bottom;
                    continue;
                }
                if merged.is_some() {
                    open.insert(column, (index, row.cells.len()));
                } else {
                    open.remove(&column);
                }
                read.blocks = self.inner_blocks(cell);
                self.cell = outer.clone();
                row.cells.push(read);
            }
            all.push(row);
        }
        self.cell = outer;
        let of = |name| own.and_then(|own| child(own, name));
        Some(Table {
            columns,
            rows: all,
            width: of("tblW").and_then(wide),
            indent: of("tblInd").and_then(|indent| twips(indent, "w")).unwrap_or(0.),
            align: match of("jc").and_then(val) {
                Some("center") => Align::Center,
                Some("right" | "end") => Align::Right,
                _ => Align::Left,
            },
            is_fixed: of("tblLayout").and_then(|layout| attr(layout, "type")) == Some("fixed"),
            anchor: of("tblpPr").map(anchor),
        })
    }

    /// A cell without what is in it. The style of its paragraphs is ready then.
    fn cell_about(
        &mut self,
        style: &str,
        chain: &[Node],
        about: &About,
        spot: Spot,
        shown: Shown,
        own: Option<Node>,
    ) -> Cell {
        let parts = spot.parts(shown);
        let table = &about.edges;
        let mut cell = Cell {
            span: spot.span,
            rows: 1,
            column: spot.column,
            width: own.and_then(|own| child(own, "tcW")).and_then(wide),
            insets: about.insets,
            edges: Edges::default(),
            ground: about.ground,
            align: about.align.unwrap_or_default(),
            blocks: Vec::new(),
        };
        add_sides(
            &mut cell.edges,
            table,
            [
                spot.row == 0,
                spot.column + spot.span >= spot.columns,
                spot.row + 1 == spot.rows,
                spot.column == 0,
            ],
        );
        let theme = &self.styles.theme;
        let change = |cell: &mut Cell, node: Node, sides: [bool; 4], is_own: bool| {
            if let Some(edges) = child(node, "tcBorders") {
                let mut own = Edges::default();
                add_edges(theme, &mut own, edges);
                add_sides(&mut cell.edges, &own, if is_own { [true; 4] } else { sides });
            }
            if let Some(ground) = child(node, "shd") {
                cell.ground = theme.ground(ground);
            }
            if let Some(align) = child(node, "vAlign") {
                cell.align = across(val(align));
            }
            if let Some(insets) = child(node, "tcMar") {
                add_insets(&mut cell.insets, insets);
            }
        };
        for (index, part) in PARTS.iter().enumerate().filter(|(index, _)| parts & (1 << index) != 0) {
            for node in chain.iter().filter_map(|style| conditional(*style, part)) {
                if let Some(own) = child(node, "tcPr") {
                    change(&mut cell, own, spot.sides(index, shown), false);
                }
            }
        }
        if let Some(own) = own {
            change(&mut cell, own, [true; 4], true);
        }
        self.cell = self.cell_style(style, parts);
        cell
    }

    /// What the paragraphs of a cell begin with. Many cells share it.
    fn cell_style(&mut self, style: &str, parts: u32) -> Rc<CellStyle<'a, 'i>> {
        let key = (style.to_owned(), parts);
        if let Some(known) = self.cells.get(&key) {
            return known.clone();
        }
        let mut nodes = self.styles.chain(style);
        for part in PARTS.iter().enumerate().filter(|(index, _)| parts & (1 << index) != 0) {
            let own = self.styles.chain(style).into_iter();
            nodes.extend(own.filter_map(|style| conditional(style, part.1)));
        }
        let own = Rc::new(CellStyle {
            // 0 is for what is in no table.
            key: self.cells.len() as u32 + 1,
            nodes,
        });
        self.cells.insert(key, own.clone());
        own
    }
}

/// What a style says about one part of a table.
fn conditional<'a, 'i>(style: Node<'a, 'i>, part: &str) -> Option<Node<'a, 'i>> {
    elements(style).find(|node| name(*node) == "tblStylePr" && attr(*node, "type") == Some(part))
}

/// Of a table that stands beside the text.
fn anchor(node: Node) -> Anchor {
    let from = |name| match attr(node, name) {
        Some("page") => From::Page,
        Some("margin") => From::Margin,
        _ => From::Text,
    };
    let place = |named: &str, at: &str| match attr(node, named) {
        Some("left" | "top" | "inside") => Place::Start,
        Some("center") => Place::Center,
        Some("right" | "bottom" | "outside") => Place::End,
        _ => Place::At(twips(node, at).unwrap_or(0.)),
    };
    let away = |name| twips(node, name).unwrap_or(0.).max(0.);
    Anchor {
        across: (from("horzAnchor"), place("tblpXSpec", "tblpX")),
        down: (from("vertAnchor"), place("tblpYSpec", "tblpY")),
        wrap: Wrap::Beside,
        is_behind: false,
        away: [
            away("topFromText"),
            away("rightFromText"),
            away("bottomFromText"),
            away("leftFromText"),
        ],
    }
}
