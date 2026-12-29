//! A draw.io file as shapes with their places. What they look like on the screen is in `diagram.rs`.

use std::collections::{HashMap, HashSet};

use base64::Engine as _;
use roxmltree::{Document as Xml, Node};

use crate::html::{Token, tokens};
use crate::route::{self, End, P, Rect};

/// Bytes of one sheet, once it is unpacked.
const LARGEST: usize = 64 << 20;
/// Shapes of one sheet.
const MOST: usize = 50_000;
const FONT: f32 = 12.;

/// Red, green, blue and how opaque it is, as GPUI reads it.
pub type Colour = u32;
const BLACK: Colour = 0x0000_00ff;
pub const WHITE: Colour = 0xffff_ffff;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    /// Only its text.
    None,
    /// A line across the middle.
    Rule,
    Box,
    Rounded,
    Ellipse,
    DoubleEllipse,
    Rhombus,
    /// Points to the right.
    Triangle,
    Hexagon,
    Parallelogram,
    Trapezoid,
    Cylinder,
    Cloud,
    Person,
    Process,
    Document,
    Note,
    Step,
    Star,
    /// With a head of this height.
    Lane(f32),
    // The devices of a network. Drawn by us, not the pictures of draw.io.
    Server,
    Switch,
    Router,
    Wireless,
    Computer,
    Firewall,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tip {
    None,
    Full,
    Open,
    Diamond(bool),
    Oval(bool),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Across {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Down {
    Top,
    Middle,
    Bottom,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub text: String,
    pub place: Rect,
    pub size: f32,
    pub colour: Colour,
    pub ground: Option<Colour>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub wraps: bool,
    pub across: Across,
    pub down: Down,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// Turned by quarters, which its place does not follow, and by degrees.
    Form { form: Form, quarters: u8, turned: f32 },
    /// Its bytes are in the file.
    Picture(usize),
    Line {
        points: Vec<P>,
        curved: bool,
        rounded: bool,
        start: Tip,
        end: Tip,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub shape: Shape,
    pub place: Rect,
    pub fill: Option<Colour>,
    pub stroke: Option<Colour>,
    pub width: f32,
    pub dashed: bool,
    pub label: Option<Label>,
    /// Of a line: its text is over the shapes around.
    pub is_over: bool,
}

#[derive(Debug, Default)]
pub struct Sheet {
    pub name: String,
    pub items: Vec<Item>,
    /// Around everything.
    pub place: Rect,
    pub pictures: Vec<Picture>,
}

#[derive(Debug, PartialEq)]
pub struct Picture {
    pub bytes: Vec<u8>,
    pub is_svg: bool,
}

impl Label {
    /// About what it covers. Only the screen knows how wide its letters are.
    pub fn reach(&self) -> Rect {
        let lines = self.text.lines().count() as f32;
        let longest = self
            .text
            .lines()
            .map(|line| line.chars().count())
            .max()
            .unwrap_or_default();
        let (mut w, h) = (longest as f32 * self.size * 0.55, lines * self.size * 1.2);
        if self.wraps {
            w = w.min(self.place.w);
        }
        let place = self.place;
        let own = Rect {
            x: match self.across {
                Across::Left => place.x,
                Across::Middle => place.center().x - w / 2.,
                Across::Right => place.right() - w,
            },
            y: match self.down {
                Down::Top => place.y,
                Down::Middle => place.center().y - h / 2.,
                Down::Bottom => place.bottom() - h,
            },
            w,
            h,
        };
        if self.wraps { own.with(place) } else { own }
    }
}

/// Slow: for a background thread. `None`: this is no diagram.
pub fn read(text: &str) -> Option<Vec<Sheet>> {
    let xml = Xml::parse(text.trim_start_matches('\u{feff}')).ok()?;
    let root = xml.root_element();
    match root.tag_name().name() {
        "mxGraphModel" => Some(vec![sheet(String::new(), root)]),
        "mxfile" => root
            .children()
            .filter(|node| node.has_tag_name("diagram"))
            .map(|node| {
                let name = node.attribute("name").unwrap_or_default().to_owned();
                if let Some(model) = node.children().find(|node| node.has_tag_name("mxGraphModel")) {
                    return Some(sheet(name, model));
                }
                let packed = node.text().unwrap_or_default().trim();
                if packed.is_empty() {
                    return Some(Sheet {
                        name,
                        ..Default::default()
                    });
                }
                let source = unpack(packed)?;
                let xml = Xml::parse(&source).ok()?;
                Some(sheet(name, xml.root_element()))
            })
            .collect(),
        _ => None,
    }
}

/// Older files: percent signs, packed, as letters.
fn unpack(packed: &str) -> Option<String> {
    let letters: String = packed.split_whitespace().collect();
    let bytes = base64::engine::general_purpose::STANDARD.decode(letters).ok()?;
    let bytes = miniz_oxide::inflate::decompress_to_vec_with_limit(&bytes, LARGEST).ok()?;
    let text = percent(&bytes);
    String::from_utf8(text).ok()
}

fn percent(bytes: &[u8]) -> Vec<u8> {
    let mut plain = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let code = (bytes[at] == b'%').then(|| bytes.get(at + 1..at + 3)).flatten();
        let code = code.and_then(|code| u8::from_str_radix(std::str::from_utf8(code).ok()?, 16).ok());
        plain.push(code.unwrap_or(bytes[at]));
        at += if code.is_some() { 3 } else { 1 };
    }
    plain
}

struct Style<'a>(HashMap<&'a str, &'a str>);

impl<'a> Style<'a> {
    fn new(style: &'a str) -> Self {
        let parts = style.split(';').map(str::trim).filter(|part| !part.is_empty());
        // A name alone is a style of draw.io, which says the shape.
        Self(parts.map(|part| part.split_once('=').unwrap_or((part, ""))).collect())
    }

    fn get(&self, name: &str) -> Option<&'a str> {
        self.0.get(name).copied()
    }

    fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    fn is(&self, name: &str) -> bool {
        self.get(name) == Some("1")
    }

    fn number(&self, name: &str) -> Option<f32> {
        number(self.get(name)?)
    }

    fn colour(&self, name: &str, usual: Option<Colour>) -> Option<Colour> {
        match self.get(name) {
            None | Some("default" | "inherit") => usual,
            Some(colour) => read_colour(colour),
        }
    }
}

fn number(text: &str) -> Option<f32> {
    text.trim()
        .parse::<f32>()
        .ok()
        .filter(|number| number.is_finite() && number.abs() < 1e7)
}

fn read_colour(text: &str) -> Option<Colour> {
    // For light and for dark: a sheet is light.
    let text = text
        .strip_prefix("light-dark(")
        .and_then(|both| both.split(',').next())
        .unwrap_or(text)
        .trim();
    if let Some(hex) = text.strip_prefix('#') {
        let value = u32::from_str_radix(hex, 16).ok()?;
        return match hex.len() {
            3 => {
                let part = |shift: u32| ((value >> shift) & 0xf) * 0x11;
                Some((part(8) << 24) | (part(4) << 16) | (part(0) << 8) | 0xff)
            }
            6 => Some((value << 8) | 0xff),
            8 => Some(value),
            _ => None,
        };
    }
    if let Some(inside) = text.strip_prefix("rgba(").or_else(|| text.strip_prefix("rgb(")) {
        let mut parts = inside
            .trim_end_matches(')')
            .split(',')
            .map(|part| part.trim().parse::<f32>().ok());
        let mut next = || Some(parts.next()??.clamp(0., 255.) as u32);
        return Some((next()? << 24) | (next()? << 16) | (next()? << 8) | 0xff);
    }
    match text.to_ascii_lowercase().as_str() {
        "black" => Some(BLACK),
        "white" => Some(WHITE),
        "red" => Some(0xff00_00ff),
        "green" => Some(0x0080_00ff),
        "blue" => Some(0x0000_ffff),
        "yellow" => Some(0xffff_00ff),
        "orange" => Some(0xffa5_00ff),
        "gray" | "grey" => Some(0x8080_80ff),
        _ => None,
    }
}

struct Cell<'a> {
    id: &'a str,
    parent: &'a str,
    value: &'a str,
    style: Style<'a>,
    is_edge: bool,
    is_vertex: bool,
    is_hidden: bool,
    is_folded: bool,
    source: Option<&'a str>,
    target: Option<&'a str>,
    /// Beside its parent.
    place: Rect,
    is_relative: bool,
    offset: P,
    from: Option<P>,
    to: Option<P>,
    points: Vec<P>,
}

