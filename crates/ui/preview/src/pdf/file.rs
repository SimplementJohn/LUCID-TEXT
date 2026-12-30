//! What a PDF file says about itself: its pages, its table of contents, and where its links lead. Files come from anywhere:
//! everything that can go round in a circle, or be endless, has a limit.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use gpui_kit::SharedString;
use hayro::hayro_interpret::TransformExt as _;
use hayro::hayro_syntax::object::{
    Array, Dict, MaybeRef, Name, Number, Object, ObjectIdentifier, Rect as Corners, String as Bytes,
};
use hayro::hayro_syntax::page::Page;
use hayro::hayro_syntax::{DecryptionError, LoadPdfError, Pdf};
use hayro::kurbo::{Affine, Point};
use ui_kit::tr;

use crate::contents::Entry;
use crate::route::Rect;

/// Pixels for each point, as at 96 dots per inch.
pub const POINT: f32 = 96. / 72.;
/// Between two pages.
pub const GAP: f32 = 16.;
/// Pixels of one side of a page.
const LARGEST: f32 = 20_000.;
const MOST_ENTRIES: usize = 10_000;
const MOST_LEVELS: usize = 32;
/// Letters of a title.
const LONGEST_TITLE: usize = 300;
/// Names of places, and nodes of their tree.
const MOST_NAMES: usize = 200_000;
/// Of one page.
const MOST_LINKS: usize = 2_000;
const LONGEST_ADDRESS: usize = 4_096;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Trouble {
    Unreadable,
    /// It wants a password, or another one.
    Locked,
    /// Locked in a way that nobody here can open.
    Strange,
}

/// A place in the file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub page: usize,
    /// In pixels from the corner of the page, where it says so.
    pub x: Option<f32>,
    pub y: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Spot(Spot),
    /// Only http, https and mailto.
    Web(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    /// In pixels from the corner of the page.
    pub place: Rect,
    pub target: Target,
}

pub struct Paper {
    pub pdf: Pdf,
    /// The pages, one below the other, in the middle.
    pub pages: Vec<Rect>,
    /// What it is, for the strip above.
    pub about: String,
    pub entries: Arc<[Entry]>,
    /// Where each entry leads. Some are only a title.
    pub spots: Vec<Option<Spot>>,
    numbers: HashMap<ObjectIdentifier, usize>,
    names: OnceLock<HashMap<Vec<u8>, Spot>>,
}

impl Paper {
    /// Slow. The password is only used here.
    pub fn read(bytes: Arc<Vec<u8>>, password: &str) -> Result<Self, Trouble> {
        let pdf = Pdf::new_with_password(bytes, password).map_err(|error| match error {
            LoadPdfError::Decryption(DecryptionError::PasswordProtected) => Trouble::Locked,
            LoadPdfError::Decryption(_) => Trouble::Strange,
            LoadPdfError::Invalid => Trouble::Unreadable,
        })?;
        let mut top = 0.;
        let place = |page: &Page| {
            let (width, height) = page.render_dimensions();
            // One without a size would stop everything.
            let [w, h] = [width, height].map(|side| (side * POINT).clamp(1., LARGEST));
            let place = Rect {
                x: -w / 2.,
                y: top,
                w,
                h,
            };
            top += h + GAP;
            place
        };
        let pages: Vec<Rect> = pdf.pages().iter().map(place).collect();
        let first = pages.first().ok_or(Trouble::Unreadable)?;
        // In millimetres, as paper is sold.
        let [wide, high] = [first.w, first.h].map(|side| (side * 25.4 / 96.).round());
        let numbers = pdf.pages().iter().enumerate();
        let numbers = numbers
            .filter_map(|(index, page)| Some((page.raw().obj_id()?, index)))
            .collect();
        let mut paper = Self {
            about: format!("PDF · {wide} × {high} mm"),
            pages,
            entries: Arc::default(),
            spots: Vec::new(),
            numbers,
            names: OnceLock::new(),
            pdf,
        };
        let (entries, spots) = paper.outline().into_iter().unzip::<_, _, Vec<_>, Vec<_>>();
        // Titles that all lead nowhere are no table of contents.
        if spots.iter().any(Option::is_some) {
            (paper.entries, paper.spots) = (entries.into(), spots);
        }
        Ok(paper)
    }

