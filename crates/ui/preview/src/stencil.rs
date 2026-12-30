//! The shapes of the libraries of draw.io, as small SVG drawings with the colours of one item.

use std::borrow::Cow;
use std::fmt::Write as _;
use std::sync::Arc;

use crate::drawio::{BLACK, Colour, Style, WHITE, read_colour};
use crate::pack::{Node, Stencils};
use crate::route::Rect;

/// Pixels of the longest side of the drawing, before it is made twice as large by GPUI: sharp when somebody zooms in.
const SMALLEST: f32 = 128.;
const LARGEST: f32 = 800.;
/// Shapes that name each other.
const DEEPEST: usize = 4;

/// The colours that the style of an item gives its shape.
#[derive(Clone, Copy, Debug)]
pub struct Colours {
    pub fill: Option<Colour>,
    pub stroke: Option<Colour>,
}

pub struct Drawn {
    pub svg: String,
    /// With its lines, and turned as the item is.
    pub place: Rect,
}

/// `None`: no library has it.
pub struct Artist<'a> {
    parts: Vec<Part>,
    style: &'a Style<'a>,
    place: Rect,
}

/// One shape in its place, in parts of the whole.
struct Part {
    shape: Arc<Node>,
    place: [f32; 4],
    ink: Ink,
    /// What `include-shape` names, found before.
    others: Vec<(String, Arc<Node>)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Ink {
    /// As the style says.
    Own,
    /// Filled with the colour of the lines, without lines.
    Stroke,
    /// The same in another colour of the style.
    Fill(Option<Colour>),
}

impl<'a> Artist<'a> {
    pub fn new(style: &'a Style<'a>, place: Rect, stencils: &mut Stencils) -> Option<Self> {
        let name = style.get("shape")?;
        if place.w < 0.5 || place.h < 0.5 {
            return None;
        }
        let parts = if let Some(packed) = name.strip_prefix("stencil(") {
            let source = crate::drawio::unpack(packed.trim_end_matches(')'))?;
            let shape = Arc::new(from_xml(&source)?);
            vec![part(shape, [0., 0., 1., 1.], Ink::Own, stencils)]
        } else {
            framed(name, style, place, stencils).or_else(|| {
                let shape = stencils.get(name)?;
                Some(vec![part(shape, [0., 0., 1., 1.], Ink::Own, stencils)])
            })?
        };
        Some(Self { parts, style, place })
    }

    pub fn draw(&self, colours: Colours) -> Drawn {
        let style = self.style;
        let (mut w, mut h) = (self.place.w, self.place.h);
        let mut turned = style.number("rotation").unwrap_or_default();
        let (mut across, mut down) = (style.is("flipH"), style.is("flipV"));
        match style.get("direction") {
            Some("south") => turned += 90.,
            Some("west") => turned += 180.,
            Some("north") => turned += 270.,
            _ => {}
        }
        if matches!(style.get("direction"), Some("south" | "north")) {
            (w, h) = (h, w);
            (across, down) = (down, across);
        }
        let mut body = String::new();
        for part in &self.parts {
            let [x, y, wide, high] = part.place;
            let mut pen = Pen {
                out: &mut body,
                style,
                colours,
                looks: Looks::new(style, colours, part.ink),
                saved: Vec::new(),
                path: String::new(),
                others: &part.others,
                depth: 0,
            };
            pen.shape(&part.shape, [x * w, y * h, wide * w, high * h]);
        }
        let angle = if across == down { turned } else { -turned };
        let (sin, cos) = angle.to_radians().sin_cos();
        let pad = 2. + style.number("strokeWidth").unwrap_or(1.).clamp(0., 40.) + w.min(h) * 0.03;
        let wide = w * cos.abs() + h * sin.abs() + 2. * pad;
        let high = w * sin.abs() + h * cos.abs() + 2. * pad;
        let longest = wide.max(high);
        let scale = (longest * 2.).clamp(SMALLEST, LARGEST) / longest;
        let mut svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="{} {} {wide} {high}">"#,
            wide * scale,
            high * scale,
            -wide / 2.,
            -high / 2.,
        );
        if let Some(to) = style.colour("gradientColor", None)
            && let Some(from) = colours.fill
        {
            let way = match style.get("gradientDirection") {
                Some("north") => [0., 1., 0., 0.],
                Some("east") => [0., 0., 1., 0.],
                Some("west") => [1., 0., 0., 0.],
                _ => [0., 0., 0., 1.],
            };
            let [x1, y1, x2, y2] = way;
            _ = write!(
                svg,
                r#"<linearGradient id="g" gradientUnits="userSpaceOnUse" x1="{}" y1="{}" x2="{}" y2="{}"><stop offset="0" stop-color="{}"/><stop offset="1" stop-color="{}"/></linearGradient>"#,
                x1 * w,
                y1 * h,
                x2 * w,
                y2 * h,
                hex(from),
                hex(to)
            );
        }
        let opacity = style.number("opacity").unwrap_or(100.).clamp(0., 100.) / 100.;
        _ = write!(
            svg,
            r#"<g opacity="{opacity}" transform="scale({} {}) rotate({angle}) translate({} {})">{body}</g></svg>"#,
            if across { -1 } else { 1 },
            if down { -1 } else { 1 },
            -w / 2.,
            -h / 2.
        );
        let center = self.place.center();
        Drawn {
            svg,
            place: Rect {
                x: center.x - wide / 2.,
                y: center.y - high / 2.,
                w: wide,
                h: high,
            },
        }
    }
}