fn cell<'a>(node: Node<'a, 'a>) -> Option<Cell<'a>> {
    // Those with data of their own are inside of an element that has the name and the text.
    let inside = if node.has_tag_name("mxCell") {
        node
    } else {
        node.children().find(|node| node.has_tag_name("mxCell"))?
    };
    let of = |name| inside.attribute(name);
    let geometry = inside.children().find(|node| node.has_tag_name("mxGeometry"));
    let size = |node: Node, name| node.attribute(name).and_then(number).unwrap_or_default();
    let point = |node: Node| P::new(size(node, "x"), size(node, "y"));
    let named = |name: &str| {
        let points = geometry?.children().filter(|node| node.has_tag_name("mxPoint"));
        points
            .filter(|node| node.attribute("as") == Some(name))
            .map(point)
            .next()
    };
    let points = geometry
        .and_then(|node| node.children().find(|node| node.has_tag_name("Array")))
        .map(|list| {
            list.children()
                .filter(|node| node.has_tag_name("mxPoint"))
                .map(point)
                .collect()
        });
    Some(Cell {
        id: node.attribute("id").or(of("id"))?,
        parent: of("parent").unwrap_or_default(),
        value: node.attribute("label").or(of("value")).unwrap_or_default(),
        style: Style::new(of("style").unwrap_or_default()),
        is_edge: of("edge") == Some("1"),
        is_vertex: of("vertex") == Some("1"),
        is_hidden: of("visible") == Some("0"),
        is_folded: of("collapsed") == Some("1"),
        source: of("source"),
        target: of("target"),
        place: geometry.map_or(Rect::default(), |node| Rect {
            x: size(node, "x"),
            y: size(node, "y"),
            w: size(node, "width").max(0.),
            h: size(node, "height").max(0.),
        }),
        is_relative: geometry.is_some_and(|node| node.attribute("relative") == Some("1")),
        offset: named("offset").unwrap_or_default(),
        from: named("sourcePoint"),
        to: named("targetPoint"),
        points: points.unwrap_or_default(),
    })
}

