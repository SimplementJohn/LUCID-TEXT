//! Charts, drawn from the numbers that the file keeps with them: bars, lines, areas, points and pies.

use std::sync::Arc;

use roxmltree::Node;

use super::model::{Across, Align, Block, Colour, Dash, Format, Leading, Outline, POINT, Paragraph, Part, TextBox};
use super::outline;
use super::read::{Letters, Reader};
use super::xml::{child, child_val, elements, find, flag, name, number};
use crate::route::{P, Rect};

const MOST_SERIES: usize = 60;
const MOST_POINTS: usize = 2_000;
const FAINT: Colour = 0x5959_59ff;
const GRID: Colour = 0xd9d9_d9ff;
/// Of the letters, in points.
const SIZE: f32 = 9.;
/// Of a line of them, in pixels.
const LINE: f32 = 16.;
const LEGEND_LINE: f32 = 18.;

type Parts = Vec<(Rect, Part)>;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// Bars that stand.
    Column,
    Bar,
    Line,
    Area,
    Points,
    Pie,
}

struct Series {
    kind: Kind,
    name: String,
    colour: Colour,
    /// Of a single bar, or a piece of a pie.
    colours: Vec<Option<Colour>>,
    names: Vec<String>,
    /// Along the axis below, for points.
    places: Vec<Option<f32>>,
    values: Vec<Option<f32>>,
}

/// The texts that the program which wrote it has kept.
fn kept(node: Option<Node>) -> Vec<String> {
    const KINDS: [&str; 4] = ["strCache", "numCache", "strLit", "numLit"];
    let Some(cache) = node.and_then(|node| KINDS.iter().find_map(|name| find(node, name))) else {
        return Vec::new();
    };
    let count = child(cache, "ptCount").and_then(|count| number::<usize>(count, "val"));
    let mut texts = vec![String::new(); count.unwrap_or(0).min(MOST_POINTS)];
    for point in elements(cache).filter(|point| name(*point) == "pt") {
        let text = child(point, "v").and_then(|text| text.text());
        let Some(index) = number::<usize>(point, "idx").filter(|index| *index < MOST_POINTS) else {
            continue;
        };
        // Not every program says how many there are.
        texts.resize(texts.len().max(index + 1), String::new());
        text.unwrap_or_default().trim().clone_into(&mut texts[index]);
    }
    texts
}

fn numbers(node: Option<Node>) -> Vec<Option<f32>> {
    let texts = kept(node).into_iter();
    texts
        .map(|text| text.parse::<f32>().ok().filter(|value| value.is_finite()))
        .collect()
}

/// Steps of 1, 2 or 5 that go over all values: the first, the last, the step.
fn steps(least: f32, most: f32) -> (f32, f32, f32) {
    let range = (most - least).max(most.abs() * 1e-3).max(1e-6);
    let rough = range / 5.;
    let power = 10_f32.powf(rough.log10().floor());
    let step = [1., 2., 5., 10.]
        .map(|step| step * power)
        .into_iter()
        .find(|step| *step >= rough * 0.999)
        .unwrap_or(rough);
    ((least / step).floor() * step, (most / step).ceil() * step, step)
}

fn value_text(value: f32, step: f32) -> String {
    let digits = (-step.log10().floor()).clamp(0., 6.) as usize;
    let text = format!("{value:.digits$}");
    let is_zero = text.trim_start_matches('-').chars().all(|digit| "0.".contains(digit));
    if is_zero { "0".to_owned() } else { text }
}

/// The part of the chart where the values are, and what its axis goes over.
struct Field {
    place: Rect,
    least: f32,
    most: f32,
    /// The values go to the right.
    is_flat: bool,
    /// Values beside each other.
    count: usize,
}

impl Field {
    fn share(&self, value: f32) -> f32 {
        (value - self.least) / (self.most - self.least).max(1e-9)
    }

    /// Of one value among its neighbours.
    fn slot(&self) -> f32 {
        let far = if self.is_flat { self.place.h } else { self.place.w };
        far / self.count as f32
    }
}

