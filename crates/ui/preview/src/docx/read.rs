//! Reads a document: its parts, and the paragraphs in them.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use roxmltree::Node;

use super::model::{
    Across, Align, Bands, Block, Break, Count, Document, Edges, Format, Heading, Inline, Insets, Instead, Link, LinkId,
    Look, LookId, Marker, Note, Numbers, Paragraph, Section, Start, Stop, Vertical, numbers, numeral,
};
use super::styles::{CellStyle, Styles, Theme, add_edges, hex};
use super::symbols;
use super::xml::{attr, child, child_val, elements, find, flag, is_on, name, number, parse, twips, val};
use super::zip::Zip;

/// Bytes of one part.
const LARGEST_PART: usize = 192 << 20;
const LARGEST_SMALL_PART: usize = 32 << 20;
/// Tables in tables, groups in groups.
pub const DEEPEST: usize = 24;
/// Pixels of a side of a page.
const SIDES: std::ops::RangeInclusive<f32> = 48.0..=6_000.0;
/// Of a heading, in letters.
const LONGEST_TITLE: usize = 300;

type Relations = Rc<HashMap<String, (String, bool)>>;

/// Something like `PAGE`, whose last result is in the file.
#[derive(Default)]
struct Field {
    code: String,
    has_result: bool,
    /// We say something else than the result.
    is_replaced: bool,
    link: Option<LinkId>,
    is_contents: bool,
    /// Of a box to check.
    box_is_checked: Option<bool>,
}

/// The letters of a paragraph as they come.
#[derive(Default)]
pub struct Letters {
    pub text: String,
    pub inlines: Vec<Inline>,
}

pub struct Reader<'z, 'a, 'i> {
    pub zip: &'z Zip,
    pub styles: Styles<'a, 'i>,
    pub document: Document,
    looks: HashMap<Look, LookId>,
    /// Of the part that is read.
    pub relations: Relations,
    pub pictures: HashMap<String, usize>,
    pub cell: Rc<CellStyle<'a, 'i>>,
    pub cells: HashMap<(String, u32), Rc<CellStyle<'a, 'i>>>,
    fields: Vec<Field>,
    pub depth: usize,
    /// Headings count, and sections end.
    is_body: bool,
    has_headings: bool,
    /// Each note that is named: whether it is an endnote, and its name.
    named_notes: Vec<(bool, String)>,
    /// The number of the note that is read.
    note: String,
    /// A paragraph whose end was deleted goes on in the next one.
    held: Option<Letters>,
    marks: Vec<Arc<str>>,
    bands: HashMap<String, Arc<Vec<Block>>>,
}

/// `word/document.xml` has its relations in `word/_rels/document.xml.rels`.
fn relations(zip: &Zip, part: &str) -> Relations {
    let (folder, file) = part.rsplit_once('/').unwrap_or(("", part));
    let list = zip.text(&format!("{folder}/_rels/{file}.rels"), LARGEST_SMALL_PART);
    let mut relations = HashMap::new();
    if let Some(xml) = list.as_deref().and_then(parse) {
        for one in elements(xml.root_element()) {
            let (Some(id), Some(target)) = (attr(one, "Id"), attr(one, "Target")) else {
                continue;
            };
            let is_outside = attr(one, "TargetMode") == Some("External");
            let target = if is_outside {
                target.to_owned()
            } else {
                resolved(folder, target)
            };
            relations.insert(id.to_owned(), (target, is_outside));
        }
    }
    Rc::new(relations)
}

fn resolved(folder: &str, target: &str) -> String {
    let from = if target.starts_with('/') { "" } else { folder };
    let mut path: Vec<&str> = from.split('/').filter(|step| !step.is_empty()).collect();
    for step in target.split(['/', '\\']) {
        match step {
            "" | "." => {}
            ".." => _ = path.pop(),
            step => path.push(step),
        }
    }
    path.join("/")
}

/// The part that the whole file begins with.
fn main_part(zip: &Zip) -> String {
    let list = zip.text("_rels/.rels", LARGEST_SMALL_PART);
    let named = list.as_deref().and_then(parse).and_then(|xml| {
        let main = elements(xml.root_element())
            .find(|one| attr(*one, "Type").is_some_and(|kind| kind.ends_with("/officeDocument")))?;
        attr(main, "Target").map(|target| resolved("", target))
    });
    named
        .filter(|name| zip.has(name))
        .unwrap_or_else(|| "word/document.xml".to_owned())
}