fn sheet(name: String, model: Node) -> Sheet {
    let mut sheet = Sheet {
        name,
        ..Default::default()
    };
    let Some(root) = model.children().find(|node| node.has_tag_name("root")) else {
        return sheet;
    };
    let cells: Vec<Cell> = root
        .children()
        .filter(Node::is_element)
        .filter_map(cell)
        .take(MOST)
        .collect();
    let index: HashMap<&str, usize> = cells.iter().enumerate().map(|(index, cell)| (cell.id, index)).collect();
    let mut inside: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut waiting = Vec::new();
    for (at, cell) in cells.iter().enumerate() {
        if index.contains_key(cell.parent) {
            inside.entry(cell.parent).or_default().push(at);
        } else {
            waiting.push((at, P::default()));
        }
    }
    // What is in a group is drawn right after it. Each once: a file may name circles.
    waiting.reverse();
    let (mut order, mut seen, mut places) = (Vec::new(), HashSet::new(), HashMap::new());
    while let Some((at, origin)) = waiting.pop() {
        let cell = &cells[at];
        if cell.is_hidden || !seen.insert(at) {
            continue;
        }
        let mut corner = origin;
        if cell.is_vertex {
            let mut place = cell.place;
            if cell.is_relative {
                let around: Rect = index
                    .get(cell.parent)
                    .and_then(|parent| places.get(parent))
                    .copied()
                    .unwrap_or_default();
                place.x = place.x * around.w + cell.offset.x;
                place.y = place.y * around.h + cell.offset.y;
            }
            place.x += origin.x;
            place.y += origin.y;
            corner = P::new(place.x, place.y);
            places.insert(at, place);
        }
        order.push((at, origin));
        if !cell.is_folded
            && let Some(inside) = inside.get(cell.id)
        {
            waiting.extend(inside.iter().rev().map(|at| (*at, corner)));
        }
    }
    let mut lines: HashMap<usize, Vec<P>> = HashMap::new();
    for (at, origin) in order {
        let cell = &cells[at];
        let item = if cell.is_edge {
            let end = |id: Option<&str>, loose: Option<P>, side: &str| {
                let at = id.and_then(|id| index.get(id));
                let other = at.and_then(|at| Some((places.get(at)?, &cells[*at])));
                let loose = loose.map(|point| point + origin).unwrap_or_default();
                match other {
                    Some((place, other)) => End {
                        place: Some(*place),
                        form: form(&other.style),
                        fixed: fixed(&cell.style, side),
                        loose,
                    },
                    None => End {
                        place: None,
                        form: Form::Box,
                        fixed: None,
                        loose,
                    },
                }
            };
            let points: Vec<P> = cell.points.iter().map(|point| *point + origin).collect();
            let is_square = cell.style.get("edgeStyle").is_some_and(|style| {
                ["orthogonal", "elbow", "entityRelation", "segment"]
                    .iter()
                    .any(|kind| style.starts_with(kind))
            });
            let from = end(cell.source, cell.from, "exit");
            let to = end(cell.target, cell.to, "entry");
            let points = route::route(&from, &to, &points, is_square);
            lines.insert(at, points.clone());
            line(cell, points)
        } else if cell.is_vertex {
            let mut place = places[&at];
            let edge = index.get(cell.parent).and_then(|parent| lines.get(parent));
            if let (Some(points), true) = (edge, cell.is_relative) {
                let middle = route::along(points, (cell.place.x + 1.) / 2., cell.place.y) + cell.offset;
                place.x = middle.x - place.w / 2.;
                place.y = middle.y - place.h / 2.;
            }
            vertex(cell, place, edge.is_some(), &mut sheet.pictures)
        } else {
            continue;
        };
        let mut around = item.place;
        if let Some(label) = &item.label {
            around = around.with(label.reach());
        }
        sheet.place = if sheet.items.is_empty() {
            around
        } else {
            sheet.place.with(around)
        };
        sheet.items.push(item);
    }
    sheet
}

