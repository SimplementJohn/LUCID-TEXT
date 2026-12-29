//! A draw.io file as its drawing. It is only read: the text of the file stays as it is.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{prelude::*, *};
use ropey::Rope;
use ui_kit::{fonts, theme, tr};

use crate::drawio::{self, Across, Colour, Down, Form, Item, Label, Shape, Sheet, Tip};
use crate::outline::outline;
use crate::pictures::{self, Loaded};
use crate::route::{P, Rect};

const DELAY: Duration = Duration::from_millis(300);
const LARGEST: usize = 64 << 20;
/// In memory, of all the pictures of a file.
const MOST_PICTURES: usize = 256 << 20;
const ZOOM: std::ops::RangeInclusive<f32> = 0.02..=8.;
/// Around the drawing, in its own pixels.
const MARGIN: f32 = 24.;
/// Smaller letters are not drawn: nobody could read them.
const SMALLEST_TEXT: f32 = 2.5;
const LINE: f32 = 1.2;
/// Between a shape and its text.
const INSET: f32 = 4.;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Trouble {
    NoDiagram,
    TooLarge,
}

struct Drawing {
    sheets: Vec<Sheet>,
    /// Of each sheet.
    pictures: Vec<Vec<Option<Loaded>>>,
}

pub struct DiagramView {
    focus: FocusHandle,
    drawing: Option<Arc<Drawing>>,
    sheet: usize,
    trouble: Option<Trouble>,
    zoom: f32,
    /// The point of the drawing in the corner of the view.
    corner: P,
    /// All of it is in view, whatever the size of the window.
    fits: bool,
    view: Bounds<Pixels>,
    dragged: Option<Point<Pixels>>,
    reading: Task<()>,
}

