//! What a document says, with every style already applied. Lengths are in pixels, 96 for an inch.

use std::collections::HashMap;
use std::sync::Arc;

pub use crate::drawio::Colour;
use crate::route::{P, Rect};

/// Of a point.
pub const POINT: f32 = 96. / 72.;

/// A look in [`Document::looks`].
pub type LookId = u32;
/// A link in [`Document::links`].
pub type LinkId = u32;

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum Underline {
    #[default]
    None,
    Single,
    Double,
    Thick,
    Dotted,
    Dashed,
    Wavy,
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum Vertical {
    #[default]
    Base,
    Super,
    Sub,
}

/// How letters look. In the small units of the file, so that equal ones are found.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Look {
    pub font: Arc<str>,
    /// Of Chinese, Japanese and Korean letters.
    pub east: Arc<str>,
    /// Of letters that are joined.
    pub complex: Arc<str>,
    /// Halves of a point.
    pub size: i32,
    pub bold: bool,
    pub italic: bool,
    pub underline: Underline,
    pub underline_colour: Option<Colour>,
    pub strike: bool,
    pub double_strike: bool,
    /// `None`: whatever can be read on its ground.
    pub colour: Option<Colour>,
    /// Behind the letters.
    pub ground: Option<Colour>,
    pub vertical: Vertical,
    pub caps: bool,
    pub small_caps: bool,
    pub hidden: bool,
    /// Between letters, twentieths of a point.
    pub spacing: i32,
    /// Halves of a point.
    pub raise: i32,
    pub framed: bool,
}

impl Default for Look {
    fn default() -> Self {
        let font: Arc<str> = "Times New Roman".into();
        Self {
            east: font.clone(),
            complex: font.clone(),
            font,
            size: 20,
            bold: false,
            italic: false,
            underline: Underline::None,
            underline_colour: None,
            strike: false,
            double_strike: false,
            colour: None,
            ground: None,
            vertical: Vertical::Base,
            caps: false,
            small_caps: false,
            hidden: false,
            spacing: 0,
            raise: 0,
            framed: false,
        }
    }
}

impl Look {
    /// In pixels, as it is drawn.
    pub fn shown_size(&self) -> f32 {
        let size = self.size as f32 / 2. * POINT;
        if self.vertical == Vertical::Base {
            size
        } else {
            size * 0.65
        }
    }

