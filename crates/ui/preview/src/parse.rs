//! From Markdown to rows.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use pulldown_cmark::{Alignment, BlockQuoteKind, CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

use crate::document::{
    Alert, Align, CODE_END, Code, Document, Frame, Leaf, Look, Marker, Picture, Piece, Row, Table, Words,
};
use crate::html::{self, Token};

/// Bytes of the source. More would take seconds and gigabytes.
const LONGEST_SOURCE: usize = 16 << 20;
/// Bytes of a text in one row.
const LONGEST_WORDS: usize = 6_000;
/// Lines of code in one row.
const CODE_ROW: usize = 40;
/// Quotes and lists inside of each other. What is deeper is shown at this depth.
const DEEPEST: usize = 12;
const MOST_COLUMNS: usize = 64;

/// Slow for long texts: for a background thread.
pub fn parse(source: &str) -> Document {
    let mut end = source.len().min(LONGEST_SOURCE);
    if end < source.len() {
        while !source.is_char_boundary(end) {
            end -= 1;
        }
        end = source[..end].rfind('\n').map_or(end, |line| line + 1);
    }
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_GFM
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
        | Options::ENABLE_PLUSES_DELIMITED_METADATA_BLOCKS;
    let mut builder = Builder::new(&source[..end]);
    for (event, range) in Parser::new_ext(&source[..end], options).into_offset_iter() {
        builder.event(event, range);
    }
    builder.flush();
    if end < source.len() {
        builder.line = builder.line_of(end);
        builder.push(Leaf::Cut, 1.);
    }
    let mut document = builder.document;
    document.lines.push(source.lines().count());
    document
}

struct Container {
    id: usize,
    frame: Frame,
}

struct Builder {
    document: Document,
    /// Where each line of the source starts.
    line_starts: Vec<usize>,
    /// Of the block that is being read.
    line: usize,

    containers: Vec<Container>,
    /// Of the row before.
    last_containers: Vec<usize>,
    next_id: usize,
    /// The number of the next item of each open list.
    lists: Vec<Option<u64>>,
    /// No row of the innermost list was made yet.
    is_new_list: bool,
    /// The next row is in a paragraph of its own, so its list has more air.
    loose: bool,
    aligns: Vec<(String, Align)>,

    pieces: Vec<Piece>,
    words: Words,
    look: Look,
    /// How many times each look was opened.
    strong: usize,
    emphasis: usize,
    strike: usize,
    key: usize,
    link: Option<Arc<str>>,
    picture: Option<Picture>,
    heading: Option<u8>,
    code: Option<(String, String, Option<usize>)>,
    front_matter: Option<String>,
    html: Option<String>,
    table: Option<TableBuilder>,
    /// By label, in the order of the text.
    footnotes: HashMap<String, usize>,
    /// How often each heading was used.
    names: HashMap<String, usize>,
}

#[derive(Default)]
struct TableBuilder {
    aligns: Vec<Align>,
    rows: Vec<(usize, Vec<Words>)>,
}

impl Builder {
    fn new(source: &str) -> Self {
        let line_starts = std::iter::once(0)
            .chain(
                source
                    .bytes()
                    .enumerate()
                    .filter(|(_, b)| *b == b'\n')
                    .map(|(at, _)| at + 1),
            )
            .collect();
        Self {
            document: Document::default(),
            line_starts,
            line: 0,
            containers: Vec::new(),
            last_containers: Vec::new(),
            next_id: 0,
            lists: Vec::new(),
            is_new_list: false,
            loose: false,
            aligns: Vec::new(),
            pieces: Vec::new(),
            words: Words::default(),
            look: Look::default(),
            strong: 0,
            emphasis: 0,
            strike: 0,
            key: 0,
            link: None,
            picture: None,
            heading: None,
            code: None,
            front_matter: None,
            html: None,
            table: None,
            footnotes: HashMap::new(),
            names: HashMap::new(),
        }
    }