fn part(shape: Arc<Node>, place: [f32; 4], ink: Ink, stencils: &mut Stencils) -> Part {
    let mut others = Vec::new();
    let mut waiting = vec![shape.clone()];
    for _ in 0..DEEPEST {
        let names: Vec<String> = waiting.iter().flat_map(|shape| included(shape)).collect();
        waiting = names
            .into_iter()
            .filter_map(|name| {
                let shape = stencils.get(&name)?;
                others.push((name, shape.clone()));
                Some(shape)
            })
            .collect();
    }
    Part {
        shape,
        place,
        ink,
        others,
    }
}

fn included(shape: &Node) -> Vec<String> {
    let layers = shape.inside.iter().flat_map(|layer| &layer.inside);
    let names = layers.filter(|node| &*node.name == "include-shape");
    names.filter_map(|node| Some(node.text("name")?.into_owned())).collect()
}

/// The shapes that draw.io puts together itself: a ground of its library, and a picture on it.
fn framed(name: &str, style: &Style, place: Rect, stencils: &mut Stencils) -> Option<Vec<Part>> {
    const WHOLE: [f32; 4] = [0., 0., 1., 1.];
    let library = |name: &str| match name.strip_prefix("mxgraph.") {
        Some(_) => name.to_owned(),
        None => format!("mxgraph.{name}"),
    };
    let mut parts = Vec::new();
    let mut add = |name: &str, place: [f32; 4], ink: Ink| {
        if let Some(shape) = stencils.get(name) {
            parts.push(part(shape, place, ink, stencils));
        }
    };
    match name {
        "mxgraph.cisco19.rect" => {
            let icon = style.get("prIcon").unwrap_or("l2_switch");
            match cisco_ground(icon) {
                Some("round") if icon == "wireless_router" => add(ROUND, [0., 0.17, 1., 0.83], Ink::Own),
                Some("round") => add(ROUND, WHOLE, Ink::Own),
                Some("acibg") => add("mxgraph.cisco19.acibg", [0.195, 0.195, 0.61, 0.61], Ink::Own),
                ground => add(&format!("mxgraph.cisco19.{}", ground.unwrap_or("bg1")), WHOLE, Ink::Own),
            }
            add(&format!("mxgraph.cisco19.{icon}"), WHOLE, Ink::Stroke);
        }
        "mxgraph.aws4.resourceIcon" | "mxgraph.aws4.productIcon" => {
            add(SQUARE, WHOLE, Ink::Own);
            let key = if name.ends_with("resourceIcon") {
                "resIcon"
            } else {
                "prIcon"
            };
            add(&library(style.get(key)?), [0.1, 0.1, 0.8, 0.8], Ink::Stroke);
        }
        "mxgraph.aws4.group" | "mxgraph.aws4.groupCenter" => {
            add(SQUARE, WHOLE, Ink::Own);
            let size = style.number("grIconSize").unwrap_or(25.);
            let (w, h) = (size / place.w, size / place.h);
            let left = if name.ends_with("Center") { (1. - w) / 2. } else { 0. };
            add(&library(style.get("grIcon")?), [left, 0., w, h], Ink::Stroke);
        }
        "mxgraph.kubernetes.icon" | "mxgraph.kubernetes.icon2" => {
            add("mxgraph.kubernetes.frame", WHOLE, Ink::Stroke);
            let fill = style.colour("fillColor", Some(WHITE));
            add("mxgraph.kubernetes.frame", [0.03, 0.03, 0.94, 0.94], Ink::Fill(fill));
            let set = if name.ends_with('2') {
                "kubernetes2"
            } else {
                "kubernetes"
            };
            let icon = style.get("prIcon")?;
            add(&format!("mxgraph.{set}.{icon}"), [0.2, 0.2, 0.6, 0.6], Ink::Stroke);
        }
        "mxgraph.networks2.icon" => {
            let icon = library(style.get("network2Icon")?);
            let ground = style.colour("network2bgFillColor", None);
            if ground.is_none() {
                add(&icon, WHOLE, Ink::Own);
            } else {
                add(SQUARE, WHOLE, Ink::Fill(ground));
                let of = |name, usual| style.number(name).unwrap_or(usual);
                let (w, h) = (of("network2IconW", 1.), of("network2IconH", 1.));
                let (x, y) = (of("network2IconXOffset", 0.), of("network2IconYOffset", 0.));
                let part = 1. / 1.4;
                let at = |size: f32, moved: f32| 1. / 7. + part * (0.5 * (1. - size) + moved);
                add(&icon, [at(w, x), at(h, y), w * part, h * part], Ink::Own);
            }
        }
        "mxgraph.gcp2.hexIcon" => {
            add("mxgraph.gcp2.outline_blank_1", [0., 0., 1., 1.], Ink::Own);
            let icon = style.get("prIcon").unwrap_or("compute_engine");
            add(
                &format!("mxgraph.gcp2.{icon}"),
                [0.27, 0.27, 0.46, 0.46],
                Ink::Fill(Some(WHITE)),
            );
        }
        "mxgraph.cisco_safe.compositeIcon" => {
            add(&library(style.get("bgIcon").unwrap_or_default()), WHOLE, Ink::Stroke);
            add(&library(style.get("resIcon")?), WHOLE, Ink::Own);
        }
        _ => return None,
    }
    (!parts.is_empty()).then_some(parts)
}