/// Slow. `None` when it cannot be read.
pub fn read(zip: &Zip) -> Option<Document> {
    let main = main_part(zip);
    let text = zip.text(&main, LARGEST_PART)?;
    let xml = parse(&text)?;
    let own = relations(zip, &main);
    // The names of the other parts are told by the relations, but they are the same in nearly every file.
    let folder = main.rsplit_once('/').map_or("", |(folder, _)| folder);
    let small = |file: &str| zip.text(&format!("{folder}/{file}"), LARGEST_SMALL_PART);
    let theme = own
        .values()
        .find(|(target, _)| target.contains("theme/"))
        .and_then(|(target, _)| zip.text(target, LARGEST_SMALL_PART));
    let theme = theme.as_deref().and_then(parse);
    let (styles, numbering) = (small("styles.xml"), small("numbering.xml"));
    let styles = styles.as_deref().and_then(parse);
    let numbering = numbering.as_deref().and_then(parse);
    let mut reader = Reader {
        zip,
        styles: Styles::new(
            Theme::new(theme.as_ref().map(roxmltree::Document::root_element)),
            styles.as_ref().map(roxmltree::Document::root_element),
            numbering.as_ref().map(roxmltree::Document::root_element),
        ),
        document: Document {
            tab: 48.,
            ..Document::default()
        },
        looks: HashMap::new(),
        relations: own,
        pictures: HashMap::new(),
        cell: Rc::default(),
        cells: HashMap::new(),
        fields: Vec::new(),
        depth: 0,
        is_body: true,
        has_headings: true,
        named_notes: Vec::new(),
        note: String::new(),
        held: None,
        marks: Vec::new(),
        bands: HashMap::new(),
    };
    let mut shows_ground = false;
    if let Some(settings) = small("settings.xml").as_deref().and_then(parse) {
        shows_ground = reader.settings(settings.root_element());
    }
    if let Some(fonts) = small("fontTable.xml").as_deref().and_then(parse) {
        reader.fonts(fonts.root_element());
    }
    let about = zip.text("docProps/app.xml", LARGEST_SMALL_PART);
    let pages = about.as_deref().and_then(parse).and_then(|about| {
        let pages = child(about.root_element(), "Pages")?;
        pages.text()?.trim().parse().ok()
    });
    reader.document.pages = pages.unwrap_or(0);
    let root = xml.root_element();
    if shows_ground {
        let ground = child(root, "background").and_then(|ground| attr(ground, "color"));
        reader.document.ground = ground.and_then(hex);
    }
    let body = child(root, "body")?;
    let mut blocks = Vec::new();
    reader.blocks(body, &mut blocks);
    let last = elements(body).filter(|node| name(*node) == "sectPr").last();
    reader.end_section(last, blocks);
    reader.notes(folder);
    reader.link_contents();
    Some(reader.document)
}

