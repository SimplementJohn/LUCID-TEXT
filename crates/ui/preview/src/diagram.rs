//! A draw.io file as its drawing. It is only read: the text of the file stays as it is.

use std::borrow::Cow;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::available_parallelism;
use std::time::Duration;

use gpui_kit::{prelude::*, *};
use ropey::Rope;
use ui_kit::{fonts, theme, tr};

use crate::contents::moon;
use crate::drawio::{self, Across, Colour, Down, Form, Item, Label, Shape, Sheet, Tip};
use crate::dusk;
use crate::find::{Finder, Finds, Look};
use crate::outline::outline;
use crate::pictures::{self, Loaded};
use crate::print::{self, DiagramPages, Printable};
use crate::route::{P, Rect};
use crate::stage::{Fit, Stage, button};

const DELAY: Duration = Duration::from_millis(300);
const LARGEST: usize = 64 << 20;
/// In memory, of all the pictures of a file.
const MOST_PICTURES: usize = 256 << 20;
/// Smaller letters are not drawn: nobody could read them.
const SMALLEST_TEXT: f32 = 2.5;
pub(crate) const LINE: f32 = 1.2;
/// On the screen. What is smaller is a plain block: a frame with thousands of them stays fast.
const SMALL: f32 = 9.;
/// Arrows and round corners that nobody would see.
const UNSEEN: f32 = 2.5;
/// Letters that were looked for are at least this large.
const READABLE: f32 = 10.;
/// Between a shape and its text.
pub(crate) const INSET: f32 = 4.;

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

pub(crate) struct Drawing {
    pub(crate) sheets: Vec<Sheet>,
    /// The same ones in the colours of the program.
    dusk: Vec<Sheet>,
    pub(crate) pictures: Vec<Option<Shown>>,
}

pub(crate) struct Shown {
    pub(crate) loaded: Loaded,
    /// In the colours of the program, if it has any of its own.
    dusk: Option<Loaded>,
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
    stage: Stage,
    reading: Task<()>,
    /// The sheet, and the item with the words.
    finder: Option<Finder<(usize, usize)>>,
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
            stage: Stage::new(Fit::Whole),
            reading: Task::ready(()),
            finder: None,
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
        let paper = u32::from(theme::night());
        self.reading = cx.spawn(async move |view, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            let read = cx.background_executor().spawn(async move {
                if text.len() > LARGEST {
                    return Err(Trouble::TooLarge);
                }
                let read = drawio::read(&text.to_string(), paper).filter(|read| !read.sheets.is_empty());
                let read = read.ok_or(Trouble::NoDiagram)?;
                let dusk = read.sheets.iter().map(|sheet| dusk::sheet(sheet, paper)).collect();
                Ok(Drawing {
                    sheets: read.sheets,
                    dusk,
                    pictures: load(read.pictures, &svg),
                })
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
                        view.place_again();
                        view.search(false, cx);
                    }
                    // The last drawing stays: a text is not whole while somebody writes it.
                    Err(trouble) => view.trouble = Some(trouble),
                }
                cx.notify();
            })
            .ok();
        });
    }

    fn place_again(&mut self) {
        let sheets = self.drawing.as_ref().map(|drawing| &drawing.sheets);
        if let Some(sheet) = sheets.and_then(|sheets| sheets.get(self.sheet)) {
            self.stage.set_place(sheet.place);
        }
    }

    fn show_sheet(&mut self, sheet: usize, cx: &mut Context<Self>) {
        let count = self.drawing.as_ref().map_or(0, |drawing| drawing.sheets.len());
        if sheet < count {
            self.sheet = sheet;
            self.place_again();
            self.stage.fit();
            cx.notify();
        }
    }

    fn zoom_by(&mut self, factor: f32, cx: &mut Context<Self>) {
        self.stage.zoom_by(factor, self.stage.view.center());
        cx.notify();
    }

    fn fit(&mut self, cx: &mut Context<Self>) {
        self.stage.fit();
        cx.notify();
    }

    pub fn print(&self, cx: &App) -> Printable {
        let drawing = self.drawing.clone().ok_or_else(print::nothing)?;
        Ok(Box::new(DiagramPages {
            drawing,
            text: cx.text_system().clone(),
            paper: None,
        }))
    }

    /// What the search says. `None`: it is not open.
    pub fn find_outcome(&self, cx: &App) -> Option<ui_kit::find::Outcome> {
        Some(self.find_card()?.read(cx).outcome())
    }

    pub fn show_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_finder(window, cx);
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // The rest belongs to the field while somebody types in it.
        if self.find_key(event, window, cx) || !self.focus.is_focused(window) {
            return;
        }
        let key = &event.keystroke;
        if key.modifiers.control || key.modifiers.alt || key.modifiers.platform {
            return;
        }
        match key.key.as_str() {
            "home" => self.stage.fit(),
            "pagedown" => self.show_sheet(self.sheet + 1, cx),
            "pageup" => self.show_sheet(self.sheet.saturating_sub(1), cx),
            key if self.stage.key(key) => {}
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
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
        let trouble = self.trouble.map(|trouble| match trouble {
            Trouble::NoDiagram => tr(
                "Ce texte n’est pas un schéma draw.io",
                "This text is no draw.io diagram",
            ),
            Trouble::TooLarge => tr("Trop grand pour un schéma (64 Mo)", "Too large for a diagram (64 MB)"),
        });
        let percent = format!("{} %", (self.stage.zoom * 100.).round());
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
                head.child(moon(
                    self.is_light,
                    |view: &mut Self, light, cx| {
                        view.set_light(light, cx);
                        cx.emit(DiagramEvent::Light(light));
                    },
                    cx,
                ))
                .child(button("smaller", "−").on_click(cx.listener(|view, _, _, cx| view.zoom_by(0.8, cx))))
                .child(button("all", percent).on_click(cx.listener(|view, _, _, cx| view.fit(cx))))
                .child(button("larger", "+").on_click(cx.listener(|view, _, _, cx| view.zoom_by(1.25, cx))))
            })
    }
}

