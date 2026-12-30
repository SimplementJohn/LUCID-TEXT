//! A diagram, one sheet of paper for each of its pages.

use std::sync::Arc;

use gpui_kit::TextSystem;
use ui_kit::fonts;
use win::print::{Colour, Mark, Pages, Paper, Sheet};

use super::rich::{Look, Rich, Ruler};
use super::{block, face, fitted, picture};
use crate::diagram::{Drawing, INSET, LINE};
use crate::drawio::{self, Across, Down, Form, Item, Label, Shape, Tip};
use crate::outline::outline;
use crate::route::{P, Rect};

/// Parts of a round corner.
const STEPS: usize = 12;

pub(crate) struct DiagramPages {
    pub drawing: Arc<Drawing>,
    pub text: Arc<TextSystem>,
    pub paper: Option<Paper>,
}

impl Pages for DiagramPages {
    fn count(&mut self, paper: Paper, _: &dyn Fn() -> bool) -> usize {
        self.paper = Some(paper);
        self.drawing.sheets.len()
    }

    fn sheet(&mut self, index: usize) -> Option<Sheet> {
        let own = self.drawing.sheets.get(index)?;
        let (mut sheet, place) = fitted(self.paper?, own.place.w, own.place.h, super::DRAWING);
        let mut pen = Pen {
            drawing: &self.drawing,
            ruler: Ruler::new(self.text.clone()),
            scale: place.w / own.place.w.max(0.01),
            from: P::new(own.place.x, own.place.y),
            to: P::new(place.x, place.y),
            marks: Vec::new(),
        };
        for item in &own.items {
            pen.item(item);
            if let Some(label) = item.label.as_ref().filter(|_| !item.is_over) {
                pen.label(label);
            }
        }
        for label in own.items.iter().filter(|item| item.is_over) {
            label.label.iter().for_each(|label| pen.label(label));
        }
        sheet.marks = pen.marks;
        Some(sheet)
    }
}

struct Pen<'a> {
    drawing: &'a Drawing,
    ruler: Ruler,
    scale: f32,
    from: P,
    to: P,
    marks: Vec<Mark>,
}

/// From the last point along a bend that `over` pulls towards itself.
fn bend(points: &mut Vec<P>, over: P, to: P) {
    let Some(from) = points.last().copied() else { return };
    for step in 1..=STEPS {
        let part = step as f32 / STEPS as f32;
        let rest = 1. - part;
        let mix = |from: f32, over: f32, to: f32| rest * rest * from + 2. * rest * part * over + part * part * to;
        points.push(P::new(mix(from.x, over.x, to.x), mix(from.y, over.y, to.y)));
    }
}