impl Reader<'_, '_, '_> {
    /// `true`: the ground of the pages is shown.
    fn settings(&mut self, root: Node) -> bool {
        if let Some(tab) = child(root, "defaultTabStop").and_then(|tab| twips(tab, "val")) {
            self.document.tab = tab.max(4.);
        }
        self.document.has_even = child(root, "evenAndOddHeaders").is_some_and(flag);
        let mode = child(root, "compat").into_iter().flat_map(elements).find_map(|one| {
            (attr(one, "name") == Some("compatibilityMode"))
                .then(|| number::<u32>(one, "val"))
                .flatten()
        });
        self.document.old_tables = mode.unwrap_or(12) < 15;
        child(root, "displayBackgroundShape").is_some_and(flag)
    }

    fn fonts(&mut self, root: Node) {
        for font in elements(root) {
            let Some(own) = attr(font, "name") else { continue };
            let names = child_val(font, "altName").unwrap_or_default();
            let instead = Instead {
                names: names.split(',').map(|name| name.trim().to_owned()).collect(),
                has_serifs: child_val(font, "family") == Some("roman"),
                is_mono: child_val(font, "family") == Some("modern") || child_val(font, "pitch") == Some("fixed"),
            };
            self.document.fonts.insert(own.into(), instead);
        }
    }

    pub fn look_id(&mut self, look: &Look) -> LookId {
        if let Some(id) = self.looks.get(look) {
            return *id;
        }
        let id = self.document.looks.len() as LookId;
        self.document.looks.push(look.clone());
        self.looks.insert(look.clone(), id);
        id
    }

    pub fn add_link(&mut self, link: Link) -> LinkId {
        // The lines of a table of contents have many parts with the same one.
        if self.document.links.last() != Some(&link) {
            self.document.links.push(link);
        }
        self.document.links.len() as LinkId - 1
    }

    /// Another part with paragraphs, in place of this one for the time of it.
    fn part<T>(&mut self, name: &str, read: impl FnOnce(&mut Self, Node) -> T) -> Option<T> {
        let text = self.zip.text(name, LARGEST_PART)?;
        let xml = parse(&text)?;
        let relations = std::mem::replace(&mut self.relations, relations(self.zip, name));
        let fields = std::mem::take(&mut self.fields);
        let (is_body, has_headings) = (self.is_body, self.has_headings);
        (self.is_body, self.has_headings) = (false, false);
        let read = read(self, xml.root_element());
        (self.is_body, self.has_headings) = (is_body, has_headings);
        self.relations = relations;
        self.fields = fields;
        self.held = None;
        Some(read)
    }

    /// Blocks inside of something: a cell, a shape.
    pub fn inner_blocks(&mut self, node: Node) -> Vec<Block> {
        let mut blocks = Vec::new();
        if self.depth >= DEEPEST {
            return blocks;
        }
        self.depth += 1;
        let is_body = std::mem::replace(&mut self.is_body, false);
        let held = self.held.take();
        self.blocks(node, &mut blocks);
        self.held = held;
        self.is_body = is_body;
        self.depth -= 1;
        blocks
    }

    fn blocks(&mut self, parent: Node, blocks: &mut Vec<Block>) {
        for node in elements(parent) {
            match name(node) {
                "p" => {
                    if let Some(paragraph) = self.paragraph(node) {
                        blocks.push(Block::Paragraph(paragraph));
                    }
                    let section = child(node, "pPr").and_then(|format| child(format, "sectPr"));
                    if let Some(section) = section.filter(|_| self.is_body) {
                        self.end_section(Some(section), std::mem::take(blocks));
                    }
                }
                "tbl" => {
                    if let Some(table) = self.table(node) {
                        blocks.push(Block::Table(table));
                    }
                }
                "sdt" => {
                    if let Some(content) = child(node, "sdtContent") {
                        self.blocks(content, blocks);
                    }
                }
                "customXml" | "ins" | "moveTo" => self.blocks(node, blocks),
                "AlternateContent" => {
                    if let Some(chosen) = chosen(node) {
                        self.blocks(chosen, blocks);
                    }
                }
                "bookmarkStart" => self.marks.extend(attr(node, "name").map(Arc::from)),
                _ => {}
            }
        }
    }

    /// `None`: it is part of the next one.
    fn paragraph(&mut self, node: Node) -> Option<Paragraph> {
        let own = child(node, "pPr");
        let style = own.and_then(|own| child_val(own, "pStyle"));
        let cell = self.cell.clone();
        let base = self.styles.base(style, &cell);
        let (mut format, mut list) = (base.format.clone(), base.list.clone());
        let mut end = base.look.clone();
        let mut is_joined = false;
        if let Some(own) = own {
            self.styles.add_format(&mut format, &mut list, own, None);
            if let Some(look) = child(own, "rPr") {
                self.add_own_look(&mut end, look);
                is_joined = child(look, "del").is_some() || child(look, "moveFrom").is_some();
            }
        }
        let is_contents = self.fields.iter().any(|field| field.is_contents);
        let mut letters = self.held.take().unwrap_or_default();
        letters.inlines.extend(self.marks.drain(..).map(Inline::Mark));
        self.inlines(node, &base.look, None, &mut letters);
        if is_joined {
            self.held = Some(letters);
            return None;
        }
        let is_contents = is_contents || self.fields.iter().any(|field| field.is_contents);
        end.hidden = false;
        // An equation alone stands in the middle.
        let mut others = elements(node).filter(|one| name(*one) != "pPr");
        if others.next().is_some_and(|one| name(one) == "oMathPara") && others.next().is_none() {
            format.align = Align::Center;
        }
        let marker = list.and_then(|(list, level)| {
            let (marker, look) = self.styles.marker(&list, level, end.clone())?;
            Some(self.shown_marker(marker, look))
        });
        let heading = format
            .outline
            .filter(|_| self.has_headings && !is_contents)
            .and_then(|level| {
                let mut title = letters.text.trim().to_owned();
                if title.is_empty() {
                    return None;
                }
                if let Some(marker) = marker.as_ref().filter(|marker| !marker.text.is_empty()) {
                    title = format!("{} {title}", marker.text);
                }
                let title = title.chars().take(LONGEST_TITLE).collect();
                self.document.headings.push(Heading {
                    level: usize::from(level),
                    title,
                });
                Some(self.document.headings.len() - 1)
            });
        Some(Paragraph {
            format: Arc::new(format),
            look: self.look_id(&end),
            marker,
            text: letters.text,
            inlines: letters.inlines,
            heading,
            is_contents,
        })
    }

    fn shown_marker(&mut self, mut marker: Marker, mut look: Look) -> Marker {
        let font = if symbols::is_symbolic(&look.font) {
            look.font.clone()
        } else {
            "Symbol".into()
        };
        let is_code = |letter: char| symbols::is_symbolic(&look.font) || ('\u{f020}'..='\u{f0ff}').contains(&letter);
        if marker.text.chars().any(is_code) {
            let shown: String = marker
                .text
                .chars()
                .map(|letter| symbols::letter(&font, letter).unwrap_or(letter))
                .collect();
            marker.text = shown.into();
            look.font = "Arial".into();
        }
        if look.caps {
            marker.text = marker.text.to_uppercase().into();
            look.caps = false;
        }
        marker.look = self.look_id(&look);
        marker
    }

    /// `w:rPr` of a run, with the style it names.
    fn add_own_look(&self, look: &mut Look, node: Node) {
        if let Some(style) = child_val(node, "rStyle") {
            self.styles.add_letter_style(look, style);
        }
        self.styles.add_look(look, node);
    }

    /// Runs, and what is around them.
    fn inlines(&mut self, parent: Node, base: &Look, link: Option<LinkId>, letters: &mut Letters) {
        for node in elements(parent) {
            match name(node) {
                "r" => self.run(node, base, link, letters),
                "hyperlink" => {
                    let link = self.hyperlink(node).or(link);
                    self.inlines(node, base, link, letters);
                }
                "ins" | "moveTo" | "smartTag" | "customXml" | "dir" | "bdo" => {
                    self.inlines(node, base, link, letters);
                }
                "sdt" => {
                    if let Some(content) = child(node, "sdtContent") {
                        self.inlines(content, base, link, letters);
                    }
                }
                "fldSimple" => {
                    self.fields.push(Field {
                        code: attr(node, "instr").unwrap_or_default().to_owned(),
                        ..Field::default()
                    });
                    self.begin_result(base, link, letters);
                    self.inlines(node, base, link, letters);
                    self.fields.pop();
                }
                "bookmarkStart" => {
                    if let Some(name) = attr(node, "name") {
                        letters.inlines.push(Inline::Mark(name.into()));
                    }
                }
                "oMath" | "oMathPara" if self.is_shown() => self.math(node, base, link, letters),
                "AlternateContent" => {
                    if let Some(chosen) = chosen(node) {
                        self.inlines(chosen, base, link, letters);
                    }
                }
                _ => {}
            }
        }
    }

    fn hyperlink(&mut self, node: Node) -> Option<LinkId> {
        let anchor = attr(node, "anchor").filter(|anchor| !anchor.is_empty());
        // `r:id` alone is meant, and there is no other.
        let target = attr(node, "id").and_then(|id| self.relations.get(id).cloned());
        let link = match (target, anchor) {
            (Some((target, _)), Some(anchor)) => Link::Outside(format!("{target}#{anchor}")),
            (Some((target, _)), None) => match target.strip_prefix('#') {
                Some(anchor) => Link::Inside(anchor.into()),
                None => Link::Outside(target),
            },
            (None, Some(anchor)) => Link::Inside(anchor.into()),
            (None, None) => return None,
        };
        Some(self.add_link(link))
    }

    /// Not inside of the code of a field, nor in a result that we say ourselves.
    fn is_shown(&self) -> bool {
        self.fields.iter().all(|field| field.has_result && !field.is_replaced)
    }

    fn run(&mut self, node: Node, base: &Look, link: Option<LinkId>, letters: &mut Letters) {
        let own;
        let look = match child(node, "rPr") {
            Some(change) => {
                let mut look = base.clone();
                self.add_own_look(&mut look, change);
                own = look;
                &own
            }
            None => base,
        };
        for one in elements(node) {
            if self.run_field(one, look, link, letters) || look.hidden || !self.is_shown() {
                continue;
            }
            let link = link.or_else(|| self.fields.iter().rev().find_map(|field| field.link));
            match name(one) {
                "t" => {
                    let text = one.text().unwrap_or_default();
                    let is_kept = one.attributes().any(|own| own.name() == "space");
                    let text = if is_kept { text } else { text.trim() };
                    self.add_text(text, look, link, letters);
                }
                "tab" => {
                    let look = self.look_id(look);
                    letters.inlines.push(Inline::Tab(look, link));
                    letters.text.push('\t');
                }
                "ptab" => {
                    let stop = match attr(one, "alignment") {
                        Some("center") => Stop::Center,
                        Some("right") => Stop::Right,
                        _ => Stop::Left,
                    };
                    let look = self.look_id(look);
                    letters.inlines.push(Inline::Jump(stop, look));
                    letters.text.push('\t');
                }
                "br" | "cr" => {
                    let kind = match attr(one, "type") {
                        Some("page") => Break::Page,
                        Some("column") => Break::Column,
                        _ => Break::Line,
                    };
                    letters.inlines.push(Inline::Break(kind));
                    letters.text.push(' ');
                }
                "noBreakHyphen" => self.add_text("\u{2011}", look, link, letters),
                "sym" => {
                    let code = attr(one, "char").and_then(|code| u32::from_str_radix(code, 16).ok());
                    if let Some(letter) = code.and_then(char::from_u32) {
                        let mut look = look.clone();
                        if let Some(font) = attr(one, "font") {
                            look.font = font.into();
                        }
                        self.add_text(&letter.to_string(), &look, link, letters);
                    }
                }
                "drawing" => self.drawing(one, link, letters),
                "pict" | "object" => self.old_drawing(one, link, letters),
                "footnoteReference" | "endnoteReference" => self.note(one, look, letters),
                "footnoteRef" | "endnoteRef" => {
                    let number = self.note.clone();
                    self.add_text(&number, look, link, letters);
                }
                "AlternateContent" => {
                    for one in chosen(one).into_iter().flat_map(elements) {
                        match name(one) {
                            "drawing" => self.drawing(one, link, letters),
                            "pict" | "object" => self.old_drawing(one, link, letters),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// `true`: it was a part of a field.
    fn run_field(&mut self, node: Node, look: &Look, link: Option<LinkId>, letters: &mut Letters) -> bool {
        match name(node) {
            "fldChar" => match attr(node, "fldCharType") {
                Some("begin") => {
                    let check = find(node, "checkBox");
                    let box_is_checked = check.map(|check| {
                        let on = child(check, "checked").or_else(|| child(check, "default"));
                        on.is_some_and(flag)
                    });
                    self.fields.push(Field {
                        box_is_checked,
                        ..Field::default()
                    });
                }
                Some("separate") => self.begin_result(look, link, letters),
                Some("end") => {
                    if self.fields.last().is_some_and(|field| !field.has_result) {
                        self.begin_result(look, link, letters);
                    }
                    self.fields.pop();
                }
                _ => {}
            },
            "instrText" => {
                if let Some(field) = self.fields.last_mut().filter(|field| !field.has_result) {
                    field.code += node.text().unwrap_or_default();
                }
            }
            _ => return false,
        }
        true
    }

    /// The code of the last field is known.
    fn begin_result(&mut self, look: &Look, link: Option<LinkId>, letters: &mut Letters) {
        let Some(field) = self.fields.last_mut() else { return };
        field.has_result = true;
        let words = words(&field.code);
        let kind = words.first().map(|kind| kind.to_uppercase()).unwrap_or_default();
        let plain = || words[1..].iter().find(|word| !word.starts_with('\\'));
        let after = |switch: &str| {
            let at = words.iter().position(|word| word.eq_ignore_ascii_case(switch))?;
            words.get(at + 1)
        };
        let count = match kind.as_str() {
            "PAGE" => Some(Count::Page),
            "NUMPAGES" => Some(Count::Pages),
            "SECTIONPAGES" => Some(Count::SectionPages),
            _ => None,
        };
        let mut found = None;
        match kind.as_str() {
            "TOC" => field.is_contents = true,
            "HYPERLINK" => {
                // `\o` has a text after it that is no address.
                let address = words.get(1).filter(|word| !word.starts_with('\\') && !word.is_empty());
                found = match (address, after("\\l")) {
                    (Some(address), Some(anchor)) => Some(Link::Outside(format!("{address}#{anchor}"))),
                    (Some(address), None) => Some(Link::Outside(address.clone())),
                    (None, Some(anchor)) => Some(Link::Inside(anchor.as_str().into())),
                    (None, None) => None,
                };
            }
            "REF" | "PAGEREF" | "NOTEREF" if words.iter().any(|word| word == "\\h") => {
                found = plain().map(|name| Link::Inside(name.as_str().into()));
            }
            _ => {}
        }
        let check = field.box_is_checked.filter(|_| kind == "FORMCHECKBOX");
        field.is_replaced = check.is_some();
        if let Some(link) = found {
            let link = self.add_link(link);
            if let Some(field) = self.fields.last_mut() {
                field.link = Some(link);
            }
        }
        let above = self.fields.len() - 1;
        let is_shown = self.fields[..above]
            .iter()
            .all(|field| field.has_result && !field.is_replaced);
        if !is_shown || look.hidden {
            return;
        }
        if let Some(count) = count {
            let id = self.look_id(look);
            letters.inlines.push(Inline::Count(count, id, link));
            self.fields[above].is_replaced = true;
        }
        if let Some(is_checked) = check {
            self.add_text(if is_checked { "☒" } else { "☐" }, look, link, letters);
        }
    }

    fn note(&mut self, node: Node, look: &Look, letters: &mut Letters) {
        // Notes cannot have notes.
        let Some(id) = attr(node, "id").filter(|_| self.note.is_empty()) else {
            return;
        };
        let is_end = name(node) == "endnoteReference";
        let index = self.named_notes.len();
        let count = self.named_notes.iter().filter(|(end, _)| *end == is_end).count() + 1;
        self.named_notes.push((is_end, id.to_owned()));
        let is_marked = attr(node, "customMarkFollows").is_some_and(is_on);
        let text = if is_marked {
            String::new()
        } else {
            numeral(count, if is_end { Numbers::SmallRoman } else { Numbers::Decimal })
        };
        self.document.notes.push(Note {
            text,
            is_end,
            ..Note::default()
        });
        let mut look = look.clone();
        if !is_marked && look.vertical == Vertical::Base {
            look.vertical = Vertical::Super;
        }
        let look = self.look_id(&look);
        letters.inlines.push(Inline::Note(index, look));
    }

    /// The texts of the notes, once their numbers are known.
    fn notes(&mut self, folder: &str) {
        for (file, end) in [("footnotes.xml", false), ("endnotes.xml", true)] {
            let named = self.named_notes.iter().enumerate();
            let named = named.filter(|(_, (is_end, _))| *is_end == end);
            let named: Vec<_> = named.map(|(index, (_, id))| (index, id.clone())).collect();
            if named.is_empty() {
                continue;
            }
            self.part(&format!("{folder}/{file}"), |reader, root| {
                let texts: HashMap<&str, Node> = elements(root)
                    .filter_map(|note| attr(note, "id").map(|id| (id, note)))
                    .collect();
                for (index, id) in named {
                    let Some(node) = texts.get(id.as_str()) else { continue };
                    // Never empty: what is in a note is read as such.
                    reader.note = reader.document.notes[index].text.clone() + "\u{200b}";
                    reader.document.notes[index].blocks = Arc::new(reader.inner_blocks(*node));
                }
                reader.note.clear();
            });
        }
    }

    /// Letters with one look, except that some are shown with other ones: small capitals, other scripts, symbols.
    pub fn add_text(&mut self, text: &str, look: &Look, link: Option<LinkId>, letters: &mut Letters) {
        let is_symbolic = symbols::is_symbolic(&look.font);
        let mut plain = look.clone();
        (plain.caps, plain.small_caps) = (false, false);
        let mut piece = String::new();
        let mut kind = Kind::Plain;
        for letter in text.chars() {
            let own = Kind::of(letter, is_symbolic, look.small_caps && !look.caps);
            if own == Kind::Nothing {
                continue;
            }
            if own != kind && !piece.is_empty() && !(own.is_neutral(letter) && kind != Kind::Symbol) {
                self.add_piece(&piece, kind, &plain, link, letters);
                piece.clear();
            }
            if piece.is_empty() || !own.is_neutral(letter) {
                kind = own;
            }
            match kind {
                Kind::Symbol => {
                    let font = if is_symbolic { &*look.font } else { "Symbol" };
                    piece.push(symbols::letter(font, letter).unwrap_or(letter));
                }
                _ if look.caps || look.small_caps => piece.extend(letter.to_uppercase()),
                _ if letter.is_control() => piece.push(' '),
                _ => piece.push(letter),
            }
        }
        self.add_piece(&piece, kind, &plain, link, letters);
    }

    fn add_piece(&mut self, piece: &str, kind: Kind, look: &Look, link: Option<LinkId>, letters: &mut Letters) {
        if piece.is_empty() {
            return;
        }
        let mut look = look.clone();
        match kind {
            Kind::East => look.font = look.east.clone(),
            Kind::Complex => look.font = look.complex.clone(),
            // It has the common ones, and the system finds the others.
            Kind::Symbol => look.font = "Arial".into(),
            Kind::Small => look.size = (look.size as f32 * 0.8).round() as i32,
            Kind::Plain | Kind::Nothing => {}
        }
        // They are the same now wherever they are used.
        look.east = look.font.clone();
        look.complex = look.font.clone();
        let look = self.look_id(&look);
        let start = letters.text.len() as u32;
        letters.text += piece;
        let end = letters.text.len() as u32;
        if let Some(Inline::Text {
            to,
            look: own,
            link: own_link,
            ..
        }) = letters.inlines.last_mut()
            && *to == start
            && *own == look
            && *own_link == link
        {
            *to = end;
            return;
        }
        letters.inlines.push(Inline::Text {
            from: start,
            to: end,
            look,
            link,
        });
    }

    fn end_section(&mut self, node: Option<Node>, blocks: Vec<Block>) {
        let before = self.document.sections.last();
        let (mut headers, mut footers) = before
            .map(|section| (section.headers.clone(), section.footers.clone()))
            .unwrap_or_default();
        let mut section = Section {
            blocks,
            start: Start::Page,
            // Letter, as Word takes it when nothing is said.
            width: 816.,
            height: 1056.,
            margins: [96.; 4],
            header: 48.,
            footer: 48.,
            columns: Vec::new(),
            is_parted: false,
            has_first: false,
            headers: Bands::default(),
            footers: Bands::default(),
            first_number: None,
            numbers: Numbers::Decimal,
            align: Across::Top,
            edges: None,
        };
        let mut columns = None;
        for one in node.into_iter().flat_map(elements) {
            match name(one) {
                "headerReference" | "footerReference" => {
                    let target = attr(one, "id").and_then(|id| self.relations.get(id).cloned());
                    let Some((target, false)) = target else { continue };
                    let blocks = self.band(&target);
                    let bands = if name(one) == "headerReference" {
                        &mut headers
                    } else {
                        &mut footers
                    };
                    match attr(one, "type") {
                        Some("first") => bands.first = blocks,
                        Some("even") => bands.even = blocks,
                        _ => bands.other = blocks,
                    }
                }
                "type" => {
                    section.start = match val(one) {
                        Some("continuous") => Start::Here,
                        Some("nextColumn") => Start::Column,
                        Some("evenPage") => Start::Even,
                        Some("oddPage") => Start::Odd,
                        _ => Start::Page,
                    }
                }
                "pgSz" => {
                    let side = |name, usual| twips(one, name).unwrap_or(usual).clamp(*SIDES.start(), *SIDES.end());
                    (section.width, section.height) = (side("w", 816.), side("h", 1056.));
                }
                "pgMar" => {
                    let [top, right, bottom, left] = ["top", "right", "bottom", "left"].map(|side| twips(one, side));
                    let gutter = twips(one, "gutter").unwrap_or(0.);
                    section.margins = [
                        top.unwrap_or(96.),
                        right.unwrap_or(96.),
                        bottom.unwrap_or(96.),
                        left.unwrap_or(96.) + gutter,
                    ];
                    section.header = twips(one, "header").unwrap_or(48.).max(0.);
                    section.footer = twips(one, "footer").unwrap_or(48.).max(0.);
                }
                "cols" => columns = Some(one),
                "titlePg" => section.has_first = flag(one),
                "pgNumType" => {
                    section.first_number = number(one, "start");
                    section.numbers = attr(one, "fmt").map_or(Numbers::Decimal, numbers);
                }
                "vAlign" => section.align = across(val(one)),
                "pgBorders" => {
                    let mut edges = Edges::default();
                    add_edges(&self.styles.theme, &mut edges, one);
                    section.edges = Some((edges, attr(one, "offsetFrom") != Some("page")));
                }
                _ => {}
            }
        }
        // Without place for a text, there would be no end of pages.
        let across = section.width - section.margins[1] - section.margins[3];
        if across < 24. {
            (section.margins[1], section.margins[3]) = (0., 0.);
        }
        let down = section.height - section.margins[0].abs() - section.margins[2].abs();
        if down < 24. {
            (section.margins[0], section.margins[2]) = (0., 0.);
        }
        let across = section.width - section.margins[1] - section.margins[3];
        section.columns = columns.map_or_else(|| vec![(0., across)], |node| self::columns(node, across));
        section.is_parted = columns.and_then(|node| attr(node, "sep")).is_some_and(is_on);
        section.headers = headers;
        section.footers = footers;
        self.document.sections.push(section);
    }

    /// A header or a footer. Sections share them.
    fn band(&mut self, name: &str) -> Option<Arc<Vec<Block>>> {
        if let Some(band) = self.bands.get(name) {
            return Some(band.clone());
        }
        let blocks = self.part(name, |reader, root| reader.inner_blocks(root))?;
        let band = Arc::new(blocks);
        self.bands.insert(name.to_owned(), band.clone());
        Some(band)
    }

    /// A line of a table of contents leads to its heading, also when only its number says so, or nothing.
    fn link_contents(&mut self) {
        let mut titles: HashMap<String, usize> = HashMap::new();
        for (index, heading) in self.document.headings.iter().enumerate() {
            titles.entry(squeezed(&heading.title)).or_insert(index);
        }
        let mut sections = std::mem::take(&mut self.document.sections);
        for section in &mut sections {
            for block in &mut section.blocks {
                let Block::Paragraph(paragraph) = block else { continue };
                if !paragraph.is_contents {
                    continue;
                }
                let known = paragraph.inlines.iter().find_map(|inline| match inline {
                    Inline::Text { link, .. } | Inline::Count(_, _, link) => *link,
                    _ => None,
                });
                let known = known.or_else(|| {
                    let text = paragraph.text.trim_end_matches(|letter: char| {
                        letter.is_ascii_digit() || letter.is_whitespace() || letter == '.'
                    });
                    let index = titles.get(&squeezed(text))?;
                    Some(self.add_link(Link::Inside(heading_mark(*index))))
                });
                for inline in &mut paragraph.inlines {
                    if let Inline::Text { link, .. } | Inline::Count(_, _, link) | Inline::Tab(_, link) = inline
                        && link.is_none()
                    {
                        *link = known;
                    }
                }
            }
        }
        self.document.sections = sections;
    }

    pub fn format_of(&mut self, align: Align) -> Format {
        let base = self.styles.base(None, &CellStyle::default());
        Format {
            align,
            style: base.format.style.clone(),
            ..Format::default()
        }
    }
}

/// Where a heading is, whatever its marks are.
pub fn heading_mark(index: usize) -> Arc<str> {
    format!("heading {index}").into()
}

fn squeezed(text: &str) -> String {
    text.chars()
        .filter(|letter| !letter.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The words of the code of a field, without their quotes.
fn words(code: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut letters = code.trim().chars().peekable();
    while let Some(first) = letters.peek().copied() {
        if first.is_whitespace() {
            letters.next();
            continue;
        }
        let mut word = String::new();
        if first == '"' {
            letters.next();
            while let Some(letter) = letters.next().filter(|letter| *letter != '"') {
                // `\\` is one of them, in a path.
                if letter == '\\' && letters.peek() == Some(&'\\') {
                    letters.next();
                }
                word.push(letter);
            }
        } else {
            while let Some(letter) = letters.next_if(|letter| !letter.is_whitespace()) {
                word.push(letter);
            }
        }
        words.push(word);
    }
    words
}

/// Of the ways to say something, the one that we understand.
pub fn chosen<'a, 'i>(node: Node<'a, 'i>) -> Option<Node<'a, 'i>> {
    const KNOWN: [&str; 7] = ["wps", "wpg", "wpc", "w14", "w15", "a14", "wp14"];
    let first = elements(node).find(|one| {
        let known = |names: &str| names.split_whitespace().all(|name| KNOWN.contains(&name));
        name(*one) == "Choice" && attr(*one, "Requires").is_some_and(known)
    });
    first
        .or_else(|| child(node, "Fallback"))
        .or_else(|| child(node, "Choice"))
}

pub fn across(name: Option<&str>) -> Across {
    match name {
        Some("center") => Across::Middle,
        Some("bottom") => Across::Bottom,
        _ => Across::Top,
    }
}

fn columns(node: Node, width: f32) -> Vec<(f32, f32)> {
    let own: Vec<Node> = elements(node).filter(|one| name(*one) == "col").take(45).collect();
    let is_equal = attr(node, "equalWidth").is_none_or(is_on);
    if !is_equal && !own.is_empty() {
        let mut at = 0.;
        let columns = own.iter().map(|one| {
            let wide = twips(*one, "w").unwrap_or(0.).clamp(24., width.max(24.));
            let place = (at, wide);
            at += wide + twips(*one, "space").unwrap_or(0.).max(0.);
            place
        });
        return columns.collect();
    }
    let count = number::<usize>(node, "num").unwrap_or(1).clamp(1, 45);
    let space = twips(node, "space").unwrap_or(48.).max(0.);
    let wide = (width - space * (count - 1) as f32) / count as f32;
    if wide < 12. {
        return vec![(0., width)];
    }
    (0..count).map(|index| (index as f32 * (wide + space), wide)).collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Plain,
    East,
    Complex,
    Symbol,
    /// A capital that is as small as the others.
    Small,
    Nothing,
}

impl Kind {
    fn of(letter: char, is_symbolic: bool, is_small: bool) -> Self {
        match letter {
            // A place where a word may be parted, which it is not here.
            '\u{ad}' => Self::Nothing,
            '\u{f020}'..='\u{f0ff}' => Self::Symbol,
            _ if is_symbolic && u32::from(letter) <= 0xff => Self::Symbol,
            '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefe}' => Self::Complex,
            _ if is_east(letter) => Self::East,
            _ if is_small && letter.is_lowercase() => Self::Small,
            _ => Self::Plain,
        }
    }

    /// Between two words of another script it is one of them.
    fn is_neutral(self, letter: char) -> bool {
        self == Self::Plain && letter == ' '
    }
}

/// Chinese, Japanese and Korean.
pub fn is_east(letter: char) -> bool {
    matches!(letter, '\u{1100}'..='\u{11ff}' | '\u{2e80}'..='\u{9fff}' | '\u{a960}'..='\u{a97f}'
        | '\u{ac00}'..='\u{d7ff}' | '\u{f900}'..='\u{faff}' | '\u{fe30}'..='\u{fe4f}' | '\u{ff00}'..='\u{ffef}'
        | '\u{20000}'..='\u{3ffff}')
}

/// Of `w:tblCellMar` and `w:tcMar`.
pub fn add_insets(insets: &mut Insets, node: Node) {
    for side in elements(node) {
        let index = match name(side) {
            "top" => 0,
            "right" | "end" => 1,
            "bottom" => 2,
            "left" | "start" => 3,
            _ => continue,
        };
        if let Some(width) = twips(side, "w") {
            insets[index] = width.clamp(0., 400.);
        }
    }
}
