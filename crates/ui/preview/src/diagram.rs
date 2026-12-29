//! A draw.io file as its drawing. It is only read: the text of the file stays as it is.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{prelude::*, *};
use ropey::Rope;
use ui_kit::{fonts, hint_view, theme, tr};

use crate::drawio::{self, Across, Colour, Down, Form, Item, Label, Shape, Sheet, Tip};
use crate::dusk;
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
/// On the screen. What is smaller is a plain block: a frame with thousands of them stays fast.
const SMALL: f32 = 9.;
/// Arrows and round corners that nobody would see.
const UNSEEN: f32 = 2.5;
/// Between a shape and its text.
const INSET: f32 = 4.;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Trouble {
    NoDiagram,
    TooLarge,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DiagramEvent {
    /// The user wants the light colours of the file, or not any more.
    Light(bool),
}

struct Drawing {
    sheets: Vec<Sheet>,
    /// The same ones in the colours of the program.
    dusk: Vec<Sheet>,
    /// Of each sheet.
    pictures: Vec<Vec<Option<Shown>>>,
}

struct Shown {
    loaded: Loaded,
    /// Dark lines on nothing, which a dark ground would hide.
    needs_paper: bool,
}

impl EventEmitter<DiagramEvent> for DiagramView {}

pub struct DiagramView {
    focus: FocusHandle,
    drawing: Option<Arc<Drawing>>,
    sheet: usize,
    trouble: Option<Trouble>,
    is_light: bool,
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
            is_light: false,
            zoom: 1.,
            corner: P::default(),
            fits: true,
            view: Bounds::default(),
            dragged: None,
            reading: Task::ready(()),
        }
    }

    /// `true`: as the file has it, on white. Else in the colours of the program.
    pub fn set_light(&mut self, light: bool, cx: &mut Context<Self>) {
        self.is_light = light;
        cx.notify();
    }

    /// Shows this text soon.
    pub fn set_text(&mut self, text: Rope, cx: &mut Context<Self>) {
        let delay = if self.drawing.is_some() { DELAY } else { Duration::ZERO };
        let svg = cx.svg_renderer();
        let paper = u32::from(theme::ground());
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
                    let needs_paper = is_dark_on_nothing(&loaded);
                    Some(Shown { loaded, needs_paper })
                };
                let pictures = sheets
                    .iter_mut()
                    .map(|sheet| std::mem::take(&mut sheet.pictures).into_iter().map(&mut load).collect())
                    .collect();
                let dusk = sheets.iter().map(|sheet| dusk::sheet(sheet, paper)).collect();
                Ok(Drawing { sheets, dusk, pictures })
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

    fn moon(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let is_light = self.is_light;
        let colour = if is_light { theme::faint_text() } else { theme::accent() };
        let (title, explanation) = if is_light {
            (
                tr("Couleurs du fichier", "Colours of the file"),
                tr(
                    "Cliquez pour le thème sombre de l'application.",
                    "Click for the dark theme of the program.",
                ),
            )
        } else {
            (
                tr("Thème de l'application", "Theme of the program"),
                tr(
                    "Cliquez pour les couleurs du fichier, sur blanc.",
                    "Click for the colours of the file, on white.",
                ),
            )
        };
        div()
            .id("moon")
            .debug_selector(|| "moon".into())
            .role(Role::Button)
            .aria_label(title)
            .relative()
            .flex_none()
            .size(px(24.))
            .rounded(px(4.))
            .cursor_pointer()
            .hover(|button| button.bg(theme::button_hover()))
            .child(crescent(colour))
            .tooltip(move |_, cx| hint_view(title.into(), Some(explanation.into()), cx))
            .on_click(cx.listener(move |view, _, _, cx| {
                view.set_light(!is_light, cx);
                cx.emit(DiagramEvent::Light(!is_light));
            }))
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
                head.child(self.moon(cx))
                    .child(button("smaller", "−".into()).on_click(cx.listener(|view, _, _, cx| {
                        view.zoom_by(0.8, view.view.center(), cx);
                    })))
                    .child(button("all", percent.into()).on_click(cx.listener(|view, _, _, cx| view.fit(cx))))
                    .child(button("larger", "+".into()).on_click(cx.listener(|view, _, _, cx| {
                        view.zoom_by(1.25, view.view.center(), cx);
                    })))
            })
    }
}

/// In the middle of its parent, which has a position.
fn crescent(colour: Rgba) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            // An arc of a round, back along the one that covers it.
            let arc = |x: f32, radius: f32, from: f32, to: f32| {
                (0..=24).map(move |step| {
                    let (sin, cos) = (from + (to - from) * step as f32 / 24.).to_radians().sin_cos();
                    (x + radius * cos, radius * sin)
                })
            };
            let (sin, cos) = (-30_f32).to_radians().sin_cos();
            let points: Vec<_> = arc(0., 6.5, 50., 310.)
                .chain(arc(4.9, 5.03, 262., 98.))
                .map(|(x, y)| bounds.center() + point(px(x * cos - y * sin), px(x * sin + y * cos)))
                .collect();
            let mut path = PathBuilder::fill();
            path.add_polygon(&points, true);
            if let Ok(path) = path.build() {
                window.paint_path(path, colour);
            }
        },
    )
    .absolute()
    .inset_0()
}

/// By some of its pixels.
fn is_dark_on_nothing(loaded: &Loaded) -> bool {
    let pixels = loaded.image.as_bytes(0).unwrap_or_default().as_chunks::<4>().0;
    let (mut nothing, mut dark, mut seen) = (0, 0, 0);
    for [blue, green, red, opaque] in pixels.iter().step_by((pixels.len() / 4_000).max(1)) {
        seen += 1;
        if *opaque < 40 {
            nothing += 1;
        } else if (u32::from(*blue) + u32::from(*green) + u32::from(*red)) / 3 < 90 {
            dark += 1;
        }
    }
    nothing * 10 > seen && dark * 5 > seen - nothing
}