fn fixed(style: &Style, side: &str) -> Option<(P, P)> {
    let of = |name: &str| style.number(&format!("{side}{name}"));
    let part = P::new(of("X")?, of("Y")?);
    Some((part, P::new(of("Dx").unwrap_or_default(), of("Dy").unwrap_or_default())))
}

fn with_opacity(colour: Option<Colour>, style: &Style, name: &str) -> Option<Colour> {
    let part = |name| style.number(name).map_or(1., |part: f32| (part / 100.).clamp(0., 1.));
    let part = part("opacity") * part(name);
    colour.map(|colour| (colour & 0xffff_ff00) | ((colour & 0xff) as f32 * part).round() as u32)
}

fn form(style: &Style) -> Form {
    let shape = style.get("shape").unwrap_or_default();
    let named = |name: &str| shape == name || (shape.is_empty() && style.has(name));
    if named("line") {
        return Form::Rule;
    }
    if named("ellipse") {
        return Form::Ellipse;
    }
    if named("swimlane") || shape == "table" {
        return Form::Lane(style.number("startSize").unwrap_or(23.));
    }
    for name in ["text", "group", "edgeLabel", "tableRow"] {
        if named(name) {
            return Form::None;
        }
    }
    match shape {
        "" => {}
        "doubleEllipse" => return Form::DoubleEllipse,
        "rhombus" => return Form::Rhombus,
        "triangle" => return Form::Triangle,
        "hexagon" => return Form::Hexagon,
        "parallelogram" => return Form::Parallelogram,
        "trapezoid" => return Form::Trapezoid,
        "cylinder" | "cylinder2" | "cylinder3" | "datastore" => return Form::Cylinder,
        "cloud" => return Form::Cloud,
        "actor" | "umlActor" => return Form::Person,
        "process" => return Form::Process,
        "document" => return Form::Document,
        "note" | "note2" | "card" => return Form::Note,
        "step" | "singleArrow" => return Form::Step,
        "partialRectangle" => return Form::None,
        _ => {
            let name = shape.to_ascii_lowercase();
            // From the most to the least telling word.
            let known = [
                ("firewall", Form::Firewall),
                ("wireless", Form::Wireless),
                ("access_point", Form::Wireless),
                ("wifi", Form::Wireless),
                ("antenna", Form::Wireless),
                ("router", Form::Router),
                ("switch", Form::Switch),
                (".hub", Form::Switch),
                ("cloud", Form::Cloud),
                ("internet", Form::Cloud),
                ("database", Form::Cylinder),
                ("storage", Form::Cylinder),
                ("disk", Form::Cylinder),
                ("server", Form::Server),
                ("rack", Form::Server),
                (".nas", Form::Server),
                ("laptop", Form::Computer),
                ("workstation", Form::Computer),
                ("terminal", Form::Computer),
                ("desktop", Form::Computer),
                ("monitor", Form::Computer),
                (".pc", Form::Computer),
                ("user", Form::Person),
                ("person", Form::Person),
                (".star", Form::Star),
                ("diamond", Form::Rhombus),
                ("decision", Form::Rhombus),
                ("document", Form::Document),
            ];
            if let Some((_, form)) = known.iter().find(|(word, _)| name.contains(word)) {
                return *form;
            }
        }
    }
    for (name, form) in [
        ("rhombus", Form::Rhombus),
        ("triangle", Form::Triangle),
        ("hexagon", Form::Hexagon),
    ] {
        if named(name) {
            return form;
        }
    }
    if style.is("rounded") { Form::Rounded } else { Form::Box }
}

