//! The shapes and pictures that draw.io files name without having them. Made by `scripts/pack-drawio.py`; whose they are
//! is in `NOTICE`.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

static STENCILS: &[u8] = include_bytes!("../assets/drawio/stencils.pack");
static PICTURES: &[u8] = include_bytes!("../assets/drawio/pictures.pack");

/// Bytes of one entry, unpacked.
const LARGEST: usize = 32 << 20;

/// The entries before the one that is looked for are only passed over: there are few of them.
fn find(pack: &'static [u8], mut wanted: impl FnMut(&str) -> bool) -> Option<Cow<'static, [u8]>> {
    let number = |at: usize| Some(u32::from_le_bytes(pack.get(at..at + 4)?.try_into().ok()?) as usize);
    let (count, mut at, mut found) = (number(4)?, 8, None);
    for _ in 0..count {
        let length = u16::from_le_bytes(pack.get(at..at + 2)?.try_into().ok()?) as usize;
        let name = std::str::from_utf8(pack.get(at + 2..at + 2 + length)?).ok()?;
        at += 2 + length;
        if found.is_none() && wanted(name) {
            found = Some((number(at)?, number(at + 4)?, pack.get(at + 8)? == &1));
        }
        at += 9;
    }
    let (offset, length, is_packed) = found?;
    let bytes = pack.get(at + offset..at + offset + length)?;
    if is_packed {
        let bytes = miniz_oxide::inflate::decompress_to_vec_with_limit(bytes, LARGEST).ok()?;
        return Some(bytes.into());
    }
    Some(bytes.into())
}

/// `img/lib/...`, as a file names it.
pub fn picture(path: &str) -> Option<Cow<'static, [u8]>> {
    let path = path.split_once("img/").map_or(path, |(_, path)| path);
    find(PICTURES, |name| name == path)
}

#[derive(Debug, Default)]
pub struct Node {
    pub name: Arc<str>,
    pub attributes: Vec<(Arc<str>, Value)>,
    pub inside: Vec<Node>,
}

#[derive(Debug, Clone)]
pub enum Value {
    Text(Arc<str>),
    Number(f32),
}

impl Node {
    pub fn text(&self, name: &str) -> Option<Cow<'_, str>> {
        let (_, value) = self.attributes.iter().find(|(own, _)| **own == *name)?;
        Some(match value {
            Value::Text(text) => Cow::Borrowed(text),
            Value::Number(number) => Cow::Owned(number.to_string()),
        })
    }

    pub fn number(&self, name: &str) -> f32 {
        let value = self.attributes.iter().find(|(own, _)| **own == *name);
        match value {
            Some((_, Value::Number(number))) => *number,
            Some((_, Value::Text(text))) => text.parse().unwrap_or_default(),
            None => 0.,
        }
    }

    pub fn is(&self, name: &str) -> bool {
        self.number(name) == 1.
    }

    pub fn child(&self, name: &str) -> Option<&Self> {
        self.inside.iter().find(|node| *node.name == *name)
    }
}

type Library = HashMap<String, Arc<Node>>;

/// Those that one file needs, unpacked once.
#[derive(Default)]
pub struct Stencils(HashMap<String, Option<Library>>);

impl Stencils {
    /// By the name in a style, such as `mxgraph.cisco.routers.router`.
    pub fn get(&mut self, name: &str) -> Option<Arc<Node>> {
        let name = name.to_lowercase();
        if let Some(own) = name.strip_prefix("mxgraph.own.") {
            let form = if own == "round" { "ellipse" } else { "rect" };
            let source = format!(
                r#"<shape w="1" h="1" strokewidth="inherit"><background><{form} x="0" y="0" w="1" h="1"/><fillstroke/></background></shape>"#
            );
            return crate::stencil::from_xml(&source).map(Arc::new);
        }
        let (library, _) = name.rsplit_once('.')?;
        let file = library.strip_prefix("mxgraph.")?;
        let shapes = self.0.entry(library.to_owned()).or_insert_with(|| {
            // The file has the name of the library with other marks: `pid/pumps_iso` is `pid.pumps_-_iso`.
            let plain = |name: &str| name.to_lowercase().replace(['/', '.'], ".").replace("_-_", "_");
            let bytes = find(STENCILS, |name| plain(name) == plain(file))
                .or_else(|| find(STENCILS, |name| plain(name).ends_with(&format!(".{}", plain(file)))))?;
            let shapes = read(&bytes)?.inside.into_iter().filter_map(|shape| {
                let name = shape.text("name")?.to_lowercase().replace(' ', "_");
                Some((format!("{library}.{name}"), Arc::new(shape)))
            });
            Some(shapes.collect())
        });
        shapes.as_ref()?.get(&name).cloned()
    }
}