/// Names of ours, for grounds that draw.io draws without its library.
pub const ROUND: &str = "mxgraph.own.round";
pub const SQUARE: &str = "mxgraph.own.square";

fn cisco_ground(icon: &str) -> Option<&'static str> {
    let grounds: [(&str, &[&str]); 9] = [
        (
            "round",
            &[
                "router",
                "csr_1000v",
                "wireless_router",
                "l3_modular3",
                "ucs_express",
                "router_with_voice",
                "router_with_firewall",
                "netflow_router",
                "secure_router",
                "ip_telephone_router",
                "asr_9000",
                "clock",
                "vbond",
                "vmanage",
                "vsmart",
                "vts2",
            ],
        ),
        (
            "bg2",
            &["l2_modular", "l3_modular", "6500_vss", "nexus_9500", "nexus_7k"],
        ),
        (
            "bg3",
            &["l2_switch_with_dual_supervisor", "l3_switch_with_dual_supervisor"],
        ),
        ("bg4", &["l2_modular2"]),
        ("bg5", &["l3_modular2", "6500_vss2", "hypervisor", "collab1"]),
        (
            "bg6",
            &[
                "content_router",
                "router_with_firewall2",
                "netflow_router2",
                "nam_virtual_service_blade",
                "ucs_5108_blade_chassis",
                "storage",
                "nexus_1kv_vsm",
                "nexus_1k",
                "nexus_1010",
                "dual mode access point",
                "wireless_lan_controller",
                "primary_codec",
                "virtual_desktop_service",
                "video_gateway",
                "video_analytics",
                "telepresence_exchange",
                "meeting_scheduling_and_management_server",
                "content_recording_streaming_server",
                "communications_manager",
                "cisco_unified_presence_service",
                "cisco_unified_contact_center_enterprise_and_hosted",
                "h323",
                "monitor",
                "telepresence_endpoint_twin_data_display",
                "operations_manager",
                "transcoder",
                "contact_center_express",
                "ip_ip_gateway",
                "shield",
                "set_top",
                "da_encoder",
                "ad_encoder",
                "da_decoder",
                "ad_decoder",
                "acs",
                "email_security",
                "vpn_concentrator",
                "ssl_terminator",
                "cisco_security_manager",
                "web_security",
                "nac_appliance",
                "ironport",
                "ips_ids",
                "firewall",
                "asa_5500",
                "flow_collector",
                "load_balancer",
                "web_application_firewall",
                "analysis_correlation",
                "flow_analytics",
                "virtual_private_network2",
                "web_security_services",
                "web_security_services2",
                "virtual_private_network_connector",
            ],
        ),
        ("bg7", &["asr_1000"]),
        (
            "bg8",
            &["fibre_channel_director_mds_9000", "fibre_channel_fabric_switch"],
        ),
        ("acibg", &["aci", "aci2"]),
    ];
    match icon {
        "ucs_c_series_server" => Some("bg9"),
        "immersive_telepresence_endpoint" => Some("bg10"),
        _ => grounds
            .iter()
            .find(|(_, icons)| icons.contains(&icon))
            .map(|(ground, _)| *ground),
    }
}