    fn line_of(&self, byte: usize) -> usize {
        self.line_starts
            .partition_point(|start| *start <= byte)
            .saturating_sub(1)
    }

    fn event(&mut self, event: Event, range: Range<usize>) {
        match event {
            Event::Start(tag) => self.start(tag, range),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => {
                if let Some((_, code, line)) = &mut self.code {
                    code.push_str(&text);
                    if line.is_none() {
                        *line = Some(self.line_starts.partition_point(|s| *s <= range.start) - 1);
                    }
                } else if let Some(matter) = &mut self.front_matter {
                    matter.push_str(&text);
                } else {
                    self.text(&text, range.start);
                }
            }
            Event::Code(text) => {
                let look = Look {
                    code: true,
                    ..self.look
                };
                self.styled(&format!("{CODE_END}{text}{CODE_END}"), look, range.start);
            }
            Event::InlineMath(text) | Event::DisplayMath(text) => self.text(&text, range.start),
            Event::Html(source) => match &mut self.html {
                Some(html) => html.push_str(&source),
                None => self.html(&source, range.start),
            },
            Event::InlineHtml(source) => self.html(&source, range.start),
            Event::FootnoteReference(label) => {
                let number = self.footnote(&label);
                let link: Arc<str> = format!("#fn:{label}").into();
                let look = Look {
                    link: true,
                    ..self.look
                };
                self.begin_text(range.start);
                self.words.push(&superscript(number), look, Some(&link));
            }
            Event::SoftBreak => self.text(" ", range.start),
            Event::HardBreak => self.text("\n", range.start),
            Event::Rule => {
                self.flush();
                self.line = self.line_of(range.start);
                self.push(Leaf::Rule, 1.4);
            }
            Event::TaskListMarker(done) => {
                if let Some(Container {
                    frame: Frame::Item { marker, .. },
                    ..
                }) = self.containers.last_mut()
                {
                    *marker = Some(Marker::Task(done));
                }
            }
        }
    }

