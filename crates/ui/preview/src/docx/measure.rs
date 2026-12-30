//! How wide and how high letters are. Word adds up the widths of single letters, and so do we: a line then breaks where
//! it does in Word, and each width is asked for only once.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::{
    Font, FontFeatures, FontId, FontStyle, FontWeight, SharedString, TextRun, TextSystem, WindowTextSystem, px,
};

use super::model::{Document, Look, LookId};

/// Letters are measured this large, in pixels.
const LARGE: f32 = 100.;

/// What stands in for the fonts of Word where they are not installed.
const INSTEAD: [(&str, &[&str]); 12] = [
    ("Calibri", &["Carlito", "Segoe UI", "Open Sans", "Liberation Sans"]),
    ("Calibri Light", &["Carlito", "Segoe UI Light", "Liberation Sans"]),
    ("Aptos", &["Calibri", "Carlito", "Segoe UI"]),
    ("Aptos Display", &["Calibri Light", "Calibri", "Carlito", "Segoe UI"]),
    ("Cambria", &["Caladea", "Georgia", "Liberation Serif"]),
    ("Cambria Math", &["Cambria", "Caladea", "Liberation Serif"]),
    ("Times New Roman", &["Liberation Serif", "Tinos", "DejaVu Serif"]),
    ("Times", &["Times New Roman", "Liberation Serif"]),
    ("Arial", &["Liberation Sans", "Arimo", "DejaVu Sans"]),
    ("Helvetica", &["Arial", "Liberation Sans"]),
    ("Courier New", &["Liberation Mono", "Cousine", "DejaVu Sans Mono"]),
    ("Courier", &["Courier New", "Liberation Mono"]),
];
const SERIFS: [&str; 5] = [
    "Times New Roman",
    "Liberation Serif",
    "DejaVu Serif",
    "Noto Serif",
    "Georgia",
];
const PLAIN: [&str; 5] = ["Arial", "Liberation Sans", "DejaVu Sans", "Noto Sans", "Segoe UI"];
const MONO: [&str; 4] = ["Courier New", "Liberation Mono", "DejaVu Sans Mono", "Consolas"];

struct Face {
    font: Font,
    id: FontId,
    /// Of the first letters of all alphabets, for one pixel of size. Not a number: not asked yet.
    plain: [f32; 256],
    others: HashMap<char, f32>,
    ascent: f32,
    /// With the space that the font wants between two lines.
    descent: f32,
}

/// The height of a line for one look.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Height {
    pub above: f32,
    pub below: f32,
}

pub struct Measure {
    text: Arc<TextSystem>,
    lines: WindowTextSystem,
    faces: Vec<Face>,
    known: HashMap<(Arc<str>, bool, bool), usize>,
    /// The face of each look, and its size.
    looks: Vec<Option<(usize, f32)>>,
    names: HashMap<Arc<str>, SharedString>,
}

fn font(family: SharedString, bold: bool, italic: bool) -> Font {
    Font {
        family,
        // Word has none of these, unless the user asks for them.
        features: FontFeatures(Arc::new(
            ["kern", "liga", "calt"].map(|name| (name.to_owned(), 0)).to_vec(),
        )),
        fallbacks: None,
        weight: if bold { FontWeight::BOLD } else { FontWeight::NORMAL },
        style: if italic { FontStyle::Italic } else { FontStyle::Normal },
    }
}

/// Letters whose form or place depends on the others.
fn is_joined(letter: char) -> bool {
    matches!(letter, '\u{300}'..='\u{36f}' | '\u{590}'..='\u{1cff}' | '\u{200c}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
        | '\u{fb1d}'..='\u{fdff}' | '\u{fe00}'..='\u{fe0f}' | '\u{fe70}'..='\u{fefe}' | '\u{1f000}'..='\u{1faff}')
}

impl Measure {
    pub fn new(text: Arc<TextSystem>) -> Self {
        Self {
            lines: WindowTextSystem::new(text.clone()),
            text,
            faces: Vec::new(),
            known: HashMap::new(),
            looks: Vec::new(),
            names: HashMap::new(),
        }
    }

    fn is_installed(&self, name: &str) -> bool {
        let wanted = font(name.to_owned().into(), false, false);
        let id = self.text.resolve_font(&wanted);
        // Another font comes in its place, and is named then.
        self.text
            .get_font_for_id(id)
            .is_some_and(|found| found.family == wanted.family)
    }