impl Pen<'_> {
    fn at(&self, at: P) -> (f32, f32) {
        (
            self.to.x + (at.x - self.from.x) * self.scale,
            self.to.y + (at.y - self.from.y) * self.scale,
        )
    }

    fn place(&self, place: Rect) -> Rect {
        let (x, y) = self.at(P::new(place.x, place.y));
        Rect {
            x,
            y,
            w: place.w * self.scale,
            h: place.h * self.scale,
        }
    }

    fn fill(&mut self, points: &[P], colour: Colour) {
        let points = points.iter().map(|point| self.at(*point)).collect();
        self.marks.push(Mark::Fill { points, colour });
    }

    fn stroke(&mut self, points: &[P], item: &Item) {
        let Some(colour) = item.stroke.filter(|_| item.width > 0.) else {
            return;
        };
        let width = (item.width * self.scale).max(0.3);
        self.marks.push(Mark::Line {
            points: points.iter().map(|point| self.at(*point)).collect(),
            width,
            colour,
            dash: item.dashed.then_some((width * 3., width * 3.)),
        });
    }

    fn item(&mut self, item: &Item) {
        match &item.shape {
            Shape::Picture {
                index,
                place,
                stretches,
            } => {
                if item.fill.is_some() || item.stroke.is_some() {
                    self.form(item, Form::Box, 0, 0.);
                }
                let drawing = self.drawing;
                let Some(Some(shown)) = drawing.pictures.get(*index) else {
                    return;
                };
                let loaded = &shown.loaded;
                let mut place = *place;
                if !stretches {
                    // Whole, in the middle of its place.
                    let share = (place.w / loaded.width).min(place.h / loaded.height);
                    let center = place.center();
                    let (w, h) = (loaded.width * share, loaded.height * share);
                    place = Rect {
                        x: center.x - w / 2.,
                        y: center.y - h / 2.,
                        w,
                        h,
                    };
                }
                let place = self.place(place);
                self.marks.push(picture(loaded, place, place));
            }
            Shape::Area(points) => {
                if let Some(fill) = item.fill {
                    self.fill(points, fill);
                }
                self.stroke(&[points.as_slice(), &points[..1]].concat(), item);
            }
            Shape::Form { form, quarters, turned } => self.form(item, *form, *quarters, *turned),
            Shape::Line {
                points,
                curved,
                rounded,
                start,
                end,
            } => {
                let Some(colour) = item.stroke else { return };
                self.stroke(&way(points, *curved, *rounded), item);
                if let [first, second, ..] = points.as_slice() {
                    self.tip(*start, *second, *first, item.width, colour);
                }
                if let [.., before, last] = points.as_slice() {
                    self.tip(*end, *before, *last, item.width, colour);
                }
            }
        }
    }

    fn form(&mut self, item: &Item, form: Form, quarters: u8, turned: f32) {
        let mut outline = outline(form, item.place, quarters, turned);
        for (points, fill) in outline.area.iter().zip(item.fill) {
            self.fill(points, fill);
        }
        for points in &mut outline.closed {
            if let Some(fill) = item.fill {
                self.fill(points, fill);
            }
            points.extend(points.first().copied());
            self.stroke(points, item);
        }
        for points in &outline.open {
            self.stroke(points, item);
        }
    }

    fn tip(&mut self, tip: Tip, from: P, to: P, width: f32, colour: Colour) {
        let length = (to.x - from.x).hypot(to.y - from.y);
        if length == 0. {
            return;
        }
        let Some((points, is_full)) = tip.points(from, to, width) else {
            return;
        };
        let line = Item {
            shape: Shape::Area(Vec::new()),
            place: Rect::default(),
            fill: None,
            stroke: Some(colour),
            width,
            dashed: false,
            label: None,
            is_over: false,
        };
        if tip == Tip::Open {
            return self.stroke(&points, &line);
        }
        self.fill(&points, if is_full { colour } else { drawio::WHITE });
        if !is_full {
            self.stroke(&[points.as_slice(), &points[..1]].concat(), &line);
        }
    }

    fn label(&mut self, label: &Label) {
        let largest = label.lines.iter().map(|line| line.size).fold(0., f32::max) * self.scale;
        if largest <= 0. {
            return;
        }
        let inset = if label.place.w > 0. { INSET * self.scale } else { 0. };
        let place = self.place(label.place);
        let room = label.wraps.then_some((place.w - 2. * inset).max(largest));
        let mut rows = Vec::new();
        for line in &label.lines {
            let size = line.size * self.scale;
            let looks = line.runs.iter().map(|run| {
                let weight = if run.bold { 700 } else { 400 };
                let look = Look {
                    ground: run.ground,
                    is_underlined: run.underline,
                    ..Look::new(face(fonts::text(), size, weight, run.italic), run.colour)
                };
                (run.length, look)
            });
            let rich = Rich {
                text: line.text.to_string(),
                looks: looks.collect(),
            };
            rows.extend(self.ruler.rows(&rich, room).into_iter().map(|row| (row, size * LINE)));
        }
        let high: f32 = rows.iter().map(|(_, height)| height).sum();
        let wide = rows.iter().map(|(row, _)| row.width).fold(0., f32::max);
        let mut top = match label.down {
            Down::Top => place.y + inset,
            Down::Middle => place.center().y - high / 2.,
            Down::Bottom => place.bottom() - inset - high,
        };
        let left = |width: f32| match label.across {
            Across::Left => place.x + inset,
            Across::Middle => place.center().x - width / 2.,
            Across::Right => place.right() - inset - width,
        };
        if let Some(ground) = label.ground {
            // A little air around the letters.
            let air = largest * 0.25;
            let behind = Rect {
                x: left(wide) - air,
                y: top,
                w: wide + 2. * air,
                h: high,
            };
            self.marks.push(block(behind, ground));
        }
        for (row, height) in rows {
            let x = left(row.width);
            self.marks.extend(row.placed(x, top, height));
            top += height;
        }
    }
}

/// The points of a line, with those of its bends.
fn way(points: &[P], curved: bool, rounded: bool) -> Vec<P> {
    if !curved && !rounded || points.len() < 3 {
        return points.to_vec();
    }
    let mut way = vec![points[0]];
    let last = points.len() - 1;
    for index in 1..last {
        let (from, to, next) = (points[index - 1], points[index], points[index + 1]);
        if curved {
            let is_last = index + 1 == last;
            let middle = P::new((to.x + next.x) / 2., (to.y + next.y) / 2.);
            bend(&mut way, to, if is_last { next } else { middle });
        } else {
            // Not more than half of either side.
            let near = |other: P| {
                let (dx, dy) = (other.x - to.x, other.y - to.y);
                let length = dx.hypot(dy);
                let part = 10_f32.min(length / 2.) / length.max(0.001);
                P::new(to.x + dx * part, to.y + dy * part)
            };
            way.push(near(from));
            bend(&mut way, to, near(next));
        }
    }
    if !curved {
        way.push(points[last]);
    }
    way
}
