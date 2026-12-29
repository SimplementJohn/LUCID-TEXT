//! The styles of a document, its colours and fonts, and the numbers of its lists.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use roxmltree::Node;

use super::model::{
    Align, Colour, Dash, Edge, Edges, Format, Leading, Look, Marker, Numbers, POINT, Stop, Suffix, Tab, Underline,
    Vertical, numbers, numeral,
};
use super::xml::{attr, child, child_val, elements, flag, is_on, name, number, twips, val};
use crate::dusk;

/// Styles that are based on others that are based on others.
const LONGEST_CHAIN: usize = 40;
pub const LEVELS: usize = 9;

#[derive(Default)]
pub struct Theme {
    colours: HashMap<String, Colour>,
    major: [Option<Arc<str>>; 3],
    minor: [Option<Arc<str>>; 3],
}

pub fn hex(value: &str) -> Option<Colour> {
    let value = value.trim_start_matches('#');
    (value.len() == 6)
        .then(|| u32::from_str_radix(value, 16).ok())
        .flatten()
        .map(|colour| (colour << 8) | 0xff)
}

pub fn highlight(name: &str) -> Option<Colour> {
    Some(match name {
        "black" => 0x0000_00ff,
        "blue" => 0x0000_ffff,
        "cyan" => 0x00ff_ffff,
        "green" => 0x00ff_00ff,
        "magenta" => 0xff00_ffff,
        "red" => 0xff00_00ff,
        "yellow" => 0xffff_00ff,
        "white" => 0xffff_ffff,
        "darkBlue" => 0x0000_80ff,
        "darkCyan" => 0x0080_80ff,
        "darkGreen" => 0x0080_00ff,
        "darkMagenta" => 0x8000_80ff,
        "darkRed" => 0x8000_00ff,
        "darkYellow" => 0x8080_00ff,
        "darkGray" => 0x8080_80ff,
        "lightGray" => 0xc0c0_c0ff,
        _ => return None,
    })
}

/// `share` of the first one over the other.
pub fn mixed(over: Colour, under: Colour, share: f32) -> Colour {
    let part = |shift: u32| {
        let of = |colour: Colour| ((colour >> shift) & 0xff) as f32;
        ((of(over) * share + of(under) * (1. - share)).round() as u32) << shift
    };
    part(24) | part(16) | part(8) | 0xff
}

impl Theme {
    pub fn new(root: Option<Node>) -> Self {
        let mut theme = Self::default();
        let Some(parts) = root.and_then(|root| child(root, "themeElements")) else {
            return theme;
        };
        for colour in child(parts, "clrScheme").into_iter().flat_map(elements) {
            let value = elements(colour)
                .next()
                .and_then(|value| attr(value, "lastClr").or_else(|| val(value)).and_then(hex));
            if let Some(value) = value {
                theme.colours.insert(name(colour).to_owned(), value);
            }
        }
        if let Some(fonts) = child(parts, "fontScheme") {
            let of = |list: &str| {
                ["latin", "ea", "cs"].map(|kind| {
                    let font = child(child(fonts, list)?, kind)?;
                    attr(font, "typeface").filter(|name| !name.is_empty()).map(Arc::from)
                })
            };
            theme.major = of("majorFont");
            theme.minor = of("minorFont");
        }
        theme
    }

    pub fn colour(&self, name: &str) -> Option<Colour> {
        let name = match name {
            "text1" | "dark1" | "tx1" => "dk1",
            "text2" | "dark2" | "tx2" => "dk2",
            "background1" | "light1" | "bg1" => "lt1",
            "background2" | "light2" | "bg2" => "lt2",
            "hyperlink" => "hlink",
            "followedHyperlink" => "folHlink",
            name => name,
        };
        let usual = || match name {
            "dk1" => Some(0x0000_00ff),
            "lt1" => Some(0xffff_ffff),
            _ => None,
        };
        self.colours.get(name).copied().or_else(usual)
    }

    fn font(&self, name: &str) -> Option<Arc<str>> {
        let fonts = if name.starts_with("major") {
            &self.major
        } else {
            &self.minor
        };
        let index = if name.ends_with("EastAsia") {
            1
        } else if name.ends_with("Bidi") {
            2
        } else {
            0
        };
        fonts[index].clone().or_else(|| fonts[0].clone())
    }