    fn start(&mut self, tag: Tag, range: Range<usize>) {
        match tag {
            Tag::Paragraph => {
                self.flush();
                self.loose = true;
            }
            Tag::Heading { level, .. } => {
                self.flush();
                self.line = self.line_of(range.start);
                self.heading = Some(level as u8);
            }
            Tag::BlockQuote(kind) => {
                self.flush();
                let alert = kind.map(|kind| match kind {
                    BlockQuoteKind::Note => Alert::Note,
                    BlockQuoteKind::Tip => Alert::Tip,
                    BlockQuoteKind::Important => Alert::Important,
                    BlockQuoteKind::Warning => Alert::Warning,
                    BlockQuoteKind::Caution => Alert::Caution,
                });
                self.open(Frame::Quote(alert));
                if let Some(alert) = alert {
                    self.line = self.line_of(range.start);
                    self.push(Leaf::AlertTitle(alert), 0.9);
                }
            }
            Tag::CodeBlock(kind) => {
                self.flush();
                self.line = self.line_of(range.start);
                let language = match &kind {
                    // `rust,ignore` and `js {1,3}` are Rust and JavaScript.
                    CodeBlockKind::Fenced(info) => info.split([',', ' ', '\t', '{']).next().unwrap_or_default(),
                    CodeBlockKind::Indented => "",
                };
                self.code = Some((language.to_owned(), String::new(), None));
            }
            Tag::HtmlBlock => {
                self.flush();
                self.line = self.line_of(range.start);
                self.html = Some(String::new());
            }
            Tag::List(first) => {
                self.flush();
                self.lists.push(first);
                self.is_new_list = true;
            }
            Tag::Item => {
                self.flush();
                self.line = self.line_of(range.start);
                self.loose = false;
                let depth = self.lists.len().saturating_sub(1);
                let marker = match self.lists.last_mut() {
                    Some(Some(number)) => {
                        *number += 1;
                        Marker::Number(*number - 1)
                    }
                    _ => Marker::Bullet(depth),
                };
                self.open_item(marker);
            }
            Tag::FootnoteDefinition(label) => {
                self.flush();
                self.line = self.line_of(range.start);
                let number = self.footnote(&label);
                self.document
                    .anchors
                    .entry(format!("fn:{label}"))
                    .or_insert(self.document.rows.len());
                self.open_item(Marker::Footnote(number));
            }
            Tag::Table(aligns) => {
                self.flush();
                self.line = self.line_of(range.start);
                let aligns = aligns
                    .into_iter()
                    .take(MOST_COLUMNS)
                    .map(|align| match align {
                        Alignment::Center => Align::Center,
                        Alignment::Right => Align::Right,
                        Alignment::None | Alignment::Left => Align::Left,
                    })
                    .collect();
                self.table = Some(TableBuilder {
                    aligns,
                    rows: Vec::new(),
                });
            }
            Tag::TableHead | Tag::TableRow => {
                let line = self.line_of(range.start);
                if let Some(table) = &mut self.table {
                    table.rows.push((line, Vec::new()));
                }
            }
            Tag::Emphasis => self.emphasis += 1,
            Tag::Strong => self.strong += 1,
            Tag::Strikethrough => self.strike += 1,
            Tag::Link { dest_url, .. } => {
                self.begin_text(range.start);
                self.link = Some(dest_url.as_ref().into());
            }
            Tag::Image { dest_url, .. } => {
                self.begin_text(range.start);
                self.picture = Some(Picture {
                    address: dest_url.to_string(),
                    link: self.link.clone(),
                    ..Picture::default()
                });
            }
            Tag::MetadataBlock(_) => {
                self.line = self.line_of(range.start);
                self.front_matter = Some(String::new());
            }
            Tag::TableCell
            | Tag::DefinitionList
            | Tag::DefinitionListTitle
            | Tag::DefinitionListDefinition
            | Tag::Superscript
            | Tag::Subscript => {}
        }
        self.update_look();
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph | TagEnd::Heading(_) => self.flush(),
            TagEnd::BlockQuote(_) | TagEnd::FootnoteDefinition => {
                self.flush();
                self.containers.pop();
            }
            TagEnd::Item => {
                self.flush();
                // Nothing after the marker.
                if matches!(
                    self.containers.last(),
                    Some(Container {
                        frame: Frame::Item { marker: Some(_), .. },
                        ..
                    })
                ) {
                    self.push_text(Vec::new());
                }
                self.containers.pop();
            }
            TagEnd::List(_) => {
                self.flush();
                self.lists.pop();
            }
            TagEnd::CodeBlock => self.end_code(),
            TagEnd::HtmlBlock => {
                if let Some(html) = self.html.take() {
                    let start = self.line_starts[self.line];
                    self.html(&html, start);
                    self.flush();
                }
            }
            TagEnd::TableCell => {
                self.end_words();
                let mut cell = Words::default();
                // Pictures in a table are their description.
                for piece in std::mem::take(&mut self.pieces) {
                    match piece {
                        Piece::Words(words) => {
                            let mut at = 0;
                            for (length, look) in &words.looks {
                                cell.push(&words.text[at..at + length], *look, None);
                                at += length;
                            }
                            let start = cell.text.len() - words.text.len();
                            cell.links.extend(
                                words
                                    .links
                                    .into_iter()
                                    .map(|(range, link)| (range.start + start..range.end + start, link)),
                            );
                        }
                        Piece::Picture(picture) => {
                            cell.push(&picture.alt, Look::default(), picture.link.as_ref());
                        }
                    }
                }
                cell.link_addresses();
                if let Some((_, cells)) = self.table.as_mut().and_then(|t| t.rows.last_mut())
                    && cells.len() < MOST_COLUMNS
                {
                    cells.push(cell);
                }
            }
            TagEnd::Table => self.end_table(),
            TagEnd::Emphasis => self.emphasis = self.emphasis.saturating_sub(1),
            TagEnd::Strong => self.strong = self.strong.saturating_sub(1),
            TagEnd::Strikethrough => self.strike = self.strike.saturating_sub(1),
            TagEnd::Link => self.link = None,
            TagEnd::Image => {
                if let Some(picture) = self.picture.take() {
                    self.add_picture(picture);
                }
            }
            TagEnd::MetadataBlock(_) => {
                if let Some(matter) = self.front_matter.take()
                    && !matter.trim().is_empty()
                {
                    self.push(Leaf::FrontMatter(matter.trim_end().into()), 0.);
                }
            }
            TagEnd::TableHead
            | TagEnd::TableRow
            | TagEnd::DefinitionList
            | TagEnd::DefinitionListTitle
            | TagEnd::DefinitionListDefinition
            | TagEnd::Superscript
            | TagEnd::Subscript => {}
        }
        self.update_look();
    }

    fn update_look(&mut self) {
        self.look = Look {
            strong: self.strong > 0,
            emphasis: self.emphasis > 0,
            strike: self.strike > 0,
            code: false,
            key: self.key > 0,
            link: self.link.is_some(),
        };
    }

    fn footnote(&mut self, label: &str) -> usize {
        let next = self.footnotes.len() + 1;
        *self.footnotes.entry(label.to_owned()).or_insert(next)
    }

    fn open(&mut self, frame: Frame) {
        self.next_id += 1;
        self.containers.push(Container {
            id: self.next_id,
            frame,
        });
    }

    fn open_item(&mut self, marker: Marker) {
        let room = match marker {
            // All digits, a point and a space.
            Marker::Number(number) => (number.checked_ilog10().unwrap_or(0) + 1) as f32 * 0.56 + 0.8,
            _ => 0.,
        };
        self.open(Frame::Item {
            marker: Some(marker),
            room: room.max(1.9),
        });
    }

    /// The row begins at the first word that is in it.
    fn begin_text(&mut self, byte: usize) {
        if self.words.text.is_empty() && self.pieces.is_empty() && self.table.is_none() {
            self.line = self.line_of(byte);
        }
    }

    fn text(&mut self, text: &str, byte: usize) {
        self.styled(text, self.look, byte);
    }

    fn styled(&mut self, text: &str, look: Look, byte: usize) {
        if let Some(picture) = &mut self.picture {
            picture.alt.push_str(&text.replace(CODE_END, ""));
            return;
        }
        self.begin_text(byte);
        self.words.push(text, look, self.link.as_ref());
    }

    fn end_words(&mut self) {
        let words = std::mem::take(&mut self.words);
        if !words.text.is_empty() {
            self.pieces.push(Piece::Words(words));
        }
    }

    fn add_picture(&mut self, picture: Picture) {
        self.end_words();
        self.pieces.push(Piece::Picture(picture));
    }

    /// Ends the block of text that is being read.
    fn flush(&mut self) {
        if self.table.is_some() {
            return;
        }
        self.end_words();
        let only_words = matches!(self.pieces.as_slice(), [Piece::Words(_)]);
        let mut pieces = Vec::new();
        for piece in std::mem::take(&mut self.pieces) {
            match piece {
                // Between two pictures there is a gap anyway.
                Piece::Words(words) if words.is_blank() => {}
                Piece::Words(words) => {
                    let parts = words.trimmed().split(LONGEST_WORDS);
                    let last = parts.len() - 1;
                    for (index, mut words) in parts.into_iter().enumerate() {
                        words.link_addresses();
                        pieces.push(Piece::Words(words));
                        if only_words && index < last {
                            self.push_text(std::mem::take(&mut pieces));
                        }
                    }
                }
                picture => pieces.push(picture),
            }
        }
        if !pieces.is_empty() {
            self.push_text(pieces);
        }
        self.heading = None;
    }

    fn push_text(&mut self, pieces: Vec<Piece>) {
        let Some(level) = self.heading else {
            let gap = if self.loose { 0.95 } else { 0.3 };
            return self.push(Leaf::Text(pieces), gap);
        };
        let text: String = pieces
            .iter()
            .map(|piece| match piece {
                Piece::Words(words) => words.text.as_str(),
                Piece::Picture(picture) => picture.alt.as_str(),
            })
            .collect();
        let name = self.name(&text);
        self.document.anchors.entry(name).or_insert(self.document.rows.len());
        let gap = match level {
            1 | 2 => 1.9,
            3 => 1.6,
            _ => 1.3,
        };
        self.push(Leaf::Heading { level, pieces }, gap);
    }

    /// Of a heading, as GitHub makes it.
    fn name(&mut self, heading: &str) -> String {
        let name: String = heading
            .trim()
            .chars()
            .filter_map(|c| match c {
                ' ' => Some('-'),
                '-' | '_' => Some(c),
                c if c.is_alphanumeric() => Some(c),
                _ => None,
            })
            .flat_map(char::to_lowercase)
            .collect();
        let used = self.names.entry(name.clone()).or_default();
        *used += 1;
        if *used == 1 {
            name
        } else {
            format!("{name}-{}", *used - 1)
        }
    }

    fn end_code(&mut self) {
        let Some((language, text, first)) = self.code.take() else {
            return;
        };
        let code = Arc::new(Code::new(&language, &text));
        let first = first.unwrap_or(self.line);
        let count = code.lines.len();
        let mut start = 0;
        while start == 0 || start < count {
            let end = (start + CODE_ROW).min(count);
            if start > 0 {
                self.line = first + start;
            }
            let leaf = Leaf::Code {
                code: code.clone(),
                lines: start..end,
            };
            self.push(leaf, if start == 0 { 1. } else { 0. });
            start += CODE_ROW;
        }
    }

    fn end_table(&mut self) {
        let Some(TableBuilder { aligns, rows }) = self.table.take() else {
            return;
        };
        let mut widths = vec![0_f32; aligns.len()];
        for (index, (_, cells)) in rows.iter().enumerate() {
            for (width, cell) in widths.iter_mut().zip(cells) {
                let longest = cell.text.lines().map(|line| line.chars().count()).max();
                // Characters are about half as wide as high, those of the header are bold.
                let character = if index == 0 { 0.62 } else { 0.56 };
                *width = width.max(longest.unwrap_or(0).min(60) as f32 * character);
            }
        }
        for width in &mut widths {
            *width = width.max(1.) + 2. * crate::render::CELL_PADDING + 0.3;
        }
        let table = Arc::new(Table { aligns, widths });
        let count = rows.len();
        for (index, (line, mut cells)) in rows.into_iter().enumerate() {
            self.line = line;
            cells.resize(table.aligns.len(), Words::default());
            let leaf = Leaf::Cells {
                table: table.clone(),
                index,
                cells,
                last: index + 1 == count,
            };
            self.push(leaf, if index == 0 { 1. } else { 0. });
        }
    }

    fn push(&mut self, leaf: Leaf, gap: f32) {
        let ids: Vec<_> = self
            .containers
            .iter()
            .take(DEEPEST)
            .map(|container| container.id)
            .collect();
        let shared = ids
            .iter()
            .zip(&self.last_containers)
            .take_while(|(id, last)| id == last)
            .count();
        let mut frames: Vec<_> = Vec::with_capacity(ids.len());
        for container in &mut self.containers {
            let frame = container.frame.clone();
            // Deeper ones lose their marker too, they are not shown.
            if let Frame::Item { marker, .. } = &mut container.frame {
                *marker = None;
            }
            if frames.len() < DEEPEST {
                frames.push(frame);
            }
        }
        let gap = if self.document.rows.is_empty() {
            0.
        } else if gap > 0. {
            self.gap(gap, shared, &frames)
        } else {
            0.
        };
        self.document.rows.push(Row {
            frames,
            shared,
            gap,
            align: self.aligns.last().map_or(Align::Left, |(_, align)| *align),
            leaf,
        });
        self.document.lines.push(self.line);
        self.last_containers = ids;
        self.is_new_list = false;
    }

    fn gap(&self, gap: f32, shared: usize, frames: &[Frame]) -> f32 {
        let last = self.document.rows.last();
        match last.map(|row| &row.leaf) {
            Some(Leaf::Heading { .. }) => return 0.75,
            Some(Leaf::AlertTitle(_)) => return 0.25,
            _ => {}
        }
        let is_item = matches!(frames.get(shared), Some(Frame::Item { .. }));
        if !is_item {
            return gap;
        }
        // The next item of a list, or the first one of a list in an item.
        let follows =
            !self.is_new_list && last.is_some_and(|row| matches!(row.frames.get(shared), Some(Frame::Item { .. })));
        let inside = matches!(frames.get(shared.wrapping_sub(1)), Some(Frame::Item { .. }));
        match (follows || inside, self.loose) {
            (true, false) => gap.min(0.3),
            (true, true) => gap.min(0.6),
            (false, _) => 0.7,
        }
    }

    /// Understands a few tags, and shows the text of the others.
    fn html(&mut self, source: &str, byte: usize) {
        let is_block =
            self.heading.is_none() && self.table.is_none() && self.words.text.is_empty() && self.pieces.is_empty();
        let mut space = true;
        for token in html::tokens(source) {
            match token {
                Token::Text(text) => {
                    for word in text.split_inclusive(char::is_whitespace) {
                        let trimmed = word.trim_end();
                        if !trimmed.is_empty() {
                            self.text(trimmed, byte);
                            space = false;
                        }
                        if trimmed.len() < word.len() && !space {
                            self.text(" ", byte);
                            space = true;
                        }
                    }
                }
                Token::Tag(tag) => match tag.name.as_str() {
                    "br" => {
                        self.text("\n", byte);
                        space = true;
                    }
                    "kbd" => {
                        if !tag.closes {
                            self.key += 1;
                            self.update_look();
                        }
                        self.text(CODE_END, byte);
                        if tag.closes {
                            self.key = self.key.saturating_sub(1);
                            self.update_look();
                        }
                    }
                    "img" if !tag.closes => {
                        let width = tag
                            .attribute("width")
                            .and_then(|width| width.trim_end_matches("px").parse().ok())
                            .filter(|width: &f32| *width >= 1.);
                        self.begin_text(byte);
                        self.add_picture(Picture {
                            address: tag.attribute("src").unwrap_or_default(),
                            alt: tag.attribute("alt").unwrap_or_default(),
                            link: self.link.clone(),
                            width,
                        });
                    }
                    "p" | "div" | "center" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                        if is_block {
                            self.flush();
                            self.loose = true;
                        }
                        space = true;
                        if tag.closes {
                            if let Some(open) = self.aligns.iter().rposition(|(name, _)| *name == tag.name) {
                                self.aligns.truncate(open);
                            }
                        } else if self.aligns.len() < 100 {
                            let align = match tag.attribute("align").as_deref() {
                                Some("center") => Align::Center,
                                Some("right") => Align::Right,
                                Some("left") => Align::Left,
                                _ if tag.name == "center" => Align::Center,
                                _ => self.aligns.last().map_or(Align::Left, |(_, align)| *align),
                            };
                            self.aligns.push((tag.name, align));
                        }
                    }
                    "summary" | "details" | "li" | "tr" | "ul" | "ol" | "table" | "section" | "blockquote" | "pre"
                    | "hr"
                        if is_block =>
                    {
                        if tag.name == "summary" {
                            if tag.closes {
                                self.flush();
                            }
                            self.strong = usize::from(!tag.closes);
                            self.update_look();
                        }
                        self.flush();
                        self.loose = true;
                        space = true;
                    }
                    "td" | "th" if !space => {
                        self.text(" ", byte);
                        space = true;
                    }
                    _ => {}
                },
            }
        }
    }
}

