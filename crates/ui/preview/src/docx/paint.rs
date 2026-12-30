//! Paints one page. Letters stay letters, so that they are sharp at every zoom.

use gpui_kit::*;
use ui_kit::{fonts, theme};

use super::look::Shades;
use super::model::{Colour, Dash, Document, Insets, Look, Outline, Underline};
use super::page::{Item, Page, Pages, Text};
use super::shown::Shown;
use crate::dusk;
use crate::route::{P, Rect};

/// Smaller letters are only a line: nobody could read them.
const SMALLEST_TEXT: f32 = 2.;
/// Dashes of one line. More would only be slow.
const MOST_DASHES: usize = 2_000;

/// A place in the text of all pages.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub struct Spot {
    pub page: usize,
    /// In the items of the page.
    pub item: usize,
    /// In the bytes of its text.
    pub at: usize,
}

pub struct Painter<'a> {
    pub document: &'a Document,
    pub pages: &'a Pages,
    pub shades: Shades,
    pub zoom: f32,
    /// What is seen of the window.
    pub view: Bounds<Pixels>,
    /// Where the page has its corner.
    pub corner: Point<Pixels>,
    pub selected: Option<(Spot, Spot)>,
    /// What was found on this page.
    pub marks: &'a [(Spot, Spot, Rgba)],
}