/// A shape that a user made: it is whole in the style.
pub fn from_xml(source: &str) -> Option<Node> {
    fn node(xml: roxmltree::Node, depth: usize) -> Node {
        let inside = xml.children().filter(|inside| inside.is_element() && depth < 8);
        Node {
            name: xml.tag_name().name().into(),
            attributes: xml
                .attributes()
                .map(|attribute| {
                    (
                        attribute.name().into(),
                        crate::pack::Value::Text(attribute.value().into()),
                    )
                })
                .collect(),
            inside: inside.map(|inside| node(inside, depth + 1)).collect(),
        }
    }
    let xml = roxmltree::Document::parse(source).ok()?;
    let root = xml.root_element();
    root.has_tag_name("shape").then(|| node(root, 0))
}

fn hex(colour: Colour) -> String {
    format!("#{:06x}", colour >> 8)
}

/// What a value of an attribute could break out of.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[derive(Clone)]
struct Looks {
    fill: Paint,
    stroke: Option<Colour>,
    letters: Option<Colour>,
    width: f32,
    opacity: f32,
    dashed: bool,
    dashes: String,
    cap: &'static str,
    join: &'static str,
    limit: f32,
    size: f32,
    marks: u32,
}

#[derive(Clone, Copy)]
enum Paint {
    Colour(Option<Colour>),
    /// From one colour to another, over the whole shape.
    Gradient,
}

impl Looks {
    fn new(style: &Style, colours: Colours, ink: Ink) -> Self {
        let has_gradient = colours.fill.is_some() && style.colour("gradientColor", None).is_some();
        let (fill, stroke) = match ink {
            Ink::Own if has_gradient => (Paint::Gradient, colours.stroke),
            Ink::Own => (Paint::Colour(colours.fill), colours.stroke),
            Ink::Stroke => (Paint::Colour(colours.stroke), None),
            Ink::Fill(colour) => (Paint::Colour(colour), None),
        };
        Self {
            fill,
            stroke,
            letters: Some(BLACK),
            width: 1.,
            opacity: 1.,
            dashed: style.is("dashed"),
            dashes: "3 3".into(),
            cap: "butt",
            join: "miter",
            limit: 10.,
            size: 11.,
            marks: 0,
        }
    }
}

struct Pen<'a> {
    out: &'a mut String,
    style: &'a Style<'a>,
    colours: Colours,
    looks: Looks,
    saved: Vec<Looks>,
    /// The last form, as an element that is still open.
    path: String,
    others: &'a [(String, Arc<Node>)],
    depth: usize,
}

/// Where the points of a shape go: moved, then made larger.
#[derive(Clone, Copy)]
struct Grid {
    x: f32,
    y: f32,
    across: f32,
    down: f32,
}