    /// Of `w:color`, or of the fill of a ground. `Some(None)`: whatever can be read.
    fn named(&self, node: Node, value: &str, theme: &str, tint: &str, shade: &str) -> Option<Option<Colour>> {
        if let Some(colour) = attr(node, theme).and_then(|name| self.colour(name)) {
            let share = |name| {
                attr(node, name)
                    .and_then(|share| u8::from_str_radix(share, 16).ok())
                    .map(|share| f32::from(share) / 255.)
            };
            let (h, s, mut l) = dusk::hsl(colour);
            if let Some(tint) = share(tint) {
                l = l * tint + (1. - tint);
            }
            if let Some(shade) = share(shade) {
                l *= shade;
            }
            return Some(Some(dusk::colour((h, s, l), colour)));
        }
        attr(node, value).map(hex)
    }

    pub fn text_colour(&self, node: Node) -> Option<Option<Colour>> {
        self.named(node, "val", "themeColor", "themeTint", "themeShade")
    }

    fn line_colour(&self, node: Node) -> Option<Colour> {
        self.named(node, "color", "themeColor", "themeTint", "themeShade")
            .flatten()
    }

    /// Of `w:shd`. `None`: nothing behind it.
    pub fn ground(&self, node: Node) -> Option<Colour> {
        let fill = self.named(node, "fill", "themeFill", "themeFillTint", "themeFillShade");
        let fill = fill.flatten();
        let share = match val(node) {
            Some("solid") => 1.,
            Some(kind) if let Some(percent) = kind.strip_prefix("pct") => percent.parse::<f32>().unwrap_or(0.) / 100.,
            // Stripes, from a little away.
            Some(kind) if kind.contains("tripe") || kind.contains("ross") => 0.3,
            _ => return fill,
        };
        let over = self.line_colour(node).unwrap_or(0xff);
        Some(mixed(over, fill.unwrap_or(0xffff_ffff), share.clamp(0., 1.)))
    }

    /// Of a drawing: the parent of `srgbClr`, `schemeClr` and the others. `own`: what `phClr` stands for.
    pub fn drawn(&self, parent: Node, own: Option<Colour>) -> Option<Colour> {
        let node = elements(parent).find(|node| name(*node).ends_with("Clr"))?;
        let value = val(node).unwrap_or_default();
        let colour = match name(node) {
            "srgbClr" => hex(value)?,
            "sysClr" => attr(node, "lastClr").and_then(hex)?,
            "schemeClr" if value == "phClr" => own?,
            "schemeClr" => self.colour(value)?,
            "prstClr" => match value {
                "gray" | "grey" => 0x8080_80ff,
                "orange" => 0xffa5_00ff,
                value => highlight(value).unwrap_or(0xff),
            },
            _ => return None,
        };
        let (mut h, mut s, mut l) = dusk::hsl(colour);
        let mut alpha = 1.;
        for change in elements(node) {
            let share = val(change).and_then(|share| share.parse::<f32>().ok()).unwrap_or(0.) / 100_000.;
            match name(change) {
                "lumMod" => l *= share,
                "lumOff" => l += share,
                "satMod" => s *= share,
                "satOff" => s += share,
                "hueOff" => h += share / 216.,
                "tint" => l = l * share + (1. - share),
                "shade" => l *= share,
                "alpha" => alpha = share,
                _ => {}
            }
        }
        let shown = dusk::colour((h.rem_euclid(1.), s.clamp(0., 1.), l.clamp(0., 1.)), colour);
        Some((shown & !0xff) | (alpha.clamp(0., 1.) * 255.).round() as u32)
    }
}

