//! Where the lines between the shapes of a diagram go.

use std::ops::Add;

use crate::drawio::Form;

/// How far a line leaves its shape before it turns.
const LEAVE: f32 = 20.;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct P {
    pub x: f32,
    pub y: f32,
}

impl P {
    pub fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

impl Add for P {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn center(&self) -> P {
        P::new(self.x + self.w / 2., self.y + self.h / 2.)
    }

    pub fn with(&self, other: Self) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Self {
            x,
            y,
            w: self.right().max(other.right()) - x,
            h: self.bottom().max(other.bottom()) - y,
        }
    }

    pub fn around(points: &[P]) -> Self {
        let mut points = points.iter().map(|point| Self {
            x: point.x,
            y: point.y,
            w: 0.,
            h: 0.,
        });
        let first = points.next().unwrap_or_default();
        points.fold(first, |all, point| all.with(point))
    }
}

/// One end of a line.
pub struct End {
    /// Of the shape it holds on to.
    pub place: Option<Rect>,
    pub form: Form,
    /// In parts of the shape, and then some pixels.
    pub fixed: Option<(P, P)>,
    /// Where it is without a shape.
    pub loose: P,
}

impl End {
    fn center(&self) -> P {
        match (self.place, self.fixed) {
            (Some(place), Some((part, more))) => P::new(place.x + place.w * part.x, place.y + place.h * part.y) + more,
            (Some(place), None) => place.center(),
            (None, _) => self.loose,
        }
    }

    /// The point of its edge on the way to another one.
    fn towards(&self, other: P) -> P {
        match self.place {
            Some(place) if self.fixed.is_none() => edge(self.form, place, other),
            _ => self.center(),
        }
    }

    /// The way out of the shape: one of the two is 0, the other 1 or -1.
    fn way(&self, other: P) -> P {
        let from = self.center();
        if let (Some(place), Some(_)) = (self.place, self.fixed) {
            let sides = [
                (from.x - place.x, P::new(-1., 0.)),
                (place.right() - from.x, P::new(1., 0.)),
                (from.y - place.y, P::new(0., -1.)),
                (place.bottom() - from.y, P::new(0., 1.)),
            ];
            let nearest = sides.into_iter().min_by(|(a, _), (b, _)| a.total_cmp(b));
            return nearest.map_or(P::new(1., 0.), |(_, way)| way);
        }
        let place = self.place.unwrap_or(Rect {
            x: from.x,
            y: from.y,
            w: 0.,
            h: 0.,
        });
        let beside = (other.x - place.right()).max(place.x - other.x);
        let above = (other.y - place.bottom()).max(place.y - other.y);
        if beside >= above {
            P::new(if other.x >= from.x { 1. } else { -1. }, 0.)
        } else {
            P::new(0., if other.y >= from.y { 1. } else { -1. })
        }
    }

    /// The middle of the side that this way leaves by.
    fn side(&self, way: P) -> P {
        match self.place {
            Some(place) if self.fixed.is_none() => {
                let center = place.center();
                P::new(center.x + way.x * place.w / 2., center.y + way.y * place.h / 2.)
            }
            _ => self.center(),
        }
    }
}

pub fn edge(form: Form, place: Rect, other: P) -> P {
    let center = place.center();
    if form == Form::Bus {
        // Straight to the bar.
        return P::new(other.x.clamp(place.x, place.right()), center.y);
    }
    let (dx, dy) = (other.x - center.x, other.y - center.y);
    let (across, down) = (place.w / 2., place.h / 2.);
    if (dx == 0. && dy == 0.) || across <= 0. || down <= 0. {
        return center;
    }
    let (x, y) = (dx.abs() / across, dy.abs() / down);
    let part = match form {
        Form::Ellipse | Form::DoubleEllipse => x.hypot(y),
        Form::Rhombus => x + y,
        _ => x.max(y),
    };
    P::new(center.x + dx / part, center.y + dy / part)
}

