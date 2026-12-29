//! The lines of the shapes that Office knows by name, and of those that a file draws itself.

use roxmltree::Node;

use super::model::Outline;
use super::xml::{attr, child, elements, name, number};
use crate::route::P;

/// Lines of a round shape.
const ROUND: usize = 48;
/// Points of a shape that a file draws.
const MOST_POINTS: usize = 20_000;

fn closed(points: &[(f32, f32)]) -> Outline {
    Outline(vec![(points.iter().map(|(x, y)| P::new(*x, *y)).collect(), true)])
}

fn arc(center: (f32, f32), radius: (f32, f32), from: f32, to: f32, steps: usize) -> impl Iterator<Item = (f32, f32)> {
    (0..=steps).map(move |step| {
        let (sin, cos) = (from + (to - from) * step as f32 / steps as f32).to_radians().sin_cos();
        (center.0 + radius.0 * cos, center.1 + radius.1 * sin)
    })
}

/// A rectangle with round corners. `radius`: a share of its shorter side.
fn round(width: f32, height: f32, radius: f32) -> Outline {
    let radius = width.min(height) * radius.clamp(0., 0.5);
    let (x, y) = (radius / width.max(0.01), radius / height.max(0.01));
    let points: Vec<_> = [
        ((x, y), 180.),
        ((1. - x, y), 270.),
        ((1. - x, 1. - y), 0.),
        ((x, 1. - y), 90.),
    ]
    .into_iter()
    .flat_map(|(center, from)| arc(center, (x, y), from, from + 90., 8))
    .collect();
    closed(&points)
}

/// An arrow to the right. `x`: where its head begins.
fn arrow(x: f32, half: f32) -> Vec<(f32, f32)> {
    let (top, bottom) = (0.5 - half, 0.5 + half);
    vec![
        (0., top),
        (x, top),
        (x, 0.),
        (1., 0.5),
        (x, 1.),
        (x, bottom),
        (0., bottom),
    ]
}