pub fn edge(theme: &Theme, node: Node) -> Edge {
    let kind = val(node).unwrap_or("single");
    // Eighths of a point.
    let width = number::<f32>(node, "sz").unwrap_or(4.).clamp(0., 96.) / 8. * POINT;
    let is_there = !matches!(kind, "nil" | "none");
    Edge {
        width: match kind {
            _ if !is_there => 0.,
            // Two lines and the space between them.
            "double" | "triple" => width.max(0.66) * 3.,
            _ => width.max(0.66),
        },
        dash: match kind {
            "dotted" => Dash::Dotted,
            "dashed" | "dashSmallGap" | "dotDash" | "dotDotDash" => Dash::Dashed,
            "double" | "triple" => Dash::Double,
            _ => Dash::Solid,
        },
        colour: theme.line_colour(node),
        space: number::<f32>(node, "space").unwrap_or(0.).clamp(0., 31.) * POINT,
    }
}

/// What `node` says goes over what is there.
pub fn add_edges(theme: &Theme, edges: &mut Edges, node: Node) {
    for side in elements(node) {
        let place = match name(side) {
            "top" => &mut edges.top,
            "left" | "start" => &mut edges.left,
            "bottom" => &mut edges.bottom,
            "right" | "end" => &mut edges.right,
            "insideH" | "between" => &mut edges.across,
            "insideV" => &mut edges.down,
            _ => continue,
        };
        *place = Some(edge(theme, side));
    }
}

/// A list, and the level in it.
pub type InList = Option<(String, usize)>;

/// What a paragraph begins with, before what is said about it alone.
#[derive(Clone, Default)]
pub struct Base {
    pub format: Format,
    pub look: Look,
    pub list: InList,
}

/// What a table says about one of its cells: the styles, those that win last.
#[derive(Default)]
pub struct CellStyle<'a, 'i> {
    pub key: u32,
    pub nodes: Vec<Node<'a, 'i>>,
}

struct Level<'a, 'i> {
    start: usize,
    numbers: Numbers,
    text: &'a str,
    suffix: Suffix,
    align: Align,
    /// The level whose numbers begin this one again. 0: none.
    restart: Option<usize>,
    /// The numbers of the levels above are plain ones.
    is_legal: bool,
    style: Option<&'a str>,
    node: Node<'a, 'i>,
}

struct List<'a, 'i> {
    levels: Vec<Option<Level<'a, 'i>>>,
    /// The style that has the levels, in place of this.
    link: Option<&'a str>,
}

struct Num<'a, 'i> {
    list: &'a str,
    starts: HashMap<usize, usize>,
    levels: HashMap<usize, Level<'a, 'i>>,
}

#[derive(Default)]
pub struct Styles<'a, 'i> {
    pub theme: Theme,
    styles: HashMap<&'a str, Node<'a, 'i>>,
    usual_paragraph: Option<&'a str>,
    pub usual_table: Option<&'a str>,
    look: Look,
    format: Format,
    lists: HashMap<&'a str, List<'a, 'i>>,
    nums: HashMap<&'a str, Num<'a, 'i>>,
    counts: HashMap<String, [Option<usize>; LEVELS]>,
    begun: Vec<String>,
    bases: HashMap<(String, u32), Rc<Base>>,
}

fn level<'a, 'i>(node: Node<'a, 'i>) -> Option<(usize, Level<'a, 'i>)> {
    let index = number::<usize>(node, "ilvl").filter(|index| *index < LEVELS)?;
    let level = Level {
        start: child(node, "start").and_then(|start| number(start, "val")).unwrap_or(0),
        numbers: child_val(node, "numFmt").map_or(Numbers::Decimal, numbers),
        text: child_val(node, "lvlText").unwrap_or_default(),
        suffix: match child_val(node, "suff") {
            Some("space") => Suffix::Space,
            Some("nothing") => Suffix::Nothing,
            _ => Suffix::Tab,
        },
        align: match child_val(node, "lvlJc") {
            Some("right" | "end") => Align::Right,
            Some("center") => Align::Center,
            _ => Align::Left,
        },
        restart: child(node, "lvlRestart").and_then(|restart| number(restart, "val")),
        is_legal: child(node, "isLgl").is_some_and(flag),
        style: child_val(node, "pStyle"),
        node,
    };
    Some((index, level))
}

fn list<'a, 'i>(node: Node<'a, 'i>) -> List<'a, 'i> {
    let mut levels: Vec<Option<Level>> = (0..LEVELS).map(|_| None).collect();
    for (index, one) in elements(node).filter(|node| name(*node) == "lvl").filter_map(level) {
        levels[index] = Some(one);
    }
    List {
        levels,
        link: child_val(node, "numStyleLink"),
    }
}

