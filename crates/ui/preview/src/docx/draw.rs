//! Reads what is drawn in a document: pictures, shapes, text boxes, and what Word 97 to 2007 wrote for them.

use std::collections::HashMap;
use std::sync::Arc;

use roxmltree::Node;
use ui_kit::tr;

use super::model::{
    Across, Align, Anchor, Block, Colour, Dash, Drawing, From, Inline, Insets, Link, LinkId, Outline, POINT, Paragraph,
    Part, Picture, Place, TextBox, Vertical, Wrap,
};
use super::outline;
use super::read::{DEEPEST, Letters, Reader, chosen};
use super::styles::{hex, highlight, mixed};
use super::xml::{attr, child, css, elements, emu, find, is_on, name, number, parse, val};
use crate::route::{P, Rect};

/// Pixels of a side.
const LARGEST: f32 = 10_000.;
/// Shapes in one drawing.
const MOST_PARTS: usize = 3_000;
const LARGEST_PART: usize = 32 << 20;

fn whole(width: f32, height: f32) -> Rect {
    Rect {
        x: 0.,
        y: 0.,
        w: width,
        h: height,
    }
}

/// `x` and `y` of `a:off`, `cx` and `cy` of `a:ext`.
fn pair(node: Option<Node>, x: &str, y: &str) -> Option<(f32, f32)> {
    let node = node?;
    Some((emu(attr(node, x)?)?, emu(attr(node, y)?)?))
}

/// Places inside of a group, in those of what the group is in.
#[derive(Clone, Copy)]
struct Within {
    from: Rect,
    to: Rect,
}

impl Within {
    fn place(self, at: (f32, f32), size: (f32, f32)) -> Rect {
        let scale = (self.to.w / self.from.w.max(0.001), self.to.h / self.from.h.max(0.001));
        Rect {
            x: self.to.x + (at.0 - self.from.x) * scale.0,
            y: self.to.y + (at.1 - self.from.y) * scale.1,
            w: size.0 * scale.0,
            h: size.1 * scale.1,
        }
    }
}

fn turned(outline: &Outline, place: Rect, degrees: f32, flips: (bool, bool)) -> Outline {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (w, h) = (place.w.max(0.01), place.h.max(0.01));
    let turn = |point: &P| {
        let x = if flips.0 { 1. - point.x } else { point.x };
        let y = if flips.1 { 1. - point.y } else { point.y };
        let (x, y) = ((x - 0.5) * w, (y - 0.5) * h);
        P::new((x * cos - y * sin) / w + 0.5, (x * sin + y * cos) / h + 0.5)
    };
    let lines = outline.0.iter();
    Outline(
        lines
            .map(|(points, is_closed)| (points.iter().map(turn).collect(), *is_closed))
            .collect(),
    )
}

type Parts = Vec<(Rect, Part)>;