    fn catalog(&self) -> Option<Dict<'_>> {
        let xref = self.pdf.xref();
        xref.get(xref.root_id())
    }

    /// What the author of a protected file allows. The library knows it, but does not tell.
    pub fn may_print(&self) -> bool {
        /// The third bit of the rights.
        const PRINT: i64 = 4;
        self.rights().is_none_or(|rights| rights & PRINT != 0)
    }

    /// `None`: the file is not protected.
    pub fn rights(&self) -> Option<i64> {
        let bytes: &[u8] = self.pdf.data().as_ref();
        let key = b"/Encrypt";
        // The last one counts: a file may have been changed by adding to its end.
        // Not the longer names that begin like it.
        let is_key = |part: &[u8]| part.starts_with(key) && !part[key.len()].is_ascii_alphabetic();
        let at = bytes.windows(key.len() + 1).rposition(is_key)?;
        let after = &bytes[at + key.len()..];
        let text = |bytes: &[u8]| -> String { bytes.iter().map(|byte| char::from(*byte)).collect() };
        let start = text(&after[..after.len().min(64)]);
        if start.trim_start().starts_with("<<") {
            // Written right here, among names and scrambled bytes.
            let inside = text(&after[..after.len().min(4_096)]);
            inside.match_indices("/P").find_map(|(at, _)| {
                let rest = inside[at + 2..].trim_start();
                let end = rest.find(|letter: char| !letter.is_ascii_digit() && letter != '-');
                rest[..end.unwrap_or(rest.len())].parse().ok()
            })
        } else {
            let mut words = start.split_ascii_whitespace();
            let numbers = (words.next().map(str::parse), words.next().map(str::parse));
            let (Some(Ok(number)), Some(Ok(generation))) = numbers else {
                return None;
            };
            let rights = self
                .pdf
                .xref()
                .get::<Dict<'_>>(ObjectIdentifier::new(number, generation));
            rights.and_then(|rights| rights.get::<i64>(b"P".as_slice()))
        }
    }

    /// From the points of the page to the pixels of [`Self::pages`].
    pub fn to_pixels(page: &Page) -> Affine {
        Affine::scale(f64::from(POINT)) * page.initial_transform(true).to_kurbo()
    }

    fn outline(&self) -> Vec<(Entry, Option<Spot>)> {
        let mut found = Vec::new();
        let mut seen = HashSet::new();
        let first = self
            .catalog()
            .and_then(|catalog| catalog.get::<Dict>("Outlines"))
            .and_then(|outlines| outlines.get::<Dict>("First"));
        // Those that wait for the ones inside of the entry before them.
        let mut rest: Vec<(Dict, usize)> = first.into_iter().map(|first| (first, 0)).collect();
        while let Some((item, level)) = rest.pop() {
            if found.len() >= MOST_ENTRIES {
                break;
            }
            // One that was there already begins a circle. One without a number cannot.
            if item.obj_id().is_some_and(|id| !seen.insert(id)) {
                continue;
            }
            let title = item.get::<Bytes>("Title").map(|title| text(title.as_bytes()));
            let title = title.as_deref().map(one_line).unwrap_or_default();
            let title = if title.is_empty() { "…".into() } else { title.into() };
            found.push((Entry { level, title }, self.leads_to(&item)));
            rest.extend(item.get::<Dict>("Next").map(|next| (next, level)));
            if level < MOST_LEVELS {
                rest.extend(item.get::<Dict>("First").map(|first| (first, level + 1)));
            }
        }
        found
    }

    /// Of an entry or a link, which say it in the same way.
    fn leads_to(&self, item: &Dict) -> Option<Spot> {
        if let Some(destination) = item.get::<Object>("Dest") {
            return self.spot(destination);
        }
        let action = item.get::<Dict>("A")?;
        let kind = action.get::<Name>("S")?;
        (kind.as_ref() == b"GoTo").then(|| self.spot(action.get::<Object>("D")?))?
    }

    fn spot(&self, destination: Object) -> Option<Spot> {
        match destination {
            Object::Array(array) => self.exact(&array),
            Object::String(name) => self.names().get(name.as_bytes()).copied(),
            Object::Name(name) => self.names().get(name.as_ref()).copied(),
            _ => None,
        }
    }

    /// `[page /XYZ left top zoom]` and its relatives.
    fn exact(&self, array: &Array) -> Option<Spot> {
        let page = match array.raw_iter().next()? {
            MaybeRef::Ref(page) => *self.numbers.get(&page.into())?,
            MaybeRef::NotRef(Object::Number(number)) => usize::try_from(number.as_i64()).ok()?,
            MaybeRef::NotRef(_) => return None,
        };
        let sheet = self.pdf.pages().get(page)?;
        let mut parts = array.iter::<Object>().skip(1);
        let kind = parts.next().and_then(Object::into_name);
        let numbers: Vec<Option<f64>> = parts
            .take(4)
            .map(|part| part.into_number().map(|number: Number| number.as_f64()))
            .collect();
        let number = |index: usize| {
            numbers
                .get(index)
                .copied()
                .flatten()
                .filter(|number| number.is_finite())
        };
        let (left, top) = match kind.as_ref().map(AsRef::as_ref) {
            Some(b"XYZ") => (number(0), number(1)),
            Some(b"FitH" | b"FitBH") => (None, number(0)),
            Some(b"FitV" | b"FitBV") => (number(0), None),
            Some(b"FitR") => (number(0), number(3)),
            _ => (None, None),
        };
        let paper = sheet.intersected_crop_box();
        let at = Self::to_pixels(sheet) * Point::new(left.unwrap_or(paper.x0), top.unwrap_or(paper.y1));
        // On a page that lies on its side, across is down.
        let is_turned = matches!(
            sheet.rotation(),
            hayro::hayro_syntax::page::Rotation::Horizontal | hayro::hayro_syntax::page::Rotation::FlippedHorizontal
        );
        let (x, y) = if is_turned { (top, left) } else { (left, top) };
        let place = self.pages[page];
        Some(Spot {
            page,
            x: x.map(|_| (at.x as f32).clamp(0., place.w)),
            y: y.map(|_| (at.y as f32).clamp(0., place.h)),
        })
    }

    /// The places that have a name. Only read when something asks for one.
    fn names(&self) -> &HashMap<Vec<u8>, Spot> {
        self.names.get_or_init(|| {
            let mut found = HashMap::new();
            let Some(catalog) = self.catalog() else { return found };
            let mut add = |name: &[u8], place: Object| {
                let array = match place {
                    Object::Array(array) => Some(array),
                    Object::Dict(dict) => dict.get::<Array>("D"),
                    _ => None,
                };
                if let Some(spot) = array.and_then(|array| self.exact(&array)) {
                    found.entry(name.to_vec()).or_insert(spot);
                }
            };
            // The old way, before PDF 1.2.
            if let Some(old) = catalog.get::<Dict>("Dests") {
                for name in old.keys().take(MOST_NAMES) {
                    if let Some(place) = old.get::<Object>(name.as_ref()) {
                        add(name.as_ref(), place);
                    }
                }
            }
            let root = catalog
                .get::<Dict>("Names")
                .and_then(|names| names.get::<Dict>("Dests"));
            let mut rest: Vec<Dict> = root.into_iter().collect();
            let (mut seen, mut left) = (HashSet::new(), MOST_NAMES);
            while let Some(node) = rest.pop() {
                if left == 0 {
                    break;
                }
                left -= 1;
                if node.obj_id().is_some_and(|id| !seen.insert(id)) {
                    continue;
                }
                if let Some(names) = node.get::<Array>("Names") {
                    let mut pairs = names.iter::<Object>();
                    while let (Some(name), Some(place)) = (pairs.next(), pairs.next()) {
                        if left == 0 {
                            break;
                        }
                        left -= 1;
                        if let Object::String(name) = name {
                            add(name.as_bytes(), place);
                        }
                    }
                }
                if let Some(kids) = node.get::<Array>("Kids") {
                    rest.extend(kids.iter::<Object>().filter_map(Object::into_dict).take(left));
                }
            }
            found
        })
    }

    /// Slow.
    pub fn links(&self, page: usize) -> Vec<Link> {
        let Some((sheet, own)) = self.pdf.pages().get(page).zip(self.pages.get(page)) else {
            return Vec::new();
        };
        let Some(notes) = sheet.raw().get::<Array>("Annots") else {
            return Vec::new();
        };
        let to_pixels = Self::to_pixels(sheet);
        let link = |note: Dict| {
            if note.get::<Name>("Subtype")?.as_ref() != b"Link" {
                return None;
            }
            let corners = note.get::<Corners>("Rect")?;
            let [a, b] = [(corners.x0, corners.y0), (corners.x1, corners.y1)].map(|at| to_pixels * Point::from(at));
            let [left, right] = [a.x.min(b.x), a.x.max(b.x)].map(|x| (x as f32).clamp(0., own.w));
            let [top, bottom] = [a.y.min(b.y), a.y.max(b.y)].map(|y| (y as f32).clamp(0., own.h));
            let place = Rect {
                x: left,
                y: top,
                w: right - left,
                h: bottom - top,
            };
            if place.w < 1. || place.h < 1. {
                return None;
            }
            let target = match self.leads_to(&note) {
                Some(spot) => Target::Spot(spot),
                None => {
                    let action = note.get::<Dict>("A")?;
                    if action.get::<Name>("S")?.as_ref() != b"URI" {
                        return None;
                    }
                    Target::Web(web(action.get::<Bytes>("URI")?.as_bytes())?)
                }
            };
            Some(Link { place, target })
        };
        let notes = notes.iter::<Object>().filter_map(Object::into_dict);
        notes.take(MOST_LINKS).filter_map(link).collect()
    }
}