fn num<'a, 'i>(node: Node<'a, 'i>) -> Option<Num<'a, 'i>> {
    let mut num = Num {
        list: child_val(node, "abstractNumId")?,
        starts: HashMap::new(),
        levels: HashMap::new(),
    };
    for change in elements(node).filter(|node| name(*node) == "lvlOverride") {
        let index = number::<usize>(change, "ilvl").unwrap_or(0);
        if let Some(start) = child(change, "startOverride").and_then(|start| number(start, "val")) {
            num.starts.insert(index, start);
        }
        if let Some((index, level)) = child(change, "lvl").and_then(level) {
            num.levels.insert(index, level);
        }
    }
    Some(num)
}

impl<'a, 'i> Styles<'a, 'i> {
    pub fn new(theme: Theme, styles: Option<Node<'a, 'i>>, numbering: Option<Node<'a, 'i>>) -> Self {
        let mut all = Self {
            theme,
            ..Self::default()
        };
        for style in styles.into_iter().flat_map(elements) {
            match name(style) {
                "style" => {
                    let Some(id) = attr(style, "styleId") else { continue };
                    let is_usual = attr(style, "default").is_some_and(is_on);
                    match attr(style, "type") {
                        Some("paragraph") if is_usual => all.usual_paragraph = Some(id),
                        Some("table") if is_usual => all.usual_table = Some(id),
                        _ => {}
                    }
                    all.styles.insert(id, style);
                }
                "docDefaults" => {
                    let of = |outer, inner| child(child(style, outer)?, inner);
                    if let Some(node) = of("rPrDefault", "rPr") {
                        let mut look = all.look.clone();
                        all.add_look(&mut look, node);
                        all.look = look;
                    }
                    if let Some(node) = of("pPrDefault", "pPr") {
                        let mut format = all.format.clone();
                        all.add_format(&mut format, &mut None, node, None);
                        all.format = format;
                    }
                }
                _ => {}
            }
        }
        for node in numbering.into_iter().flat_map(elements) {
            match name(node) {
                "abstractNum" => {
                    if let Some(id) = attr(node, "abstractNumId") {
                        all.lists.insert(id, list(node));
                    }
                }
                "num" => {
                    if let (Some(id), Some(num)) = (attr(node, "numId"), num(node)) {
                        all.nums.insert(id, num);
                    }
                }
                _ => {}
            }
        }
        all
    }

    pub fn style(&self, id: &str) -> Option<Node<'a, 'i>> {
        self.styles.get(id).copied()
    }

    /// From the one that all are based on to `id`.
    pub fn chain(&self, id: &str) -> Vec<Node<'a, 'i>> {
        let mut chain = Vec::new();
        let mut next = self.style(id);
        while let Some(style) = next {
            // A style may be based on itself.
            if chain.len() >= LONGEST_CHAIN || chain.contains(&style) {
                break;
            }
            chain.push(style);
            next = child_val(style, "basedOn").and_then(|id| self.style(id));
        }
        chain.reverse();
        chain
    }

    /// The styles behind a paragraph in a cell, or in none.
    pub fn base(&mut self, id: Option<&str>, cell: &CellStyle) -> Rc<Base> {
        let id = id
            .filter(|id| self.styles.contains_key(id))
            .or(self.usual_paragraph)
            .unwrap_or_default();
        let key = (id.to_owned(), cell.key);
        if let Some(base) = self.bases.get(&key) {
            return base.clone();
        }
        let mut base = Base {
            format: self.format.clone(),
            look: self.look.clone(),
            list: None,
        };
        for node in cell.nodes.iter().copied() {
            self.add_style(&mut base, node, None);
        }
        for node in self.chain(id) {
            self.add_style(&mut base, node, attr(node, "styleId"));
            // Some programs leave out what every heading is.
            let name = child_val(node, "name").unwrap_or_default().to_lowercase();
            let level = name.strip_prefix("heading ").and_then(|level| level.parse::<u8>().ok());
            if let Some(level) = level.filter(|level| (1..=9).contains(level))
                && child(node, "pPr").and_then(|node| child(node, "outlineLvl")).is_none()
            {
                base.format.outline = Some(level - 1);
            }
        }
        base.format.style = id.into();
        let base = Rc::new(base);
        self.bases.insert(key, base.clone());
        base
    }