impl Reader<'_, '_, '_> {
    /// `None`: it is of a kind that is not drawn.
    pub fn chart(&mut self, root: Node, place: Rect, parts: &mut Parts) -> Option<()> {
        let chart = child(root, "chart")?;
        let mut series = Vec::new();
        let (mut is_stacked, mut is_share) = (false, false);
        for node in elements(child(chart, "plotArea")?) {
            let kind = match name(node) {
                "barChart" | "bar3DChart" if child_val(node, "barDir") == Some("bar") => Kind::Bar,
                "barChart" | "bar3DChart" => Kind::Column,
                "lineChart" | "line3DChart" => Kind::Line,
                "areaChart" | "area3DChart" => Kind::Area,
                "scatterChart" | "bubbleChart" => Kind::Points,
                "pieChart" | "pie3DChart" | "doughnutChart" | "ofPieChart" => Kind::Pie,
                other if other.ends_with("Chart") => return None,
                _ => continue,
            };
            let grouping = child_val(node, "grouping");
            is_share |= grouping == Some("percentStacked");
            is_stacked |= is_share || grouping == Some("stacked");
            for one in elements(node).filter(|one| name(*one) == "ser") {
                if series.len() < MOST_SERIES {
                    series.push(self.series(one, kind, series.len()));
                }
            }
        }
        let first = series.first()?;
        if series.iter().all(|one| one.values.iter().all(Option::is_none)) {
            return None;
        }
        let mut inner = Rect {
            x: place.x + 10.,
            y: place.y + 8.,
            w: place.w - 20.,
            h: place.h - 16.,
        };
        if inner.w < 60. || inner.h < 40. {
            return None;
        }
        let title = title(chart).or_else(|| {
            let is_told = !child(chart, "autoTitleDeleted").is_some_and(flag);
            (series.len() == 1 && is_told).then(|| first.name.clone())
        });
        if let Some(title) = title.filter(|title| !title.is_empty()) {
            self.label(&title, Rect { h: 26., ..inner }, Align::Center, 14., parts);
            (inner.y, inner.h) = (inner.y + 30., inner.h - 30.);
        }
        if let Some(legend) = child(chart, "legend") {
            let names: Vec<(String, Colour)> = if first.kind == Kind::Pie {
                let of = |index: usize| first.names.get(index).cloned().unwrap_or_default();
                let pieces = 0..first.values.len();
                pieces.map(|index| (of(index), self.piece(first, index))).collect()
            } else {
                series.iter().map(|one| (one.name.clone(), one.colour)).collect()
            };
            if matches!(child_val(legend, "legendPos"), Some("b" | "t")) {
                self.legend_below(&names, &mut inner, parts);
            } else {
                self.legend_beside(&names, &mut inner, parts);
            }
        }
        if first.kind == Kind::Pie {
            self.pie(first, inner, parts);
        } else {
            self.plot(&series, inner, is_stacked, is_share, parts);
        }
        Some(())
    }

    fn series(&self, node: Node, kind: Kind, index: usize) -> Series {
        let own = child(node, "spPr");
        let fill = own.and_then(|own| self.fill(own)).flatten();
        let line = own.and_then(|own| self.line(own, None)).map(|(colour, ..)| colour);
        let said = if matches!(kind, Kind::Line | Kind::Points) {
            line.or(fill)
        } else {
            fill.or(line)
        };
        let values = numbers(child(node, "val").or_else(|| child(node, "yVal")));
        let mut colours = vec![None; values.len()];
        for point in elements(node).filter(|one| name(*one) == "dPt") {
            let place = child(point, "idx").and_then(|index| number::<usize>(index, "val"));
            let colour = child(point, "spPr").and_then(|own| self.fill(own)).flatten();
            if let Some(place) = place.and_then(|place| colours.get_mut(place)) {
                *place = colour;
            }
        }
        Series {
            kind,
            name: kept(child(node, "tx")).into_iter().next().unwrap_or_default(),
            colour: said.unwrap_or_else(|| self.accent(index)),
            colours,
            names: kept(child(node, "cat")),
            places: numbers(child(node, "xVal")),
            values,
        }
    }

    fn accent(&self, index: usize) -> Colour {
        const USUAL: [Colour; 6] = [
            0x4472_c4ff,
            0xed7d_31ff,
            0xa5a5_a5ff,
            0xffc0_00ff,
            0x5b9b_d5ff,
            0x70ad_47ff,
        ];
        let own = self.styles.theme.colour(&format!("accent{}", index % 6 + 1));
        own.unwrap_or(USUAL[index % 6])
    }

    fn piece(&self, series: &Series, index: usize) -> Colour {
        let own = series.colours.get(index).copied().flatten();
        own.unwrap_or_else(|| self.accent(index))
    }

    fn label(&mut self, text: &str, place: Rect, align: Align, size: f32, parts: &mut Parts) {
        if text.is_empty() {
            return;
        }
        let cell = self.cell.clone();
        let mut look = self.styles.base(None, &cell).look.clone();
        look.size = (size * 2.) as i32;
        look.colour = Some(FAINT);
        let mut letters = Letters::default();
        self.add_text(text, &look, None, &mut letters);
        let paragraph = Paragraph {
            format: Arc::new(Format {
                align,
                leading: Leading::Exactly(size * POINT * 1.2),
                ..Format::default()
            }),
            look: self.look_id(&look),
            marker: None,
            text: letters.text,
            inlines: letters.inlines,
            heading: None,
            is_contents: false,
        };
        let shape = Part::Shape {
            outline: Arc::default(),
            fill: None,
            line: None,
            arrows: (false, false),
            text: Some(Arc::new(TextBox {
                blocks: vec![Block::Paragraph(paragraph)],
                insets: [0.; 4],
                align: Across::Middle,
            })),
        };
        parts.push((place, shape));
    }

    fn legend_beside(&mut self, names: &[(String, Colour)], inner: &mut Rect, parts: &mut Parts) {
        let width = names.iter().map(|(name, _)| legend_width(name)).fold(0., f32::max);
        let width = width.min(inner.w * 0.4);
        inner.w -= width + 8.;
        let high = names.len() as f32 * LEGEND_LINE;
        let mut at = P::new(inner.right() + 8., inner.y + ((inner.h - high) / 2.).max(0.));
        for (name, colour) in names {
            if at.y + LEGEND_LINE > inner.bottom() + 1. {
                break;
            }
            self.legend_line(name, *colour, at, width, parts);
            at.y += LEGEND_LINE;
        }
    }

    fn legend_below(&mut self, names: &[(String, Colour)], inner: &mut Rect, parts: &mut Parts) {
        let mut rows: Vec<(f32, Vec<&(String, Colour)>)> = Vec::new();
        for one in names {
            let width = legend_width(&one.0);
            match rows.last_mut() {
                Some((used, row)) if *used + width <= inner.w => {
                    *used += width;
                    row.push(one);
                }
                _ => rows.push((width, vec![one])),
            }
        }
        rows.truncate(4);
        inner.h -= rows.len() as f32 * LEGEND_LINE + 4.;
        for (index, (used, row)) in rows.iter().enumerate() {
            let y = inner.bottom() + 4. + index as f32 * LEGEND_LINE;
            let mut x = inner.x + (inner.w - used) / 2.;
            for (name, colour) in row {
                let width = legend_width(name);
                self.legend_line(name, *colour, P::new(x, y), width, parts);
                x += width;
            }
        }
    }

    fn legend_line(&mut self, name: &str, colour: Colour, at: P, width: f32, parts: &mut Parts) {
        let square = Rect {
            x: at.x,
            y: at.y + 5.,
            w: 8.,
            h: 8.,
        };
        parts.push((square, area(outline::named("rect", 8., 8., &[]), colour)));
        let text = Rect {
            x: at.x + 12.,
            y: at.y,
            w: width - 8.,
            h: LEGEND_LINE,
        };
        self.label(name, text, Align::Left, SIZE, parts);
    }

    fn pie(&mut self, series: &Series, inner: Rect, parts: &mut Parts) {
        let side = inner.w.min(inner.h);
        let place = Rect {
            x: inner.center().x - side / 2.,
            y: inner.center().y - side / 2.,
            w: side,
            h: side,
        };
        let values = series.values.iter().map(|value| value.unwrap_or(0.).max(0.));
        let all: f32 = values.clone().sum();
        let mut from = -90.;
        for (index, value) in values.enumerate().filter(|(_, value)| *value > 0.) {
            let to = from + value / all * 360.;
            let count = ((to - from) / 5.).ceil().max(1.) as usize;
            let mut points = vec![P::new(0.5, 0.5)];
            points.extend((0..=count).map(|step| {
                let angle = from + (to - from) * step as f32 / count as f32;
                let (sin, cos) = angle.to_radians().sin_cos();
                P::new(0.5 + cos / 2., 0.5 + sin / 2.)
            }));
            let shape = area(Outline(vec![(points, true)]), self.piece(series, index));
            parts.push((place, shape));
            from = to;
        }
    }

    /// Everything that has two axes.
    fn plot(&mut self, series: &[Series], inner: Rect, is_stacked: bool, is_share: bool, parts: &mut Parts) {
        let count = series.iter().map(|one| one.values.len()).max().unwrap_or(0).max(1);
        let spans = spans(series, count, is_stacked, is_share);
        let ends = spans.iter().flatten().flatten().map(|(_, to)| *to);
        let (least, most, step) = steps(ends.clone().fold(0., f32::min), ends.fold(0., f32::max));
        let is_flat = series.iter().any(|one| one.kind == Kind::Bar);
        let names = series.iter().map(|one| &one.names).find(|names| !names.is_empty());
        let names = names.cloned().unwrap_or_default();
        let longest = if is_flat {
            let letters = names.iter().map(|name| name.chars().count());
            letters.max().unwrap_or(0).min(18)
        } else {
            let texts = [value_text(most, step), value_text(least, step)];
            texts.iter().map(String::len).max().unwrap_or(0) + usize::from(is_share)
        };
        let beside = longest as f32 * SIZE * POINT * 0.55 + 8.;
        let field = Field {
            place: Rect {
                x: inner.x + beside,
                y: inner.y + 6.,
                w: (inner.w - beside - 6.).max(10.),
                h: (inner.h - 26.).max(10.),
            },
            least,
            most,
            is_flat,
            count,
        };
        self.values(&field, step, beside, is_share, parts);
        let bars: Vec<usize> = (0..series.len())
            .filter(|index| matches!(series[*index].kind, Kind::Bar | Kind::Column))
            .collect();
        let together = if is_stacked { 1 } else { bars.len().max(1) };
        for (index, one) in series.iter().enumerate() {
            if matches!(one.kind, Kind::Bar | Kind::Column) {
                let turn = bars.iter().position(|bar| *bar == index).unwrap_or(0);
                add_bars(one, &spans[index], &field, (turn % together, together), parts);
            } else {
                add_line(one, &spans[index], &field, parts);
            }
        }
        self.names(&names, &field, beside, parts);
    }

    /// The lines behind, with what they stand for.
    fn values(&mut self, field: &Field, step: f32, beside: f32, is_share: bool, parts: &mut Parts) {
        let place = field.place;
        for index in 0..=20 {
            let at = field.least + step * index as f32;
            if at > field.most + step / 2. {
                break;
            }
            let along = field.share(at);
            let text = value_text(at, step) + if is_share { "%" } else { "" };
            let (from, to, corner, width, align) = if field.is_flat {
                let x = place.x + place.w * along;
                let corner = P::new(x - 30., place.bottom() + 3.);
                (
                    P::new(x, place.y),
                    P::new(x, place.bottom()),
                    corner,
                    60.,
                    Align::Center,
                )
            } else {
                let y = place.bottom() - place.h * along;
                let corner = P::new(place.x - beside, y - LINE / 2.);
                (
                    P::new(place.x, y),
                    P::new(place.right(), y),
                    corner,
                    beside - 6.,
                    Align::Right,
                )
            };
            parts.push(line(&[from, to], GRID, 1.));
            let label = Rect {
                x: corner.x,
                y: corner.y,
                w: width,
                h: LINE,
            };
            self.label(&text, label, align, SIZE, parts);
        }
    }

    /// As many as there is room for.
    fn names(&mut self, names: &[String], field: &Field, beside: f32, parts: &mut Parts) {
        let (place, slot) = (field.place, field.slot());
        let every = ((if field.is_flat { 14. } else { 44. }) / slot).ceil().max(1.) as usize;
        for (index, name) in names.iter().enumerate().take(field.count).step_by(every) {
            let along = slot * index as f32;
            let (label, align) = if field.is_flat {
                let label = Rect {
                    x: place.x - beside,
                    y: place.bottom() - along - slot / 2. - LINE / 2.,
                    w: beside - 6.,
                    h: LINE,
                };
                (label, Align::Right)
            } else {
                let label = Rect {
                    x: place.x + along,
                    y: place.bottom() + 3.,
                    w: slot * every as f32,
                    h: LINE,
                };
                (label, Align::Center)
            };
            self.label(name, label, align, SIZE, parts);
        }
    }
}