fn forget(drawing: &Drawing, cx: &mut App) {
    for shown in drawing.pictures.iter().flatten().flatten() {
        cx.drop_image(shown.loaded.image.clone(), None);
    }
}

impl Render for DiagramView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (drawing, sheet, is_light) = (self.drawing.clone(), self.sheet, self.is_light);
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
                    is_light,
                };
                let seen = Rect {
                    x: corner.x,
                    y: corner.y,
                    w: f32::from(bounds.size.width) / zoom,
                    h: f32::from(bounds.size.height) / zoom,
                };
                let sheets = if is_light { &drawing.sheets } else { &drawing.dusk };
                let items = &sheets[sheet].items;
                let label = |item: &Item, window: &mut Window, cx: &mut App| {
                    if let Some(label) = &item.label
                        && touches(label.reach(), seen, 20.)
                    {
                        pen.label(label, window, cx);
                    }
                };
                for item in items {
                    // Its line, its arrow, or its turned corners may stand out.
                    let more = item.width + 20. + item.place.w.max(item.place.h) / 4.;
                    if touches(item.place, seen, more) {
                        pen.item(item, window);
                    }
                    if !item.is_over {
                        label(item, window, cx);
                    }
                }
                for item in items.iter().filter(|item| item.is_over) {
                    label(item, window, cx);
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
            .bg(if self.is_light { theme::paper() } else { theme::ground() })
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
    pictures: &'a [Option<Shown>],
    is_light: bool,
}

impl Pen<'_> {
    fn paper(&self) -> Colour {
        if self.is_light {
            drawio::WHITE
        } else {
            theme::ground().into()
        }
    }

    fn at(&self, point: P) -> Point<Pixels> {
        self.origin
            + gpui_kit::point(
                px((point.x - self.corner.x) * self.zoom),
                px((point.y - self.corner.y) * self.zoom),
            )
    }

    /// Without points that are too near to be told apart: a small round needs few. The last one stays.
    fn on_screen(&self, points: &[P]) -> Vec<Point<Pixels>> {
        let mut shown: Vec<Point<Pixels>> = Vec::with_capacity(points.len());
        for (index, point) in points.iter().enumerate() {
            let point = self.at(*point);
            let is_near = shown.last().is_some_and(|last| {
                let away = point - *last;
                away.x.abs() < px(0.7) && away.y.abs() < px(0.7)
            });
            if !is_near || index + 1 == points.len() {
                shown.push(point);
            }
        }
        shown
    }

    fn bounds(&self, place: Rect) -> Bounds<Pixels> {
        let size = size(px(place.w * self.zoom), px(place.h * self.zoom));
        Bounds::new(self.at(P::new(place.x, place.y)), size)
    }

    fn item(&self, item: &Item, window: &mut Window) {
        match &item.shape {
            Shape::Picture(index) => {
                let Some(Some(Shown { loaded, needs_paper })) = self.pictures.get(*index) else {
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
                if *needs_paper && !self.is_light {
                    let around = bounds.dilate(px(3. * self.zoom));
                    window.paint_quad(fill(around, theme::picture_paper()).corner_radii(px(4. * self.zoom)));
                }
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
        // What most shapes are, without a path, which costs far more.
        let is_plain = turned == 0. && !item.dashed;
        let (across, down) = (item.place.w * self.zoom, item.place.h * self.zoom);
        let is_small = across.max(down) < SMALL && !matches!(form, Form::Rule | Form::Lane(_));
        if is_small || (is_plain && matches!(form, Form::Box | Form::None | Form::Rounded)) {
            let radius = match form {
                Form::Rounded => across.min(down) * 0.15,
                Form::Ellipse | Form::DoubleEllipse | Form::Rhombus | Form::Cloud => across.min(down) * 0.5,
                _ => 0.,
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
        let points = self.on_screen(points);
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
        let points = self.on_screen(points);
        let rounded = rounded && 10. * self.zoom > UNSEEN;
        let is_square = |pair: &[Point<Pixels>]| pair[0].x == pair[1].x || pair[0].y == pair[1].y;
        // Blocks over each other would show through.
        let is_whole = colour & 0xff == 0xff;
        if is_whole && !item.dashed && !curved && !rounded && points.windows(2).all(is_square) {
            for pair in points.windows(2) {
                let corner = pair[0].min(&pair[1]);
                let long = (pair[1] - pair[0]).map(|side| side.abs());
                // As far as the middle of the next one's side, so that corners are whole.
                let block = Bounds::new(corner, size(long.x, long.y)).dilate(px(width / 2.));
                window.paint_quad(gpui_kit::fill(block, rgba(colour)));
            }
            return;
        }
        let mut path = PathBuilder::stroke(px(width));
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
        if size * self.zoom < UNSEEN {
            return;
        }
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
            is_over: false,
        };
        if tip == Tip::Open {
            return self.stroke(&points, &line, false, false, window);
        }
        self.fill(&points, if is_full { colour } else { self.paper() }, window);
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
            let behind = Bounds::new(gpui_kit::point(left(wide), top), gpui_kit::size(wide, high));
            // A little air around the letters.
            let air = Edges {
                left: px(size * 0.25),
                right: px(size * 0.25),
                ..Default::default()
            };
            window.paint_quad(fill(behind.extend(air), rgba(ground)).corner_radii(px(size * 0.25)));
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