    fn add_style(&self, base: &mut Base, style: Node, id: Option<&str>) {
        if let Some(node) = child(style, "pPr") {
            self.add_format(&mut base.format, &mut base.list, node, id);
        }
        if let Some(node) = child(style, "rPr") {
            self.add_look(&mut base.look, node);
        }
    }

    /// A style of letters. What is bold already is no longer so with a bold style: that is how it stands out.
    pub fn add_letter_style(&self, look: &mut Look, id: &str) {
        let before = look.clone();
        let mut own = Look::default();
        for node in self.chain(id).into_iter().filter_map(|style| child(style, "rPr")) {
            self.add_look(look, node);
            self.add_look(&mut own, node);
        }
        look.bold = before.bold ^ own.bold;
        look.italic = before.italic ^ own.italic;
        look.caps = before.caps ^ own.caps;
        look.small_caps = before.small_caps ^ own.small_caps;
        look.strike = before.strike ^ own.strike;
        look.hidden = before.hidden ^ own.hidden;
    }

    /// `w:rPr`.
    pub fn add_look(&self, look: &mut Look, node: Node) {
        for one in elements(node) {
            match name(one) {
                "rFonts" => {
                    let font = |theme: &str, own: &str| {
                        let themed = attr(one, theme).and_then(|name| self.theme.font(name));
                        themed.or_else(|| attr(one, own).filter(|name| !name.is_empty()).map(Arc::from))
                    };
                    if let Some(font) = font("asciiTheme", "ascii").or_else(|| font("hAnsiTheme", "hAnsi")) {
                        look.font = font;
                    }
                    if let Some(font) = font("eastAsiaTheme", "eastAsia") {
                        look.east = font;
                    }
                    if let Some(font) = font("cstheme", "cs") {
                        look.complex = font;
                    }
                }
                "b" => look.bold = flag(one),
                "i" => look.italic = flag(one),
                "caps" => look.caps = flag(one),
                "smallCaps" => look.small_caps = flag(one),
                "strike" => look.strike = flag(one),
                "dstrike" => look.double_strike = flag(one),
                "vanish" => look.hidden = flag(one),
                "u" => {
                    look.underline = match val(one).unwrap_or("single") {
                        "none" => Underline::None,
                        "double" => Underline::Double,
                        "thick" => Underline::Thick,
                        "dotted" | "dottedHeavy" => Underline::Dotted,
                        "wave" | "wavyHeavy" | "wavyDouble" => Underline::Wavy,
                        kind if kind.starts_with("das") || kind.starts_with("dot") => Underline::Dashed,
                        _ => Underline::Single,
                    };
                    look.underline_colour = self.theme.line_colour(one);
                }
                "color" => {
                    if let Some(colour) = self.theme.text_colour(one) {
                        look.colour = colour;
                    }
                }
                "highlight" => look.ground = val(one).and_then(highlight),
                // A highlight wins over it.
                "shd" if child(node, "highlight").is_none() => look.ground = self.theme.ground(one),
                "sz" => {
                    if let Some(size) = number::<f32>(one, "val") {
                        look.size = (size.round() as i32).clamp(2, 3_276);
                    }
                }
                "vertAlign" => {
                    look.vertical = match val(one) {
                        Some("superscript") => Vertical::Super,
                        Some("subscript") => Vertical::Sub,
                        _ => Vertical::Base,
                    }
                }
                "spacing" => look.spacing = number(one, "val").unwrap_or(0_i32).clamp(-2_000, 2_000),
                "position" => look.raise = number(one, "val").unwrap_or(0_i32).clamp(-2_000, 2_000),
                "bdr" => look.framed = !matches!(val(one), Some("nil" | "none") | None),
                _ => {}
            }
        }
    }