/// In shares of a shape of this size. `change`: the first of the numbers that move its lines, as a share.
pub fn named(name: &str, width: f32, height: f32, change: &[f32]) -> Outline {
    let first = |usual: f32| change.first().copied().unwrap_or(usual);
    // Of a slope that is as wide as a share of the height.
    let slope = |share: f32| (share * width.min(height) / width.max(0.01)).clamp(0., 1.);
    let quarter = |points: &[(f32, f32)], turns: usize| {
        let turned: Vec<_> = points
            .iter()
            .map(|(x, y)| match turns {
                1 => (1. - y, *x),
                2 => (1. - x, 1. - y),
                3 => (*y, 1. - x),
                _ => (*x, *y),
            })
            .collect();
        closed(&turned)
    };
    let head = |along: f32, across: f32| {
        let long = change.get(1).copied().unwrap_or(0.5) * across / along.max(0.01);
        arrow(1. - long.clamp(0., 1.), first(0.5).clamp(0., 1.) / 2.)
    };
    let polygon = |count: usize, from: f32| {
        let step = 360. / count as f32;
        let points: Vec<_> = (0..count)
            .map(|index| {
                let (sin, cos) = (from + step * index as f32).to_radians().sin_cos();
                (0.5 + cos / 2., 0.5 + sin / 2.)
            })
            .collect();
        closed(&points)
    };
    match name {
        "ellipse" | "oval" | "flowChartConnector" | "donut" => {
            closed(&arc((0.5, 0.5), (0.5, 0.5), 0., 360., ROUND).collect::<Vec<_>>())
        }
        "roundRect" | "round2SameRect" | "flowChartAlternateProcess" | "wedgeRoundRectCallout" => {
            round(width, height, first(0.166_67))
        }
        "flowChartTerminator" => round(width, height, 0.5),
        "triangle" | "isosTriangle" | "flowChartExtract" => closed(&[(first(0.5), 0.), (1., 1.), (0., 1.)]),
        "flowChartMerge" => closed(&[(0., 0.), (1., 0.), (0.5, 1.)]),
        "rtTriangle" => closed(&[(0., 0.), (1., 1.), (0., 1.)]),
        "diamond" | "flowChartDecision" => closed(&[(0.5, 0.), (1., 0.5), (0.5, 1.), (0., 0.5)]),
        "parallelogram" | "flowChartInputOutput" => {
            let x = slope(first(0.25));
            closed(&[(x, 0.), (1., 0.), (1. - x, 1.), (0., 1.)])
        }
        "trapezoid" => {
            let x = slope(first(0.25));
            closed(&[(x, 0.), (1. - x, 0.), (1., 1.), (0., 1.)])
        }
        "hexagon" | "flowChartPreparation" => {
            let x = slope(first(0.25)).min(0.5);
            closed(&[(x, 0.), (1. - x, 0.), (1., 0.5), (1. - x, 1.), (x, 1.), (0., 0.5)])
        }
        "octagon" => {
            let (x, y) = (
                slope(first(0.29)),
                (first(0.29) * width.min(height) / height.max(0.01)).min(0.5),
            );
            closed(&[
                (x, 0.),
                (1. - x, 0.),
                (1., y),
                (1., 1. - y),
                (1. - x, 1.),
                (x, 1.),
                (0., 1. - y),
                (0., y),
            ])
        }
        "pentagon" => polygon(5, -90.),
        "star5" => {
            let points: Vec<_> = (0..10)
                .map(|index| {
                    let far = if index % 2 == 0 { 0.5 } else { 0.2 };
                    let (sin, cos) = (-90. + 36. * index as f32).to_radians().sin_cos();
                    (0.5 + cos * far, 0.5 + sin * far)
                })
                .collect();
            closed(&points)
        }
        "plus" | "mathPlus" => {
            let (x, y) = (slope(first(0.25)), first(0.25) * width.min(height) / height.max(0.01));
            closed(&[
                (x, 0.),
                (1. - x, 0.),
                (1. - x, y),
                (1., y),
                (1., 1. - y),
                (1. - x, 1. - y),
                (1. - x, 1.),
                (x, 1.),
                (x, 1. - y),
                (0., 1. - y),
                (0., y),
                (x, y),
            ])
        }
        "homePlate" | "flowChartOffpageConnector" => {
            let x = 1. - slope(first(0.5));
            closed(&[(0., 0.), (x, 0.), (1., 0.5), (x, 1.), (0., 1.)])
        }
        "chevron" => {
            let x = slope(first(0.5));
            closed(&[(0., 0.), (1. - x, 0.), (1., 0.5), (1. - x, 1.), (0., 1.), (x, 0.5)])
        }
        "rightArrow" | "notchedRightArrow" | "stripedRightArrow" => quarter(&head(width, height), 0),
        "leftArrow" => quarter(&head(width, height), 2),
        "downArrow" => quarter(&head(height, width), 1),
        "upArrow" => quarter(&head(height, width), 3),
        "leftRightArrow" => {
            let right = head(width, height);
            let half: Vec<_> = right[1..6].to_vec();
            let other = half.iter().map(|(x, y)| (1. - x, 1. - y));
            closed(&half.iter().copied().chain(other).collect::<Vec<_>>())
        }
        "line" | "straightConnector1" | "curvedConnector3" => {
            Outline(vec![(vec![P::new(0., 0.), P::new(1., 1.)], false)])
        }
        "bentConnector2" => Outline(vec![(vec![P::new(0., 0.), P::new(1., 0.), P::new(1., 1.)], false)]),
        "bentConnector3" | "bentConnector4" | "bentConnector5" => {
            let x = first(0.5);
            let points = [(0., 0.), (x, 0.), (x, 1.), (1., 1.)];
            Outline(vec![(points.iter().map(|(x, y)| P::new(*x, *y)).collect(), false)])
        }
        "wedgeRectCallout" => {
            // Its tail comes out of the side below.
            let tail = (0.5 + first(-0.208), 0.5 + change.get(1).copied().unwrap_or(0.625));
            closed(&[(0., 0.), (1., 0.), (1., 1.), (0.42, 1.), tail, (0.17, 1.), (0., 1.)])
        }
        "wedgeEllipseCallout" => closed(&arc((0.5, 0.5), (0.5, 0.5), 0., 360., ROUND).collect::<Vec<_>>()),
        "flowChartManualInput" => closed(&[(0., 0.2), (1., 0.), (1., 1.), (0., 1.)]),
        "flowChartManualOperation" => closed(&[(0., 0.), (1., 0.), (0.8, 1.), (0.2, 1.)]),
        "snip1Rect" | "foldedCorner" | "flowChartPunchedCard" => {
            let x = slope(0.166);
            let y = 0.166 * width.min(height) / height.max(0.01);
            closed(&[(0., 0.), (1. - x, 0.), (1., y), (1., 1.), (0., 1.)])
        }
        _ => closed(&[(0., 0.), (1., 0.), (1., 1.), (0., 1.)]),
    }
}