/// `is_square`: only across and down.
pub fn route(from: &End, to: &End, points: &[P], is_square: bool) -> Vec<P> {
    let next = points.first().copied().unwrap_or_else(|| to.center());
    let last = points.last().copied().unwrap_or_else(|| from.center());
    let line = match (is_square, points.is_empty()) {
        (false, _) => {
            let mut line = vec![from.towards(next)];
            line.extend(points);
            line.push(to.towards(last));
            line
        }
        (true, true) => square(from, to),
        (true, false) => {
            let (start, way) = beside(from, next);
            let (end, _) = beside(to, last);
            let mut line = vec![start];
            let mut is_across = way.x != 0.;
            for point in points.iter().chain([&end]) {
                let now = line[line.len() - 1];
                let (dx, dy) = ((point.x - now.x).abs(), (point.y - now.y).abs());
                if dx > 0.5 && dy > 0.5 {
                    line.push(if is_across {
                        P::new(point.x, now.y)
                    } else {
                        P::new(now.x, point.y)
                    });
                } else {
                    is_across = dx > dy;
                }
                line.push(*point);
                if !(dx > 0.5 && dy > 0.5) {
                    is_across = !is_across;
                }
            }
            line
        }
    };
    simple(line)
}

/// Straight out to a point, if it is beside the shape.
fn beside(end: &End, point: P) -> (P, P) {
    let way = end.way(point);
    let mut start = end.side(way);
    if let Some(place) = end.place.filter(|_| end.fixed.is_none()) {
        if (place.x..=place.right()).contains(&point.x) && way.y != 0. {
            start.x = point.x;
        } else if (place.y..=place.bottom()).contains(&point.y) && way.x != 0. {
            start.y = point.y;
        }
    }
    (start, way)
}

fn square(from: &End, to: &End) -> Vec<P> {
    let (mut out, mut back) = (from.way(to.center()), to.way(from.center()));
    if let (Some(a), Some(b), None, None) = (from.place, to.place, from.fixed, to.fixed) {
        let beside = (b.x - a.right()).max(a.x - b.right());
        let above = (b.y - a.bottom()).max(a.y - b.bottom());
        let (a_center, b_center) = (a.center(), b.center());
        if beside >= above {
            let way = if b_center.x >= a_center.x { 1. } else { -1. };
            (out, back) = (P::new(way, 0.), P::new(-way, 0.));
            let (top, bottom) = (a.y.max(b.y), a.bottom().min(b.bottom()));
            if top < bottom && beside >= 0. {
                let y = (top + bottom) / 2.;
                return vec![P::new(from.side(out).x, y), P::new(to.side(back).x, y)];
            }
        } else {
            let way = if b_center.y >= a_center.y { 1. } else { -1. };
            (out, back) = (P::new(0., way), P::new(0., -way));
            let (left, right) = (a.x.max(b.x), a.right().min(b.right()));
            if left < right && above >= 0. {
                let x = (left + right) / 2.;
                return vec![P::new(x, from.side(out).y), P::new(x, to.side(back).y)];
            }
        }
    }
    let (start, end) = (from.side(out), to.side(back));
    let is_ahead = |from: P, way: P, to: P| (to.x - from.x) * way.x + (to.y - from.y) * way.y >= 0.;
    if out.x != 0. && back.x == -out.x && is_ahead(start, out, end) {
        let x = (start.x + end.x) / 2.;
        return vec![start, P::new(x, start.y), P::new(x, end.y), end];
    }
    if out.y != 0. && back.y == -out.y && is_ahead(start, out, end) {
        let y = (start.y + end.y) / 2.;
        return vec![start, P::new(start.x, y), P::new(end.x, y), end];
    }
    if (out.x == 0.) != (back.x == 0.) {
        let corner = if out.x != 0. {
            P::new(end.x, start.y)
        } else {
            P::new(start.x, end.y)
        };
        if is_ahead(start, out, corner) && is_ahead(end, back, corner) {
            return vec![start, corner, end];
        }
    }
    let far = |point: P, way: P| P::new(point.x + way.x * LEAVE, point.y + way.y * LEAVE);
    let (mut a, mut b) = (far(start, out), far(end, back));
    // Both leave the same way: around the farther one.
    if out == back {
        if out.x != 0. {
            a.x = if out.x > 0. { a.x.max(b.x) } else { a.x.min(b.x) };
            b.x = a.x;
        } else {
            a.y = if out.y > 0. { a.y.max(b.y) } else { a.y.min(b.y) };
            b.y = a.y;
        }
    }
    let corner = if out.x != 0. {
        P::new(a.x, b.y)
    } else {
        P::new(b.x, a.y)
    };
    vec![start, a, corner, b, end]
}