fn vertex(cell: &Cell, place: Rect, is_on_line: bool, pictures: &mut Vec<Picture>) -> Item {
    let style = &cell.style;
    let form = form(style);
    let is_bare = form == Form::None;
    let usual = |colour| (!is_bare).then_some(colour);
    let picture = style.get("image").and_then(picture);
    let has_picture = picture.is_some();
    let shape = match picture {
        Some(picture) => {
            pictures.push(picture);
            Shape::Picture(pictures.len() - 1)
        }
        None => Shape::Form {
            form,
            quarters: match style.get("direction") {
                Some("south") => 1,
                Some("west") => 2,
                Some("north") => 3,
                _ => 0,
            },
            turned: style.number("rotation").unwrap_or_default(),
        },
    };
    let mut item = Item {
        shape,
        place,
        fill: with_opacity(style.colour("fillColor", usual(WHITE)), style, "fillOpacity").filter(|_| !has_picture),
        stroke: with_opacity(style.colour("strokeColor", usual(BLACK)), style, "strokeOpacity")
            .filter(|_| !has_picture),
        width: style.number("strokeWidth").unwrap_or(1.).clamp(0., 100.),
        dashed: style.is("dashed"),
        label: label(cell, place, is_on_line),
        is_over: is_on_line,
    };
    // A picture that is elsewhere is not fetched: its server would know that the file is open.
    if style.get("shape") == Some("image") && !has_picture {
        item.fill = None;
        item.dashed = true;
        item.stroke = Some(0x9999_99ff);
    }
    if let (Form::Lane(head), Some(label)) = (form, &mut item.label) {
        if style.get("horizontal") == Some("0") {
            label.place.w = head.min(place.w);
        } else {
            label.place.h = head.min(place.h);
        }
    }
    item
}

