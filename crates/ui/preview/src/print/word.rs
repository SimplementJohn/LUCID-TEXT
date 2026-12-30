//! The pages of a Word document, as they were laid out for the screen.

use std::sync::Arc;

use gpui_kit::{Font, FontStyle, SvgRenderer, TextSystem};
use ui_kit::fonts;
use win::print::{Colour, Face, Mark, Pages, Paper, Sheet};

use super::rich::Ruler;
use super::{block, face, faint, line, picture};
use crate::docx::{
    Dash, Document, Insets, Item, Look, Outline, Page, PagesOfWord, Shades, Text, Underline, Zip, lay, load_picture,
};
use crate::route::{P, Rect};

/// Dashes are as long as the line is wide, or so many times longer.
const LONG: f32 = 4.;

pub(crate) struct WordPages {
    pub document: Arc<Document>,
    pub zip: Arc<Zip>,
    pub pages: Arc<PagesOfWord>,
    pub text: Arc<TextSystem>,
    pub svg: SvgRenderer,
}

impl Pages for WordPages {
    fn count(&mut self, _: Paper, _: &dyn Fn() -> bool) -> usize {
        // The first pages are shown before the others are laid out.
        if !self.pages.is_whole {
            self.pages = Arc::new(lay(&self.document, self.text.clone(), None));
        }
        self.pages.pages.len()
    }

    fn sheet(&mut self, index: usize) -> Option<Sheet> {
        let page = self.pages.pages.get(index)?;
        let mut pen = Pen {
            own: self,
            ruler: Ruler::new(self.text.clone()),
            shades: Shades::new(true, 0, self.document.ground),
            faces: vec![None; self.document.looks.len()],
            marks: Vec::new(),
        };
        pen.page(page);
        Some(Sheet {
            width: page.width,
            height: page.height,
            marks: pen.marks,
        })
    }
}

struct Pen<'a> {
    own: &'a WordPages,
    ruler: Ruler,
    shades: Shades,
    faces: Vec<Option<Arc<Face>>>,
    marks: Vec<Mark>,
}

fn dash(dash: Dash, width: f32) -> Option<(f32, f32)> {
    match dash {
        Dash::Solid | Dash::Double => None,
        Dash::Dotted => Some((width, width)),
        Dash::Dashed => Some((width * LONG, width * LONG)),
    }
}