/// `a:custGeom`.
pub fn drawn(node: Node) -> Option<Outline> {
    let mut lines: Vec<(Vec<P>, bool)> = Vec::new();
    let mut left = MOST_POINTS;
    for path in elements(child(node, "pathLst")?) {
        let side = |name| number::<f32>(path, name).filter(|side| *side > 0.).unwrap_or(1.);
        let (width, height) = (side("w"), side("h"));
        for step in elements(path) {
            let points: Vec<P> = elements(step)
                .filter(|point| name(*point) == "pt")
                .filter_map(|point| {
                    let of = |name| attr(point, name)?.parse::<f32>().ok();
                    Some(P::new(of("x")? / width, of("y")? / height))
                })
                .collect();
            left = left.checked_sub(9)?;
            match (name(step), &points[..]) {
                ("moveTo", [at]) => lines.push((vec![*at], false)),
                ("lnTo", [at]) => lines.last_mut()?.0.push(*at),
                ("cubicBezTo", [a, b, to]) => {
                    let line = &mut lines.last_mut()?.0;
                    let from = *line.last()?;
                    line.extend((1..=8).map(|step| {
                        let t = step as f32 / 8.;
                        let u = 1. - t;
                        let (p, q, r, s) = (u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t);
                        P::new(
                            from.x * p + a.x * q + b.x * r + to.x * s,
                            from.y * p + a.y * q + b.y * r + to.y * s,
                        )
                    }));
                }
                ("quadBezTo", [a, to]) => {
                    let line = &mut lines.last_mut()?.0;
                    let from = *line.last()?;
                    line.extend((1..=8).map(|step| {
                        let t = step as f32 / 8.;
                        let u = 1. - t;
                        P::new(
                            from.x * u * u + a.x * 2. * u * t + to.x * t * t,
                            from.y * u * u + a.y * 2. * u * t + to.y * t * t,
                        )
                    }));
                }
                ("arcTo", _) => {
                    let of = |name| number::<f32>(step, name).unwrap_or(0.);
                    let (x, y) = (of("wR") / width, of("hR") / height);
                    // In 60000ths of a degree.
                    let (start, swing) = (of("stAng") / 60_000., of("swAng") / 60_000.);
                    let line = &mut lines.last_mut()?.0;
                    let from = *line.last()?;
                    let (sin, cos) = start.to_radians().sin_cos();
                    let center = (from.x - x * cos, from.y - y * sin);
                    line.extend(arc(center, (x, y), start, start + swing, 16).map(|(x, y)| P::new(x, y)));
                }
                ("close", _) => lines.last_mut()?.1 = true,
                _ => {}
            }
        }
    }
    let is_sane = |point: &P| point.x.abs() < 100. && point.y.abs() < 100.;
    let all_sane = lines.iter().all(|(points, _)| points.iter().all(is_sane));
    (!lines.is_empty() && all_sane).then_some(Outline(lines))
}

#[cfg(test)]
mod tests {
    use super::super::xml::parse;
    use super::*;

    #[test]
    fn every_name_has_lines() {
        for name in [
            "rect",
            "ellipse",
            "roundRect",
            "rightArrow",
            "upArrow",
            "leftRightArrow",
            "star5",
            "octagon",
            "nothing",
        ] {
            let Outline(lines) = named(name, 100., 50., &[]);
            assert!(!lines.is_empty());
            for point in lines.iter().flat_map(|(points, _)| points) {
                assert!(
                    (-0.01..=1.01).contains(&point.x) && (-0.01..=1.01).contains(&point.y),
                    "{name} {point:?}"
                );
            }
        }
    }

    #[test]
    fn a_file_draws_its_own() {
        let xml = parse(
            "<g><pathLst><path w='10' h='20'><moveTo><pt x='0' y='0'/></moveTo><lnTo><pt x='10' y='20'/></lnTo><close/>\
             </path></pathLst></g>",
        )
        .unwrap();
        let outline = drawn(xml.root_element()).unwrap();
        assert_eq!(outline.0, [(vec![P::new(0., 0.), P::new(1., 1.)], true)]);
        let broken = parse("<g><pathLst><path><lnTo><pt x='1' y='1'/></lnTo></path></pathLst></g>").unwrap();
        assert!(drawn(broken.root_element()).is_none());
    }
}