    /// `w:pPr`. `style`: the one it is of, which a level of a list may name.
    pub fn add_format(&self, format: &mut Format, list: &mut InList, node: Node, style: Option<&str>) {
        // The place of a list comes before what the same paragraph says itself.
        if let Some(own) = child(node, "numPr") {
            let id = child_val(own, "numId").or_else(|| list.as_ref().map(|(id, _)| id.as_str()));
            let id = id.unwrap_or("0").to_owned();
            let index = child(own, "ilvl").and_then(|index| number(index, "val"));
            let named = || {
                (0..LEVELS).find(|index| {
                    let level = self.level(&id, *index);
                    style.is_some() && level.is_some_and(|level| level.style == style)
                })
            };
            let index = index
                .or_else(named)
                .or_else(|| list.as_ref().map(|(_, index)| *index))
                .unwrap_or(0)
                .min(LEVELS - 1);
            if id == "0" {
                // The place of the list goes with it.
                if list.take().is_some() {
                    (format.left, format.first) = (0., 0.);
                }
            } else {
                if let Some(place) = self.level(&id, index).and_then(|level| child(level.node, "pPr")) {
                    self.add_plain_format(format, place);
                }
                *list = Some((id, index));
            }
        }
        self.add_plain_format(format, node);
    }

    fn add_plain_format(&self, format: &mut Format, node: Node) {
        if let Some(from_right) = child(node, "bidi").map(flag) {
            if from_right != format.from_right {
                format.align = match format.align {
                    Align::Left => Align::Right,
                    Align::Right => Align::Left,
                    align => align,
                };
            }
            format.from_right = from_right;
        }
        for one in elements(node) {
            match name(one) {
                "jc" => {
                    // They change sides with the direction of the text.
                    let (start, end) = if format.from_right {
                        (Align::Right, Align::Left)
                    } else {
                        (Align::Left, Align::Right)
                    };
                    format.align = match val(one).unwrap_or_default() {
                        "center" => Align::Center,
                        "right" | "end" => end,
                        "both" | "distribute" | "lowKashida" | "mediumKashida" | "highKashida" | "thaiDistribute" => {
                            Align::Justify
                        }
                        _ => start,
                    }
                }
                "ind" => {
                    if let Some(left) = twips(one, "left").or_else(|| twips(one, "start")) {
                        format.left = left;
                    }
                    if let Some(right) = twips(one, "right").or_else(|| twips(one, "end")) {
                        format.right = right;
                    }
                    let hanging = twips(one, "hanging").map(|first| -first);
                    if let Some(first) = hanging.or_else(|| twips(one, "firstLine")) {
                        format.first = first;
                    }
                }
                "spacing" => add_spacing(format, one),
                "contextualSpacing" => format.contextual = flag(one),
                "keepNext" => format.keep_next = flag(one),
                "keepLines" => format.keep_lines = flag(one),
                "pageBreakBefore" => format.page_before = flag(one),
                "widowControl" => format.widow = flag(one),
                "pBdr" => add_edges(&self.theme, &mut format.edges, one),
                "shd" => format.ground = self.theme.ground(one),
                "outlineLvl" => format.outline = number::<u8>(one, "val").filter(|level| *level < 9),
                "tabs" => add_tabs(&mut format.tabs, one),
                "framePr" => {
                    let is_drop = matches!(attr(one, "dropCap"), Some("drop" | "margin"));
                    format.drop_lines = is_drop.then(|| number(one, "lines").unwrap_or(3).clamp(1, 10));
                }
                _ => {}
            }
        }
    }

    fn level(&self, num: &str, index: usize) -> Option<&Level<'a, 'i>> {
        let mut num = self.nums.get(num)?;
        // A list may be the one of a style, which may lead back here.
        for _ in 0..8 {
            if let Some(level) = num.levels.get(&index) {
                return Some(level);
            }
            let list = self.lists.get(num.list)?;
            let Some(link) = list.link else {
                return list.levels.get(index)?.as_ref();
            };
            let own = child(child(self.style(link)?, "pPr")?, "numPr")?;
            num = self.nums.get(child_val(own, "numId")?)?;
        }
        None
    }