fn run(font: Font, colour: Colour, len: usize) -> TextRun {
    TextRun {
        len,
        font,
        color: rgba(colour).into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

/// A line of letters as it is painted, with the place of each letter.
pub struct Shaped {
    /// Pieces, with where each begins: in pixels of the screen and in bytes.
    pieces: Vec<(Pixels, usize, ShapedLine)>,
}

impl Shaped {
    pub fn x(&self, at: usize) -> Pixels {
        let piece = self.pieces.iter().rev().find(|(_, from, _)| *from <= at);
        piece.map_or(px(0.), |(x, from, line)| *x + line.x_for_index(at - from))
    }

    /// The end of a letter that is nearest.
    pub fn at(&self, x: Pixels) -> usize {
        let piece = self.pieces.iter().rev().find(|(from, ..)| *from <= x);
        let Some((left, from, line)) = piece.or(self.pieces.first()) else {
            return 0;
        };
        from + line.closest_index_for_x(x - *left)
    }
}

/// The letters of a piece of text, `zoom` times as large.
pub fn shaped(document: &Document, pages: &Pages, text: &Text, zoom: f32, colour: Colour, window: &Window) -> Shaped {
    let look = &document.looks[text.look as usize];
    let font = pages.fonts[text.look as usize].clone();
    let size = px(look.shown_size() * zoom);
    let shape = |text: SharedString| {
        let run = run(font.clone(), colour, text.len());
        window.text_system().shape_line(text, size, &[run], None)
    };
    if look.spacing == 0 {
        let line = shape(text.text.clone());
        return Shaped {
            pieces: vec![(px(0.), 0, line)],
        };
    }
    // GPUI knows no space between letters.
    let between = px(look.spacing as f32 / 15. * zoom);
    let (mut x, mut pieces) = (px(0.), Vec::new());
    for (at, letter) in text.text.char_indices() {
        let line = shape(letter.to_string().into());
        let width = line.width;
        pieces.push((x, at, line));
        x += width + between;
    }
    Shaped { pieces }
}

impl Painter<'_> {
    fn x(&self, x: f32) -> Pixels {
        self.corner.x + px(x * self.zoom)
    }

    fn y(&self, y: f32) -> Pixels {
        self.corner.y + px(y * self.zoom)
    }

    fn at(&self, at: P) -> Point<Pixels> {
        point(self.x(at.x), self.y(at.y))
    }

    fn place(&self, place: Rect) -> Bounds<Pixels> {
        Bounds::from_corners(
            self.at(P::new(place.x, place.y)),
            self.at(P::new(place.right(), place.bottom())),
        )
    }

    /// `index`: of the page. `pictures`: those that are there already.
    pub fn page(&self, page: &Page, index: usize, pictures: &Shown, window: &mut Window, cx: &mut App) {
        let paper = Bounds::new(
            self.corner,
            size(px(page.width * self.zoom), px(page.height * self.zoom)),
        );
        window.paint_quad(fill(paper, rgba(self.shades.paper)));
        let shown = paper.intersect(&self.view);
        window.with_content_mask(Some(ContentMask { bounds: shown }), |window| {
            let top = f32::from(shown.top() - self.corner.y) / self.zoom;
            let bottom = f32::from(shown.bottom() - self.corner.y) / self.zoom;
            for (items, is_text) in [(&page.behind, false), (&page.items, true), (&page.front, false)] {
                for (at, item) in items.iter().enumerate() {
                    let (from, to) = item.reach();
                    if to < top || from > bottom {
                        continue;
                    }
                    let spot = is_text.then_some(Spot {
                        page: index,
                        item: at,
                        at: 0,
                    });
                    self.item(item, spot, pictures, window, cx);
                }
            }
        });
    }

    fn item(&self, item: &Item, spot: Option<Spot>, pictures: &Shown, window: &mut Window, cx: &mut App) {
        match item {
            Item::Text(text) => self.text(text, spot, window, cx),
            Item::Ground(place, colour) => {
                window.paint_quad(fill(self.place(*place), rgba(self.shades.ground(*colour))));
            }
            Item::Rule {
                from,
                to,
                width,
                dash,
                colour,
            } => self.rule(*from, *to, *width, *dash, self.shades.line(*colour, None), window),
            Item::Shape {
                place,
                outline,
                fill,
                line,
                arrows,
            } => self.shape(*place, outline, *fill, *line, *arrows, window),
            Item::Picture { place, id, cut, turns } => {
                self.picture(*place, *id, *cut, *turns, pictures, window, cx);
            }
            Item::Letters {
                place,
                text,
                look,
                colour,
            } => self.letters(*place, text, *look, *colour, window, cx),
            Item::Unknown(place, name) => self.unknown(*place, name, window, cx),
            Item::Link(..) => {}
        }
    }

    fn text(&self, text: &Text, spot: Option<Spot>, window: &mut Window, cx: &mut App) {
        let look = &self.document.looks[text.look as usize];
        let colour = self.shades.letters(look.colour, text.ground);
        let (left, base) = (self.x(text.x), self.y(text.base));
        let width = px(text.width * self.zoom);
        let high = look.shown_size() * self.zoom;
        if high < SMALLEST_TEXT {
            let thick = px((high * 0.5).max(0.5));
            let bar = Bounds::new(point(left, base - thick), size(width, thick));
            let faint = colour & 0xffff_ff00 | 0x60;
            window.paint_quad(gpui_kit::fill(bar, rgba(faint)));
            return;
        }
        if !text.text.is_empty() {
            let shaped = shaped(self.document, self.pages, text, self.zoom, colour, window);
            if let Some(spot) = spot {
                self.selection(text, &shaped, spot, window);
            }
            for (x, _, line) in &shaped.pieces {
                let height = line.ascent + line.descent.abs();
                let at = point(left + *x, base - line.ascent);
                _ = line.paint(at, height, TextAlign::Left, None, window, cx);
            }
        }
        if text.is_filling && !text.text.is_empty() {
            return;
        }
        self.underline(look, colour, left, base, width, window);
        let thick = self.thick(look, window);
        let strike = |away: f32, window: &mut Window| {
            let line = Bounds::new(point(left, base - px(high * away)), size(width, thick));
            window.paint_quad(gpui_kit::fill(line, rgba(colour)));
        };
        if look.double_strike {
            strike(0.24, window);
            strike(0.34, window);
        } else if look.strike {
            strike(0.29, window);
        }
    }

    fn thick(&self, look: &Look, window: &Window) -> Pixels {
        let screen = window.scale_factor();
        // Whole pixels of the screen are sharp.
        let pixels = (look.size as f32 / 2. * self.zoom * screen / 14.).round().max(1.);
        px(pixels / screen)
    }

    fn underline(&self, look: &Look, colour: Colour, left: Pixels, base: Pixels, width: Pixels, window: &mut Window) {
        if look.underline == Underline::None {
            return;
        }
        let colour = match look.underline_colour {
            Some(own) => self.shades.line(Some(own), None),
            None => colour,
        };
        let size_of = look.size as f32 / 2. * self.zoom * 96. / 72.;
        let mut thick = self.thick(look, window);
        let mut at = point(left, base + px(size_of * 0.12));
        if look.underline == Underline::Thick {
            thick *= 2.;
        }
        let style = |wavy| UnderlineStyle {
            color: Some(rgba(colour).into()),
            thickness: thick,
            wavy,
        };
        let part = match look.underline {
            Underline::Wavy => {
                window.paint_underline(at, width, &style(true));
                return;
            }
            Underline::Dotted => thick,
            Underline::Dashed => thick * 4.,
            _ => {
                window.paint_underline(at, width, &style(false));
                if look.underline == Underline::Double {
                    at.y += thick * 2.;
                    window.paint_underline(at, width, &style(false));
                }
                return;
            }
        };
        let end = left + width;
        for _ in 0..MOST_DASHES {
            if at.x >= end {
                break;
            }
            window.paint_underline(at, part.min(end - at.x), &style(false));
            at.x += part * 2.;
        }
    }

    fn selection(&self, text: &Text, shaped: &Shaped, spot: Spot, window: &mut Window) {
        if text.is_filling {
            return;
        }
        let chosen = if self.shades.is_light {
            theme::paper_selection()
        } else {
            theme::sheet_selection()
        };
        let chosen = self.selected.map(|(from, to)| (from, to, chosen));
        for (from, to, colour) in self.marks.iter().copied().chain(chosen) {
            self.band(text, shaped, spot, (from, to), colour, window);
        }
    }

    /// Behind the letters from one place to another, as far as they are in this text.
    fn band(
        &self,
        text: &Text,
        shaped: &Shaped,
        spot: Spot,
        (from, to): (Spot, Spot),
        colour: Rgba,
        window: &mut Window,
    ) {
        let end = Spot {
            at: text.text.len(),
            ..spot
        };
        let (from, to) = (from.max(spot), to.min(end));
        if from >= to {
            return;
        }
        let left = self.x(text.x);
        // Up to the next piece: letters and spaces of a justified line have no holes between them.
        let right = if to == end {
            self.x(text.x + text.width)
        } else {
            left + shaped.x(to.at)
        };
        let place = Bounds::from_corners(
            point(left + shaped.x(from.at), self.y(text.top)),
            point(right, self.y(text.bottom)),
        );
        window.paint_quad(fill(place, colour));
    }

    fn rule(&self, from: P, to: P, width: f32, dash: Dash, colour: Colour, window: &mut Window) {
        let screen = window.scale_factor();
        let thick = px((width * self.zoom * screen).round().max(1.) / screen);
        let (from, to) = (self.at(from), self.at(to));
        let is_across = (to.x - from.x) >= (to.y - from.y);
        let length = if is_across { to.x - from.x } else { to.y - from.y };
        // Whole pixels, as all lines of the program.
        let snap = |at: Pixels| px((f32::from(at) * screen).round() / screen);
        let part = |start: Pixels, long: Pixels, thick: Pixels, away: Pixels, window: &mut Window| {
            let bounds = if is_across {
                Bounds::new(
                    point(from.x + start, snap(from.y - thick / 2. + away)),
                    size(long, thick),
                )
            } else {
                Bounds::new(
                    point(snap(from.x - thick / 2. + away), from.y + start),
                    size(thick, long),
                )
            };
            window.paint_quad(fill(bounds, rgba(colour)));
        };
        let dash = match dash {
            Dash::Double if width * self.zoom * screen >= 2.5 => {
                let one = px((width * self.zoom * screen / 3.).round().max(1.) / screen);
                part(-one, length + one * 2., one, -one, window);
                part(-one, length + one * 2., one, one, window);
                return;
            }
            Dash::Solid | Dash::Double => {
                // So that corners are closed.
                part(-thick / 2., length + thick, thick, px(0.), window);
                return;
            }
            Dash::Dotted => thick,
            Dash::Dashed => thick * 4.,
        };
        let mut at = px(0.);
        for _ in 0..MOST_DASHES {
            if at >= length {
                break;
            }
            part(at, dash.min(length - at), thick, px(0.), window);
            at += dash * 2.;
        }
    }

    fn shape(
        &self,
        place: Rect,
        outline: &Outline,
        fill: Option<Colour>,
        line: Option<(Colour, f32, Dash)>,
        arrows: (bool, bool),
        window: &mut Window,
    ) {
        let on_screen = |points: &[P]| -> Vec<Point<Pixels>> {
            let point = |at: &P| self.at(P::new(place.x + at.x * place.w, place.y + at.y * place.h));
            points.iter().map(point).collect()
        };
        for (points, is_closed) in &outline.0 {
            let points = on_screen(points);
            if points.len() < 2 {
                continue;
            }
            if let Some(fill) = fill.filter(|_| *is_closed && points.len() > 2) {
                polygon(&points, self.shades.ground(fill), window);
            }
            let Some((colour, width, dash)) = line else { continue };
            let colour = self.shades.line(Some(colour), fill.filter(|_| *is_closed));
            let wide = px((width * self.zoom).max(0.6));
            let mut path = PathBuilder::stroke(wide);
            path = match dash {
                Dash::Dotted => path.dash_array(&[wide, wide * 2.]),
                Dash::Dashed => path.dash_array(&[wide * 4., wide * 3.]),
                _ => path,
            };
            path.move_to(points[0]);
            for point in &points[1..] {
                path.line_to(*point);
            }
            if *is_closed {
                path.close();
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, rgba(colour));
            }
            if *is_closed {
                continue;
            }
            let last = points.len() - 1;
            for (is_there, tip, from) in [
                (arrows.0, points[0], points[1]),
                (arrows.1, points[last], points[last - 1]),
            ] {
                if is_there {
                    arrow(tip, from, wide, colour, window);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn picture(
        &self,
        place: Rect,
        id: usize,
        cut: Insets,
        turns: u8,
        pictures: &Shown,
        window: &mut Window,
        cx: &mut App,
    ) {
        let bounds = self.place(place);
        let Some(found) = pictures.get(id, turns) else {
            // It comes in a moment.
            return;
        };
        let Some(picture) = found else {
            let name = &self.document.pictures[id].name;
            let name = name.rsplit_once('.').map_or("", |(_, end)| end).to_uppercase();
            self.unknown(place, &name, window, cx);
            return;
        };
        if picture.needs_paper && !self.shades.is_light {
            window.paint_quad(fill(bounds, theme::picture_paper()));
        }
        let [top, right, bottom, left] = cut;
        let across = (1. - left - right).max(0.001);
        let down = (1. - top - bottom).max(0.001);
        let whole = size(bounds.size.width / across, bounds.size.height / down);
        let all = Bounds::new(
            point(bounds.left() - whole.width * left, bounds.top() - whole.height * top),
            whole,
        );
        let wide = f32::from(whole.width) * window.scale_factor();
        let image = picture.loaded.fitting(wide).clone();
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            _ = window.paint_image(all, all, Corners::default(), image, 0, false);
        });
    }

    /// As large as their place, as a word over the whole page is.
    fn letters(&self, place: Rect, text: &SharedString, look: u32, colour: Colour, window: &mut Window, cx: &mut App) {
        let bounds = self.place(place);
        let font = self.pages.fonts[look as usize].clone();
        let colour = if self.shades.is_light {
            colour
        } else {
            // Faint letters stay faint.
            let (h, s, l) = dusk::hsl(colour);
            let paper = dusk::hsl(self.shades.paper).2;
            dusk::colour((h, s.min(0.5), paper + (1. - l) * (1. - paper) * 0.8 + 0.06), colour)
        };
        let run = run(font, colour, text.len());
        let shape = |size: Pixels| {
            let run = std::slice::from_ref(&run);
            window.text_system().shape_line(text.clone(), size, run, None)
        };
        let test = shape(px(100.));
        let high = test.ascent + test.descent.abs();
        let factor = (bounds.size.width / test.width.max(px(1.))).min(bounds.size.height / high.max(px(1.)));
        let line = shape(px((100. * factor).clamp(1., 2_000.)));
        let high = line.ascent + line.descent.abs();
        let at = point(bounds.center().x - line.width / 2., bounds.center().y - high / 2.);
        _ = line.paint(at, high, TextAlign::Left, None, window, cx);
    }

    /// A frame with the name of what cannot be drawn.
    fn unknown(&self, place: Rect, name: &str, window: &mut Window, cx: &mut App) {
        let bounds = self.place(place);
        let colour = self.shades.line(Some(0x7f7f_7fff), None);
        window.paint_quad(outline(bounds, rgba(colour), BorderStyle::Dashed));
        if name.is_empty() || bounds.size.height < px(14.) {
            return;
        }
        let run = run(font(fonts::text()), colour, name.len());
        let line = window
            .text_system()
            .shape_line(name.replace('\n', " ").into(), px(fonts::size()), &[run], None);
        if line.width < bounds.size.width {
            let at = bounds.center() - point(line.width / 2., px(9.));
            _ = line.paint(at, px(18.), TextAlign::Left, None, window, cx);
        }
    }
}

fn polygon(points: &[Point<Pixels>], colour: Colour, window: &mut Window) {
    let mut path = PathBuilder::fill();
    path.add_polygon(points, true);
    if let Ok(path) = path.build() {
        window.paint_path(path, rgba(colour));
    }
}

fn arrow(tip: Point<Pixels>, from: Point<Pixels>, wide: Pixels, colour: Colour, window: &mut Window) {
    let away = from - tip;
    let length = away.magnitude() as f32;
    if length <= 0. {
        return;
    }
    let long = f32::from(wide) * 3. + 3.;
    let along = point(away.x * (long / length), away.y * (long / length));
    let side = point(-along.y * 0.45, along.x * 0.45);
    polygon(&[tip, tip + along + side, tip + along - side], colour, window);
}