impl Pen<'_> {
    fn page(&mut self, page: &Page) {
        // White needs no ink.
        if self.own.document.ground.is_some() {
            let paper = Rect {
                x: 0.,
                y: 0.,
                w: page.width,
                h: page.height,
            };
            self.marks.push(block(paper, self.shades.paper));
        }
        for item in page.behind.iter().chain(&page.items).chain(&page.front) {
            self.item(item);
        }
    }

    fn item(&mut self, item: &Item) {
        match item {
            Item::Text(text) => self.text(text),
            Item::Ground(place, colour) => self.marks.push(block(*place, self.shades.ground(*colour))),
            Item::Rule {
                from,
                to,
                width,
                dash: kind,
                colour,
            } => self.rule(*from, *to, *width, *kind, self.shades.line(*colour, None)),
            Item::Shape {
                place,
                outline,
                fill,
                line,
                arrows,
            } => self.shape(*place, outline, *fill, *line, *arrows),
            Item::Picture { place, id, cut, turns } => self.picture(*place, *id, *cut, *turns),
            Item::Letters {
                place,
                text,
                look,
                colour,
            } => self.letters(*place, text, *look as usize, *colour),
            Item::Unknown(place, name) => self.unknown(*place, name),
            Item::Link(..) => {}
        }
    }

    fn face(&mut self, look: usize) -> Arc<Face> {
        if let Some(Some(face)) = self.faces.get(look) {
            return face.clone();
        }
        let own = &self.own.document.looks[look];
        let made = Arc::new(face_of(&self.own.pages.fonts[look], own));
        if let Some(place) = self.faces.get_mut(look) {
            *place = Some(made.clone());
        }
        made
    }

    fn text(&mut self, text: &Text) {
        let document = self.own.document.clone();
        let look = &document.looks[text.look as usize];
        let colour = self.shades.letters(look.colour, text.ground);
        let face = self.face(text.look as usize);
        let letters = text.text.replace(['\u{200b}', '\u{ad}'], "");
        if !letters.trim().is_empty() {
            self.marks.push(Mark::Text {
                x: text.x,
                base: text.base,
                text: letters,
                face,
                colour,
            });
        }
        if text.is_filling && !text.text.is_empty() {
            return;
        }
        let high = look.shown_size();
        let thick = (look.size as f32 / 28.).max(0.5);
        let (left, right) = (text.x, text.x + text.width);
        self.underline(look, colour, (left, right), text.base, thick);
        let strikes: &[f32] = match (look.double_strike, look.strike) {
            (true, _) => &[0.24, 0.34],
            (false, true) => &[0.29],
            _ => &[],
        };
        for away in strikes {
            let y = text.base - high * away;
            self.marks.push(line((left, y), (right, y), thick, colour));
        }
    }

    fn underline(&mut self, look: &Look, colour: Colour, (left, right): (f32, f32), base: f32, thick: f32) {
        let colour = look
            .underline_colour
            .map_or(colour, |own| self.shades.line(Some(own), None));
        let y = base + look.size as f32 / 2. * 96. / 72. * 0.12 + thick / 2.;
        let (thick, dash) = match look.underline {
            Underline::None => return,
            Underline::Thick => (thick * 2., None),
            Underline::Dotted => (thick, Some((thick, thick))),
            Underline::Dashed => (thick, Some((thick * LONG, thick * LONG))),
            Underline::Wavy => {
                let step = thick * 2.;
                let count = ((right - left) / step) as usize;
                let wave = |index: usize| {
                    (
                        left + index as f32 * step,
                        y + if index.is_multiple_of(2) { 0. } else { step },
                    )
                };
                self.marks.push(Mark::Line {
                    points: (0..=count).map(wave).collect(),
                    width: thick * 0.7,
                    colour,
                    dash: None,
                });
                return;
            }
            Underline::Double => {
                self.marks
                    .push(line((left, y + thick * 2.), (right, y + thick * 2.), thick, colour));
                (thick, None)
            }
            _ => (thick, None),
        };
        self.marks.push(Mark::Line {
            points: vec![(left, y), (right, y)],
            width: thick,
            colour,
            dash,
        });
    }

    fn rule(&mut self, from: P, to: P, width: f32, kind: Dash, colour: Colour) {
        let width = width.max(0.3);
        let is_across = (to.x - from.x) >= (to.y - from.y);
        // So that corners are closed.
        let more = if kind == Dash::Solid || kind == Dash::Double {
            width / 2.
        } else {
            0.
        };
        let (dx, dy) = if is_across { (more, 0.) } else { (0., more) };
        let (away, thick) = if kind == Dash::Double {
            (width / 3., width / 3.)
        } else {
            (0., width)
        };
        let sides: &[f32] = if kind == Dash::Double { &[-1., 1.] } else { &[0.] };
        for side in sides {
            let (ax, ay) = if is_across {
                (0., away * side)
            } else {
                (away * side, 0.)
            };
            self.marks.push(Mark::Line {
                points: vec![(from.x - dx + ax, from.y - dy + ay), (to.x + dx + ax, to.y + dy + ay)],
                width: thick,
                colour,
                dash: dash(kind, width),
            });
        }
    }

    fn shape(
        &mut self,
        place: Rect,
        outline: &Outline,
        fill: Option<Colour>,
        stroke: Option<(Colour, f32, Dash)>,
        arrows: (bool, bool),
    ) {
        for (points, is_closed) in &outline.0 {
            let mut points: Vec<(f32, f32)> = points
                .iter()
                .map(|at| (place.x + at.x * place.w, place.y + at.y * place.h))
                .collect();
            if points.len() < 2 {
                continue;
            }
            let fill = fill.filter(|_| *is_closed && points.len() > 2);
            if let Some(fill) = fill {
                self.marks.push(Mark::Fill {
                    points: points.clone(),
                    colour: self.shades.ground(fill),
                });
            }
            let Some((colour, width, kind)) = stroke else { continue };
            let colour = self.shades.line(Some(colour), fill);
            let width = width.max(0.3);
            let last = points.len() - 1;
            if !is_closed {
                for (_, tip, from) in [
                    (arrows.0, points[0], points[1]),
                    (arrows.1, points[last], points[last - 1]),
                ]
                .into_iter()
                .filter(|(is_there, ..)| *is_there)
                {
                    self.marks.extend(arrow(tip, from, width, colour));
                }
            } else {
                points.push(points[0]);
            }
            let dash = match kind {
                Dash::Dotted => Some((width, width * 2.)),
                Dash::Dashed => Some((width * 4., width * 3.)),
                _ => None,
            };
            self.marks.push(Mark::Line {
                points,
                width,
                colour,
                dash,
            });
        }
    }

    fn picture(&mut self, place: Rect, id: usize, cut: Insets, turns: u8) {
        let Some(own) = self.own.document.pictures.get(id) else {
            return;
        };
        let Some(ready) = load_picture(&self.own.zip, own, turns, &self.own.svg) else {
            let name = own.name.rsplit_once('.').map_or("", |(_, end)| end).to_uppercase();
            return self.unknown(place, &name);
        };
        let [top, right, bottom, left] = cut;
        let (w, h) = (
            place.w / (1. - left - right).max(0.001),
            place.h / (1. - top - bottom).max(0.001),
        );
        let whole = Rect {
            x: place.x - w * left,
            y: place.y - h * top,
            w,
            h,
        };
        self.marks.push(picture(&ready.loaded, whole, place));
    }

    /// As large as their place.
    fn letters(&mut self, place: Rect, text: &str, look: usize, colour: Colour) {
        let mut own = (*self.face(look)).clone();
        (own.size, own.spacing) = (100., 0.);
        let wide = self.ruler.width(text, &own).max(1.);
        // A line of most fonts is so much higher than their size.
        let factor = (place.w / wide).min(place.h / 133.);
        own.size = (100. * factor).clamp(1., 2_000.);
        self.marks.push(Mark::Text {
            x: place.center().x - wide * factor / 2.,
            base: place.center().y + own.size * 0.36,
            text: text.to_owned(),
            face: Arc::new(own),
            colour,
        });
    }

    /// A frame with the name of what cannot be drawn.
    fn unknown(&mut self, place: Rect, name: &str) {
        let (left, top, right, bottom) = (place.x, place.y, place.right(), place.bottom());
        self.marks.push(Mark::Line {
            points: vec![(left, top), (right, top), (right, bottom), (left, bottom), (left, top)],
            width: 1.,
            colour: faint(),
            dash: Some((4., 3.)),
        });
        let face = face(fonts::text(), 12., 400, false);
        let wide = self.ruler.width(name, &face);
        if place.h > 14. && wide < place.w && !name.is_empty() {
            self.marks.push(Mark::Text {
                x: place.center().x - wide / 2.,
                base: place.center().y + 4.,
                text: name.replace('\n', " "),
                face,
                colour: faint(),
            });
        }
    }
}

fn face_of(font: &Font, look: &Look) -> Face {
    Face {
        family: font.family.to_string().into(),
        size: look.shown_size(),
        weight: font.weight.0 as u16,
        is_italic: font.style == FontStyle::Italic,
        spacing: look.spacing as f32 / 15.,
        is_loose: true,
    }
}

fn arrow(tip: (f32, f32), from: (f32, f32), wide: f32, colour: Colour) -> Option<Mark> {
    let (dx, dy) = (from.0 - tip.0, from.1 - tip.1);
    let length = dx.hypot(dy);
    if length <= 0. {
        return None;
    }
    let long = wide * 3. + 3.;
    let (ax, ay) = (dx / length * long, dy / length * long);
    let (sx, sy) = (-ay * 0.45, ax * 0.45);
    Some(Mark::Fill {
        points: vec![
            tip,
            (tip.0 + ax + sx, tip.1 + ay + sy),
            (tip.0 + ax - sx, tip.1 + ay - sy),
        ],
        colour,
    })
}