impl Reader<'_, '_, '_> {
    /// `w:drawing`.
    pub fn drawing(&mut self, node: Node, link: Option<LinkId>, letters: &mut Letters) {
        for one in elements(node) {
            let Some((width, height)) = pair(child(one, "extent"), "cx", "cy") else {
                continue;
            };
            let (width, height) = (width.clamp(0., LARGEST), height.clamp(0., LARGEST));
            let about = child(one, "docPr");
            if about.is_some_and(|about| attr(about, "hidden").is_some_and(is_on)) {
                continue;
            }
            let own = about.and_then(|about| child(about, "hlinkClick"));
            let own = own.or_else(|| find(one, "cNvPr").and_then(|about| child(about, "hlinkClick")));
            let own = own.and_then(|click| self.relations.get(attr(click, "id")?).cloned());
            let link = match own {
                Some((target, _)) => Some(self.add_link(match target.strip_prefix('#') {
                    Some(anchor) => Link::Inside(anchor.into()),
                    None => Link::Outside(target),
                })),
                None => link,
            };
            let mut parts = Vec::new();
            let content = child(one, "graphic").and_then(|graphic| child(graphic, "graphicData"));
            for shape in content.into_iter().flat_map(elements) {
                self.shape(shape, whole(width, height), None, &mut parts);
            }
            let anchor = (name(one) == "anchor").then(|| anchor(one));
            self.add_drawing(width, height, parts, anchor, link, letters);
        }
    }

    fn add_drawing(
        &mut self,
        width: f32,
        height: f32,
        parts: Parts,
        anchor: Option<Anchor>,
        link: Option<LinkId>,
        letters: &mut Letters,
    ) {
        if parts.is_empty() {
            return;
        }
        let drawing = Arc::new(Drawing {
            width,
            height,
            parts,
            anchor,
        });
        letters.inlines.push(if anchor.is_some() {
            Inline::Anchored(drawing, link)
        } else {
            Inline::Drawing(drawing, link)
        });
    }

    /// Something in a drawing. `within`: the group it is in. Without one it takes the whole `place`.
    fn shape(&mut self, node: Node, place: Rect, within: Option<Within>, parts: &mut Parts) {
        if parts.len() >= MOST_PARTS || self.depth >= DEEPEST {
            return;
        }
        let own = elements(node).find(|one| matches!(name(*one), "spPr" | "grpSpPr"));
        let transform = own.and_then(|own| child(own, "xfrm")).or_else(|| child(node, "xfrm"));
        let size = pair(transform.and_then(|own| child(own, "ext")), "cx", "cy");
        let at = pair(transform.and_then(|own| child(own, "off")), "x", "y");
        let place = match (within, at, size) {
            (Some(within), Some(at), Some(size)) => within.place(at, size),
            _ => place,
        };
        let number = |name| transform.and_then(|own| number::<f32>(own, name)).unwrap_or(0.);
        // In 60000ths of a degree.
        let degrees = number("rot") / 60_000.;
        let flips = ["flipH", "flipV"].map(|name| transform.and_then(|own| attr(own, name)).is_some_and(is_on));
        match name(node) {
            "wgp" | "grpSp" | "wpc" | "spTree" => {
                let from = pair(transform.and_then(|own| child(own, "chOff")), "x", "y").unwrap_or_default();
                let size = pair(transform.and_then(|own| child(own, "chExt")), "cx", "cy");
                let size = size.unwrap_or((place.w, place.h));
                let within = Within {
                    from: Rect {
                        x: from.0,
                        y: from.1,
                        w: size.0,
                        h: size.1,
                    },
                    to: place,
                };
                self.depth += 1;
                for one in elements(node) {
                    self.shape(one, place, Some(within), parts);
                }
                self.depth -= 1;
            }
            "pic" => {
                let fill = child(node, "blipFill");
                self.picture(fill, place, degrees, parts);
                // Its frame.
                let line = own.and_then(|own| self.line(own, None));
                if line.is_some() {
                    let outline = Arc::new(outline::named("rect", place.w, place.h, &[]));
                    parts.push((
                        place,
                        Part::Shape {
                            outline,
                            fill: None,
                            line,
                            arrows: (false, false),
                            text: None,
                        },
                    ));
                }
            }
            "wsp" | "sp" | "cxnSp" => self.plain_shape(node, own, place, degrees, (flips[0], flips[1]), parts),
            "graphicFrame" => {
                let content = child(node, "graphic").and_then(|graphic| child(graphic, "graphicData"));
                for one in content.into_iter().flat_map(elements) {
                    self.shape(one, place, None, parts);
                }
            }
            "chart" => {
                let part = attr(node, "id").and_then(|id| self.relations.get(id).cloned());
                let drawn = part.and_then(|(part, _)| self.zip.text(&part, LARGEST_PART));
                let drawn = drawn.and_then(|text| {
                    let xml = parse(&text)?;
                    self.chart(xml.root_element(), place, parts)
                });
                if drawn.is_none() {
                    parts.push((place, Part::Unknown(tr("Graphique", "Chart").to_owned())));
                }
            }
            "relIds" => {
                if self.smart_art(node, place, parts).is_none() {
                    parts.push((place, Part::Unknown("SmartArt".to_owned())));
                }
            }
            "AlternateContent" => {
                for one in chosen(node).into_iter().flat_map(elements) {
                    self.shape(one, place, within, parts);
                }
            }
            _ => {}
        }
    }

    /// The program that wrote it has drawn it in a part of its own.
    fn smart_art(&mut self, node: Node, place: Rect, parts: &mut Parts) -> Option<()> {
        let data = self.relations.get(attr(node, "dm")?)?.0.clone();
        let text = self.zip.text(&data, LARGEST_PART)?;
        let xml = parse(&text)?;
        let id = attr(find(xml.root_element(), "dataModelExt")?, "relId")?;
        let part = self.relations.get(id)?.0.clone();
        let text = self.zip.text(&part, LARGEST_PART)?;
        let xml = parse(&text)?;
        let tree = child(xml.root_element(), "spTree")?;
        let before = parts.len();
        let within = Within {
            from: whole(place.w, place.h),
            to: place,
        };
        // Pictures in it have relations of their own, which are rare: a frame says where they are.
        for one in elements(tree) {
            self.shape(one, place, Some(within), parts);
        }
        (parts.len() > before).then_some(())
    }

    fn plain_shape(
        &mut self,
        node: Node,
        own: Option<Node>,
        place: Rect,
        degrees: f32,
        flips: (bool, bool),
        parts: &mut Parts,
    ) {
        let style = child(node, "style");
        let styled = |name| {
            let node = style.and_then(|style| child(style, name))?;
            (attr(node, "idx") != Some("0")).then_some(node)
        };
        let usual_fill = styled("fillRef").and_then(|node| self.styles.theme.drawn(node, None));
        let usual_line = styled("lnRef").and_then(|node| {
            let width = number::<f32>(node, "idx").unwrap_or(1.).clamp(1., 3.) * 0.5 * POINT;
            Some((self.styles.theme.drawn(node, None)?, width))
        });
        let shape = own.and_then(|own| child(own, "prstGeom"));
        let kind = shape.and_then(|shape| attr(shape, "prst")).unwrap_or("rect");
        let change: Vec<f32> = shape
            .and_then(|shape| child(shape, "avLst"))
            .into_iter()
            .flat_map(elements)
            // `val 25000`
            .filter_map(|guide| attr(guide, "fmla")?.strip_prefix("val ")?.trim().parse::<f32>().ok())
            .map(|value| value / 100_000.)
            .collect();
        let custom = own.and_then(|own| child(own, "custGeom")).and_then(outline::drawn);
        let is_line = kind == "line" || kind.contains("onnector");
        let mut lines = custom.unwrap_or_else(|| outline::named(kind, place.w, place.h, &change));
        if degrees != 0. || flips != (false, false) {
            lines = turned(&lines, place, degrees, flips);
        }
        if own.is_some_and(|own| child(own, "blipFill").is_some()) {
            self.picture(own.and_then(|own| child(own, "blipFill")), place, degrees, parts);
        }
        let fill = own
            .and_then(|own| self.fill(own))
            .unwrap_or(usual_fill)
            .filter(|_| !is_line);
        let line = own.map_or_else(
            || usual_line.map(|(colour, width)| (colour, width, Dash::Solid)),
            |own| self.line(own, usual_line),
        );
        let ends = own.and_then(|own| child(own, "ln"));
        let has_end = |name| {
            let end = ends.and_then(|line| child(line, name));
            end.and_then(|end| attr(end, "type")).is_some_and(|kind| kind != "none")
        };
        let arrows = (has_end("headEnd"), has_end("tailEnd"));
        let about = child(node, "bodyPr").or_else(|| child(node, "txBody").and_then(|text| child(text, "bodyPr")));
        let blocks = if let Some(content) = child(node, "txbx").and_then(|text| child(text, "txbxContent")) {
            self.inner_blocks(content)
        } else if let Some(body) = child(node, "txBody") {
            self.drawn_text(body, None)
        } else {
            Vec::new()
        };
        let text = (!blocks.is_empty()).then(|| {
            let inset = |name: &str, usual: f32| {
                let own = about.and_then(|about| attr(about, name)).and_then(emu);
                own.unwrap_or(usual).max(0.)
            };
            Arc::new(TextBox {
                blocks,
                insets: [
                    inset("tIns", 4.8),
                    inset("rIns", 9.6),
                    inset("bIns", 4.8),
                    inset("lIns", 9.6),
                ],
                align: match about.and_then(|about| attr(about, "anchor")) {
                    Some("ctr") => Across::Middle,
                    Some("b") => Across::Bottom,
                    _ => Across::Top,
                },
            })
        });
        if fill.is_none() && line.is_none() && text.is_none() {
            return;
        }
        parts.push((
            place,
            Part::Shape {
                outline: Arc::new(lines),
                fill,
                line,
                arrows,
                text,
            },
        ));
    }

    /// `Some(None)`: it is said that there is nothing. A slow change of colours is the one in its middle.
    pub fn fill(&self, own: Node) -> Option<Option<Colour>> {
        let theme = &self.styles.theme;
        elements(own).find_map(|one| match name(one) {
            "noFill" | "grpFill" | "blipFill" => Some(None),
            "solidFill" => Some(theme.drawn(one, None)),
            "gradFill" => {
                let stops: Vec<Colour> = child(one, "gsLst")
                    .into_iter()
                    .flat_map(elements)
                    .filter_map(|stop| theme.drawn(stop, None))
                    .collect();
                Some(match (stops.first(), stops.last()) {
                    (Some(first), Some(last)) => Some(mixed(*first, *last, 0.5)),
                    _ => None,
                })
            }
            "pattFill" => Some(child(one, "fgClr").and_then(|colour| theme.drawn(colour, None))),
            _ => None,
        })
    }

    pub fn line(&self, own: Node, usual: Option<(Colour, f32)>) -> Option<(Colour, f32, Dash)> {
        let node = child(own, "ln");
        let colour = match node.and_then(|node| self.fill(node)) {
            Some(colour) => colour?,
            None => usual?.0,
        };
        let width = node.and_then(|node| attr(node, "w")).and_then(emu);
        let width = width.unwrap_or(usual.map_or(1., |(_, width)| width)).clamp(0.5, 200.);
        let dash = node.and_then(|node| child(node, "prstDash")).and_then(val);
        let dash = match dash {
            None | Some("solid") => Dash::Solid,
            Some("dot" | "sysDot") => Dash::Dotted,
            Some(_) => Dash::Dashed,
        };
        Some((colour, width, dash))
    }

    /// `pic:blipFill`.
    fn picture(&mut self, fill: Option<Node>, place: Rect, degrees: f32, parts: &mut Parts) {
        let blip = fill.and_then(|fill| child(fill, "blip"));
        let target = |node: Node, name: &str| self.relations.get(attr(node, name)?).cloned();
        let plain = blip.and_then(|blip| target(blip, "embed"));
        let svg = blip
            .and_then(|blip| find(blip, "svgBlip"))
            .and_then(|svg| target(svg, "embed"));
        let named = svg
            .clone()
            .or_else(|| plain.clone())
            .filter(|(_, is_outside)| !is_outside);
        let Some((part, _)) = named else {
            // Nothing is brought from elsewhere: it would tell somebody that the document was opened.
            parts.push((place, Part::Unknown(tr("Image liée", "Linked picture").to_owned())));
            return;
        };
        let other = svg.and(plain).map(|(name, _)| name);
        let id = self.picture_id(&part, other);
        let share = |name: &str| {
            let cut = fill
                .and_then(|fill| child(fill, "srcRect"))
                .and_then(|cut| number::<f32>(cut, name));
            (cut.unwrap_or(0.) / 100_000.).clamp(-4., 0.99)
        };
        parts.push((
            place,
            Part::Picture {
                id,
                cut: [share("t"), share("r"), share("b"), share("l")],
                turns: (degrees / 90.).round().rem_euclid(4.) as u8,
            },
        ));
    }

    fn picture_id(&mut self, name: &str, other: Option<String>) -> usize {
        if let Some(id) = self.pictures.get(name) {
            return *id;
        }
        let id = self.document.pictures.len();
        self.document.pictures.push(Picture {
            name: name.to_owned(),
            other,
        });
        self.pictures.insert(name.to_owned(), id);
        id
    }

    /// The text of a drawing that is not of Word: `a:p` and `a:r`.
    pub fn drawn_text(&mut self, body: Node, usual_size: Option<f32>) -> Vec<Block> {
        let mut blocks = Vec::new();
        for node in elements(body).filter(|node| name(*node) == "p") {
            let own = child(node, "pPr");
            let align = match own.and_then(|own| attr(own, "algn")) {
                Some("ctr") => Align::Center,
                Some("r") => Align::Right,
                Some("just") => Align::Justify,
                _ => Align::Left,
            };
            let cell = self.cell.clone();
            let mut base = self.styles.base(None, &cell).look.clone();
            base.size = usual_size.map_or(base.size, |size| (size * 2.) as i32);
            let mut letters = Letters::default();
            for run in elements(node) {
                let mut look = base.clone();
                if let Some(own) = child(run, "rPr") {
                    // In hundredths of a point.
                    if let Some(size) = number::<f32>(own, "sz") {
                        look.size = (size / 50.).round().clamp(2., 2_000.) as i32;
                    }
                    look.bold = attr(own, "b").map_or(look.bold, is_on);
                    look.italic = attr(own, "i").map_or(look.italic, is_on);
                    look.colour = self.fill(own).flatten().or(look.colour);
                    look.vertical = match number::<f32>(own, "baseline") {
                        Some(raise) if raise > 0. => Vertical::Super,
                        Some(raise) if raise < 0. => Vertical::Sub,
                        _ => Vertical::Base,
                    };
                }
                match name(run) {
                    "r" | "fld" => {
                        let text = child(run, "t").and_then(|text| text.text()).unwrap_or_default();
                        self.add_text(text, &look, None, &mut letters);
                    }
                    "br" => letters.inlines.push(Inline::Break(super::model::Break::Line)),
                    _ => {}
                }
            }
            if letters.inlines.is_empty() {
                continue;
            }
            blocks.push(Block::Paragraph(Paragraph {
                format: Arc::new(self.format_of(align)),
                look: self.look_id(&base),
                marker: None,
                text: letters.text,
                inlines: letters.inlines,
                heading: None,
                is_contents: false,
            }));
        }
        blocks
    }

    /// `w:pict` and `w:object`.
    pub fn old_drawing(&mut self, node: Node, link: Option<LinkId>, letters: &mut Letters) {
        for one in elements(node) {
            let style = css_style(attr(one, "style").unwrap_or_default());
            let is_rule = attr(one, "hr").is_some_and(|value| value.starts_with('t') || value == "1");
            let side = |name: &str| style.get(name).and_then(|side| css(side));
            let height = side("height").unwrap_or(0.).clamp(0., LARGEST);
            // A rule is as wide as the text, which the layout knows.
            let width = if is_rule {
                Drawing::AS_THE_TEXT
            } else {
                side("width").unwrap_or(0.).clamp(0., LARGEST)
            };
            let mut parts = Vec::new();
            self.old_shape(one, whole(width, height), &mut parts);
            let is_beside = style.get("position").is_some_and(|position| *position == "absolute");
            let anchor = is_beside.then(|| old_anchor(one, &style));
            self.add_drawing(width, height, parts, anchor, link, letters);
        }
    }

    fn old_shape(&mut self, node: Node, place: Rect, parts: &mut Parts) {
        if parts.len() >= MOST_PARTS || self.depth >= DEEPEST {
            return;
        }
        let kind = match name(node) {
            "shape" | "rect" => "rect",
            "roundrect" => "roundRect",
            "oval" => "ellipse",
            "line" => "line",
            "group" => {
                let two = |name: &str| {
                    let (x, y) = attr(node, name)?.split_once(',')?;
                    Some((x.trim().parse::<f32>().ok()?, y.trim().parse::<f32>().ok()?))
                };
                let (from, size) = (two("coordorigin").unwrap_or_default(), two("coordsize"));
                let size = size.unwrap_or((1_000., 1_000.));
                let within = Within {
                    from: Rect {
                        x: from.0,
                        y: from.1,
                        w: size.0,
                        h: size.1,
                    },
                    to: place,
                };
                self.depth += 1;
                for one in elements(node) {
                    let style = css_style(attr(one, "style").unwrap_or_default());
                    let side = |name: &str| style.get(name).and_then(|side| css(side)).unwrap_or(0.);
                    let place = within.place((side("left"), side("top")), (side("width"), side("height")));
                    self.old_shape(one, place, parts);
                }
                self.depth -= 1;
                return;
            }
            _ => return,
        };
        let colour = |name: &str| {
            let value = attr(node, name)?;
            // `#4f81bd [3204]`
            let value = value.split_whitespace().next()?;
            hex(value).or_else(|| highlight(value))
        };
        let is_there =
            |name: &str, usual: bool| attr(node, name).map_or(usual, |value| !(value.starts_with('f') || value == "0"));
        if let Some(letters) = child(node, "textpath").and_then(|path| attr(path, "string")) {
            let cell = self.cell.clone();
            let mut look = self.styles.base(None, &cell).look.clone();
            let style = child(node, "textpath").and_then(|path| attr(path, "style"));
            let style = css_style(style.unwrap_or_default());
            if let Some(font) = style.get("font-family") {
                look.font = font.trim_matches(['"', '\'']).into();
            }
            look.bold = style.get("font-weight").is_some_and(|weight| *weight == "bold");
            let look = self.look_id(&look);
            parts.push((
                place,
                Part::Letters {
                    text: letters.into(),
                    look,
                    colour: colour("fillcolor").unwrap_or(0xc0c0_c0ff),
                },
            ));
            return;
        }
        let picture = child(node, "imagedata");
        if let Some(picture) = picture {
            let target = attr(picture, "id").and_then(|id| self.relations.get(id).cloned());
            if let Some((name, false)) = target {
                let id = self.picture_id(&name, None);
                parts.push((
                    place,
                    Part::Picture {
                        id,
                        cut: Insets::default(),
                        turns: 0,
                    },
                ));
            }
        }
        // `v:shape` is a picture, a text box or something of its own that is not drawn.
        let is_plain = name(node) != "shape" || attr(node, "type").is_some_and(|kind| kind.contains("t202"));
        let content = child(node, "textbox").and_then(|text| child(text, "txbxContent"));
        let blocks = content.map(|content| self.inner_blocks(content)).unwrap_or_default();
        let is_shown = picture.is_none() && (is_plain || !blocks.is_empty());
        let fill = (is_shown && kind != "line" && is_there("filled", true))
            .then(|| colour("fillcolor").unwrap_or(0xffff_ffff));
        let line = (is_shown && is_there("stroked", true)).then(|| {
            let width = attr(node, "strokeweight").and_then(css).unwrap_or(POINT * 0.75);
            (
                colour("strokecolor").unwrap_or(0xff),
                width.clamp(0.5, 100.),
                Dash::Solid,
            )
        });
        if fill.is_none() && line.is_none() && blocks.is_empty() {
            return;
        }
        let text = (!blocks.is_empty()).then(|| {
            Arc::new(TextBox {
                blocks,
                insets: [4.8, 9.6, 4.8, 9.6],
                align: Across::Top,
            })
        });
        parts.push((
            place,
            Part::Shape {
                outline: Arc::new(outline::named(kind, place.w, place.h, &[])),
                fill,
                line,
                arrows: (false, false),
                text,
            },
        ));
    }
}