/// Without points that change nothing. At least two are left.
fn simple(line: Vec<P>) -> Vec<P> {
    let mut simple: Vec<P> = Vec::with_capacity(line.len());
    for point in line {
        if let [.., a, b] = simple.as_slice() {
            let is_between = (a.x == b.x && b.x == point.x && (b.y - a.y) * (point.y - b.y) >= 0.)
                || (a.y == b.y && b.y == point.y && (b.x - a.x) * (point.x - b.x) >= 0.);
            if is_between {
                simple.pop();
            }
        }
        if simple.last() != Some(&point) || simple.len() < 2 {
            simple.push(point);
        }
    }
    simple
}

/// `part` from 0 to 1 of its length, and some pixels beside it.
pub fn along(points: &[P], part: f32, beside: f32) -> P {
    let lengths = points
        .windows(2)
        .map(|pair| (pair[1].x - pair[0].x).hypot(pair[1].y - pair[0].y));
    let mut left = lengths.clone().sum::<f32>() * part.clamp(0., 1.);
    for (pair, length) in points.windows(2).zip(lengths) {
        if left <= length && length > 0. {
            let (dx, dy) = ((pair[1].x - pair[0].x) / length, (pair[1].y - pair[0].y) / length);
            return P::new(pair[0].x + dx * left + dy * beside, pair[0].y + dy * left - dx * beside);
        }
        left -= length;
    }
    points.last().copied().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn end(x: f32, y: f32) -> End {
        End {
            place: Some(Rect { x, y, w: 100., h: 40. }),
            form: Form::Box,
            fixed: None,
            loose: P::default(),
        }
    }

    #[test]
    fn a_square_line_has_no_slope() {
        for x in [-300., -120., -50., 0., 50., 120., 300.] {
            for y in [-300., -60., -20., 0., 20., 60., 300.] {
                for fixed in [
                    None,
                    Some((P::new(0.5, 0.), P::default())),
                    Some((P::new(1., 0.5), P::default())),
                ] {
                    for points in [
                        vec![],
                        vec![P::new(170., 90.)],
                        vec![P::new(50., 90.), P::new(200., 95.)],
                    ] {
                        let from = End { fixed, ..end(0., 0.) };
                        let line = route(&from, &end(x, y), &points, true);
                        assert!(line.len() >= 2);
                        for pair in line.windows(2) {
                            let (dx, dy) = (pair[1].x - pair[0].x, pair[1].y - pair[0].y);
                            assert!(dx.abs() < 0.51 || dy.abs() < 0.51, "{x} {y} {fixed:?} {line:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_straight_line_stops_at_the_shape() {
        let line = route(&end(0., 0.), &end(200., 0.), &[], false);
        assert_eq!(line, [P::new(100., 20.), P::new(200., 20.)]);
        let round = End {
            form: Form::Ellipse,
            ..end(0., 0.)
        };
        let start = route(&round, &end(200., 200.), &[], false)[0];
        let (x, y) = ((start.x - 50.) / 50., (start.y - 20.) / 20.);
        assert!((x.hypot(y) - 1.).abs() < 0.001);
    }

    #[test]
    fn finds_the_middle() {
        let line = [P::new(0., 0.), P::new(10., 0.), P::new(10., 30.)];
        assert_eq!(along(&line, 0.5, 0.), P::new(10., 10.));
        assert_eq!(along(&line, 0., -5.), P::new(0., 5.));
        assert_eq!(along(&[], 0.5, 0.), P::default());
    }
}