impl Pen<'_> {
    fn shape(&mut self, shape: &Node, [x, y, w, h]: [f32; 4]) {
        let size = |name| Some(shape.number(name)).filter(|size| *size > 0.).unwrap_or(100.);
        let (own_w, own_h) = (size("w"), size("h"));
        let mut grid = Grid {
            x,
            y,
            across: w / own_w,
            down: h / own_h,
        };
        if shape.text("aspect").as_deref() == Some("fixed") {
            let scale = grid.across.min(grid.down);
            grid.x += (w - own_w * scale) / 2.;
            grid.y += (h - own_h * scale) / 2.;
            (grid.across, grid.down) = (scale, scale);
        }
        self.looks.width = match shape.text("strokewidth").as_deref() {
            None | Some("inherit") => self.style.number("strokeWidth").unwrap_or(1.),
            Some(width) => width.parse().unwrap_or(1.) * grid.across.min(grid.down),
        };
        let (saved, before) = (std::mem::take(&mut self.saved), self.looks.clone());
        for layer in ["background", "foreground"] {
            for node in shape.child(layer).map(|layer| &layer.inside).into_iter().flatten() {
                self.node(node, grid);
            }
        }
        (self.saved, self.looks) = (saved, before);
    }

    fn colour(&self, node: &Node) -> Option<Colour> {
        let value = node.text("color")?;
        match &*value {
            "stroke" => return self.colours.stroke,
            "fill" => return self.colours.fill,
            "font" => return self.style.colour("fontColor", Some(BLACK)),
            "none" => return None,
            _ => {}
        }
        if let Some(colour) = read_colour(&value) {
            return Some(colour);
        }
        // The name of a style, which the item may have.
        let usual = node.text("default");
        let usual = usual.as_deref().and_then(read_colour);
        match (&*value, self.style.get(&value)) {
            ("fillColor", _) => self.colours.fill,
            ("strokeColor", _) => self.colours.stroke,
            (_, Some("default")) | (_, None) => usual,
            (_, Some(colour)) => read_colour(colour),
        }
    }

    fn node(&mut self, node: &Node, grid: Grid) {
        let Grid { x, y, across, down } = grid;
        let least = across.min(down);
        let place = || {
            let (left, top) = (x + node.number("x") * across, y + node.number("y") * down);
            (left, top, node.number("w") * across, node.number("h") * down)
        };
        match &*node.name {
            "save" => self.saved.push(self.looks.clone()),
            "restore" => {
                if let Some(looks) = self.saved.pop() {
                    self.looks = looks;
                }
            }
            "path" => {
                self.path.clear();
                self.path.push_str("<path d=\"");
                for step in &node.inside {
                    let at =
                        |name_x: &str, name_y: &str| (x + step.number(name_x) * across, y + step.number(name_y) * down);
                    let ((ax, ay), (bx, by), (cx, cy)) = (at("x1", "y1"), at("x2", "y2"), at("x3", "y3"));
                    let (to_x, to_y) = at("x", "y");
                    _ = match &*step.name {
                        "move" => write!(self.path, "M{to_x} {to_y}"),
                        "line" => write!(self.path, "L{to_x} {to_y}"),
                        "quad" => write!(self.path, "Q{ax} {ay} {bx} {by}"),
                        "curve" => write!(self.path, "C{ax} {ay} {bx} {by} {cx} {cy}"),
                        "arc" => write!(
                            self.path,
                            "A{} {} {} {} {} {to_x} {to_y}",
                            step.number("rx") * across,
                            step.number("ry") * down,
                            step.number("x-axis-rotation"),
                            u8::from(step.is("large-arc-flag")),
                            u8::from(step.is("sweep-flag")),
                        ),
                        "close" => write!(self.path, "Z"),
                        _ => Ok(()),
                    };
                }
                self.path.push('"');
            }
            "rect" | "roundrect" => {
                let (left, top, w, h) = place();
                let round = match (&*node.name, node.number("arcsize")) {
                    ("rect", _) => 0.,
                    (_, 0.) => 0.15 * w.min(h),
                    (_, part) => part / 100. * w.min(h),
                };
                self.path = format!(r#"<rect x="{left}" y="{top}" width="{w}" height="{h}" rx="{round}""#);
            }
            "ellipse" => {
                let (left, top, w, h) = place();
                let (rx, ry) = (w / 2., h / 2.);
                self.path = format!(r#"<ellipse cx="{}" cy="{}" rx="{rx}" ry="{ry}""#, left + rx, top + ry);
            }
            "fillstroke" => self.paint(true, true),
            "fill" => self.paint(true, false),
            "stroke" => self.paint(false, true),
            "strokewidth" => {
                self.looks.width = node.number("width") * if node.is("fixed") { 1. } else { least };
            }
            "dashed" => self.looks.dashed = node.is("dashed"),
            "dashpattern" => {
                let pattern = node.text("pattern").unwrap_or_default();
                let lengths = pattern.split(' ').filter_map(|length| length.parse::<f32>().ok());
                let lengths: Vec<String> = lengths.map(|length| (length * least).to_string()).collect();
                self.looks.dashes = lengths.join(" ");
            }
            "strokecolor" => self.looks.stroke = self.colour(node),
            "fillcolor" => self.looks.fill = Paint::Colour(self.colour(node)),
            "fontcolor" => self.looks.letters = self.colour(node),
            "alpha" | "fillalpha" | "strokealpha" => self.looks.opacity = node.number("alpha").clamp(0., 1.),
            "linecap" => {
                self.looks.cap = match node.text("cap").as_deref() {
                    Some("round") => "round",
                    Some("square") => "square",
                    _ => "butt",
                }
            }
            "linejoin" => {
                self.looks.join = match node.text("join").as_deref() {
                    Some("round") => "round",
                    Some("bevel") => "bevel",
                    _ => "miter",
                }
            }
            "miterlimit" => self.looks.limit = node.number("limit").max(1.),
            "fontsize" => self.looks.size = node.number("size") * least,
            "fontstyle" => self.looks.marks = node.number("style") as u32,
            "text" => self.text(node, grid),
            "include-shape" if self.depth < DEEPEST => {
                let (left, top, w, h) = place();
                let name = node.text("name").unwrap_or_default();
                if let Some((_, shape)) = self.others.iter().find(|(own, _)| *own == name) {
                    let shape = shape.clone();
                    self.depth += 1;
                    self.shape(&shape, [left, top, w, h]);
                    self.depth -= 1;
                }
            }
            _ => {}
        }
    }

    fn paint(&mut self, fills: bool, strokes: bool) {
        let fill = match self.looks.fill {
            Paint::Gradient => Some(Cow::Borrowed("url(#g)")),
            Paint::Colour(colour) => colour.map(|colour| hex(colour).into()),
        };
        let fill = fill.filter(|_| fills);
        let stroke = self.looks.stroke.filter(|_| strokes && self.looks.width > 0.);
        if self.path.is_empty() || (fill.is_none() && stroke.is_none()) {
            return;
        }
        let looks = &self.looks;
        let out = &mut *self.out;
        _ = write!(out, r#"{} fill="{}""#, self.path, fill.unwrap_or("none".into()));
        if let Some(stroke) = stroke {
            _ = write!(
                out,
                r#" stroke="{}" stroke-width="{}" stroke-linecap="{}" stroke-linejoin="{}" stroke-miterlimit="{}""#,
                hex(stroke),
                looks.width,
                looks.cap,
                looks.join,
                looks.limit
            );
            if looks.dashed && !looks.dashes.is_empty() {
                _ = write!(out, r#" stroke-dasharray="{}""#, looks.dashes);
            }
        }
        if looks.opacity < 1. {
            _ = write!(out, r#" opacity="{}""#, looks.opacity);
        }
        out.push_str("/>");
    }

    fn text(&mut self, node: &Node, grid: Grid) {
        let Some(text) = node.text("str") else { return };
        let looks = &self.looks;
        let (x, y) = (
            grid.x + node.number("x") * grid.across,
            grid.y + node.number("y") * grid.down,
        );
        let anchor = match node.text("align").as_deref() {
            Some("center") => "middle",
            Some("right") => "end",
            _ => "start",
        };
        // From the line that the letters stand on.
        let drop = match node.text("valign").as_deref() {
            Some("middle") => 0.35,
            Some("bottom") => -0.2,
            _ => 0.95,
        };
        let turned = if node.is("vertical") { -90. } else { 0. } - node.number("rotation");
        _ = write!(
            self.out,
            r#"<text transform="translate({x} {y}) rotate({turned})" y="{}" font-family="Segoe UI, Arial, sans-serif" font-size="{}" font-weight="{}" font-style="{}" text-anchor="{anchor}" fill="{}">{}</text>"#,
            looks.size * drop,
            looks.size,
            if looks.marks & 1 != 0 { "bold" } else { "normal" },
            if looks.marks & 2 != 0 { "italic" } else { "normal" },
            looks.letters.map_or("none".into(), hex),
            escaped(&text)
        );
    }
}