/// On several processors: a file may have hundreds of them.
fn load(pictures: Vec<drawio::Picture>, svg: &SvgRenderer) -> Vec<Option<Shown>> {
    let used = AtomicUsize::new(0);
    let read = |bytes: Cow<'static, [u8]>, is_svg: bool| {
        if used.load(Ordering::Relaxed) > MOST_PICTURES {
            return None;
        }
        let read = AssertUnwindSafe(|| pictures::read(bytes.into_owned(), is_svg, svg.clone()));
        let loaded = catch_unwind(read).ok().flatten()?;
        used.fetch_add(loaded.bytes, Ordering::Relaxed);
        Some(loaded)
    };
    let one = |picture: drawio::Picture| {
        let loaded = read(picture.bytes, picture.is_svg)?;
        let dusk = picture.dusk.and_then(|bytes| read(bytes.into(), true));
        let needs_paper = dusk.is_none() && is_dark_on_nothing(&loaded);
        Some(Shown {
            loaded,
            dusk,
            needs_paper,
        })
    };
    let threads = available_parallelism().map_or(1, usize::from).clamp(1, 8);
    let share = pictures.len().div_ceil(threads).max(1);
    let shares: Vec<Vec<_>> = pictures.chunks(share).map(<[_]>::to_vec).collect();
    std::thread::scope(|scope| {
        let work = shares.into_iter().map(|share| {
            let one = &one;
            (
                share.len(),
                scope.spawn(move || share.into_iter().map(one).collect::<Vec<_>>()),
            )
        });
        let work: Vec<_> = work.collect();
        let done = work.into_iter().flat_map(|(count, work)| {
            // Without the pictures of one that failed.
            work.join().unwrap_or_else(|_| (0..count).map(|_| None).collect())
        });
        done.collect()
    })
}

/// By some of its pixels.
fn is_dark_on_nothing(loaded: &Loaded) -> bool {
    let pixels = loaded.image.as_bytes(0).unwrap_or_default().as_chunks::<4>().0;
    let (mut nothing, mut dark, mut seen) = (0, 0, 0);
    for [blue, green, red, opaque] in pixels.iter().step_by((pixels.len() / 4_000).max(1)) {
        seen += 1;
        if *opaque < 40 {
            nothing += 1;
        } else if *blue.max(green).max(red) < 100 {
            dark += 1;
        }
    }
    nothing * 10 > seen && dark * 2 > seen - nothing
}