impl Drawing {
    /// Wider than anything: the width of the text is meant.
    pub const AS_THE_TEXT: f32 = 1e6;
}

fn css_style(style: &str) -> HashMap<&str, &str> {
    let pairs = style.split(';').filter_map(|pair| pair.split_once(':'));
    pairs.map(|(name, value)| (name.trim(), value.trim())).collect()
}

fn away(node: Node) -> Insets {
    ["distT", "distR", "distB", "distL"].map(|name| attr(node, name).and_then(emu).unwrap_or(0.).max(0.))
}

/// `wp:anchor`.
fn anchor(node: Node) -> Anchor {
    let place = |name: &str| {
        let own = child(node, name)?;
        let from = match attr(own, "relativeFrom")? {
            "page" => From::Page,
            "margin" => From::Margin,
            "leftMargin" | "topMargin" | "insideMargin" => From::Before,
            "rightMargin" | "bottomMargin" | "outsideMargin" => From::After,
            _ => From::Text,
        };
        let said = |name: &str| find(own, name).and_then(|node| node.text()).map(str::trim);
        let at = if let Some(at) = said("posOffset").and_then(emu) {
            Place::At(at)
        } else if let Some(share) = said("pctPosHOffset").or_else(|| said("pctPosVOffset")) {
            Place::Share(share.parse::<f32>().unwrap_or(0.) / 100_000.)
        } else {
            match said("align") {
                Some("center") => Place::Center,
                Some("right" | "bottom" | "outside") => Place::End,
                _ => Place::Start,
            }
        };
        Some((from, at))
    };
    let wrap = elements(node).find_map(|one| match name(one) {
        "wrapNone" => Some(Wrap::None),
        "wrapTopAndBottom" => Some(Wrap::Below),
        "wrapSquare" | "wrapTight" | "wrapThrough" => Some(Wrap::Beside),
        _ => None,
    });
    let usual = (From::Text, Place::At(0.));
    Anchor {
        across: place("positionH").unwrap_or(usual),
        down: place("positionV").unwrap_or(usual),
        wrap: wrap.unwrap_or(Wrap::None),
        is_behind: attr(node, "behindDoc").is_some_and(is_on),
        away: away(node),
    }
}