    /// Above the line of the text.
    pub fn lift(&self) -> f32 {
        let size = self.size as f32 / 2. * POINT;
        let lift = match self.vertical {
            Vertical::Base => 0.,
            Vertical::Super => 0.34,
            Vertical::Sub => -0.14,
        };
        size * lift + self.raise as f32 / 2. * POINT
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Leading {
    /// Of what the font wants.
    Times(f32),
    AtLeast(f32),
    Exactly(f32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Dash {
    #[default]
    Solid,
    Dotted,
    Dashed,
    Double,
}

/// The edge of a cell or a paragraph.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    pub width: f32,
    pub dash: Dash,
    pub colour: Option<Colour>,
    /// From the text.
    pub space: f32,
}

/// `None`: nothing is said about it. An edge without a width is not there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edges {
    pub top: Option<Edge>,
    pub left: Option<Edge>,
    pub bottom: Option<Edge>,
    pub right: Option<Edge>,
    /// Between rows, or paragraphs that are alike.
    pub across: Option<Edge>,
    /// Between columns.
    pub down: Option<Edge>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stop {
    Left,
    Center,
    Right,
    Decimal,
    Bar,
    /// Takes away the one of a style.
    Clear,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tab {
    pub at: f32,
    pub stop: Stop,
    pub leader: Option<char>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Format {
    /// Of the style, to know whether two paragraphs are of the same.
    pub style: Arc<str>,
    pub align: Align,
    pub left: f32,
    pub right: f32,
    /// Of the first line, from `left`.
    pub first: f32,
    pub before: f32,
    pub after: f32,
    pub auto_before: bool,
    pub auto_after: bool,
    pub contextual: bool,
    pub leading: Leading,
    pub keep_next: bool,
    pub keep_lines: bool,
    pub page_before: bool,
    /// No line of it alone on a page.
    pub widow: bool,
    pub edges: Edges,
    pub ground: Option<Colour>,
    pub tabs: Vec<Tab>,
    /// 0 for a title of the first level.
    pub outline: Option<u8>,
    /// Lines that a large first letter goes over.
    pub drop_lines: Option<u8>,
    pub from_right: bool,
}

impl Default for Format {
    fn default() -> Self {
        Self {
            style: "".into(),
            align: Align::Left,
            left: 0.,
            right: 0.,
            first: 0.,
            before: 0.,
            after: 0.,
            auto_before: false,
            auto_after: false,
            contextual: false,
            leading: Leading::Times(1.),
            keep_next: false,
            keep_lines: false,
            page_before: false,
            widow: true,
            edges: Edges::default(),
            ground: None,
            tabs: Vec::new(),
            outline: None,
            drop_lines: None,
            from_right: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Break {
    Line,
    Page,
    Column,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Count {
    Page,
    Pages,
    SectionPages,
}

#[derive(Clone, Debug)]
pub enum Inline {
    /// A part of [`Paragraph::text`].
    Text {
        from: u32,
        to: u32,
        look: LookId,
        link: Option<LinkId>,
    },
    Tab(LookId, Option<LinkId>),
    /// To the middle or the end of the line, whatever the tabs are.
    Jump(Stop, LookId),
    Break(Break),
    /// A number that only the layout knows.
    Count(Count, LookId, Option<LinkId>),
    /// The number of a note, and the note.
    Note(usize, LookId),
    /// On the line, like a letter.
    Drawing(Arc<Drawing>, Option<LinkId>),
    /// Beside the text, over or under it.
    Anchored(Arc<Drawing>, Option<LinkId>),
    /// Where links lead.
    Mark(Arc<str>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Suffix {
    Tab,
    Space,
    Nothing,
}

/// The number or the bullet of a list.
#[derive(Clone, Debug)]
pub struct Marker {
    pub text: Arc<str>,
    pub look: LookId,
    pub suffix: Suffix,
    pub align: Align,
}

#[derive(Clone, Debug)]
pub struct Paragraph {
    pub format: Arc<Format>,
    /// Of a paragraph without letters.
    pub look: LookId,
    pub marker: Option<Marker>,
    pub text: String,
    pub inlines: Vec<Inline>,
    /// In [`Document::headings`].
    pub heading: Option<usize>,
    /// A line of the table of contents.
    pub is_contents: bool,
}

#[derive(Clone, Debug)]
pub enum Block {
    Paragraph(Paragraph),
    Table(Table),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Across {
    #[default]
    Top,
    Middle,
    Bottom,
}

/// Above, right, below, left.
pub type Insets = [f32; 4];

#[derive(Clone, Debug)]
pub struct Cell {
    /// Columns.
    pub span: usize,
    /// Rows.
    pub rows: usize,
    /// Of the column where it begins.
    pub column: usize,
    pub width: Option<Wide>,
    pub insets: Insets,
    pub edges: Edges,
    pub ground: Option<Colour>,
    pub align: Across,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wide {
    Pixels(f32),
    /// Of what there is.
    Share(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum High {
    AtLeast(f32),
    Exactly(f32),
}

#[derive(Clone, Debug)]
pub struct Row {
    pub cells: Vec<Cell>,
    pub height: Option<High>,
    /// Again at the top of every page.
    pub is_head: bool,
    pub is_whole: bool,
}

#[derive(Clone, Debug)]
pub struct Table {
    pub columns: Vec<f32>,
    pub rows: Vec<Row>,
    pub width: Option<Wide>,
    pub indent: f32,
    pub align: Align,
    /// The columns are as wide as the file says, whatever is in them.
    pub is_fixed: bool,
    /// Beside the text.
    pub anchor: Option<Anchor>,
}

/// What a place is measured from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum From {
    Page,
    Margin,
    /// The column, or the paragraph.
    Text,
    /// The space beside the text: left or above, right or below.
    Before,
    After,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    At(f32),
    Share(f32),
    Start,
    Center,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wrap {
    /// The text does not know about it.
    None,
    Beside,
    /// Nothing beside it.
    Below,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    pub across: (From, Place),
    pub down: (From, Place),
    pub wrap: Wrap,
    pub is_behind: bool,
    /// Space that the text leaves.
    pub away: Insets,
}

/// Lines of a shape, in shares of its place.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outline(pub Vec<(Vec<P>, bool)>);

#[derive(Clone, Debug)]
pub enum Part {
    Picture {
        id: usize,
        /// Shares that are cut off: above, right, below, left.
        cut: Insets,
        /// Quarters of a turn.
        turns: u8,
    },
    Shape {
        outline: Arc<Outline>,
        fill: Option<Colour>,
        line: Option<(Colour, f32, Dash)>,
        /// At its first point, and at its last.
        arrows: (bool, bool),
        text: Option<Arc<TextBox>>,
    },
    /// Letters as large as the shape.
    Letters {
        text: Arc<str>,
        look: LookId,
        colour: Colour,
    },
    /// It cannot be drawn: a frame with its name.
    Unknown(String),
}

#[derive(Clone, Debug)]
pub struct TextBox {
    pub blocks: Vec<Block>,
    pub insets: Insets,
    pub align: Across,
}

#[derive(Clone, Debug)]
pub struct Drawing {
    pub width: f32,
    pub height: f32,
    /// Each with its place inside.
    pub parts: Vec<(Rect, Part)>,
    pub anchor: Option<Anchor>,
}

/// Bytes of a file, drawn when they are seen.
#[derive(Clone, Debug)]
pub struct Picture {
    /// In the zip file.
    pub name: String,
    /// Drawn in place of it, if it can be: SVG has a PNG beside it.
    pub other: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Link {
    Outside(String),
    /// A mark in the document.
    Inside(Arc<str>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Start {
    #[default]
    Page,
    Here,
    Column,
    Odd,
    Even,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Numbers {
    #[default]
    Decimal,
    Zero,
    SmallLetter,
    Letter,
    SmallRoman,
    Roman,
    Ordinal,
    /// `- 3 -`
    Dashes,
    Bullet,
    None,
}

/// Those of the first page, of even pages, and of the others.
#[derive(Clone, Debug, Default)]
pub struct Bands {
    pub first: Option<Arc<Vec<Block>>>,
    pub even: Option<Arc<Vec<Block>>>,
    pub other: Option<Arc<Vec<Block>>>,
}

#[derive(Clone, Debug)]
pub struct Section {
    pub blocks: Vec<Block>,
    pub start: Start,
    pub width: f32,
    pub height: f32,
    pub margins: Insets,
    /// Of the header from above, of the footer from below.
    pub header: f32,
    pub footer: f32,
    /// Place and width of each column, from the margin.
    pub columns: Vec<(f32, f32)>,
    pub is_parted: bool,
    pub has_first: bool,
    pub headers: Bands,
    pub footers: Bands,
    pub first_number: Option<usize>,
    pub numbers: Numbers,
    pub align: Across,
    /// Around each page, and whether it is measured from the text.
    pub edges: Option<(Edges, bool)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Heading {
    pub level: usize,
    pub title: String,
}

#[derive(Clone, Debug, Default)]
pub struct Note {
    pub text: String,
    pub blocks: Arc<Vec<Block>>,
    pub is_end: bool,
}

#[derive(Default)]
pub struct Document {
    pub looks: Vec<Look>,
    pub links: Vec<Link>,
    pub pictures: Vec<Picture>,
    pub sections: Vec<Section>,
    pub headings: Vec<Heading>,
    pub notes: Vec<Note>,
    /// Between tabs that nobody has set.
    pub tab: f32,
    pub has_even: bool,
    /// Tables begin left of the text, by the space in their cells, as before Word 2013.
    pub old_tables: bool,
    /// The program that wrote it has counted them.
    pub pages: usize,
    pub ground: Option<Colour>,
    /// What to use for a font that this computer does not have.
    pub fonts: HashMap<Arc<str>, Instead>,
}

#[derive(Clone, Debug, Default)]
pub struct Instead {
    pub names: Vec<String>,
    pub has_serifs: bool,
    pub is_mono: bool,
}

/// `count` in the numbers of a list or of a page.
pub fn numeral(count: usize, numbers: Numbers) -> String {
    let letters = |first: u8| {
        // After z come aa, bb.
        let index = count.saturating_sub(1);
        let letter = char::from(first + (index % 26) as u8);
        letter.to_string().repeat((index / 26 + 1).min(20))
    };
    let roman = || {
        const PARTS: [(usize, &str); 13] = [
            (1000, "m"),
            (900, "cm"),
            (500, "d"),
            (400, "cd"),
            (100, "c"),
            (90, "xc"),
            (50, "l"),
            (40, "xl"),
            (10, "x"),
            (9, "ix"),
            (5, "v"),
            (4, "iv"),
            (1, "i"),
        ];
        let (mut left, mut text) = (count.min(20_000), String::new());
        for (value, letters) in PARTS {
            while left >= value {
                text += letters;
                left -= value;
            }
        }
        text
    };
    match numbers {
        Numbers::Bullet | Numbers::None => String::new(),
        _ if count == 0 => "0".to_owned(),
        Numbers::Decimal => count.to_string(),
        Numbers::Zero => format!("{count:02}"),
        Numbers::SmallLetter => letters(b'a'),
        Numbers::Letter => letters(b'A'),
        Numbers::SmallRoman => roman(),
        Numbers::Roman => roman().to_uppercase(),
        Numbers::Ordinal => {
            let end = match (count % 10, count % 100) {
                (_, 11..=13) => "th",
                (1, _) => "st",
                (2, _) => "nd",
                (3, _) => "rd",
                _ => "th",
            };
            format!("{count}{end}")
        }
        Numbers::Dashes => format!("- {count} -"),
    }
}

/// The name of numbers in the file.
pub fn numbers(name: &str) -> Numbers {
    match name {
        "decimalZero" => Numbers::Zero,
        "lowerLetter" => Numbers::SmallLetter,
        "upperLetter" => Numbers::Letter,
        "lowerRoman" => Numbers::SmallRoman,
        "upperRoman" => Numbers::Roman,
        "ordinal" => Numbers::Ordinal,
        "numberInDash" => Numbers::Dashes,
        "bullet" => Numbers::Bullet,
        "none" => Numbers::None,
        _ => Numbers::Decimal,
    }
}