    /// The next number of a list. `look`: of the end of the paragraph.
    pub fn marker(&mut self, num: &str, index: usize, mut look: Look) -> Option<(Marker, Look)> {
        let list = self.nums.get(num)?.list.to_owned();
        self.level(num, index)?;
        let mut counts = self.counts.get(&list).copied().unwrap_or_default();
        if !self.begun.iter().any(|begun| begun == num) {
            self.begun.push(num.to_owned());
            // It begins again, although others of the same kind came before.
            if let Some(first) = self.nums[num].starts.keys().min() {
                counts[(*first).min(LEVELS - 1)..].fill(None);
            }
        }
        let start = |index: usize| {
            let own = self.nums[num].starts.get(&index).copied();
            own.or_else(|| self.level(num, index).map(|level| level.start))
                .unwrap_or(1)
        };
        counts[index] = Some(counts[index].map_or_else(|| start(index), |count| count.saturating_add(1)));
        for (above, count) in counts.iter_mut().enumerate().take(index) {
            count.get_or_insert_with(|| start(above));
        }
        for (below, count) in counts.iter_mut().enumerate().skip(index + 1) {
            let restart = self.level(num, below).and_then(|level| level.restart);
            if restart.is_none_or(|restart| index < restart) {
                *count = None;
            }
        }
        let level = self.level(num, index)?;
        let text = self.marker_text(num, level, &counts);
        // Lines are for the text, not for its number.
        look.underline = Underline::None;
        if let Some(own) = child(level.node, "rPr") {
            self.add_look(&mut look, own);
        }
        let marker = Marker {
            text: text.into(),
            look: 0,
            suffix: level.suffix,
            align: level.align,
        };
        self.counts.insert(list, counts);
        Some((marker, look))
    }

    /// `%1.%2` with the numbers in it.
    fn marker_text(&self, num: &str, level: &Level, counts: &[Option<usize>; LEVELS]) -> String {
        let mut text = String::new();
        let mut letters = level.text.chars().peekable();
        while let Some(letter) = letters.next() {
            let digit = letters.peek().and_then(|digit| digit.to_digit(10));
            let Some(digit) = digit.filter(|digit| letter == '%' && *digit > 0) else {
                text.push(letter);
                continue;
            };
            letters.next();
            let at = digit as usize - 1;
            let own = self.level(num, at).map_or(Numbers::Decimal, |level| level.numbers);
            let own = if level.is_legal && own != Numbers::None {
                Numbers::Decimal
            } else {
                own
            };
            text += &numeral(counts[at].unwrap_or(0), own);
        }
        text
    }
}

fn add_spacing(format: &mut Format, node: Node) {
    if let Some(before) = twips(node, "before") {
        format.before = before.max(0.);
    }
    if let Some(after) = twips(node, "after") {
        format.after = after.max(0.);
    }
    if let Some(auto) = attr(node, "beforeAutospacing") {
        format.auto_before = is_on(auto);
    }
    if let Some(auto) = attr(node, "afterAutospacing") {
        format.auto_after = is_on(auto);
    }
    if let Some(line) = twips(node, "line") {
        format.leading = match attr(node, "lineRule") {
            Some("exact") => Leading::Exactly(line.abs().max(1.)),
            Some("atLeast") => Leading::AtLeast(line.abs()),
            // 240 for one line.
            _ => Leading::Times((line * 15. / 240.).clamp(0.06, 132.)),
        };
    }
}

fn add_tabs(tabs: &mut Vec<Tab>, node: Node) {
    for tab in elements(node).take(200) {
        let Some(at) = twips(tab, "pos") else { continue };
        let stop = match val(tab).unwrap_or_default() {
            "clear" => Stop::Clear,
            "center" => Stop::Center,
            "right" | "end" => Stop::Right,
            "decimal" => Stop::Decimal,
            "bar" => Stop::Bar,
            _ => Stop::Left,
        };
        let leader = match attr(tab, "leader") {
            Some("dot") => Some('.'),
            Some("middleDot") => Some('·'),
            Some("hyphen") => Some('-'),
            Some("underscore" | "heavy") => Some('_'),
            _ => None,
        };
        tabs.retain(|other| (other.at - at).abs() > 0.5);
        if stop != Stop::Clear {
            tabs.push(Tab { at, stop, leader });
        }
    }
    tabs.sort_by(|a, b| a.at.total_cmp(&b.at));
}
