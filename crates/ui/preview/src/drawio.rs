//! A draw.io file as shapes with their places. What they look like on the screen is in `diagram.rs`.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, Hash, RandomState};
use std::sync::Arc;

use base64::Engine as _;
use roxmltree::{Document as Xml, Node};

use crate::dusk;
use crate::html::{Tag, Token, tokens};
use crate::pack::{self, Stencils};
use crate::route::{self, End, P, Rect};
use crate::stencil::{Artist, Colours};

/// Bytes of one sheet, once it is unpacked.
const LARGEST: usize = 64 << 20;
/// Shapes of one sheet.
const MOST: usize = 50_000;
const FONT: f32 = 12.;

/// Red, green, blue and how opaque it is, as GPUI reads it.
pub type Colour = u32;
pub const BLACK: Colour = 0x0000_00ff;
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
    Hexagon(Size),
    Parallelogram(Size),
    Trapezoid(Size),
    Cylinder,
    Cloud,
    Person,
    Process,
    Document,
    Step(Size),
    Star,
    // With the pixels of what is cut, folded or thick.
    Card(f32),
    Note(f32),
    Cube(f32),
    Folder(f32, f32),
    ManualInput(f32),
    LoopLimit(f32),
    Corner(f32, f32),
    Tee(f32, f32),
    InternalStorage(f32, f32),
    // In parts of the shape.
    Arrow(f32, f32),
    DoubleArrow(f32, f32),
    OffPage(f32),
    Cross(f32),
    Display(f32),
    DataStorage(f32),
    Brace(f32),
    Callout {
        high: f32,
        from: f32,
        to: f32,
        wide: f32,
    },
    Tape,
    Delay,
    Or,
    Sum,
    /// The cable of a network, as a bar.
    Bus,
    /// Lines only on some of its sides: top, right, bottom, left.
    Sides([bool; 4]),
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
pub enum Size {
    Part(f32),
    Pixels(f32),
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
    pub lines: Vec<Line>,
    pub place: Rect,
    pub ground: Option<Colour>,
    pub wraps: bool,
    pub across: Across,
    pub down: Down,
    /// About what it covers. Only the screen knows how wide its letters are.
    pub reach: Rect,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: Arc<str>,
    /// Of its largest letters.
    pub size: f32,
    pub runs: Vec<Run>,
}

/// Bytes that look the same.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    pub length: usize,
    pub colour: Colour,
    pub ground: Option<Colour>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// Turned by quarters, which its place does not follow, and by degrees.
    Form {
        form: Form,
        quarters: u8,
        turned: f32,
    },
    /// By its number, and where it is drawn: a turned one, or its lines, may stand out.
    Picture {
        index: usize,
        place: Rect,
        stretches: bool,
    },
    Area(Vec<P>),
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
}

#[derive(Debug, Default)]
pub struct Diagram {
    pub sheets: Vec<Sheet>,
    /// Of all the sheets, each once.
    pub pictures: Vec<Picture>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub bytes: Cow<'static, [u8]>,
    pub is_svg: bool,
    /// In the colours of the program.
    pub dusk: Option<Vec<u8>>,
}

/// What the sheets of a file share while it is read.
struct Shelf {
    pictures: Vec<Picture>,
    /// By what they are made of. Where one is drawn is beside the corner of its item.
    known: HashMap<u64, Option<(usize, Rect)>>,
    hasher: RandomState,
    stencils: Stencils,
    /// The ground of the program.
    paper: Colour,
}

impl Shelf {
    fn add(&mut self, picture: Picture) -> usize {
        self.pictures.push(picture);
        self.pictures.len() - 1
    }