impl Focusable for DiagramView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl DiagramView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.on_release(|view, cx| {
            if let Some(drawing) = view.drawing.take() {
                forget(&drawing, cx);
            }
        })
        .detach();
        Self {
            focus: cx.focus_handle(),
            drawing: None,
            sheet: 0,
            trouble: None,
            zoom: 1.,
            corner: P::default(),
            fits: true,
            view: Bounds::default(),
            dragged: None,
            reading: Task::ready(()),
        }
    }

    /// Shows this text soon.
    pub fn set_text(&mut self, text: Rope, cx: &mut Context<Self>) {
        let delay = if self.drawing.is_some() { DELAY } else { Duration::ZERO };
        let svg = cx.svg_renderer();
        self.reading = cx.spawn(async move |view, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            let read = cx.background_executor().spawn(async move {
                if text.len() > LARGEST {
                    return Err(Trouble::TooLarge);
                }
                let sheets = drawio::read(&text.to_string()).filter(|sheets| !sheets.is_empty());
                let mut sheets = sheets.ok_or(Trouble::NoDiagram)?;
                let mut used = 0;
                let mut load = |picture: drawio::Picture| {
                    if used > MOST_PICTURES {
                        return None;
                    }
                    let svg = svg.clone();
                    let load = AssertUnwindSafe(|| pictures::read(picture.bytes, picture.is_svg, svg));
                    let loaded = catch_unwind(load).ok().flatten()?;
                    used += loaded.bytes;
                    Some(loaded)
                };
                let pictures = sheets
                    .iter_mut()
                    .map(|sheet| std::mem::take(&mut sheet.pictures).into_iter().map(&mut load).collect())
                    .collect();
                Ok(Drawing { sheets, pictures })
            });
            let read = read.await;
            view.update(cx, |view, cx| {
                match read {
                    Ok(drawing) => {
                        view.trouble = None;
                        view.sheet = view.sheet.min(drawing.sheets.len() - 1);
                        if let Some(old) = view.drawing.replace(Arc::new(drawing)) {
                            forget(&old, cx);
                        }
                        view.fit_again();
                    }
                    // The last drawing stays: a text is not whole while somebody writes it.
                    Err(trouble) => view.trouble = Some(trouble),
                }
                cx.notify();
            })
            .ok();
        });
    }

    fn sheet(&self) -> Option<&Sheet> {
        self.drawing.as_ref()?.sheets.get(self.sheet)
    }

    fn show_sheet(&mut self, sheet: usize, cx: &mut Context<Self>) {
        let count = self.drawing.as_ref().map_or(0, |drawing| drawing.sheets.len());
        if sheet < count {
            self.sheet = sheet;
            self.fit(cx);
        }
    }

    fn fit(&mut self, cx: &mut Context<Self>) {
        self.fits = true;
        self.fit_again();
        cx.notify();
    }

    fn fit_again(&mut self) {
        let Some(place) = self.sheet().map(|sheet| sheet.place).filter(|_| self.fits) else {
            return;
        };
        let (width, height) = (f32::from(self.view.size.width), f32::from(self.view.size.height));
        if width <= 0. || height <= 0. {
            return;
        }
        let zoom = (width / (place.w + 2. * MARGIN)).min(height / (place.h + 2. * MARGIN));
        self.zoom = zoom.clamp(*ZOOM.start(), 1.);
        let center = place.center();
        self.corner = P::new(center.x - width / self.zoom / 2., center.y - height / self.zoom / 2.);
    }

    /// The point of the drawing under `at` stays there.
    fn zoom_by(&mut self, factor: f32, at: Point<Pixels>, cx: &mut Context<Self>) {
        let zoom = (self.zoom * factor).clamp(*ZOOM.start(), *ZOOM.end());
        let within = at - self.view.origin;
        let moved = 1. / self.zoom - 1. / zoom;
        self.fits = false;
        self.zoom = zoom;
        self.move_to(
            self.corner + P::new(f32::from(within.x) * moved, f32::from(within.y) * moved),
            cx,
        );
    }

    /// Some of the drawing always stays in view.
    fn move_to(&mut self, corner: P, cx: &mut Context<Self>) {
        let Some(place) = self.sheet().map(|sheet| sheet.place) else {
            return;
        };
        let size = self.view.size.map(|side| f32::from(side) / self.zoom);
        let some = 60. / self.zoom;
        self.corner = P::new(
            corner.x.clamp(
                place.x - (size.width - some).max(0.),
                (place.right() - some).max(place.x),
            ),
            corner.y.clamp(
                place.y - (size.height - some).max(0.),
                (place.bottom() - some).max(place.y),
            ),
        );
        self.fits = false;
        cx.notify();
    }

    fn move_by(&mut self, across: f32, down: f32, cx: &mut Context<Self>) {
        self.move_to(self.corner + P::new(across / self.zoom, down / self.zoom), cx);
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if key.modifiers.control || key.modifiers.alt || key.modifiers.platform {
            return;
        }
        let center = self.view.center();
        match key.key.as_str() {
            "left" => self.move_by(-60., 0., cx),
            "right" => self.move_by(60., 0., cx),
            "up" => self.move_by(0., -60., cx),
            "down" => self.move_by(0., 60., cx),
            "+" | "=" => self.zoom_by(1.25, center, cx),
            "-" => self.zoom_by(0.8, center, cx),
            "0" | "home" => self.fit(cx),
            "pagedown" => self.show_sheet(self.sheet + 1, cx),
            "pageup" => self.show_sheet(self.sheet.saturating_sub(1), cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let moved = event.delta.pixel_delta(px(40.));
        let (mut side, mut down) = (f32::from(moved.x), f32::from(moved.y));
        if event.modifiers.control {
            return self.zoom_by((down / 300.).clamp(-1., 1.).exp(), event.position, cx);
        }
        if event.modifiers.shift && side == 0. {
            (side, down) = (down, 0.);
        }
        self.move_by(-side, -down, cx);
    }

    fn drag(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.dragged = None;
        }
        if let Some(last) = self.dragged {
            let moved = last - event.position;
            self.dragged = Some(event.position);
            self.move_by(moved.x.into(), moved.y.into(), cx);
        }
    }

    /// The names of the sheets, and how large it is drawn.
    fn head(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let sheets = self.drawing.iter().flat_map(|drawing| &drawing.sheets).enumerate();
        let names = sheets.map(|(index, sheet)| {
            let name = if sheet.name.is_empty() {
                format!("Page {}", index + 1)
            } else {
                sheet.name.clone()
            };
            div()
                .id(("sheet", index))
                .flex_none()
                .max_w(px(220.))
                .truncate()
                .child(name)
                .map(|step| {
                    if index == self.sheet {
                        return step.text_color(theme::accent());
                    }
                    step.cursor_pointer()
                        .hover(|step| step.text_color(theme::accent()))
                        .on_click(cx.listener(move |view, _, _, cx| view.show_sheet(index, cx)))
                })
        });
        let button = |id: &'static str, text: SharedString| {
            div()
                .id(id)
                .flex_none()
                .min_w(px(24.))
                .h(px(22.))
                .px(px(7.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .cursor_pointer()
                .hover(|button| button.bg(theme::button_hover()))
                .child(text)
        };
        let trouble = self.trouble.map(|trouble| match trouble {
            Trouble::NoDiagram => tr(
                "Ce texte n’est pas un schéma draw.io",
                "This text is no draw.io diagram",
            ),
            Trouble::TooLarge => tr("Trop grand pour un schéma (64 Mo)", "Too large for a diagram (64 MB)"),
        });
        let percent = format!("{} %", (self.zoom * 100.).round());
        div()
            .flex_none()
            .h(px(32.))
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(4.))
            .bg(theme::panel())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .gap(px(16.))
                    .overflow_hidden()
                    .children(names),
            )
            .children(trouble.map(|text| div().flex_none().text_color(theme::danger()).child(text)))
            .when(self.drawing.is_some(), |head| {
                head.child(button("smaller", "−".into()).on_click(cx.listener(|view, _, _, cx| {
                    view.zoom_by(0.8, view.view.center(), cx);
                })))
                .child(button("all", percent.into()).on_click(cx.listener(|view, _, _, cx| view.fit(cx))))
                .child(button("larger", "+".into()).on_click(cx.listener(|view, _, _, cx| {
                    view.zoom_by(1.25, view.view.center(), cx);
                })))
            })
    }
}