fn line(cell: &Cell, points: Vec<P>) -> Item {
    let style = &cell.style;
    let tip = |name: &str, filled: &str, usual: Tip| {
        let full = style.get(filled) != Some("0");
        match style.get(name) {
            None => usual,
            Some("none" | "") => Tip::None,
            Some("classic" | "classicThin" | "block" | "blockThin") if full => Tip::Full,
            Some("diamond" | "diamondThin") => Tip::Diamond(full),
            Some("oval" | "circle") => Tip::Oval(full),
            Some(_) => Tip::Open,
        }
    };
    let place = Rect::around(&points);
    let middle = route::along(&points, (cell.place.x + 1.) / 2., cell.place.y) + cell.offset;
    let middle = Rect {
        x: middle.x,
        y: middle.y,
        w: 0.,
        h: 0.,
    };
    Item {
        place,
        fill: None,
        stroke: with_opacity(style.colour("strokeColor", Some(BLACK)), style, "strokeOpacity"),
        width: style.number("strokeWidth").unwrap_or(1.).clamp(0., 100.),
        dashed: style.is("dashed"),
        label: label(cell, middle, true),
        is_over: true,
        shape: Shape::Line {
            points,
            curved: style.is("curved"),
            rounded: style.is("rounded"),
            start: tip("startArrow", "startFill", Tip::None),
            end: tip("endArrow", "endFill", Tip::Full),
        },
    }
}

fn label(cell: &Cell, mut place: Rect, is_on_line: bool) -> Option<Label> {
    let style = &cell.style;
    if style.is("noLabel") {
        return None;
    }
    let written = if style.is("html") {
        from_html(cell.value)
    } else {
        Written {
            text: cell.value.trim().to_owned(),
            ..Default::default()
        }
    };
    if written.text.is_empty() {
        return None;
    }
    let marks = style.number("fontStyle").unwrap_or_default() as u32;
    // Beside the shape, as the name of a device.
    match style.get("verticalLabelPosition") {
        Some("bottom") => place.y += place.h,
        Some("top") => place.y -= place.h,
        _ => {}
    }
    match style.get("labelPosition") {
        Some("left") => place.x -= place.w,
        Some("right") => place.x += place.w,
        _ => {}
    }
    let ground = style.colour("labelBackgroundColor", is_on_line.then_some(WHITE));
    Some(Label {
        place,
        size: written
            .size
            .or(style.number("fontSize"))
            .unwrap_or(if is_on_line { FONT - 1. } else { FONT })
            .clamp(1., 400.),
        colour: written
            .colour
            .or(style.colour("fontColor", Some(BLACK)))
            .unwrap_or(BLACK),
        ground,
        bold: written.bold || marks & 1 != 0,
        italic: written.italic || marks & 2 != 0,
        underline: written.underline || marks & 4 != 0,
        wraps: style.get("whiteSpace") == Some("wrap") && place.w > 0.,
        across: match style.get("align") {
            Some("left") => Across::Left,
            Some("right") => Across::Right,
            _ => Across::Middle,
        },
        down: match style.get("verticalAlign") {
            Some("top") => Down::Top,
            Some("bottom") => Down::Bottom,
            _ => Down::Middle,
        },
        text: written.text,
    })
}

/// How the first letter looks, for all of them.
#[derive(Debug, Default, PartialEq)]
struct Written {
    text: String,
    size: Option<f32>,
    colour: Option<Colour>,
    bold: bool,
    italic: bool,
    underline: bool,
}