    /// The font to draw with, for the one that a document names.
    fn family(&mut self, document: &Document, name: &Arc<str>) -> SharedString {
        if let Some(found) = self.names.get(name) {
            return found.clone();
        }
        let about = document.fonts.get(name);
        let own = INSTEAD.iter().find(|(own, _)| own.eq_ignore_ascii_case(name));
        let last: &[&str] = match about {
            Some(about) if about.is_mono => &MONO,
            Some(about) if about.has_serifs => &SERIFS,
            _ => &PLAIN,
        };
        let mut names = std::iter::once(&**name)
            .chain(own.into_iter().flat_map(|(_, names)| names.iter().copied()))
            .chain(
                about
                    .into_iter()
                    .flat_map(|about| about.names.iter().map(String::as_str)),
            )
            .chain(last.iter().copied());
        let found = names.find(|name| !name.is_empty() && self.is_installed(name));
        let found: SharedString = found.unwrap_or(&**name).to_owned().into();
        self.names.insert(name.clone(), found.clone());
        found
    }

    fn face(&mut self, document: &Document, look: &Look) -> usize {
        let key = (look.font.clone(), look.bold, look.italic);
        if let Some(index) = self.known.get(&key) {
            return *index;
        }
        let family = self.family(document, &look.font);
        let font = font(family, look.bold, look.italic);
        let id = self.text.resolve_font(&font);
        let size = px(LARGE);
        let ascent = f32::from(self.text.ascent(id, size)) / LARGE;
        // The whole line, as the system would set it, has the space between lines as well.
        let run = run(&font, 1);
        let line = self.lines.layout_line("x", size, &[run], None);
        let high = f32::from(line.ascent + line.descent.abs()) / LARGE;
        let descent = f32::from(self.text.descent(id, size)).abs() / LARGE;
        self.faces.push(Face {
            font,
            id,
            plain: [f32::NAN; 256],
            others: HashMap::new(),
            ascent,
            descent: (high - ascent).max(descent),
        });
        self.known.insert(key, self.faces.len() - 1);
        self.faces.len() - 1
    }

    fn of(&mut self, document: &Document, look: LookId) -> (usize, f32) {
        let index = look as usize;
        if self.looks.len() <= index {
            self.looks.resize(document.looks.len().max(index + 1), None);
        }
        if let Some(found) = self.looks[index] {
            return found;
        }
        let own = &document.looks[index];
        let found = (self.face(document, own), own.shown_size());
        self.looks[index] = Some(found);
        found
    }

    pub fn font(&mut self, document: &Document, look: LookId) -> Font {
        let (face, _) = self.of(document, look);
        self.faces[face].font.clone()
    }

    pub fn height(&mut self, document: &Document, look: LookId) -> Height {
        let (face, size) = self.of(document, look);
        let (face, lift) = (&self.faces[face], document.looks[look as usize].lift());
        // A raised letter needs only what it takes itself.
        Height {
            above: (face.ascent * size + lift).max(0.),
            below: (face.descent * size - lift).max(0.),
        }
    }

    pub fn width(&mut self, document: &Document, look: LookId, text: &str) -> f32 {
        let (face, size) = self.of(document, look);
        let spacing = document.looks[look as usize].spacing;
        let mut width = 0.;
        if text.bytes().all(|byte| byte < 128) {
            for byte in text.bytes() {
                width += self.letter(face, char::from(byte));
            }
        } else if text.chars().any(is_joined) {
            let run = run(&self.faces[face].font, text.len());
            width = f32::from(self.lines.layout_line(text, px(LARGE), &[run], None).width) / LARGE;
        } else {
            for letter in text.chars() {
                width += self.letter(face, letter);
            }
        }
        let between = if spacing == 0 {
            0.
        } else {
            spacing as f32 / 15. * text.chars().count() as f32
        };
        (width * size + between).max(0.)
    }

    /// For one pixel of size.
    fn letter(&mut self, face: usize, letter: char) -> f32 {
        let code = letter as usize;
        let own = &self.faces[face];
        let known = match own.plain.get(code) {
            Some(width) if width.is_nan() => None,
            Some(width) => Some(*width),
            None => own.others.get(&letter).copied(),
        };
        if let Some(width) = known {
            return width;
        }
        let id = own.id;
        let width = match letter {
            '\u{200b}' | '\u{2060}' | '\u{feff}' => 0.,
            // Others may be in another font, which only the whole way of a line finds.
            ' '..='~' => {
                let size = self.text.advance(id, px(LARGE), letter);
                size.map_or(LARGE / 2., |size| f32::from(size.width)) / LARGE
            }
            _ => f32::from(self.text.layout_width(id, px(LARGE), letter)) / LARGE,
        };
        let own = &mut self.faces[face];
        match own.plain.get_mut(code) {
            Some(place) => *place = width,
            None => _ = own.others.insert(letter, width),
        }
        width
    }
}

fn run(font: &Font, len: usize) -> TextRun {
    TextRun {
        len,
        font: font.clone(),
        color: ui_kit::theme::text().into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}