fn superscript(number: usize) -> String {
    number
        .to_string()
        .chars()
        .map(|digit| match digit {
            '1' => '¹',
            '2' => '²',
            '3' => '³',
            '0' => '⁰',
            digit => char::from_u32('⁴' as u32 + digit as u32 - '4' as u32).unwrap_or(digit),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One line for each row: its line, its frames, its content.
    fn outline(source: &str) -> Vec<String> {
        let document = parse(source);
        assert_eq!(document.lines.len(), document.rows.len() + 1);
        assert!(document.lines.is_sorted(), "{:?}", document.lines);
        document
            .rows
            .iter()
            .zip(&document.lines)
            .map(|(row, line)| {
                let frames: String = row
                    .frames
                    .iter()
                    .map(|frame| match frame {
                        Frame::Quote(_) => "> ".to_owned(),
                        Frame::Item { marker: None, .. } => "  ".to_owned(),
                        Frame::Item {
                            marker: Some(marker), ..
                        } => match marker {
                            Marker::Bullet(_) => "- ".into(),
                            Marker::Number(number) => format!("{number}. "),
                            Marker::Task(true) => "[x] ".into(),
                            Marker::Task(false) => "[ ] ".into(),
                            Marker::Footnote(number) => format!("^{number} "),
                        },
                    })
                    .collect();
                let leaf = match &row.leaf {
                    Leaf::Heading { level, pieces } => {
                        format!("{} {}", "#".repeat(usize::from(*level)), shown(pieces))
                    }
                    Leaf::Text(pieces) => shown(pieces),
                    Leaf::AlertTitle(alert) => format!("{alert:?}"),
                    Leaf::Code { code, lines } => {
                        format!("{}: {}", code.language, code.lines[lines.clone()].join("|"))
                    }
                    Leaf::Cells { cells, .. } => {
                        let cells: Vec<_> = cells.iter().map(|cell| cell.text.as_str()).collect();
                        cells.join(" | ")
                    }
                    Leaf::FrontMatter(text) => format!("--- {text}"),
                    Leaf::Rule => "---".into(),
                    Leaf::Cut => "cut".into(),
                };
                format!("{line} {frames}{leaf}")
            })
            .collect()
    }

    fn shown(pieces: &[Piece]) -> String {
        pieces
            .iter()
            .map(|piece| match piece {
                Piece::Words(words) => words.text.replace('\u{202f}', "`"),
                Piece::Picture(picture) => format!("![{}]({})", picture.alt, picture.address),
            })
            .collect()
    }

    #[test]
    fn makes_rows_with_their_lines() {
        let source = "---\ntitle: x\n---\n# One\n\nTwo *three*\nfour\n\n- a\n  - b\n\n    c\n- [x] d\n\n> q\n>\n> 9. r\n>\n> ```rs\n> let a;\n> ```\n\n***\n";
        assert_eq!(
            outline(source),
            [
                "0 --- title: x",
                "3 # One",
                "5 Two three four",
                "8 - a",
                "9   - b",
                "11     c",
                "12 [x] d",
                "14 > q",
                "16 > 9. r",
                "18 > rs: let a;",
                "22 ---",
            ]
        );
    }

    #[test]
    fn makes_rows_of_tables_and_footnotes() {
        let source = "| a | b |\n|---|:-:|\n| `c` | ![d](e.png) |\n| f |\n\nsee[^x]\n\n[^x]: the note\n";
        assert_eq!(
            outline(source),
            [
                "0 a | b",
                "2 \u{202f}c\u{202f} | d",
                "3 f | ",
                "5 see¹",
                "7 ^1 the note"
            ]
        );
        let document = parse(source);
        assert_eq!(document.anchors["fn:x"], 4);
        let Leaf::Cells { table, .. } = &document.rows[0].leaf else {
            panic!("no table")
        };
        assert_eq!(table.aligns, [Align::Left, Align::Center]);
    }

    #[test]
    fn understands_a_little_html() {
        let source = "<p align=\"center\">\n  <img src=\"a.png\" alt=\"A\" width=\"90\">\n  <b>bold</b> text\n</p>\n\nPress <kbd>Ctrl</kbd> or<br>Vec<T> <!-- no -->\n\n<div align=center>\n\n## Inside\n\n</div>\n\n<details>\n<summary>More</summary>\n\nhidden\n\n</details>\n\n<script>alert(1)</script>\n";
        assert_eq!(
            outline(source),
            [
                "0 ![A](a.png)bold text",
                "5 Press `Ctrl` or\nVec<T>",
                "9 ## Inside",
                "13 More",
                "16 hidden",
            ]
        );
        let document = parse(source);
        let aligns: Vec<_> = document.rows.iter().map(|row| row.align).collect();
        assert_eq!(
            aligns,
            [Align::Center, Align::Left, Align::Center, Align::Left, Align::Left]
        );
    }

    #[test]
    fn names_headings() {
        let document = parse("# A b, c!\n## Été_x\n# A b c\n");
        assert_eq!(document.anchors["a-b-c"], 0);
        assert_eq!(document.anchors["été_x"], 1);
        assert_eq!(document.anchors["a-b-c-1"], 2);
    }

    #[test]
    fn only_changed_rows_are_new() {
        let old = parse("# a\n\nb\n\nc\n\nd\n");
        let new = parse("# a\n\nb\n\nnew\n\nlines\n\nd\n");
        let change = new.change_from(&old);
        assert_eq!((change.start, change.old_end, change.new_end), (2, 3, 4));
        let same = old.change_from(&old);
        assert_eq!((same.start, same.old_end, same.new_end), (4, 4, 4));
        let empty = Document::default();
        let all = old.change_from(&empty);
        assert_eq!((all.start, all.old_end, all.new_end), (0, 0, 4));
    }

    #[test]
    fn lines_and_rows_match() {
        let document = parse("# a\n\nb\n\n\n\nc\n");
        assert_eq!(document.row_at(0.), Some((0, 0.)));
        assert_eq!(document.row_at(1.), Some((0, 0.5)));
        assert_eq!(document.row_at(4.), Some((1, 0.5)));
        assert_eq!(document.line_at(1, 0.5), 4.);
        assert_eq!(document.row_at(99.), Some((2, 1.)));
        assert_eq!(parse("").row_at(3.), None);
    }

    /// `cargo test --release -p preview -- --ignored --nocapture`
    #[test]
    #[ignore = "a measurement"]
    fn measure() {
        let part = "## Part\n\nSome *text* with `code` and [a link](x.md).\n\n- an item\n\n";
        let source = part.repeat((1 << 20) / part.len());
        let start = std::time::Instant::now();
        let old = parse(&source);
        println!("1 MB, {} rows: {:?}", old.rows.len(), start.elapsed());
        let start = std::time::Instant::now();
        let change = parse(&(source + "x")).change_from(&old);
        println!("again, with what changed: {:?}, {change:?}", start.elapsed());
    }

    #[test]
    fn survives_hostile_texts() {
        for source in [
            ">".repeat(50_000),
            "- ".repeat(5_000),
            "<a ".repeat(50_000),
            "<p>".repeat(50_000),
            "&".repeat(100_000),
            "http://(((".repeat(20_000),
            "[a](".repeat(20_000),
            "*a_".repeat(50_000),
            "|a".repeat(20_000) + "\n" + &"|-".repeat(20_000) + "\n|b",
            "word ".repeat(100_000),
            "\0\u{202f}\r\r\n".repeat(100),
        ] {
            let start = std::time::Instant::now();
            let document = parse(&source);
            for row in &document.rows {
                assert!(row.frames.len() <= DEEPEST);
                if let Leaf::Text(pieces) = &row.leaf {
                    for piece in pieces {
                        if let Piece::Words(words) = piece {
                            assert!(words.text.len() <= LONGEST_WORDS);
                        }
                    }
                }
            }
            assert!(start.elapsed().as_secs() < 5, "{}", &source[..10]);
        }
    }
}