    /// The picture that a style names, and where it is drawn.
    fn find(&mut self, style: &Style, place: Rect) -> Option<(usize, Rect)> {
        let image = style.get("image").filter(|image| !image.is_empty());
        let shape = style.get("shape").unwrap_or_default();
        if image.is_none() && !shape.starts_with("mxgraph.") && !shape.starts_with("stencil(") {
            return None;
        }
        let key = match image {
            Some(image) => self.hasher.hash_one(image),
            None => {
                let mut names: Vec<_> = style.0.iter().filter(|(name, _)| !name.starts_with("font")).collect();
                names.sort_unstable();
                let mut hasher = self.hasher.build_hasher();
                (names, place.w.to_bits(), place.h.to_bits()).hash(&mut hasher);
                std::hash::Hasher::finish(&hasher)
            }
        };
        let own = Rect { x: 0., y: 0., ..place };
        let found = if let Some(found) = self.known.get(&key) {
            *found
        } else {
            let found = match image {
                Some(image) => picture(image).map(|picture| (self.add(picture), own)),
                None => self.draw(style, own),
            };
            self.known.insert(key, found);
            found
        };
        let (index, mut drawn) = found?;
        if image.is_some() {
            drawn = own;
        }
        drawn.x += place.x;
        drawn.y += place.y;
        Some((index, drawn))
    }

    fn draw(&mut self, style: &Style, place: Rect) -> Option<(usize, Rect)> {
        let artist = Artist::new(style, place, &mut self.stencils)?;
        let colours = Colours {
            fill: style.colour("fillColor", Some(WHITE)),
            stroke: style.colour("strokeColor", Some(BLACK)),
        };
        let drawn = artist.draw(colours);
        let dusk = artist.draw(dusk::stencil(colours, self.paper)).svg;
        let index = self.add(Picture {
            dusk: (dusk != drawn.svg).then(|| dusk.into_bytes()),
            bytes: drawn.svg.into_bytes().into(),
            is_svg: true,
        });
        Some((index, drawn.place))
    }
}

impl Label {
    fn measure(&mut self) {
        let wide = |line: &Line| line.text.chars().count() as f32 * line.size * 0.55;
        let mut w = self.lines.iter().map(wide).fold(0., f32::max);
        let h = self.lines.iter().map(|line| line.size * 1.2).sum();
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
        self.reach = if self.wraps { own.with(place) } else { own };
    }

    #[cfg(test)]
    fn text(&self) -> String {
        let lines: Vec<&str> = self.lines.iter().map(|line| &*line.text).collect();
        lines.join("\n")
    }
}

/// Slow: for a background thread. `None`: this is no diagram. `paper`: the ground of the program.
pub fn read(text: &str, paper: Colour) -> Option<Diagram> {
    let mut shelf = Shelf {
        pictures: Vec::new(),
        known: HashMap::new(),
        hasher: RandomState::new(),
        stencils: Stencils::default(),
        paper,
    };
    let sheets = read_sheets(text, &mut shelf)?;
    Some(Diagram {
        sheets,
        pictures: shelf.pictures,
    })
}