fn from_html(source: &str) -> Written {
    let mut written = Written::default();
    let new_line = |text: &mut String| {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
    };
    // Of the tag whose text has no size, and how many of its name are open. A paste of draw.io leaves such texts.
    let mut unseen: Option<(String, usize)> = None;
    for token in tokens(source) {
        if let Some((name, depth)) = &mut unseen {
            if let Token::Tag(tag) = token
                && tag.name == *name
            {
                *depth = if tag.closes { *depth - 1 } else { *depth + 1 };
                if *depth == 0 {
                    unseen = None;
                }
            }
            continue;
        }
        match token {
            Token::Text(text) => {
                let mut was_blank = written.text.is_empty() || written.text.ends_with(['\n', ' ']);
                for letter in text.chars() {
                    let is_blank = letter.is_ascii_whitespace();
                    if !(is_blank && was_blank) {
                        written.text.push(if is_blank { ' ' } else { letter });
                    }
                    was_blank = is_blank;
                }
            }
            Token::Tag(tag) => {
                let looks = tag.attribute("style").unwrap_or_default();
                if !tag.closes && has_no_size(&looks) {
                    unseen = Some((tag.name, 1));
                    continue;
                }
                let is_first = written.text.trim().is_empty() && !tag.closes;
                match tag.name.as_str() {
                    "br" => written.text.push('\n'),
                    "div" | "p" | "li" | "tr" | "h1" | "h2" | "h3" | "h4" | "hr" | "ul" | "ol" => {
                        new_line(&mut written.text);
                        if tag.name == "li" && !tag.closes {
                            written.text.push_str("• ");
                        }
                    }
                    "td" | "th" if tag.closes => written.text.push(' '),
                    "b" | "strong" if is_first => written.bold = true,
                    "i" | "em" if is_first => written.italic = true,
                    "u" if is_first => written.underline = true,
                    _ => {}
                }
                if !is_first {
                    continue;
                }
                for (name, value) in looks.split(';').filter_map(|part| part.split_once(':')) {
                    let value = value.trim();
                    match name.trim() {
                        "font-size" => written.size = number(value.trim_end_matches("px")).or(written.size),
                        "color" => written.colour = read_colour(value).or(written.colour),
                        "font-weight" => written.bold |= value == "bold" || value == "700",
                        _ => {}
                    }
                }
                if let Some(colour) = tag.attribute("color").and_then(|colour| read_colour(&colour)) {
                    written.colour = Some(colour);
                }
            }
        }
    }
    written.text = written.text.trim().to_owned();
    written
}

fn has_no_size(looks: &str) -> bool {
    let mut looks = looks.split(';').filter_map(|part| part.split_once(':'));
    looks.any(|(name, value)| name.trim() == "font-size" && number(value.trim().trim_end_matches("px")) == Some(0.))
}