/// Roughly, as no font is at hand here.
fn legend_width(name: &str) -> f32 {
    name.chars().count().min(40) as f32 * SIZE * POINT * 0.52 + 26.
}

fn title(chart: Node) -> Option<String> {
    let texts = child(chart, "title")?.descendants();
    let texts = texts.filter(|node| node.is_element() && name(*node) == "t");
    let title: String = texts.filter_map(|node| node.text()).collect();
    (!title.is_empty()).then_some(title)
}

/// From where to where each value goes: on top of each other, or each from zero.
fn spans(series: &[Series], count: usize, is_stacked: bool, is_share: bool) -> Vec<Vec<Option<(f32, f32)>>> {
    let value = |one: &Series, index: usize| one.values.get(index).copied().flatten();
    let whole: Vec<f32> = (0..count)
        .map(|index| {
            let values = series.iter().filter_map(|one| value(one, index));
            values.map(f32::abs).sum()
        })
        .collect();
    let mut sums = vec![(0_f32, 0_f32); count];
    let mut span = |one: &Series, index: usize| {
        let mut own = value(one, index)?;
        if is_share {
            own = own / whole[index].max(1e-9) * 100.;
        }
        if !is_stacked {
            return Some((0., own));
        }
        let sum = if own < 0. {
            &mut sums[index].1
        } else {
            &mut sums[index].0
        };
        let from = *sum;
        *sum += own;
        Some((from, *sum))
    };
    series
        .iter()
        .map(|one| (0..count).map(|index| span(one, index)).collect())
        .collect()
}