/// The address, when it is one that may leave the program: a page, or a letter to write.
fn web(address: &[u8]) -> Option<String> {
    let address = std::str::from_utf8(address).ok()?.trim();
    let begins = |scheme: &str| {
        address
            .get(..scheme.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
    };
    let scheme = ["http://", "https://", "mailto:"]
        .into_iter()
        .find(|scheme| begins(scheme))?;
    let is_right = address.len() <= LONGEST_ADDRESS && !address.contains(char::is_control);
    is_right.then(|| format!("{scheme}{}", &address[scheme.len()..]))
}

/// As the format writes texts that are shown: in UTF-16 or UTF-8 with a mark, or with a table of its own.
fn text(bytes: &[u8]) -> String {
    let wide = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|pair| unit(*pair)).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xfe, 0xff, rest @ ..] => wide(rest, u16::from_be_bytes),
        [0xff, 0xfe, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => bytes.iter().map(|byte| own_letter(*byte)).collect(),
    }
}

/// Of PDFDocEncoding: Latin 1 with other letters at the places that it leaves free.
fn own_letter(byte: u8) -> char {
    const LOW: [char; 8] = ['˘', 'ˇ', 'ˆ', '˙', '˝', '˛', '˚', '˜'];
    const HIGH: [char; 33] = [
        '•', '†', '‡', '…', '—', '–', 'ƒ', '⁄', '‹', '›', '−', '‰', '„', '“', '”', '‘', '’', '‚', '™', 'ﬁ', 'ﬂ', 'Ł',
        'Œ', 'Š', 'Ÿ', 'Ž', 'ı', 'ł', 'œ', 'š', 'ž', '\u{fffd}', '€',
    ];
    match byte {
        0x18..=0x1f => LOW[usize::from(byte - 0x18)],
        0x80..=0xa0 => HIGH[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

fn one_line(title: &str) -> String {
    let title = title.replace(|letter: char| letter.is_control(), " ");
    let words: Vec<&str> = title.split_whitespace().collect();
    words.join(" ").chars().take(LONGEST_TITLE).collect()
}

/// Of a link, for the hint.
pub fn describe(target: &Target) -> SharedString {
    match target {
        Target::Spot(spot) => format!("{} {}", tr("Page", "Page"), spot.page + 1).into(),
        Target::Web(address) if address.chars().count() > 120 => {
            // The end counts as well: the name of the computer is at the start.
            format!("{}…", address.chars().take(120).collect::<String>()).into()
        }
        Target::Web(address) => address.clone().into(),
    }
}

#[cfg(test)]
mod tests {
    // Not the one of GPUI.
    use core::prelude::v1::test;

    use super::*;
    use crate::pdf::tests::{file, read};

    fn titles(paper: &Paper) -> Vec<(usize, &str, Option<Spot>)> {
        let entries = paper.entries.iter().zip(&paper.spots);
        entries
            .map(|(entry, spot)| (entry.level, entry.title.as_ref(), *spot))
            .collect()
    }

    fn at(page: usize, x: Option<f32>, y: Option<f32>) -> Option<Spot> {
        Some(Spot { page, x, y })
    }

    /// Two pages of 300 × 150 points, the second one on its side, and what is given.
    fn with(catalog: &str, more: &[&str]) -> Paper {
        let mut objects = vec![
            format!("<</Type/Catalog/Pages 2 0 R{catalog}>>"),
            "<</Type/Pages/Count 2/Kids[3 0 R 4 0 R]>>".to_owned(),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 150]>>".to_owned(),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 150]/Rotate 90>>".to_owned(),
        ];
        objects.extend(more.iter().map(|object| (*object).to_owned()));
        read(&file(&objects))
    }

    #[test]
    fn every_kind_of_place_is_found() {
        let paper = with(
            "/Outlines 5 0 R/Dests<</old[4 0 R/Fit]>>/Names<</Dests 6 0 R>>",
            &[
                "<</First 8 0 R>>",
                "<</Kids[7 0 R 6 0 R]>>",
                "<</Names[(a)[3 0 R/FitH 75](b)<</D[3 0 R/XYZ 30 150 0]>>]>>",
                "<</Title(Exact)/Dest[3 0 R/XYZ 30 75 null]/Next 9 0 R/First 14 0 R/Count -1>>",
                "<</Title(Named)/Dest(a)/Next 10 0 R>>",
                "<</Title(In a dictionary)/A<</S/GoTo/D(b)>>/Next 11 0 R>>",
                "<</Title(Old)/Dest/old/Next 12 0 R>>",
                "<</Title(By its number)/Dest[1/XYZ 30 75 0]/Next 13 0 R>>",
                "<</Title(Nowhere)/Dest(none)>>",
                "<</Title(Inside)/A<</S/GoTo/D[3 0 R/FitR 30 0 90 150]>>>>",
            ],
        );
        assert_eq!(
            titles(&paper),
            [
                (0, "Exact", at(0, Some(40.), Some(100.))),
                (1, "Inside", at(0, Some(40.), Some(0.))),
                (0, "Named", at(0, None, Some(100.))),
                (0, "In a dictionary", at(0, Some(40.), Some(0.))),
                (0, "Old", at(1, None, None)),
                // Turned to the right, what was at the left is at the top.
                (0, "By its number", at(1, Some(100.), Some(40.))),
                (0, "Nowhere", None),
            ]
        );
    }

    #[test]
    fn a_circle_ends() {
        let paper = with(
            "/Outlines 5 0 R",
            &[
                "<</First 6 0 R>>",
                "<</Title(One)/Dest[0/Fit]/First 6 0 R/Next 7 0 R>>",
                "<</Title(Two)/First 6 0 R/Next 6 0 R>>",
            ],
        );
        assert_eq!(titles(&paper).len(), 2);
        // A tree of names that is its own child.
        let names = with(
            "/Outlines 5 0 R/Names<</Dests 6 0 R>>",
            &["<</First 7 0 R>>", "<</Kids[6 0 R 6 0 R]>>", "<</Title(A)/Dest(x)>>"],
        );
        assert_eq!(names.entries.len(), 0);
        // Too many, and too deep.
        let many: Vec<String> = (0..MOST_ENTRIES + 50)
            .map(|index| format!("<</Title(T)/Dest[0/Fit]/First {} 0 R>>", 7 + index))
            .collect();
        let mut more = vec!["<</First 6 0 R>>"];
        more.extend(many.iter().map(String::as_str));
        assert_eq!(with("/Outlines 5 0 R", &more).entries.len(), MOST_LEVELS + 1);
    }

    #[test]
    fn titles_are_read_in_every_writing() {
        assert_eq!(text(b"\xfe\xff\x00\xc9\x00t\x00\xe9"), "Été");
        assert_eq!(text(b"\xff\xfe\xc9\x00"), "É");
        assert_eq!(text("\u{feff}Été ☀".as_bytes()), "Été ☀");
        assert_eq!(text(b"\xc9t\xe9 \x84 \x9c\x93\xa0"), "Été — œﬁ€");
        // Half a letter at the end.
        assert_eq!(text(b"\xfe\xff\x00A\x00"), "A");
        assert_eq!(one_line("  a\r\n b\0 "), "a b");
    }

    #[test]
    fn links_lead_inside_or_to_the_web() {
        let note = |rect: &str, rest: &str| format!("<</Subtype/Link/Rect[{rect}]{rest}>>");
        let uri = |uri: &str| note("0 0 30 15", &format!("/A<</S/URI/URI({uri})>>"));
        let notes = [
            note("30 30 60 45", "/Dest[1/Fit]"),
            uri("HTTPS://example.org/a"),
            uri("mailto:ada@example.org"),
            uri("file:///C:/Windows/System32/calc.exe"),
            uri("javascript:alert\\(1\\)"),
            uri("\\\\\\\\server\\\\share"),
            uri("https://a.example/\\012b"),
            note("0 0 30 15", "/A<</S/Launch/F(calc.exe)>>"),
            note("900 900 990 990", "/Dest[1/Fit]"),
            "<</Subtype/Text/Rect[0 0 9 9]/Dest[1/Fit]>>".to_owned(),
        ];
        let paper = read(&file(&[
            "<</Type/Catalog/Pages 2 0 R>>".to_owned(),
            "<</Type/Pages/Count 2/Kids[3 0 R 4 0 R]>>".to_owned(),
            format!(
                "<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 150]/Annots[{}]>>",
                notes.concat()
            ),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 150]>>".to_owned(),
        ]));
        let links = paper.links(0);
        let targets: Vec<&Target> = links.iter().map(|link| &link.target).collect();
        assert_eq!(
            targets,
            [
                &Target::Spot(Spot {
                    page: 1,
                    x: None,
                    y: None
                }),
                &Target::Web("https://example.org/a".into()),
                &Target::Web("mailto:ada@example.org".into()),
            ]
        );
        let place = links[0].place;
        assert_eq!((place.x, place.y, place.w, place.h), (40., 140., 40., 20.));
        assert!(paper.links(1).is_empty() && paper.links(9).is_empty());
    }
}