fn read_sheets(text: &str, shelf: &mut Shelf) -> Option<Vec<Sheet>> {
    let xml = Xml::parse(text.trim_start_matches('\u{feff}')).ok()?;
    let root = xml.root_element();
    match root.tag_name().name() {
        "mxGraphModel" => Some(vec![sheet(String::new(), root, shelf)]),
        "mxfile" => root
            .children()
            .filter(|node| node.has_tag_name("diagram"))
            .map(|node| {
                let name = node.attribute("name").unwrap_or_default().to_owned();
                if let Some(model) = node.children().find(|node| node.has_tag_name("mxGraphModel")) {
                    return Some(sheet(name, model, shelf));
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
                Some(sheet(name, xml.root_element(), shelf))
            })
            .collect(),
        _ => None,
    }
}

/// Older files: percent signs, packed, as letters.
pub fn unpack(packed: &str) -> Option<String> {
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

pub struct Style<'a>(HashMap<&'a str, &'a str>);

/// Styles that a file names without what they are. Its own values win.
const NAMED: [(&str, &[(&str, &str)]); 9] = [
    ("text", TEXT),
    ("edgeLabel", TEXT),
    ("group", &[("verticalAlign", "top")]),
    ("swimlane", &[("shape", "swimlane"), ("fontStyle", "1")]),
    ("ellipse", &[("shape", "ellipse"), ("perimeter", "ellipsePerimeter")]),
    ("rhombus", &[("shape", "rhombus"), ("perimeter", "rhombusPerimeter")]),
    ("triangle", &[("shape", "triangle")]),
    (
        "line",
        &[("shape", "line"), ("strokeWidth", "4"), ("verticalAlign", "top")],
    ),
    (
        "image",
        &[
            ("shape", "image"),
            ("labelBackgroundColor", "default"),
            ("verticalAlign", "top"),
            ("verticalLabelPosition", "bottom"),
        ],
    ),
];
const TEXT: &[(&str, &str)] = &[("align", "left"), ("verticalAlign", "top")];

impl<'a> Style<'a> {
    fn new(style: &'a str) -> Self {
        let parts = style.split(';').map(str::trim).filter(|part| !part.is_empty());
        // A name alone is a style of draw.io, which says the shape.
        let mut style: HashMap<_, _> = parts.map(|part| part.split_once('=').unwrap_or((part, ""))).collect();
        for (name, values) in NAMED {
            if style.get(name) == Some(&"") {
                for (name, value) in values {
                    style.entry(name).or_insert(value);
                }
            }
        }
        Self(style)
    }

    pub fn get(&self, name: &str) -> Option<&'a str> {
        self.0.get(name).copied()
    }

    fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    pub fn is(&self, name: &str) -> bool {
        self.get(name) == Some("1")
    }

    pub fn number(&self, name: &str) -> Option<f32> {
        number(self.get(name)?)
    }

    pub fn colour(&self, name: &str, usual: Option<Colour>) -> Option<Colour> {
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

pub fn read_colour(text: &str) -> Option<Colour> {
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

fn sheet(name: String, model: Node, shelf: &mut Shelf) -> Sheet {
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
                        form: perimeter(&other.style),
                        fixed: fixed(&cell.style, side, *place, perimeter(&other.style)),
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
            vertex(cell, place, edge.is_some(), shelf)
        } else {
            continue;
        };
        let mut around = item.place;
        if let Some(label) = &item.label {
            around = around.with(label.reach);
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

/// What the lines to a shape stop at.
fn perimeter(style: &Style) -> Form {
    match style.get("perimeter") {
        Some("ellipsePerimeter") => Form::Ellipse,
        Some("rhombusPerimeter") => Form::Rhombus,
        Some("backbonePerimeter") => Form::Bus,
        _ => Form::Box,
    }
}

fn fixed(style: &Style, side: &str, place: Rect, form: Form) -> Option<(P, P)> {
    let of = |name: &str| style.number(&format!("{side}{name}"));
    let mut part = P::new(of("X")?, of("Y")?);
    if of("Perimeter") != Some(0.) && place.w > 0. && place.h > 0. {
        // On the way from the middle to that point.
        let on = route::edge(
            form,
            place,
            P::new(place.x + place.w * part.x, place.y + place.h * part.y),
        );
        part = P::new((on.x - place.x) / place.w, (on.y - place.y) / place.h);
    }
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
    let of = |name: &str, usual: f32| style.number(name).unwrap_or(usual);
    let size = |part: f32| match style.is("fixedSize") {
        true => Size::Pixels(of("size", 20.)),
        false => Size::Part(of("size", part)),
    };
    if shape == "partialRectangle" || shape == "tableRow" {
        let sides = ["top", "right", "bottom", "left"];
        return Form::Sides(sides.map(|side| match shape {
            "tableRow" => style.is(side),
            _ => style.get(side) != Some("0"),
        }));
    }
    for name in ["text", "group", "edgeLabel"] {
        if named(name) {
            return Form::None;
        }
    }
    match shape {
        "" => {}
        "doubleEllipse" => return Form::DoubleEllipse,
        "rhombus" => return Form::Rhombus,
        "triangle" => return Form::Triangle,
        "hexagon" => return Form::Hexagon(size(0.25)),
        "parallelogram" => return Form::Parallelogram(size(0.2)),
        "trapezoid" => return Form::Trapezoid(size(0.2)),
        "cylinder" | "cylinder2" | "cylinder3" | "datastore" => return Form::Cylinder,
        "cloud" => return Form::Cloud,
        "actor" | "umlActor" => return Form::Person,
        "process" => return Form::Process,
        "document" => return Form::Document,
        "note" | "note2" => return Form::Note(of("size", 30.)),
        "card" => return Form::Card(of("size", 30.)),
        "cube" | "isoCube" | "isoCube2" => return Form::Cube(of("size", 20.)),
        "folder" => return Form::Folder(of("tabWidth", 60.), of("tabHeight", 20.)),
        "step" => return Form::Step(size(0.2)),
        "singleArrow" => return Form::Arrow(of("arrowWidth", 0.3), of("arrowSize", 0.2)),
        "doubleArrow" => return Form::DoubleArrow(of("arrowWidth", 0.3), of("arrowSize", 0.2)),
        "manualInput" => return Form::ManualInput(of("size", 30.)),
        "loopLimit" => return Form::LoopLimit(of("size", 20.)),
        "corner" => return Form::Corner(of("dx", 20.), of("dy", 20.)),
        "tee" => return Form::Tee(of("dx", 20.), of("dy", 20.)),
        "internalStorage" => return Form::InternalStorage(of("dx", 20.), of("dy", 20.)),
        "offPageConnector" => return Form::OffPage(of("size", 0.375)),
        "cross" => return Form::Cross(of("size", 0.2)),
        "display" => return Form::Display(of("size", 0.25)),
        "dataStorage" => return Form::DataStorage(of("size", 0.1)),
        "curlyBracket" => return Form::Brace(of("size", 0.5)),
        "tape" => return Form::Tape,
        "delay" => return Form::Delay,
        "orEllipse" => return Form::Or,
        "sumEllipse" => return Form::Sum,
        "mxgraph.networks.bus" => return Form::Bus,
        "callout" => {
            return Form::Callout {
                high: of("size", 30.),
                from: of("position", 0.5),
                to: of("position2", 0.5),
                wide: of("base", 20.),
            };
        }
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
        ("hexagon", Form::Hexagon(size(0.25))),
    ] {
        if named(name) {
            return form;
        }
    }
    if style.is("rounded") { Form::Rounded } else { Form::Box }
}

fn vertex(cell: &Cell, place: Rect, is_on_line: bool, shelf: &mut Shelf) -> Item {
    let style = &cell.style;
    let form = form(style);
    let is_bare = form == Form::None;
    let usual = |colour| (!is_bare).then_some(colour);
    let picture = if form == Form::Bus {
        None
    } else {
        shelf.find(style, place)
    };
    let (mut fill, mut stroke) = (
        with_opacity(style.colour("fillColor", usual(WHITE)), style, "fillOpacity"),
        with_opacity(style.colour("strokeColor", usual(BLACK)), style, "strokeOpacity"),
    );
    let mut dashed = style.is("dashed");
    let shape = match picture {
        Some((index, place)) => {
            fill = style.colour("imageBackground", None);
            stroke = style.colour("imageBorder", None);
            Shape::Picture {
                index,
                place,
                stretches: style.get("imageAspect") == Some("0"),
            }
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
    // A picture that is elsewhere is not fetched: its server would know that the file is open.
    if style.get("shape") == Some("image") && picture.is_none() {
        fill = None;
        dashed = true;
        stroke = Some(0x9999_99ff);
    }
    let mut item = Item {
        shape,
        place,
        fill,
        stroke,
        width: style.number("strokeWidth").unwrap_or(1.).clamp(0., 100.),
        dashed,
        label: label(cell, place, is_on_line),
        is_over: is_on_line,
    };
    if let (Form::Lane(head), Some(label)) = (form, &mut item.label) {
        if style.get("horizontal") == Some("0") {
            label.place.w = head.min(place.w);
        } else {
            label.place.h = head.min(place.h);
        }
        label.measure();
    }
    item
}

/// The flash of a radio link, as draw.io draws it.
fn flash(from: P, to: P) -> Vec<P> {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let at = |along: f32, beside: f32| P::new(from.x + dx * along - dy * beside, from.y + dy * along + dx * beside);
    let (far, near) = (0.09, 0.03);
    vec![
        at(0.05, 0.),
        at(0.5 + far, -far),
        at(0.5 + near, near),
        at(0.95, 0.),
        at(0.5 - far, far),
        at(0.5 - near, -near),
    ]
}

/// A wide arrow, with its body and its head in pixels.
fn wide_arrow(from: P, to: P, style: &Style) -> Vec<P> {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let length = dx.hypot(dy).max(0.001);
    let half = style.number("width").unwrap_or(10.) / 2.;
    let wing = half + style.number("endWidth").unwrap_or(20.) / 2.;
    let head = (style.number("endSize").unwrap_or(6.) * 3.).min(length);
    let at = |along: f32, beside: f32| {
        P::new(
            from.x + (dx * along - dy * beside) / length,
            from.y + (dy * along + dx * beside) / length,
        )
    };
    let neck = length - head;
    vec![
        at(0., -half),
        at(neck, -half),
        at(neck, -wing),
        at(length, 0.),
        at(neck, wing),
        at(neck, half),
        at(0., half),
    ]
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
    let area = match (style.get("shape"), points.as_slice()) {
        (Some("mxgraph.networks.comm_link_edge"), [first, .., last]) => Some(flash(*first, *last)),
        (Some("flexArrow" | "arrow"), [first, last]) => Some(wide_arrow(*first, *last, style)),
        _ => None,
    };
    Item {
        place: area.as_deref().map_or(place, Rect::around),
        fill: with_opacity(style.colour("fillColor", Some(WHITE)), style, "fillOpacity").filter(|_| area.is_some()),
        stroke: with_opacity(style.colour("strokeColor", Some(BLACK)), style, "strokeOpacity"),
        width: style.number("strokeWidth").unwrap_or(1.).clamp(0., 100.),
        dashed: style.is("dashed"),
        label: label(cell, middle, true),
        is_over: true,
        shape: match area {
            Some(points) => Shape::Area(points),
            None => Shape::Line {
                points,
                curved: style.is("curved"),
                rounded: style.get("rounded") != Some("0"),
                start: tip("startArrow", "startFill", Tip::None),
                end: tip("endArrow", "endFill", Tip::Full),
            },
        },
    }
}

fn label(cell: &Cell, mut place: Rect, is_on_line: bool) -> Option<Label> {
    let style = &cell.style;
    if style.is("noLabel") {
        return None;
    }
    let marks = style.number("fontStyle").unwrap_or_default() as u32;
    let size = style
        .number("fontSize")
        .unwrap_or(if is_on_line { FONT - 1. } else { FONT })
        .clamp(1., 400.);
    let colour = style.colour("fontColor", Some(BLACK)).unwrap_or(BLACK);
    let written = if style.is("html") {
        from_html(cell.value, size)
    } else {
        let lines = cell.value.trim().lines();
        lines.map(|line| vec![(line.to_owned(), Look::default())]).collect()
    };
    if written.iter().flatten().all(|(text, _)| text.trim().is_empty()) {
        return None;
    }
    let lines = written.into_iter().map(|pieces| {
        let sizes = pieces.iter().filter(|(text, _)| !text.trim().is_empty());
        let largest = sizes.map(|(_, look)| look.size.unwrap_or(size)).fold(0., f32::max);
        let run = |(text, look): &(String, Look)| Run {
            length: text.len(),
            colour: look.colour.unwrap_or(colour),
            ground: look.ground,
            bold: look.bold || marks & 1 != 0,
            italic: look.italic || marks & 2 != 0,
            underline: look.underline || marks & 4 != 0,
        };
        Line {
            size: if largest > 0. { largest } else { size }.clamp(1., 400.),
            runs: pieces.iter().map(run).collect(),
            text: pieces.iter().map(|(text, _)| text.as_str()).collect::<String>().into(),
        }
    });
    let lines = lines.collect();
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
    let space = |side| style.number(side).unwrap_or_default().clamp(-1e4, 1e4);
    let (left, top) = (space("spacingLeft"), space("spacingTop"));
    place.x += left;
    place.y += top;
    place.w = (place.w - left - space("spacingRight")).max(0.);
    place.h = (place.h - top - space("spacingBottom")).max(0.);
    let mut label = Label {
        lines,
        place,
        ground: match style.get("labelBackgroundColor") {
            Some("default") => Some(WHITE),
            _ => style.colour("labelBackgroundColor", is_on_line.then_some(WHITE)),
        },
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
        reach: Rect::default(),
    };
    label.measure();
    Some(label)
}

/// What the tags around a text say about it. `None`: as the style of the shape says.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Look {
    size: Option<f32>,
    colour: Option<Colour>,
    ground: Option<Colour>,
    bold: bool,
    italic: bool,
    underline: bool,
}

impl Look {
    /// `usual`: how large the letters are without any tag.
    fn with(mut self, tag: &Tag, looks: &str, usual: f32) -> Self {
        match tag.name.as_str() {
            "b" | "strong" | "th" => self.bold = true,
            "i" | "em" => self.italic = true,
            "u" => self.underline = true,
            "h1" | "h2" | "h3" | "h4" => {
                self.bold = true;
                let larger = match tag.name.as_str() {
                    "h1" => 2.,
                    "h2" => 1.5,
                    "h3" => 1.17,
                    _ => 1.,
                };
                self.size = Some(usual * larger);
            }
            "font" => {
                let size = tag.attribute("size").and_then(|size| size.parse::<usize>().ok());
                let sizes = [10., 13., 16., 18., 24., 32., 48.];
                self.size = size.map(|size| sizes[size.clamp(1, 7) - 1]).or(self.size);
                let colour = tag.attribute("color").and_then(|colour| read_colour(&colour));
                self.colour = colour.or(self.colour);
            }
            _ => {}
        }
        for (name, value) in looks.split(';').filter_map(|part| part.split_once(':')) {
            let value = value.trim();
            match name.trim() {
                "font-size" => self.size = length(value, self.size.unwrap_or(usual)).or(self.size),
                "color" => self.colour = read_colour(value).or(self.colour),
                "background-color" | "background" => self.ground = read_colour(value),
                "font-weight" => self.bold = matches!(value, "bold" | "bolder" | "600" | "700" | "800" | "900"),
                "font-style" => self.italic = value == "italic",
                "text-decoration" => self.underline |= value.contains("underline"),
                _ => {}
            }
        }
        self
    }
}

/// In pixels.
fn length(text: &str, around: f32) -> Option<f32> {
    for (unit, pixels) in [("px", 1.), ("pt", 4. / 3.), ("em", around), ("%", around / 100.)] {
        if let Some(value) = text.strip_suffix(unit) {
            return Some(number(value)? * pixels);
        }
    }
    number(text)
}

/// Lines of pieces that look the same.
fn from_html(source: &str, usual: f32) -> Vec<Vec<(String, Look)>> {
    let mut lines: Vec<Vec<(String, Look)>> = vec![Vec::new()];
    // The tags that are open, and how their text looks.
    let mut open: Vec<(String, Look)> = Vec::new();
    // Of the tag whose text has no size, and how many of its name are open. A paste of draw.io leaves such texts.
    let mut unseen: Option<(String, usize)> = None;
    let is_blank = |line: &Vec<(String, Look)>| line.iter().all(|(text, _)| text.trim().is_empty());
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
        let look = open.last().map(|(_, look)| *look).unwrap_or_default();
        let line = lines.last_mut().expect("one from the start");
        let mut add = |text: &str| match line.last_mut() {
            Some((last, own)) if *own == look => last.push_str(text),
            _ => line.push((text.to_owned(), look)),
        };
        match token {
            Token::Text(text) => {
                let mut plain = String::with_capacity(text.len());
                for letter in text.chars() {
                    let is_space = letter.is_ascii_whitespace();
                    if !(is_space && plain.ends_with(' ')) {
                        plain.push(if is_space { ' ' } else { letter });
                    }
                }
                if !plain.is_empty() {
                    add(&plain);
                }
            }
            Token::Tag(tag) => {
                let looks = tag.attribute("style").unwrap_or_default();
                if !tag.closes && has_no_size(&looks) {
                    unseen = Some((tag.name, 1));
                    continue;
                }
                match tag.name.as_str() {
                    "br" => {
                        lines.push(Vec::new());
                        continue;
                    }
                    "hr" | "img" => continue,
                    "div" | "p" | "li" | "tr" | "h1" | "h2" | "h3" | "h4" | "ul" | "ol" => {
                        if !is_blank(line) {
                            lines.push(Vec::new());
                        }
                        if tag.name == "li" && !tag.closes {
                            lines.last_mut().expect("as above").push(("• ".into(), look));
                        }
                    }
                    "td" | "th" if tag.closes => add(" "),
                    _ => {}
                }
                if !tag.closes {
                    let look = look.with(&tag, &looks, usual);
                    open.push((tag.name, look));
                } else if let Some(at) = open.iter().rposition(|(name, _)| *name == tag.name) {
                    open.truncate(at);
                }
            }
        }
    }
    let is_empty = is_blank;
    while lines.last().is_some_and(is_empty) {
        lines.pop();
    }
    let first = lines.iter().position(|line| !is_empty(line)).unwrap_or_default();
    lines.drain(..first);
    for line in &mut lines {
        if let Some((text, _)) = line.first_mut() {
            *text = text.trim_start_matches(' ').to_owned();
        }
        if let Some((text, _)) = line.last_mut() {
            text.truncate(text.trim_end_matches(' ').len());
        }
    }
    lines
}

fn has_no_size(looks: &str) -> bool {
    let mut looks = looks.split(';').filter_map(|part| part.split_once(':'));
    looks.any(|(name, value)| name.trim() == "font-size" && number(value.trim().trim_end_matches("px")) == Some(0.))
}

/// In the file, or one of the library of draw.io.
fn picture(source: &str) -> Option<Picture> {
    if source.contains("img/") && !source.contains(':') {
        return Some(Picture {
            bytes: pack::picture(source)?,
            is_svg: source.ends_with(".svg"),
            dusk: None,
        });
    }
    let (kind, data) = source.strip_prefix("data:image/")?.split_once(',')?;
    let is_svg = kind.starts_with("svg");
    let engine = base64::engine::general_purpose::STANDARD;
    let bytes = match engine.decode(data.trim()) {
        Ok(bytes) => bytes,
        Err(_) if is_svg => percent(data.as_bytes()),
        Err(_) => return None,
    };
    Some(Picture {
        bytes: bytes.into(),
        is_svg,
        dusk: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(cells: &str) -> String {
        format!(r#"<mxGraphModel><root><mxCell id="0"/><mxCell id="1" parent="0"/>{cells}</root></mxGraphModel>"#)
    }

    fn one(cells: &str) -> Sheet {
        read(&model(cells), BLACK).unwrap().sheets.remove(0)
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
            (label.text().as_str(), label.lines[0].runs[0].bold, label.wraps),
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
        let sheets = read(&file, BLACK).unwrap().sheets;
        assert_eq!((sheets[0].name.as_str(), sheets[0].items.len()), ("Net", 3));
        assert!(sheets[1].items.is_empty());
        assert!(read("<mxfile><diagram>bad</diagram></mxfile>", BLACK).is_none());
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
        assert!(matches!(sheet.items[0].shape, Shape::Picture { .. }));
        let label = sheet.items[0].label.as_ref().unwrap();
        assert_eq!(
            (label.text().as_str(), label.place.y, label.down),
            ("Named", 30., Down::Top)
        );
    }

    #[test]
    fn a_text_without_a_size_is_not_seen() {
        let text = |source| {
            let lines = from_html(source, 12.);
            let lines: Vec<String> = lines
                .iter()
                .map(|line| line.iter().map(|(text, _)| text.as_str()).collect())
                .collect();
            lines.join("\n")
        };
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
        assert_eq!(picture("data:image/png,YWI=").unwrap().bytes[..], b"ab"[..]);
        assert_eq!(
            picture("data:image/svg+xml,%3Csvg/%3E").unwrap().bytes[..],
            b"<svg/>"[..]
        );
    }

    #[test]
    fn other_texts_are_no_diagram() {
        assert!(read("", BLACK).is_none());
        assert!(read("<html/>", BLACK).is_none());
        assert!(read("<mxfile><diagram>", BLACK).is_none());
        assert_eq!(read("<mxGraphModel/>", BLACK).unwrap().sheets.len(), 1);
    }
}
