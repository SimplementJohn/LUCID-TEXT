//! The lines of the shapes of a diagram.

use std::f32::consts::{PI, TAU};

use crate::drawio::Form;
use crate::route::{P, Rect};

#[derive(Debug, Default)]
pub struct Outline {
    /// Filled, and with a line around them.
    pub closed: Vec<Vec<P>>,
    /// Only lines.
    pub open: Vec<Vec<P>>,
}

/// `quarters` of a turn that the shape was given, which exchange its sides. `turned` is in degrees.
pub fn outline(form: Form, place: Rect, quarters: u8, turned: f32) -> Outline {
    let center = place.center();
    let mut own = place;
    if quarters % 2 == 1 {
        (own.w, own.h) = (place.h, place.w);
        (own.x, own.y) = (center.x - own.w / 2., center.y - own.h / 2.);
    }
    let mut outline = draw(form, own);
    let angle = (f32::from(quarters) * 90. + turned).to_radians();
    if angle != 0. {
        let (sin, cos) = angle.sin_cos();
        for point in outline.closed.iter_mut().chain(&mut outline.open).flatten() {
            let (x, y) = (point.x - center.x, point.y - center.y);
            *point = P::new(center.x + x * cos - y * sin, center.y + x * sin + y * cos);
        }
    }
    outline
}

fn arc(center: P, across: f32, down: f32, from: f32, to: f32) -> Vec<P> {
    let steps = ((to - from).abs() / TAU * 48.).ceil().max(2.) as usize;
    let angle = |step: usize| from + (to - from) * step as f32 / steps as f32;
    (0..=steps)
        .map(angle)
        .map(|angle| P::new(center.x + across * angle.cos(), center.y + down * angle.sin()))
        .collect()
}

fn round(center: P, across: f32, down: f32) -> Vec<P> {
    let mut points = arc(center, across, down, 0., TAU);
    points.pop();
    points
}