/// What draws, and has places that are written as steps from the last one.
const DRAWS: [&str; 11] = [
    "move",
    "line",
    "quad",
    "curve",
    "arc",
    "rect",
    "roundrect",
    "ellipse",
    "text",
    "image",
    "include-shape",
];

/// The five streams of a library: what comes, steps across, steps down, other numbers, words.
fn read(bytes: &[u8]) -> Option<Node> {
    let mut streams = Vec::new();
    let mut at = 20_usize;
    for index in 0..5 {
        let length = u32::from_be_bytes(bytes.get(index * 4..index * 4 + 4)?.try_into().ok()?) as usize;
        streams.push(bytes.get(at..at.checked_add(length)?)?);
        at += length;
    }
    let mut words = std::str::from_utf8(streams[4]).ok()?.split('\0').map(Arc::<str>::from);
    let mut steps = streams[0].iter().copied();
    let mut places = [0_usize; 4];
    let mut number = |stream: usize| {
        let (mut value, mut shift) = (0_u64, 0);
        loop {
            let byte = *streams[stream].get(places[stream])?;
            places[stream] += 1;
            value |= u64::from(byte & 0x7f).checked_shl(shift)?;
            shift += 7;
            if byte & 0x80 == 0 {
                let half = (value >> 1) as i64;
                return Some(if value & 1 == 1 { -half - 1 } else { half });
            }
        }
    };
    let (mut names, mut attribute_names) = (Vec::<Arc<str>>::new(), Vec::<Arc<str>>::new());
    let (mut across, mut down) = (0_i64, 0_i64);
    let mut others: HashMap<(usize, usize), i64> = HashMap::new();
    let mut open = vec![Node::default()];
    while let Some(step) = steps.next() {
        if step == 255 {
            let done = open.pop()?;
            open.last_mut()?.inside.push(done);
            continue;
        }
        let kind = usize::from(step >> 1);
        if kind == names.len() {
            names.push(words.next()?);
        }
        let name = names.get(kind)?.clone();
        let draws = DRAWS.contains(&&*name);
        if &*name == "shape" {
            (across, down) = (0, 0);
            others.clear();
        }
        let mut node = Node {
            name,
            ..Default::default()
        };
        for _ in 0..steps.next()? {
            let index = usize::from(steps.next()?);
            if index == attribute_names.len() {
                attribute_names.push(words.next()?);
            }
            let attribute = attribute_names.get(index)?.clone();
            let value = if steps.next()? == 0 {
                Value::Text(words.next()?)
            } else {
                let sum = match &*attribute {
                    "x" | "x1" | "x2" | "x3" if draws => {
                        across += number(1)?;
                        across
                    }
                    "y" | "y1" | "y2" | "y3" if draws => {
                        down += number(2)?;
                        down
                    }
                    _ => {
                        let last = others.entry((kind, index)).or_default();
                        *last += number(3)?;
                        *last
                    }
                };
                Value::Number(sum as f32 / 1000.)
            };
            node.attributes.push((attribute, value));
        }
        if step & 1 == 1 {
            open.last_mut()?.inside.push(node);
        } else {
            open.push(node);
        }
    }
    // The library is the only one in the first.
    while open.len() > 1 {
        let done = open.pop()?;
        open.last_mut()?.inside.push(done);
    }
    open.pop()?.inside.pop()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_library_can_be_read() {
        let mut names = Vec::new();
        find(STENCILS, |name| {
            names.push(name.to_owned());
            false
        });
        assert!(names.len() > 200);
        let mut shapes = 0;
        for name in names {
            let library = read(&find(STENCILS, |own| own == name).unwrap()).expect(&name);
            assert_eq!(&*library.name, "shapes", "{name}");
            let package = library.text("name").unwrap().to_lowercase();
            let first = library.inside[0].text("name").unwrap().replace(' ', "_");
            assert!(
                Stencils::default().get(&format!("{package}.{first}")).is_some(),
                "{name}: {package}.{first}"
            );
            shapes += library.inside.len();
        }
        assert!(shapes > 9_000, "{shapes}");
    }

    #[test]
    fn finds_shapes_and_pictures_by_the_name_in_a_file() {
        let tower = Stencils::default().get("mxgraph.networks.radio_tower").unwrap();
        assert_eq!((tower.number("w"), tower.number("h")), (53.34, 98.8));
        assert!(
            picture("img/lib/clip_art/networking/Firewall_02_128x128.png")
                .unwrap()
                .starts_with(b"\x89PNG")
        );
        assert!(picture("img/lib/active_directory/generic_server.svg").is_some());
        assert!(picture("img/lib/none.svg").is_none());
        assert!(Stencils::default().get("mxgraph.none.none").is_none());
    }
}
