//! The lines of the shapes of a diagram.

use std::f32::consts::{PI, TAU};

use crate::drawio::{Form, Size};
use crate::route::{P, Rect};

#[derive(Debug, Default)]
pub struct Outline {
    /// Only filled.
    pub area: Vec<Vec<P>>,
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
        for point in [&mut outline.closed, &mut outline.open, &mut outline.area]
            .into_iter()
            .flatten()
            .flatten()
        {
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
        ..Default::default()
    };
    // How much of the width.
    let part = |size: Size| match size {
        Size::Part(part) => part,
        Size::Pixels(pixels) => pixels / w.max(0.001),
    };
    // From the corner, in pixels.
    let px = |across: f32, down: f32| P::new(x + across, y + down);
    let least = w.min(h);
    let bend = |from: P, over: P, to: P| {
        (1..=16).map(move |step| {
            let t = step as f32 / 16.;
            let (a, b, c) = ((1. - t) * (1. - t), 2. * t * (1. - t), t * t);
            P::new(a * from.x + b * over.x + c * to.x, a * from.y + b * over.y + c * to.y)
        })
    };
    match form {
        Form::None | Form::Box => one(whole()),
        Form::Rule => Outline {
            closed: vec![],
            open: vec![parts(&[(0., 0.5), (1., 0.5)])],
            ..Default::default()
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
            ..Default::default()
        },
        Form::Rhombus => one(parts(&[(0.5, 0.), (1., 0.5), (0.5, 1.), (0., 0.5)])),
        Form::Triangle => one(parts(&[(0., 0.), (1., 0.5), (0., 1.)])),
        Form::Hexagon(size) => {
            let s = part(size).clamp(0., 0.5);
            one(parts(&[
                (s, 0.),
                (1. - s, 0.),
                (1., 0.5),
                (1. - s, 1.),
                (s, 1.),
                (0., 0.5),
            ]))
        }
        Form::Parallelogram(size) => {
            let s = part(size).clamp(0., 1.);
            one(parts(&[(s, 0.), (1., 0.), (1. - s, 1.), (0., 1.)]))
        }
        Form::Trapezoid(size) => {
            let s = part(size).clamp(0., 0.5);
            one(parts(&[(s, 0.), (1. - s, 0.), (1., 1.), (0., 1.)]))
        }
        Form::Step(size) => {
            let s = part(size).clamp(0., 1.);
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
                ..Default::default()
            }
        }
        Form::Cloud => {
            const BENDS: [[(f32, f32); 3]; 6] = [
                [(0.05, 0.25), (0., 0.5), (0.16, 0.55)],
                [(0., 0.66), (0.18, 0.9), (0.31, 0.8)],
                [(0.4, 1.), (0.7, 1.), (0.8, 0.8)],
                [(1., 0.8), (1., 0.6), (0.875, 0.5)],
                [(1., 0.3), (0.8, 0.1), (0.625, 0.2)],
                [(0.5, 0.05), (0.3, 0.05), (0.25, 0.25)],
            ];
            let mut points = Vec::new();
            let mut from = (0.25, 0.25);
            for [a, b, to] in BENDS {
                for step in 0..12 {
                    let t = step as f32 / 12.;
                    let s = 1. - t;
                    let of = |p: f32, q: f32, r: f32, z: f32| {
                        s * s * s * p + 3. * s * s * t * q + 3. * s * t * t * r + t * t * t * z
                    };
                    points.push(at(of(from.0, a.0, b.0, to.0), of(from.1, a.1, b.1, to.1)));
                }
                from = to;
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
                ..Default::default()
            }
        }
        Form::Process => Outline {
            closed: vec![whole()],
            open: vec![parts(&[(0.1, 0.), (0.1, 1.)]), parts(&[(0.9, 0.), (0.9, 1.)])],
            ..Default::default()
        },
        Form::Document => {
            let mut points = parts(&[(0., 0.), (1., 0.)]);
            points.extend((0..=24).map(|step| {
                let part = step as f32 / 24.;
                at(1. - part, 0.88 - 0.1 * (part * TAU).sin())
            }));
            one(points)
        }
        Form::Sides([top, right, bottom, left]) => {
            let sides = [
                (top, [(0., 0.), (1., 0.)]),
                (right, [(1., 0.), (1., 1.)]),
                (bottom, [(1., 1.), (0., 1.)]),
                (left, [(0., 1.), (0., 0.)]),
            ];
            Outline {
                area: vec![whole()],
                open: sides
                    .iter()
                    .filter(|(is_there, _)| *is_there)
                    .map(|(_, side)| parts(side))
                    .collect(),
                ..Default::default()
            }
        }
        Form::Card(size) => {
            let s = size.clamp(0., least);
            one(vec![px(s, 0.), px(w, 0.), px(w, h), px(0., h), px(0., s)])
        }
        Form::Cube(size) => {
            let s = size.clamp(0., least);
            Outline {
                closed: vec![vec![
                    px(0., 0.),
                    px(w - s, 0.),
                    px(w, s),
                    px(w, h),
                    px(s, h),
                    px(0., h - s),
                ]],
                open: vec![vec![px(s, h), px(s, s), px(0., 0.)], vec![px(s, s), px(w, s)]],
                ..Default::default()
            }
        }
        Form::Folder(wide, high) => {
            let (wide, high) = (wide.clamp(0., w), high.clamp(0., h));
            Outline {
                closed: vec![vec![
                    px(w - wide, high),
                    px(w - wide, 0.),
                    px(w, 0.),
                    px(w, h),
                    px(0., h),
                    px(0., high),
                ]],
                open: vec![vec![px(w - wide, high), px(w, high)]],
                ..Default::default()
            }
        }
        Form::ManualInput(size) => one(vec![px(0., h), px(0., size.clamp(0., h)), px(w, 0.), px(w, h)]),
        Form::LoopLimit(size) => {
            let s = size.clamp(0., (w / 2.).min(h));
            one(vec![
                px(s, 0.),
                px(w - s, 0.),
                px(w, s * 0.8),
                px(w, h),
                px(0., h),
                px(0., s * 0.8),
            ])
        }
        Form::Corner(dx, dy) => {
            let (dx, dy) = (dx.clamp(0., w), dy.clamp(0., h));
            one(vec![px(0., 0.), px(w, 0.), px(w, dy), px(dx, dy), px(dx, h), px(0., h)])
        }
        Form::Tee(dx, dy) => {
            let (dy, left, right) = (dy.clamp(0., h), (w - dx.clamp(0., w)) / 2., (w + dx.clamp(0., w)) / 2.);
            one(vec![
                px(0., 0.),
                px(w, 0.),
                px(w, dy),
                px(right, dy),
                px(right, h),
                px(left, h),
                px(left, dy),
                px(0., dy),
            ])
        }
        Form::InternalStorage(dx, dy) => {
            let (dx, dy) = (dx.clamp(0., w), dy.clamp(0., h));
            Outline {
                closed: vec![whole()],
                open: vec![vec![px(0., dy), px(w, dy)], vec![px(dx, 0.), px(dx, h)]],
                ..Default::default()
            }
        }
        Form::Arrow(wide, long) => {
            let (top, neck) = ((1. - wide.clamp(0., 1.)) / 2., 1. - long.clamp(0., 1.));
            one(parts(&[
                (0., top),
                (neck, top),
                (neck, 0.),
                (1., 0.5),
                (neck, 1.),
                (neck, 1. - top),
                (0., 1. - top),
            ]))
        }
        Form::DoubleArrow(wide, long) => {
            let (top, head) = ((1. - wide.clamp(0., 1.)) / 2., long.clamp(0., 0.5));
            one(parts(&[
                (0., 0.5),
                (head, 0.),
                (head, top),
                (1. - head, top),
                (1. - head, 0.),
                (1., 0.5),
                (1. - head, 1.),
                (1. - head, 1. - top),
                (head, 1. - top),
                (head, 1.),
            ]))
        }
        Form::OffPage(size) => {
            let s = 1. - size.clamp(0., 1.);
            one(parts(&[(0., 0.), (1., 0.), (1., s), (0.5, 1.), (0., s)]))
        }
        Form::Cross(size) => {
            let thick = least * size.clamp(0., 1.) / 2.;
            let (l, r, t, b) = (w / 2. - thick, w / 2. + thick, h / 2. - thick, h / 2. + thick);
            one(vec![
                px(0., t),
                px(l, t),
                px(l, 0.),
                px(r, 0.),
                px(r, t),
                px(w, t),
                px(w, b),
                px(r, b),
                px(r, h),
                px(l, h),
                px(l, b),
                px(0., b),
            ])
        }
        Form::Display(_) | Form::Delay => {
            let round = w.min(h / 2.);
            let mut points = match form {
                Form::Display(size) => {
                    let s = (size.clamp(0., 1.) * w).min(w - round);
                    vec![px(s, h), px(0., h / 2.), px(s, 0.)]
                }
                _ => vec![px(0., h), px(0., 0.)],
            };
            let (from, middle, to) = (px(w - round, 0.), px(w, h / 2.), px(w - round, h));
            points.push(from);
            points.extend(bend(from, px(w, 0.), middle));
            points.extend(bend(middle, px(w, h), to));
            one(points)
        }
        Form::DataStorage(size) => {
            let s = size.clamp(0., 0.5);
            let mut points = vec![at(s, 0.), at(1., 0.)];
            points.extend(bend(at(1., 0.), at(1. - 2. * s, 0.5), at(1., 1.)));
            points.push(at(s, 1.));
            points.extend(bend(at(s, 1.), at(-s, 0.5), at(s, 0.)));
            one(points)
        }
        Form::Brace(size) => {
            let s = size.clamp(0., 1.);
            Outline {
                open: vec![
                    parts(&[(1., 0.), (s, 0.), (s, 1.), (1., 1.)]),
                    parts(&[(0., 0.5), (s, 0.5)]),
                ],
                ..Default::default()
            }
        }
        Form::Callout { high, from, to, wide } => {
            let bottom = h - high.clamp(0., h);
            let (from, tip) = (w * from.clamp(0., 1.), w * to.clamp(0., 1.));
            one(vec![
                px(0., 0.),
                px(w, 0.),
                px(w, bottom),
                px((from + wide.max(0.)).min(w), bottom),
                px(tip, h),
                px(from, bottom),
                px(0., bottom),
            ])
        }
        Form::Tape => {
            let wave = |down: f32, way: f32| {
                (0..=24).map(move |step| {
                    let along = step as f32 / 24.;
                    (along, down + way * 0.1 * (along * TAU).sin())
                })
            };
            let mut points: Vec<_> = wave(0.15, 1.).collect();
            let bottom: Vec<_> = wave(0.85, 1.).collect();
            points.extend(bottom.into_iter().rev());
            one(parts(&points))
        }
        Form::Or => Outline {
            closed: vec![round(center, w / 2., h / 2.)],
            open: vec![parts(&[(0., 0.5), (1., 0.5)]), parts(&[(0.5, 0.), (0.5, 1.)])],
            ..Default::default()
        },
        Form::Sum => Outline {
            closed: vec![round(center, w / 2., h / 2.)],
            open: vec![
                parts(&[(0.145, 0.145), (0.855, 0.855)]),
                parts(&[(0.855, 0.145), (0.145, 0.855)]),
            ],
            ..Default::default()
        },
        Form::Bus => {
            let (r, thick) = (8_f32.min(w / 4.), 10_f32.min(h / 2.));
            let mut body = arc(px(r, h / 2.), r / 2., thick, PI / 2., 1.5 * PI);
            body.extend([px(w - r, h / 2. - thick), px(w - r, h / 2. + thick)]);
            Outline {
                closed: vec![body, round(px(w - r, h / 2.), r / 2., thick)],
                ..Default::default()
            }
        }
        Form::Note(size) => {
            let fold = size.clamp(0., least);
            let (a, b) = (P::new(place.right() - fold, y), P::new(place.right(), y + fold));
            Outline {
                closed: vec![vec![P::new(x, y), a, b, at(1., 1.), at(0., 1.)]],
                open: vec![vec![a, P::new(a.x, b.y), b]],
                ..Default::default()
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
            ..Default::default()
        },
        Form::Server => Outline {
            closed: vec![whole(), round(at(0.78, 0.86), w.min(h) * 0.06, w.min(h) * 0.06)],
            open: [0.14, 0.28, 0.42]
                .map(|down| parts(&[(0.15, down), (0.85, down)]))
                .into(),
            ..Default::default()
        },
        Form::Switch => Outline {
            closed: vec![whole()],
            open: vec![
                parts(&[(0.15, 0.35), (0.85, 0.35)]),
                parts(&[(0.7, 0.18), (0.85, 0.35), (0.7, 0.52)]),
                parts(&[(0.85, 0.68), (0.15, 0.68)]),
                parts(&[(0.3, 0.51), (0.15, 0.68), (0.3, 0.85)]),
            ],
            ..Default::default()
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
            ..Default::default()
        },
        Form::Wireless => {
            let wave = |far: f32| arc(at(0.5, 0.52), w * far, h * far, 1.25 * PI, 1.75 * PI);
            Outline {
                closed: vec![whole(), round(at(0.5, 0.56), w * 0.05, h * 0.05)],
                open: vec![wave(0.18), wave(0.3), wave(0.42), parts(&[(0.5, 0.6), (0.5, 0.85)])],
                ..Default::default()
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
            ..Default::default()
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
                ..Default::default()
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
            Form::Hexagon(Size::Part(0.25)),
            Form::Hexagon(Size::Pixels(20.)),
            Form::Parallelogram(Size::Pixels(20.)),
            Form::Trapezoid(Size::Part(0.2)),
            Form::Cylinder,
            Form::Cloud,
            Form::Person,
            Form::Process,
            Form::Document,
            Form::Note(30.),
            Form::Step(Size::Part(0.2)),
            Form::Sides([true; 4]),
            Form::Card(30.),
            Form::Cube(20.),
            Form::Folder(60., 20.),
            Form::ManualInput(30.),
            Form::LoopLimit(20.),
            Form::Corner(20., 20.),
            Form::Tee(20., 20.),
            Form::InternalStorage(20., 20.),
            Form::Arrow(0.3, 0.2),
            Form::DoubleArrow(0.3, 0.2),
            Form::OffPage(0.375),
            Form::Cross(0.2),
            Form::Display(0.25),
            Form::DataStorage(0.1),
            Form::Brace(0.5),
            Form::Callout {
                high: 30.,
                from: 0.5,
                to: 0.5,
                wide: 20.,
            },
            Form::Tape,
            Form::Delay,
            Form::Or,
            Form::Sum,
            Form::Bus,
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