fn forget(drawing: &Drawing, cx: &mut App) {
    for shown in drawing.pictures.iter().flatten() {
        for image in [&shown.loaded].into_iter().chain(&shown.dusk).flat_map(Loaded::images) {
            cx.drop_image(image.clone(), None);
        }
    }
}

impl Render for DiagramView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (drawing, sheet, is_light) = (self.drawing.clone(), self.sheet, self.is_light);
        let view = cx.entity();
        let marks: Vec<(usize, Rgba)> = self.finder.as_ref().map_or_else(Vec::new, |finder| {
            let found = finder.within(|place| place.0 < sheet, |place| place.0 == sheet);
            let colour = |is_current| {
                if is_current {
                    theme::found_current()
                } else {
                    theme::found()
                }
            };
            found.map(|(place, is_current)| (place.1, colour(is_current))).collect()
        });
        let page = canvas(
            move |bounds, _, cx| {
                view.update(cx, |view, _| {
                    view.stage.set_view(bounds);
                    (view.stage.corner, view.stage.zoom, view.stage.seen())
                })
            },
            move |bounds, (corner, zoom, seen), window, cx| {
                let Some(drawing) = drawing else { return };
                let mut lit = Vec::new();
                let pen = Pen {
                    origin: bounds.origin,
                    corner,
                    zoom,
                    pictures: &drawing.pictures,
                    is_light,
                };
                let sheets = if is_light { &drawing.sheets } else { &drawing.dusk };
                let items = &sheets[sheet].items;
                for (item, colour) in &marks {
                    if let Some(label) = items.get(*item).and_then(|item| item.label.as_ref())
                        && touches(label.reach, seen, 20.)
                    {
                        let around = pen.bounds(label.reach).dilate(px(3.));
                        lit.push((*item, around, *colour));
                    }
                }
                let label = |item: &Item, window: &mut Window, cx: &mut App| {
                    if let Some(label) = &item.label
                        && touches(label.reach, seen, 20.)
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
                // Over the drawing: a shape would hide what is behind it.
                for (_, around, colour) in lit {
                    window.paint_quad(fill(around, colour).corner_radii(px(3.)));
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
            .bg(if self.is_light { theme::paper() } else { theme::night() })
            .text_color(theme::text())
            .font_family(fonts::text())
            .text_size(px(fonts::size()))
            .child(self.head(cx))
            .child(
                div()
                    .id("drawing")
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .map(|page| {
                        if self.stage.is_dragged() {
                            page.cursor_grabbing()
                        } else {
                            page.cursor_grab()
                        }
                    })
                    .on_scroll(cx.listener(|view, event: &ScrollEvent, _, cx| {
                        cx.stop_propagation();
                        view.stage.wheel(event, false);
                        cx.notify();
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|view, event: &MouseDownEvent, window, cx| {
                            window.focus(&view.focus, cx);
                            if event.click_count == 2 {
                                return view.fit(cx);
                            }
                            view.stage.press(event.position);
                            cx.notify();
                        }),
                    )
                    // The wheel held down moves it too, as in draw.io.
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(|view, event: &MouseDownEvent, window, cx| {
                            window.focus(&view.focus, cx);
                            view.stage.press(event.position);
                            cx.notify();
                        }),
                    )
                    .on_mouse_up(
                        MouseButton::Middle,
                        cx.listener(|view, _, _, cx| {
                            view.stage.release();
                            cx.notify();
                        }),
                    )
                    .on_mouse_move(cx.listener(|view, event: &MouseMoveEvent, _, cx| {
                        if view.stage.drag(event) {
                            cx.notify();
                        }
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|view, _, _, cx| {
                            view.stage.release();
                            cx.notify();
                        }),
                    )
                    .child(page)
                    .relative()
                    .children(self.find_card()),
            )
    }
}

impl Finds for DiagramView {
    type Place = (usize, usize);

    fn finder(&self) -> Option<&Finder<Self::Place>> {
        self.finder.as_ref()
    }

    fn finder_mut(&mut self) -> &mut Option<Finder<Self::Place>> {
        &mut self.finder
    }

    fn look(&self) -> Option<Look<Self::Place>> {
        let drawing = self.drawing.clone()?;
        Some(Box::new(move |search| {
            let items = drawing.sheets.iter().enumerate().flat_map(|(sheet, one)| {
                let items = one.items.iter().enumerate();
                items.filter_map(move |(index, item)| Some(((sheet, index), item.label.as_ref()?)))
            });
            let has_words = |label: &Label| {
                let lines: Vec<&str> = label.lines.iter().map(|line| &*line.text).collect();
                search.within(&lines.join(" ")).next().is_some()
            };
            items
                .filter(|(_, label)| has_words(label))
                .map(|(place, _)| place)
                .collect()
        }))
    }

    fn nearest(&self, found: &[Self::Place]) -> usize {
        let nearest = found.partition_point(|(sheet, _)| *sheet < self.sheet);
        if nearest == found.len() { 0 } else { nearest }
    }

    fn go_to_found(&mut self, &(sheet, item): &Self::Place, cx: &mut Context<Self>) {
        if sheet != self.sheet {
            self.show_sheet(sheet, cx);
        }
        let drawing = self.drawing.as_ref();
        let label = drawing.and_then(|drawing| drawing.sheets.get(sheet)?.items.get(item)?.label.as_ref());
        let Some(label) = label else { return };
        let size = label.lines.iter().map(|line| line.size).fold(0., f32::max);
        let place = label.reach;
        if size * self.stage.zoom < READABLE {
            self.stage
                .zoom_by(READABLE / (size * self.stage.zoom).max(0.01), self.stage.view.center());
        }
        self.stage.reveal(place);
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
            theme::night().into()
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
            Shape::Picture {
                index,
                place,
                stretches,
            } => {
                if item.fill.is_some() || item.stroke.is_some() {
                    self.form(item, Form::Box, 0, 0., window);
                }
                let Some(Some(shown)) = self.pictures.get(*index) else {
                    return;
                };
                let loaded = shown.dusk.as_ref().filter(|_| !self.is_light).unwrap_or(&shown.loaded);
                // Whole, in the middle of its place.
                let mut place = *place;
                if !stretches {
                    let share = (place.w / loaded.width).min(place.h / loaded.height);
                    let (w, h) = (loaded.width * share, loaded.height * share);
                    let center = place.center();
                    place = Rect {
                        x: center.x - w / 2.,
                        y: center.y - h / 2.,
                        w,
                        h,
                    };
                }
                let bounds = self.bounds(place);
                if shown.needs_paper && !self.is_light && item.fill.is_none() {
                    let around = bounds.dilate(px(3. * self.zoom));
                    window.paint_quad(fill(around, theme::picture_paper()).corner_radii(px(4. * self.zoom)));
                }
                let image = loaded
                    .fitting(f32::from(bounds.size.width) * window.scale_factor())
                    .clone();
                _ = window.paint_image(bounds, bounds, Corners::default(), image, 0, false);
            }
            Shape::Area(points) => {
                if let Some(fill) = item.fill {
                    self.fill(points, fill, window);
                }
                let around = [points.as_slice(), &points[..1]].concat();
                self.stroke(&around, item, false, false, window);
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
        for (points, fill) in outline.area.iter().zip(item.fill) {
            self.fill(points, fill, window);
        }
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
        if (7. + 2. * width) * self.zoom < UNSEEN {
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
            return self.stroke(&points, &line, false, false, window);
        }
        self.fill(&points, if is_full { colour } else { self.paper() }, window);
        if !is_full {
            let around = [points.as_slice(), &points[..1]].concat();
            self.stroke(&around, &line, false, false, window);
        }
    }

    fn label(&self, label: &Label, window: &mut Window, cx: &mut App) {
        let sizes = label.lines.iter().map(|line| line.size);
        let largest = sizes.fold(0., f32::max) * self.zoom;
        if largest < SMALLEST_TEXT {
            return;
        }
        let inset = if label.place.w > 0. { INSET * self.zoom } else { 0. };
        let place = self.bounds(label.place);
        let room = (place.size.width - px(2. * inset)).max(px(largest));
        let wrap = label.wraps.then_some(room);
        let mut lines = Vec::with_capacity(label.lines.len());
        for line in &label.lines {
            let runs: Vec<TextRun> = line.runs.iter().map(run).collect();
            let size = px(line.size * self.zoom);
            let height = size * LINE;
            let shaped = window
                .text_system()
                .shape_text(line.text.clone().into(), size, &runs, wrap, None);
            for line in shaped.into_iter().flatten() {
                let size = line.size(height);
                lines.push((line, size, height));
            }
        }
        let high = lines.iter().map(|(_, size, _)| size.height).sum::<Pixels>();
        let wide = lines.iter().map(|(_, size, _)| size.width).max().unwrap_or_default();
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
                left: px(largest * 0.25),
                right: px(largest * 0.25),
                ..Default::default()
            };
            window.paint_quad(fill(behind.extend(air), rgba(ground)).corner_radii(px(largest * 0.25)));
        }
        let align = match label.across {
            Across::Left => TextAlign::Left,
            Across::Middle => TextAlign::Center,
            Across::Right => TextAlign::Right,
        };
        for (line, size, height) in lines {
            let width = wrap.unwrap_or(size.width);
            let bounds = Bounds::new(gpui_kit::point(left(width), top), gpui_kit::size(width, size.height));
            _ = line.paint_background(bounds.origin, height, align, Some(bounds), window, cx);
            _ = line.paint(bounds.origin, height, align, Some(bounds), window, cx);
            top += size.height;
        }
    }
}

impl Tip {
    /// Its corners at the end of a line, and whether it is filled with the colour of the line.
    pub(crate) fn points(self, from: P, to: P, width: f32) -> Option<(Vec<P>, bool)> {
        let length = (to.x - from.x).hypot(to.y - from.y);
        if self == Self::None || length == 0. {
            return None;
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
        Some(match self {
            Self::None => return None,
            Self::Full => (vec![at(0., 0.), at(1., 0.45), at(0.75, 0.), at(1., -0.45)], true),
            Self::Open => (vec![at(1., 0.5), at(0., 0.), at(1., -0.5)], true),
            Self::Diamond(full) => (vec![at(0., 0.), at(0.8, 0.45), at(1.6, 0.), at(0.8, -0.45)], full),
            Self::Oval(full) => {
                let round = (0..16).map(|step| (step as f32 * std::f32::consts::TAU / 16.).sin_cos());
                (round.map(|(sin, cos)| at(0.35 * cos, 0.35 * sin)).collect(), full)
            }
        })
    }
}

fn run(run: &drawio::Run) -> TextRun {
    let colour: Hsla = rgba(run.colour).into();
    TextRun {
        len: run.length,
        font: Font {
            weight: if run.bold { FontWeight::BOLD } else { FontWeight::NORMAL },
            style: if run.italic {
                FontStyle::Italic
            } else {
                FontStyle::Normal
            },
            ..font(fonts::text())
        },
        color: colour,
        background_color: run.ground.map(|ground| rgba(ground).into()),
        underline: run.underline.then(|| UnderlineStyle {
            thickness: px(1.),
            color: Some(colour),
            wavy: false,
        }),
        strikethrough: None,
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
        let state =
            |cx: &mut VisualTestContext| view.read_with(cx, |view, _| (view.sheet, view.stage.zoom, view.stage.fits));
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
            let (sheets, corner) = (&view.drawing.as_ref().unwrap().sheets, view.stage.corner);
            let place = sheets[view.sheet].place;
            assert!(corner.x < place.right() && corner.y < place.bottom());
        });
        // The wheel held down moves it, and only while it is held.
        let from = view.read_with(cx, |view, _| view.stage.view.center());
        let corner = |cx: &mut VisualTestContext| view.read_with(cx, |view, _| view.stage.corner);
        let (middle, none) = (MouseButton::Middle, Modifiers::default());
        let before = corner(cx);
        cx.simulate_mouse_down(from, middle, none);
        cx.simulate_mouse_move(from + point(px(30.), px(20.)), middle, none);
        let moved = corner(cx);
        assert!(moved.x < before.x && moved.y < before.y);
        cx.simulate_mouse_up(from, middle, none);
        cx.simulate_mouse_move(from, None, none);
        assert_eq!(corner(cx), moved);
        // Broken while somebody writes: the last drawing stays.
        view.update(cx, |view, cx| view.set_text(Rope::from_str("<mxfile"), cx));
        settle(cx);
        view.read_with(cx, |view, _| {
            assert_eq!(view.trouble, Some(Trouble::NoDiagram));
            assert!(view.drawing.is_some());
        });
    }
}