fn picture(source: &str) -> Option<Picture> {
    let (kind, data) = source.strip_prefix("data:image/")?.split_once(',')?;
    let is_svg = kind.starts_with("svg");
    let engine = base64::engine::general_purpose::STANDARD;
    let bytes = match engine.decode(data.trim()) {
        Ok(bytes) => bytes,
        Err(_) if is_svg => percent(data.as_bytes()),
        Err(_) => return None,
    };
    Some(Picture { bytes, is_svg })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(cells: &str) -> String {
        format!(r#"<mxGraphModel><root><mxCell id="0"/><mxCell id="1" parent="0"/>{cells}</root></mxGraphModel>"#)
    }

    fn one(cells: &str) -> Sheet {
        read(&model(cells)).unwrap().remove(0)
    }

    const TWO: &str = r##"
        <mxCell id="a" value="&lt;b&gt;One&lt;/b&gt;&lt;br&gt;more" style="rounded=1;html=1;whiteSpace=wrap;fillColor=#dae8fc;strokeColor=#6c8ebf;" vertex="1" parent="1"><mxGeometry x="10" y="20" width="100" height="40" as="geometry"/></mxCell>
        <mxCell id="b" value="Two" style="ellipse;" vertex="1" parent="1"><mxGeometry x="210" y="20" width="100" height="40" as="geometry"/></mxCell>
        <mxCell id="e" value="to" style="edgeStyle=orthogonalEdgeStyle;" edge="1" parent="1" source="a" target="b"><mxGeometry relative="1" as="geometry"/></mxCell>"##;

    #[test]
    fn reads_shapes_and_the_line_between_them() {
        let sheet = one(TWO);
        let [a, b, line] = sheet.items.as_slice() else {
            panic!("{sheet:?}")
        };
        assert!(matches!(
            a.shape,
            Shape::Form {
                form: Form::Rounded,
                ..
            }
        ));
        assert_eq!((a.fill, a.stroke), (Some(0xdae8_fcff), Some(0x6c8e_bfff)));
        let label = a.label.as_ref().unwrap();
        assert_eq!(
            (label.text.as_str(), label.bold, label.wraps),
            ("One\nmore", true, true)
        );
        assert!(matches!(
            b.shape,
            Shape::Form {
                form: Form::Ellipse,
                ..
            }
        ));
        let Shape::Line { points, end, .. } = &line.shape else {
            panic!()
        };
        assert_eq!(*points, [P::new(110., 40.), P::new(210., 40.)]);
        assert_eq!(*end, Tip::Full);
        assert_eq!(line.label.as_ref().unwrap().place.x, 160.);
        assert_eq!((sheet.place.x, sheet.place.w), (10., 300.));
    }

    #[test]
    fn a_packed_sheet_is_the_same() {
        let source: String = model(TWO).bytes().map(|byte| format!("%{byte:02X}")).collect();
        let packed = miniz_oxide::deflate::compress_to_vec(source.as_bytes(), 6);
        let packed = base64::engine::general_purpose::STANDARD.encode(packed);
        let file = format!(r#"<mxfile><diagram name="Net">{packed}</diagram><diagram name="Empty"/></mxfile>"#);
        let sheets = read(&file).unwrap();
        assert_eq!((sheets[0].name.as_str(), sheets[0].items.len()), ("Net", 3));
        assert!(sheets[1].items.is_empty());
        assert!(read("<mxfile><diagram>bad</diagram></mxfile>").is_none());
    }

    #[test]
    fn what_is_in_a_group_moves_with_it() {
        let sheet = one(
            r#"<mxCell id="c" value="in" vertex="1" parent="g"><mxGeometry x="5" y="6" width="10" height="10" as="geometry"/></mxCell>
            <mxCell id="g" style="swimlane;startSize=30;" value="Lane" vertex="1" parent="1"><mxGeometry x="100" y="100" width="200" height="90" as="geometry"/></mxCell>
            <mxCell id="h" visible="0" vertex="1" parent="1"/>
            <mxCell id="x" vertex="1" parent="y"/><mxCell id="y" vertex="1" parent="x"/>"#,
        );
        // The group first, though the file has it later. Circles are left out.
        assert_eq!(sheet.items.len(), 2);
        assert_eq!(sheet.items[0].label.as_ref().unwrap().place.h, 30.);
        assert_eq!((sheet.items[1].place.x, sheet.items[1].place.y), (105., 106.));
    }

    #[test]
    fn a_name_in_the_element_around_counts() {
        let sheet = one(
            r#"<object id="o" label="Named" ip="1"><mxCell style="shape=mxgraph.cisco.servers.fileserver;verticalLabelPosition=bottom;verticalAlign=top;" vertex="1" parent="1"><mxGeometry width="20" height="30" as="geometry"/></mxCell></object>"#,
        );
        assert!(matches!(sheet.items[0].shape, Shape::Form { form: Form::Server, .. }));
        let label = sheet.items[0].label.as_ref().unwrap();
        assert_eq!(
            (label.text.as_str(), label.place.y, label.down),
            ("Named", 30., Down::Top)
        );
    }

    #[test]
    fn a_text_without_a_size_is_not_seen() {
        let text = |source| from_html(source).text;
        let left =
            r#"<div>A<span style="color: rgb(0,0,0); font-size: 0px;">%3Cmx<span>x</span>y</span></div><b>B</b>"#;
        assert_eq!(text(left), "A\nB");
        assert_eq!(text(r#"<font style="font-size: 10px;">C</font>"#), "C");
    }

    #[test]
    fn colours_and_pictures() {
        assert_eq!(read_colour("light-dark(#fff, #000)"), Some(WHITE));
        assert_eq!(read_colour("rgb(255, 0, 16)"), Some(0xff00_10ff));
        assert_eq!(read_colour("none"), None);
        assert_eq!(read_colour("#é"), None);
        assert!(picture("https://example.org/a.png").is_none());
        assert_eq!(picture("data:image/png,YWI=").unwrap().bytes, b"ab");
        assert_eq!(picture("data:image/svg+xml,%3Csvg/%3E").unwrap().bytes, b"<svg/>");
    }

    #[test]
    fn other_texts_are_no_diagram() {
        assert!(read("").is_none());
        assert!(read("<html/>").is_none());
        assert!(read("<mxfile><diagram>").is_none());
        assert_eq!(read("<mxGraphModel/>").unwrap().len(), 1);
    }
}