fn draw(form: Form, place: Rect) -> Outline {
    let Rect { x, y, w, h } = place;
    // In parts of the shape.
    let at = |across: f32, down: f32| P::new(x + w * across, y + h * down);
    let parts = |points: &[(f32, f32)]| points.iter().map(|(x, y)| at(*x, *y)).collect::<Vec<_>>();
    let center = place.center();
    let whole = || parts(&[(0., 0.), (1., 0.), (1., 1.), (0., 1.)]);
    let one = |points: Vec<P>| Outline {
        closed: vec![points],
        open: vec![],
    };
    let slant = |most: f32| (20_f32).min(w * most) / w.max(0.001);
    match form {
        Form::None | Form::Box => one(whole()),
        Form::Rule => Outline {
            closed: vec![],
            open: vec![parts(&[(0., 0.5), (1., 0.5)])],
        },
        Form::Rounded => {
            let r = w.min(h) * 0.15;
            let corner = |x: f32, y: f32, from: f32| arc(P::new(x, y), r, r, from, from + PI / 2.);
            let (right, bottom) = (place.right() - r, place.bottom() - r);
            one([
                corner(right, bottom, 0.),
                corner(x + r, bottom, PI / 2.),
                corner(x + r, y + r, PI),
                corner(right, y + r, 1.5 * PI),
            ]
            .concat())
        }
        Form::Ellipse => one(round(center, w / 2., h / 2.)),
        Form::DoubleEllipse => Outline {
            closed: vec![
                round(center, w / 2., h / 2.),
                round(center, (w / 2. - 4.).max(0.), (h / 2. - 4.).max(0.)),
            ],
            open: vec![],
        },
        Form::Rhombus => one(parts(&[(0.5, 0.), (1., 0.5), (0.5, 1.), (0., 0.5)])),
        Form::Triangle => one(parts(&[(0., 0.), (1., 0.5), (0., 1.)])),
        Form::Hexagon => {
            let s = slant(0.25);
            one(parts(&[
                (s, 0.),
                (1. - s, 0.),
                (1., 0.5),
                (1. - s, 1.),
                (s, 1.),
                (0., 0.5),
            ]))
        }
        Form::Parallelogram => {
            let s = slant(0.5);
            one(parts(&[(s, 0.), (1., 0.), (1. - s, 1.), (0., 1.)]))
        }
        Form::Trapezoid => {
            let s = slant(0.4);
            one(parts(&[(s, 0.), (1. - s, 0.), (1., 1.), (0., 1.)]))
        }
        Form::Step => {
            let s = slant(0.5);
            one(parts(&[
                (0., 0.),
                (1. - s, 0.),
                (1., 0.5),
                (1. - s, 1.),
                (0., 1.),
                (s, 0.5),
            ]))
        }
        Form::Star => one((0..10)
            .map(|step| {
                let far = if step % 2 == 0 { 0.5 } else { 0.2 };
                let angle = step as f32 * PI / 5. - PI / 2.;
                at(0.5 + far * angle.cos(), 0.5 + far * angle.sin())
            })
            .collect()),
        Form::Cylinder => {
            let r = (h * 0.15).min(15.);
            let (top, bottom) = (P::new(center.x, y + r), P::new(center.x, place.bottom() - r));
            let mut side = arc(top, w / 2., r, PI, TAU);
            side.extend(arc(bottom, w / 2., r, 0., PI));
            Outline {
                closed: vec![side],
                open: vec![arc(top, w / 2., r, 0., PI)],
            }
        }
        Form::Cloud => {
            // Round pieces around the middle, from one valley to the next.
            const VALLEYS: [(f32, f32); 7] = [
                (0.22, 0.88),
                (0.06, 0.58),
                (0.2, 0.26),
                (0.5, 0.14),
                (0.8, 0.24),
                (0.94, 0.56),
                (0.76, 0.88),
            ];
            let mut points = Vec::new();
            for (index, from) in VALLEYS.iter().enumerate() {
                let to = VALLEYS[(index + 1) % VALLEYS.len()];
                let middle = ((from.0 + to.0) / 2., (from.1 + to.1) / 2.);
                let half = ((to.0 - from.0) / 2., (to.1 - from.1) / 2.);
                for step in 0..10 {
                    let (sin, cos) = (step as f32 * PI / 10.).sin_cos();
                    let out = sin * 0.75;
                    points.push(at(
                        (middle.0 - half.0 * cos + half.1 * out).clamp(0., 1.),
                        (middle.1 - half.1 * cos - half.0 * out).clamp(0., 1.),
                    ));
                }
            }
            one(points)
        }
        Form::Person => {
            let head = round(at(0.5, 0.18), w * 0.18, h * 0.18);
            let mut body = arc(at(0.5, 0.75), w * 0.4, h * 0.35, PI, TAU);
            body.extend(parts(&[(0.9, 1.), (0.1, 1.)]));
            Outline {
                closed: vec![body, head],
                open: vec![],
            }
        }
        Form::Process => Outline {
            closed: vec![whole()],
            open: vec![parts(&[(0.1, 0.), (0.1, 1.)]), parts(&[(0.9, 0.), (0.9, 1.)])],
        },
        Form::Document => {
            let mut points = parts(&[(0., 0.), (1., 0.)]);
            points.extend((0..=24).map(|step| {
                let part = step as f32 / 24.;
                at(1. - part, 0.88 - 0.1 * (part * TAU).sin())
            }));
            one(points)
        }
        Form::Note => {
            let fold = 20_f32.min(w / 2.).min(h / 2.);
            let (a, b) = (P::new(place.right() - fold, y), P::new(place.right(), y + fold));
            Outline {
                closed: vec![vec![P::new(x, y), a, b, at(1., 1.), at(0., 1.)]],
                open: vec![vec![a, P::new(a.x, b.y), b]],
            }
        }
        Form::Lane(head) => Outline {
            closed: vec![vec![
                P::new(x, y),
                P::new(place.right(), y),
                P::new(place.right(), y + head.min(h)),
                P::new(x, y + head.min(h)),
            ]],
            open: vec![parts(&[(0., 0.), (1., 0.), (1., 1.), (0., 1.), (0., 0.)])],
        },
        Form::Server => Outline {
            closed: vec![whole(), round(at(0.78, 0.86), w.min(h) * 0.06, w.min(h) * 0.06)],
            open: [0.14, 0.28, 0.42]
                .map(|down| parts(&[(0.15, down), (0.85, down)]))
                .into(),
        },
        Form::Switch => Outline {
            closed: vec![whole()],
            open: vec![
                parts(&[(0.15, 0.35), (0.85, 0.35)]),
                parts(&[(0.7, 0.18), (0.85, 0.35), (0.7, 0.52)]),
                parts(&[(0.85, 0.68), (0.15, 0.68)]),
                parts(&[(0.3, 0.51), (0.15, 0.68), (0.3, 0.85)]),
            ],
        },
        Form::Router => Outline {
            closed: vec![round(center, w / 2., h / 2.)],
            open: vec![
                parts(&[(0.24, 0.24), (0.42, 0.42)]),
                parts(&[(0.42, 0.28), (0.42, 0.42), (0.28, 0.42)]),
                parts(&[(0.76, 0.76), (0.58, 0.58)]),
                parts(&[(0.58, 0.72), (0.58, 0.58), (0.72, 0.58)]),
                parts(&[(0.58, 0.42), (0.76, 0.24)]),
                parts(&[(0.62, 0.24), (0.76, 0.24), (0.76, 0.38)]),
                parts(&[(0.42, 0.58), (0.24, 0.76)]),
                parts(&[(0.24, 0.62), (0.24, 0.76), (0.38, 0.76)]),
            ],
        },
        Form::Wireless => {
            let wave = |far: f32| arc(at(0.5, 0.52), w * far, h * far, 1.25 * PI, 1.75 * PI);
            Outline {
                closed: vec![whole(), round(at(0.5, 0.56), w * 0.05, h * 0.05)],
                open: vec![wave(0.18), wave(0.3), wave(0.42), parts(&[(0.5, 0.6), (0.5, 0.85)])],
            }
        }
        Form::Computer => Outline {
            closed: vec![
                parts(&[(0., 0.), (1., 0.), (1., 0.75), (0., 0.75)]),
                parts(&[(0.42, 0.75), (0.58, 0.75), (0.7, 1.), (0.3, 1.)]),
            ],
            open: vec![parts(&[
                (0.07, 0.08),
                (0.93, 0.08),
                (0.93, 0.67),
                (0.07, 0.67),
                (0.07, 0.08),
            ])],
        },
        Form::Firewall => {
            let mut open = Vec::new();
            for row in 0..4 {
                let (top, bottom) = (row as f32 / 4., (row + 1) as f32 / 4.);
                if row > 0 {
                    open.push(parts(&[(0., top), (1., top)]));
                }
                let joints: &[f32] = if row % 2 == 0 {
                    &[0.33, 0.67]
                } else {
                    &[0.17, 0.5, 0.83]
                };
                open.extend(joints.iter().map(|across| parts(&[(*across, top), (*across, bottom)])));
            }
            Outline {
                closed: vec![whole()],
                open,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shape_stays_in_its_place() {
        let forms = [
            Form::None,
            Form::Rule,
            Form::Box,
            Form::Rounded,
            Form::Ellipse,
            Form::DoubleEllipse,
            Form::Rhombus,
            Form::Triangle,
            Form::Hexagon,
            Form::Parallelogram,
            Form::Trapezoid,
            Form::Cylinder,
            Form::Cloud,
            Form::Person,
            Form::Process,
            Form::Document,
            Form::Note,
            Form::Step,
            Form::Star,
            Form::Lane(23.),
            Form::Server,
            Form::Switch,
            Form::Router,
            Form::Wireless,
            Form::Computer,
            Form::Firewall,
        ];
        for form in forms {
            for (w, h) in [(120., 60.), (30., 80.), (0., 0.)] {
                for quarters in 0..4 {
                    let place = Rect { x: 10., y: 20., w, h };
                    let outline = outline(form, place, quarters, 0.);
                    for point in outline.closed.iter().chain(&outline.open).flatten() {
                        let is_in = point.x >= 9.9
                            && point.y >= 19.9
                            && point.x <= place.right() + 0.1
                            && point.y <= place.bottom() + 0.1;
                        assert!(is_in, "{form:?} {place:?} {quarters} {point:?}");
                    }
                }
            }
        }
    }
}
