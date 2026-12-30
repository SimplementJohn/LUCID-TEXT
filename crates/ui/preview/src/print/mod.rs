//! The same things on paper: always dark on white, with letters that stay letters.

mod diagram;
mod markdown;
mod pictures;
mod rich;
mod text;
mod word;

use std::sync::Arc;

use gpui_kit::RenderImage;
use ui_kit::{fonts, theme, tr};
use win::print::{Colour, Face, Mark, Pages, Paper, Pixels, Sheet};

pub use text::print_text;

pub(crate) use diagram::DiagramPages;
pub(crate) use markdown::MarkdownPages;
pub(crate) use pictures::{PdfPages, PicturePages};
pub(crate) use word::WordPages;

use crate::pictures::Loaded;
use crate::route::Rect;
use rich::Ruler;

/// What can be given to a printer, or why it cannot.
pub type Printable = Result<Box<dyn Pages>, &'static str>;

/// Dots of a picture for each pixel of the page, which has 96 to an inch.
pub(crate) const DOTS: f32 = 300. / 96.;
/// 15 and 10 millimetres.
const MARGIN: f32 = 57.;
const NARROW: f32 = 38.;
/// Below the last line, for the name of the file and the number of the page.
const FOOT: f32 = 72.;
const FOOT_SIZE: f32 = 10.5;

/// Nothing is there yet, or nothing of it can be shown.
pub(crate) fn nothing() -> &'static str {
    tr("Il n’y a rien à imprimer", "There is nothing to print")
}

fn ink() -> Colour {
    theme::paper_ink().into()
}

fn faint() -> Colour {
    theme::paper_faint().into()
}

fn face(family: &str, size: f32, weight: u16, is_italic: bool) -> Arc<Face> {
    Arc::new(Face {
        family: family.into(),
        size,
        weight,
        is_italic,
        spacing: 0.,
        is_loose: false,
    })
}

fn block(place: Rect, colour: Colour) -> Mark {
    let (left, top, right, bottom) = (place.x, place.y, place.right(), place.bottom());
    Mark::Fill {
        points: vec![(left, top), (right, top), (right, bottom), (left, bottom)],
        colour,
    }
}

fn line(from: (f32, f32), to: (f32, f32), width: f32, colour: Colour) -> Mark {
    Mark::Line {
        points: vec![from, to],
        width,
        colour,
        dash: None,
    }
}

struct Shot(Arc<RenderImage>);

impl AsRef<[u8]> for Shot {
    fn as_ref(&self) -> &[u8] {
        self.0.as_bytes(0).unwrap_or_default()
    }
}

fn shot(image: &Arc<RenderImage>, place: Rect, seen: Rect) -> Mark {
    let size = image.size(0);
    let edges = |place: Rect| [place.x, place.y, place.right(), place.bottom()];
    Mark::Picture {
        place: edges(place),
        seen: edges(seen),
        width: size.width.0 as u32,
        height: size.height.0 as u32,
        pixels: Pixels(Arc::new(Shot(image.clone()))),
    }
}

/// With no more dots than the printer can use.
fn picture(loaded: &Loaded, place: Rect, seen: Rect) -> Mark {
    shot(loaded.fitting(place.w * DOTS), place, seen)
}

fn move_by(mark: &mut Mark, dx: f32, dy: f32) {
    match mark {
        Mark::Text { x, base, .. } => {
            *x += dx;
            *base += dy;
        }
        Mark::Fill { points, .. } | Mark::Line { points, .. } => {
            for (x, y) in points {
                *x += dx;
                *y += dy;
            }
        }
        Mark::Picture { place, seen, .. } => {
            for edges in [place, seen] {
                edges[0] += dx;
                edges[1] += dy;
                edges[2] += dx;
                edges[3] += dy;
            }
        }
    }
}

/// What is inside of the margins of a page with text.
fn body(paper: Paper) -> Rect {
    let side = MARGIN.max(paper.edge);
    let foot = FOOT.max(paper.edge + FOOT_SIZE * 2.);
    Rect {
        x: side,
        y: side,
        w: (paper.width - 2. * side).max(60.),
        h: (paper.height - side - foot).max(60.),
    }
}

/// The name of the file and the number of the page, below the text.
fn foot(ruler: &Ruler, paper: Paper, name: &str, index: usize, count: usize) -> Vec<Mark> {
    let body = body(paper);
    let base = body.bottom() + 24.;
    let face = face(fonts::text(), FOOT_SIZE, 400, false);
    let number = format!("{} / {count}", index + 1);
    let right = body.right() - ruler.width(&number, &face);
    let mut name = name.to_owned();
    while name.chars().count() > 4 && body.x + ruler.width(&name, &face) > right - 20. {
        name = name.chars().take(name.chars().count() * 9 / 10 - 1).collect::<String>() + "…";
    }
    let text = |x: f32, text: String| Mark::Text {
        x,
        base,
        text,
        face: face.clone(),
        colour: faint(),
    };
    vec![text(body.x, name), text(right, number)]
}

/// Drawings have sharp lines at every size, but nobody wants huge letters.
const DRAWING: f32 = 1.8;
/// Pictures would only show their dots.
const DOTTED: f32 = 1.;

/// Something of this size in the middle of a sheet, which lies when it is wide. `most`: how much larger it may become.
fn fitted(paper: Paper, width: f32, height: f32, most: f32) -> (Sheet, Rect) {
    let is_turned = (width > height) != (paper.width > paper.height);
    let (across, down) = if is_turned {
        (paper.height, paper.width)
    } else {
        (paper.width, paper.height)
    };
    let edge = NARROW.max(paper.edge);
    let (width, height) = (width.max(0.01), height.max(0.01));
    let scale = ((across - 2. * edge) / width)
        .min((down - 2. * edge) / height)
        .min(most);
    let (w, h) = (width * scale, height * scale);
    let place = Rect {
        x: (across - w) / 2.,
        y: (down - h) / 2.,
        w,
        h,
    };
    let sheet = Sheet {
        width: across,
        height: down,
        marks: Vec::new(),
    };
    (sheet, place)
}