fn forget(drawing: &Drawing, cx: &mut App) {
    for loaded in drawing.pictures.iter().flatten().flatten() {
        cx.drop_image(loaded.image.clone(), None);
    }
}

impl Render for DiagramView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (drawing, sheet) = (self.drawing.clone(), self.sheet);
        let view = cx.entity();
        let page = canvas(
            move |bounds, _, cx| {
                view.update(cx, |view, _| {
                    if view.view != bounds {
                        view.view = bounds;
                        view.fit_again();
                    }
                    (view.corner, view.zoom)
                })
            },
            move |bounds, (corner, zoom), window, cx| {
                let Some(drawing) = drawing else { return };
                let pen = Pen {
                    origin: bounds.origin,
                    corner,
                    zoom,
                    pictures: &drawing.pictures[sheet],
                };
                let seen = Rect {
                    x: corner.x,
                    y: corner.y,
                    w: f32::from(bounds.size.width) / zoom,
                    h: f32::from(bounds.size.height) / zoom,
                };
                for item in &drawing.sheets[sheet].items {
                    // Its line, its arrow, or its turned corners may stand out.
                    let more = item.width + 20. + item.place.w.max(item.place.h) / 4.;
                    if touches(item.place, seen, more) {
                        pen.item(item, window);
                    }
                    if let Some(label) = &item.label
                        && touches(label.reach(), seen, 20.)
                    {
                        pen.label(label, window, cx);
                    }
                }
            },
        )
        .size_full();
        div()
            .key_context("DiagramView")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::paper())
            .text_color(theme::text())
            .font_family(fonts::TEXT)
            .text_size(px(fonts::SIZE))
            .child(self.head(cx))
            .child(
                div()
                    .id("drawing")
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .map(|page| {
                        if self.dragged.is_some() {
                            page.cursor_grabbing()
                        } else {
                            page.cursor_grab()
                        }
                    })
                    .on_scroll(cx.listener(Self::wheel))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|view, event: &MouseDownEvent, window, cx| {
                            window.focus(&view.focus, cx);
                            if event.click_count == 2 {
                                return view.fit(cx);
                            }
                            view.dragged = Some(event.position);
                            cx.notify();
                        }),
                    )
                    .on_mouse_move(cx.listener(Self::drag))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|view, _, _, cx| {
                            view.dragged = None;
                            cx.notify();
                        }),
                    )
                    .child(page),
            )
    }
}