/// `turn`: which one it is of those that stand together.
fn add_bars(series: &Series, spans: &[Option<(f32, f32)>], field: &Field, turn: (usize, usize), parts: &mut Parts) {
    let (place, slot) = (field.place, field.slot());
    let thick = slot * 0.65 / turn.1 as f32;
    for (index, span) in spans.iter().enumerate() {
        let Some((from, to)) = *span else { continue };
        let (low, high) = (field.share(from.min(to)), field.share(from.max(to)));
        let along = slot * (index as f32 + 0.175) + thick * turn.0 as f32;
        let bar = if field.is_flat {
            Rect {
                x: place.x + place.w * low,
                y: place.bottom() - along - thick,
                w: place.w * (high - low),
                h: thick,
            }
        } else {
            Rect {
                x: place.x + along,
                y: place.bottom() - place.h * high,
                w: thick,
                h: place.h * (high - low),
            }
        };
        let colour = series.colours.get(index).copied().flatten().unwrap_or(series.colour);
        parts.push((bar, area(outline::named("rect", bar.w, bar.h, &[]), colour)));
    }
}

fn add_line(series: &Series, spans: &[Option<(f32, f32)>], field: &Field, parts: &mut Parts) {
    let place = field.place;
    let places = series.places.iter().flatten().copied();
    let first = places.clone().fold(f32::MAX, f32::min);
    let last = places.fold(f32::MIN, f32::max);
    let point = |index: usize, value: f32| {
        let across = match series.places.get(index).copied().flatten() {
            Some(place) if last > first => (place - first) / (last - first),
            _ => (index as f32 + 0.5) / field.count as f32,
        };
        P::new(
            place.x + place.w * across,
            place.bottom() - place.h * field.share(value),
        )
    };
    let known = spans.iter().enumerate();
    let known = known.filter_map(|(index, span)| span.map(|(from, to)| (point(index, from), point(index, to))));
    let (below, tops): (Vec<P>, Vec<P>) = known.unzip();
    match series.kind {
        Kind::Area if tops.len() > 1 => {
            let around: Vec<P> = tops.iter().copied().chain(below.into_iter().rev()).collect();
            let place = Rect::around(&around);
            parts.push((place, area(inside(&around, place, true), series.colour)));
        }
        Kind::Line if tops.len() > 1 => parts.push(line(&tops, series.colour, 2.5)),
        _ => {
            for point in tops {
                let dot = Rect {
                    x: point.x - 3.,
                    y: point.y - 3.,
                    w: 6.,
                    h: 6.,
                };
                parts.push((dot, area(outline::named("ellipse", 6., 6., &[]), series.colour)));
            }
        }
    }
}