/// Of a shape of VML, whose place is in its style.
fn old_anchor(node: Node, style: &HashMap<&str, &str>) -> Anchor {
    let from = |name: &str| match style.get(name).copied() {
        Some("page") => From::Page,
        Some("margin") => From::Margin,
        _ => From::Text,
    };
    let place = |named: &str, at: [&str; 2]| match style.get(named).copied() {
        Some("center") => Place::Center,
        Some("left" | "top" | "inside") => Place::Start,
        Some("right" | "bottom" | "outside") => Place::End,
        _ => Place::At(at.iter().filter_map(|name| css(style.get(name)?)).sum()),
    };
    let wrap = child(node, "wrap").and_then(|wrap| attr(wrap, "type"));
    let is_behind = style.get("z-index").is_some_and(|index| index.starts_with('-'));
    Anchor {
        across: (
            from("mso-position-horizontal-relative"),
            place("mso-position-horizontal", ["margin-left", "left"]),
        ),
        down: (
            from("mso-position-vertical-relative"),
            place("mso-position-vertical", ["margin-top", "top"]),
        ),
        wrap: match wrap {
            Some("square" | "tight" | "through") => Wrap::Beside,
            Some("topAndBottom") => Wrap::Below,
            _ => Wrap::None,
        },
        is_behind,
        away: [0., 12., 0., 12.],
    }
}