fn touches(place: Rect, seen: Rect, more: f32) -> bool {
    place.x - more <= seen.right()
        && place.right() + more >= seen.x
        && place.y - more <= seen.bottom()
        && place.bottom() + more >= seen.y
}

struct Pen<'a> {
    origin: Point<Pixels>,
    corner: P,
    zoom: f32,
    pictures: &'a [Option<Loaded>],
}

impl Pen<'_> {
    fn at(&self, point: P) -> Point<Pixels> {
        self.origin
            + gpui_kit::point(
                px((point.x - self.corner.x) * self.zoom),
                px((point.y - self.corner.y) * self.zoom),
            )
    }

    fn bounds(&self, place: Rect) -> Bounds<Pixels> {
        let size = size(px(place.w * self.zoom), px(place.h * self.zoom));
        Bounds::new(self.at(P::new(place.x, place.y)), size)
    }

    fn item(&self, item: &Item, window: &mut Window) {
        match &item.shape {
            Shape::Picture(index) => {
                let Some(Some(loaded)) = self.pictures.get(*index) else {
                    return;
                };
                // Whole, in the middle of its place.
                let place = item.place;
                let share = (place.w / loaded.width).min(place.h / loaded.height);
                let (w, h) = (loaded.width * share, loaded.height * share);
                let center = place.center();
                let place = Rect {
                    x: center.x - w / 2.,
                    y: center.y - h / 2.,
                    w,
                    h,
                };
                let bounds = self.bounds(place);
                _ = window.paint_image(bounds, bounds, Corners::default(), loaded.image.clone(), 0, false);
            }
            Shape::Form { form, quarters, turned } => self.form(item, *form, *quarters, *turned, window),
            Shape::Line {
                points,
                curved,
                rounded,
                start,
                end,
            } => {
                let Some(colour) = item.stroke else { return };
                self.stroke(points, item, *curved, *rounded, window);
                if let [first, second, ..] = points.as_slice() {
                    self.tip(*start, *second, *first, item.width, colour, window);
                }
                if let [.., before, last] = points.as_slice() {
                    self.tip(*end, *before, *last, item.width, colour, window);
                }
            }
        }
    }

    fn form(&self, item: &Item, form: Form, quarters: u8, turned: f32, window: &mut Window) {
        // What most shapes are, without a path.
        let is_plain = turned == 0. && !item.dashed;
        if is_plain && matches!(form, Form::Box | Form::None | Form::Rounded) {
            let radius = if form == Form::Rounded {
                item.place.w.min(item.place.h) * 0.15 * self.zoom
            } else {
                0.
            };
            let border = item.stroke.map_or(0., |_| (item.width * self.zoom).max(0.6));
            window.paint_quad(quad(
                self.bounds(item.place),
                px(radius),
                item.fill.map_or(transparent_black(), |fill| rgba(fill).into()),
                px(border),
                item.stroke.map_or(transparent_black(), |stroke| rgba(stroke).into()),
                BorderStyle::Solid,
            ));
            return;
        }
        let mut outline = outline(form, item.place, quarters, turned);
        for points in &mut outline.closed {
            if let Some(fill) = item.fill {
                self.fill(points, fill, window);
            }
            if let Some(first) = points.first().copied() {
                points.push(first);
            }
            self.stroke(points, item, false, false, window);
        }
        for points in &outline.open {
            self.stroke(points, item, false, false, window);
        }
    }

    fn fill(&self, points: &[P], colour: Colour, window: &mut Window) {
        let points: Vec<_> = points.iter().map(|point| self.at(*point)).collect();
        let mut path = PathBuilder::fill();
        path.add_polygon(&points, true);
        if let Ok(path) = path.build() {
            window.paint_path(path, rgba(colour));
        }
    }

    fn stroke(&self, points: &[P], item: &Item, curved: bool, rounded: bool, window: &mut Window) {
        let Some(colour) = item.stroke.filter(|_| item.width > 0.) else {
            return;
        };
        let width = (item.width * self.zoom).max(0.6);
        let mut path = PathBuilder::stroke(px(width));
        let points: Vec<_> = points.iter().map(|point| self.at(*point)).collect();
        let length: f32 = points
            .windows(2)
            .map(|pair| (pair[1] - pair[0]).magnitude() as f32)
            .sum();
        // So many of them would only be a slower line.
        if item.dashed && length < width * 6_000. {
            path = path.dash_array(&[px(width * 3.), px(width * 3.)]);
        }
        let Some((first, rest)) = points.split_first() else {
            return;
        };
        path.move_to(*first);
        let middle = |a: Point<Pixels>, b: Point<Pixels>| gpui_kit::point((a.x + b.x) / 2., (a.y + b.y) / 2.);
        for (index, to) in rest.iter().enumerate() {
            let Some(next) = rest.get(index + 1).filter(|_| curved || rounded) else {
                path.line_to(*to);
                continue;
            };
            let from = points[index];
            if curved {
                let is_last = index + 2 == rest.len();
                path.curve_to(if is_last { *next } else { middle(*to, *next) }, *to);
                if is_last {
                    break;
                }
            } else {
                // Not more than half of either side.
                let near = |other: Point<Pixels>| {
                    let away = other - *to;
                    let length = away.magnitude() as f32;
                    let part = (10. * self.zoom).min(length / 2.) / length.max(0.001);
                    gpui_kit::point(to.x + away.x * part, to.y + away.y * part)
                };
                path.line_to(near(from));
                path.curve_to(near(*next), *to);
            }
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, rgba(colour));
        }
    }

    fn tip(&self, tip: Tip, from: P, to: P, width: f32, colour: Colour, window: &mut Window) {
        let length = (to.x - from.x).hypot(to.y - from.y);
        if tip == Tip::None || length == 0. {
            return;
        }
        let (dx, dy) = ((to.x - from.x) / length, (to.y - from.y) / length);
        let size = 7. + 2. * width;
        // So far back along the line, and so far beside it.
        let at = |back: f32, beside: f32| {
            P::new(
                to.x - dx * back * size - dy * beside * size,
                to.y - dy * back * size + dx * beside * size,
            )
        };
        let (points, is_full) = match tip {
            Tip::None => return,
            Tip::Full => (vec![at(0., 0.), at(1., 0.45), at(0.75, 0.), at(1., -0.45)], true),
            Tip::Open => (vec![at(1., 0.5), at(0., 0.), at(1., -0.5)], true),
            Tip::Diamond(full) => (vec![at(0., 0.), at(0.8, 0.45), at(1.6, 0.), at(0.8, -0.45)], full),
            Tip::Oval(full) => {
                let round = (0..16).map(|step| (step as f32 * std::f32::consts::TAU / 16.).sin_cos());
                (round.map(|(sin, cos)| at(0.35 * cos, 0.35 * sin)).collect(), full)
            }
        };
        let line = Item {
            shape: Shape::Picture(0),
            place: Rect::default(),
            fill: None,
            stroke: Some(colour),
            width,
            dashed: false,
            label: None,
        };
        if tip == Tip::Open {
            return self.stroke(&points, &line, false, false, window);
        }
        self.fill(&points, if is_full { colour } else { drawio::WHITE }, window);
        if !is_full {
            let around = [points.as_slice(), &points[..1]].concat();
            self.stroke(&around, &line, false, false, window);
        }
    }

    fn label(&self, label: &Label, window: &mut Window, cx: &mut App) {
        let size = label.size * self.zoom;
        if size < SMALLEST_TEXT {
            return;
        }
        let colour: Hsla = rgba(label.colour).into();
        let text: SharedString = label.text.clone().into();
        let run = TextRun {
            len: text.len(),
            font: Font {
                weight: if label.bold {
                    FontWeight::BOLD
                } else {
                    FontWeight::NORMAL
                },
                style: if label.italic {
                    FontStyle::Italic
                } else {
                    FontStyle::Normal
                },
                ..font(fonts::TEXT)
            },
            color: colour,
            background_color: None,
            underline: label.underline.then(|| UnderlineStyle {
                thickness: px(1.),
                color: Some(colour),
                wavy: false,
            }),
            strikethrough: None,
        };
        let inset = if label.place.w > 0. { INSET * self.zoom } else { 0. };
        let place = self.bounds(label.place);
        let room = (place.size.width - px(2. * inset)).max(px(size));
        let wrap = label.wraps.then_some(room);
        let Ok(lines) = window.text_system().shape_text(text, px(size), &[run], wrap, None) else {
            return;
        };
        let height = px(size * LINE);
        let sizes: Vec<_> = lines.iter().map(|line| line.size(height)).collect();
        let high = sizes.iter().map(|size| size.height).sum::<Pixels>();
        let wide = sizes.iter().map(|size| size.width).max().unwrap_or_default();
        let mut top = match label.down {
            Down::Top => place.top() + px(inset),
            Down::Middle => place.center().y - high / 2.,
            Down::Bottom => place.bottom() - px(inset) - high,
        };
        let left = |width: Pixels| match label.across {
            Across::Left => place.left() + px(inset),
            Across::Middle => place.center().x - width / 2.,
            Across::Right => place.right() - px(inset) - width,
        };
        if let Some(ground) = label.ground {
            let ground = fill(
                Bounds::new(gpui_kit::point(left(wide), top), gpui_kit::size(wide, high)),
                rgba(ground),
            );
            window.paint_quad(ground);
        }
        let align = match label.across {
            Across::Left => TextAlign::Left,
            Across::Middle => TextAlign::Center,
            Across::Right => TextAlign::Right,
        };
        for (line, size) in lines.iter().zip(sizes) {
            let width = wrap.unwrap_or(size.width);
            let bounds = Bounds::new(gpui_kit::point(left(width), top), gpui_kit::size(width, size.height));
            _ = line.paint(bounds.origin, height, align, Some(bounds), window, cx);
            top += size.height;
        }
    }
}