/// Points as shares of a place.
fn inside(points: &[P], place: Rect, is_closed: bool) -> Outline {
    let share = |at: f32, from: f32, size: f32| if size > 0. { (at - from) / size } else { 0. };
    let points = points
        .iter()
        .map(|point| P::new(share(point.x, place.x, place.w), share(point.y, place.y, place.h)));
    Outline(vec![(points.collect(), is_closed)])
}

fn area(outline: Outline, colour: Colour) -> Part {
    Part::Shape {
        outline: Arc::new(outline),
        fill: Some(colour),
        line: None,
        arrows: (false, false),
        text: None,
    }
}

fn line(points: &[P], colour: Colour, width: f32) -> (Rect, Part) {
    let place = Rect::around(points);
    let shape = Part::Shape {
        outline: Arc::new(inside(points, place, false)),
        fill: None,
        line: Some((colour, width, Dash::Solid)),
        arrows: (false, false),
        text: None,
    };
    (place, shape)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_axis_has_round_numbers() {
        assert_eq!(steps(0., 4.3), (0., 5., 1.));
        assert_eq!(steps(-3., 87.), (-20., 100., 20.));
        assert_eq!(value_text(0.5, 0.1), "0.5");
        assert_eq!(value_text(-0.000_01, 1.), "0");
        // Nothing to divide by, and no end of steps.
        let (from, to, step) = steps(0., 0.);
        assert!(step > 0. && to >= from);
    }
}