#[cfg(test)]
mod tests {
    // Not the one of GPUI.
    use core::prelude::v1::test;

    use super::*;

    const TEXT: &str = include_str!("../../../app/assets/demo/network.drawio");

    #[gpui_kit::test]
    fn shows_all_of_it_then_moves_and_zooms(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| DiagramView::new(cx));
        let settle = |cx: &mut VisualTestContext| {
            cx.executor().advance_clock(Duration::from_secs(1));
            cx.run_until_parked();
        };
        view.update(cx, |view, cx| view.set_text(Rope::from_str(TEXT), cx));
        settle(cx);
        cx.update(|window, cx| window.focus(&view.focus_handle(cx), cx));
        let state = |cx: &mut VisualTestContext| view.read_with(cx, |view, _| (view.sheet, view.zoom, view.fits));
        assert!(state(cx).2 && state(cx).1 <= 1.);
        let fitted = state(cx).1;
        cx.simulate_keystrokes("+ right");
        assert!(state(cx).1 > fitted && !state(cx).2);
        cx.simulate_keystrokes("pagedown pagedown");
        assert!(state(cx).0 == 1 && state(cx).2);
        // Never out of sight.
        for _ in 0..200 {
            cx.simulate_keystrokes("right down");
        }
        view.read_with(cx, |view, _| {
            let place = view.sheet().unwrap().place;
            assert!(view.corner.x < place.right() && view.corner.y < place.bottom());
        });
        // Broken while somebody writes: the last drawing stays.
        view.update(cx, |view, cx| view.set_text(Rope::from_str("<mxfile"), cx));
        settle(cx);
        view.read_with(cx, |view, _| {
            assert_eq!(view.trouble, Some(Trouble::NoDiagram));
            assert!(view.drawing.is_some());
        });
    }
}
