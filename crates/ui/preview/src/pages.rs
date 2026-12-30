//! A picture, or a drawing. They are only read. What is seen is drawn as sharp as the screen can show it. The pages of a PDF
//! file have a view of their own inside of this one.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{prelude::*, *};
use image::{Frame, RgbaImage};
use ropey::Rope;
use ui_kit::{fonts, theme, tr, tr_count};

use crate::contents::LightEvent;
use crate::film::{self, Film, Next};
use crate::pdf::{PdfView, is_pdf};
use crate::pictures::{self, Loaded};
use crate::print::{self, PicturePages, Printable};
use crate::route::Rect;
use crate::stage::{Fit, Stage, button};
use crate::view::PreviewEvent;

/// After the last letter of an SVG text, and after the last step of a zoom.
const DELAY: Duration = Duration::from_millis(150);
/// Bytes of an SVG text.
const LARGEST_SVG: usize = 16 << 20;
/// Pixels of one page or drawing.
const MOST_PIXELS: f32 = 24e6;
/// Bytes of the pages that are kept.
const MOST_KEPT: usize = 256 << 20;
/// Between two pages.
const GAP: f32 = 16.;
/// Pixels of the screen of one square behind what is clear.
const SQUARE: usize = 8;
const SQUARES: usize = 64;
/// Until the next picture of a film is read.
const SOON: Duration = Duration::from_millis(4);
/// A film that is later than this does not hurry to catch up.
const LATE: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Trouble {
    Unreadable,
    TooLarge,
}

enum Source {
    /// With all their pixels.
    Pixels(Vec<Loaded>),
    Svg(Box<(ParsedSvg, SvgRenderer)>),
}

struct Page {
    place: Rect,
    /// Under it, for the sizes of an icon.
    name: Option<SharedString>,
}

struct Book {
    source: Source,
    pages: Vec<Page>,
    /// What it is, for the strip above.
    about: String,
    /// The file, when it has more pictures than the first one.
    film: Option<Arc<Vec<u8>>>,
}

/// A page as it was last drawn.
struct Drawn {
    loaded: Loaded,
    /// Pixels for each of its own.
    scale: f32,
    /// The frame that showed it last.
    frame: u64,
}

pub struct PagesView {
    focus: FocusHandle,
    stage: Stage,
    book: Option<Arc<Book>>,
    trouble: Option<Trouble>,
    drawn: HashMap<usize, Drawn>,
    /// The page that is drawn now, and how sharp.
    work: Option<(usize, f32, Task<()>)>,
    /// Pages that could not be drawn.
    failed: Vec<usize>,
    reading: Task<()>,
    squares: Arc<RenderImage>,
    frame: u64,
    /// The pages of a PDF file, in place of everything here.
    pdf: Option<Entity<PdfView>>,
    is_light: bool,
    film: Option<Film>,
    /// The picture of the film that is seen, in place of the first one.
    now: Option<Loaded>,
    /// Shows the next ones. It ends when nobody sees them, as in a tab behind another one.
    playing: Option<Task<()>>,
    is_paused: bool,
    /// Since the last picture of the film.
    was_seen: bool,
}

impl EventEmitter<LightEvent> for PagesView {}
/// Only links that are opened.
impl EventEmitter<PreviewEvent> for PagesView {}

impl Focusable for PagesView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.pdf {
            Some(pdf) => pdf.focus_handle(cx),
            None => self.focus.clone(),
        }
    }
}

/// Whether [`PagesView`] can show a file that begins like this.
pub fn is_picture(bytes: &[u8]) -> bool {
    is_pdf(bytes)
        || matches!(
            image::guess_format(bytes),
            Ok(image::ImageFormat::Png
                | image::ImageFormat::Jpeg
                | image::ImageFormat::Gif
                | image::ImageFormat::Bmp
                | image::ImageFormat::WebP
                | image::ImageFormat::Ico)
        )
}

impl PagesView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.on_release(|view, cx| {
            view.forget_drawn(cx);
            view.end_film(cx);
            if let Some(book) = view.book.take() {
                forget(&book, cx);
            }
            cx.drop_image(view.squares.clone(), None);
        })
        .detach();
        Self {
            focus: cx.focus_handle(),
            stage: Stage::new(Fit::Whole),
            book: None,
            trouble: None,
            drawn: HashMap::new(),
            work: None,
            failed: Vec::new(),
            reading: Task::ready(()),
            squares: squares(),
            frame: 0,
            pdf: None,
            is_light: false,
            film: None,
            now: None,
            playing: None,
            is_paused: false,
            was_seen: false,
        }
    }

    /// Pages of a PDF file as on paper. Pictures and drawings always have their own colours.
    pub fn set_light(&mut self, light: bool, cx: &mut Context<Self>) {
        self.is_light = light;
        if let Some(pdf) = &self.pdf {
            pdf.update(cx, |pdf, cx| pdf.set_light(light, cx));
        }
    }

    /// Of a film: the picture that is seen. Of an icon: the largest one.
    pub fn print(&self, cx: &App) -> Printable {
        if let Some(pdf) = &self.pdf {
            return pdf.read(cx).print();
        }
        let book = self.book.clone().ok_or_else(print::nothing)?;
        let size = |page: &Page| page.place.w * page.place.h;
        let largest = book.pages.iter().enumerate();
        let largest = largest.max_by(|(_, a), (_, b)| size(a).total_cmp(&size(b)));
        let (index, page) = largest.ok_or_else(print::nothing)?;
        let (width, height, now) = (page.place.w, page.place.h, self.now.clone());
        let is_drawing = matches!(book.source, Source::Svg(_));
        let draw = move |dots: f32| match &book.source {
            Source::Pixels(pictures) => now.clone().or_else(|| pictures.get(index).cloned()),
            Source::Svg(_) => draw(&book, index, dots / width),
        };
        Ok(Box::new(PicturePages {
            width,
            height,
            is_drawing,
            draw: Box::new(draw),
            paper: None,
        }))
    }

    pub fn find_outcome(&self, cx: &App) -> Option<ui_kit::find::Outcome> {
        self.pdf.as_ref()?.read(cx).find_outcome(cx)
    }

    /// `false`: a picture has no words.
    pub fn show_find(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some(pdf) = &self.pdf {
            pdf.update(cx, |pdf, cx| pdf.open_finder(window, cx));
        }
        self.pdf.is_some()
    }

    /// The bytes of a file that [`is_picture`].
    pub fn set_bytes(&mut self, bytes: Arc<Vec<u8>>, cx: &mut Context<Self>) {
        if is_pdf(&bytes) {
            let light = self.is_light;
            let pdf = self.pdf.get_or_insert_with(|| {
                let pdf = cx.new(PdfView::new);
                cx.subscribe(&pdf, |_, _, event: &LightEvent, cx| cx.emit(*event))
                    .detach();
                cx.subscribe(&pdf, |_, _, event: &PreviewEvent, cx| cx.emit(event.clone()))
                    .detach();
                pdf
            });
            pdf.update(cx, |pdf, cx| {
                pdf.set_light(light, cx);
                pdf.set_bytes(bytes, cx);
            });
            return cx.notify();
        }
        self.read(Duration::ZERO, cx, move |_| {
            let mut book = read_pixels(&bytes)?;
            book.film = (bytes.starts_with(b"GIF") && film::moves(&bytes)).then_some(bytes);
            Ok(book)
        });
    }

    /// The text of an SVG file.
    pub fn set_svg(&mut self, text: Rope, cx: &mut Context<Self>) {
        let delay = if self.book.is_some() { DELAY } else { Duration::ZERO };
        self.read(delay, cx, move |renderer| {
            if text.len() > LARGEST_SVG {
                return Err(Trouble::TooLarge);
            }
            read_svg(&text.to_string(), renderer).ok_or(Trouble::Unreadable)
        });
    }

    fn read(
        &mut self,
        delay: Duration,
        cx: &mut Context<Self>,
        read: impl FnOnce(SvgRenderer) -> Result<Book, Trouble> + Send + 'static,
    ) {
        let renderer = cx.svg_renderer();
        self.reading = cx.spawn(async move |view, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            let read = move || catch_unwind(AssertUnwindSafe(|| read(renderer))).unwrap_or(Err(Trouble::Unreadable));
            let read = cx.background_executor().spawn(async move { read() }).await;
            view.update(cx, |view, cx| {
                match read {
                    Ok(book) => view.show(book, cx),
                    // The last drawing stays: a text is not whole while somebody writes it.
                    Err(trouble) => view.trouble = Some(trouble),
                }
                cx.notify();
            })
            .ok();
        });
    }

    fn show(&mut self, book: Book, cx: &mut Context<Self>) {
        let place = book
            .pages
            .iter()
            .map(|page| page.place)
            .reduce(|all, page| all.with(page));
        self.stage.set_place(place.unwrap_or_default());
        self.trouble = None;
        self.work = None;
        self.failed.clear();
        self.forget_drawn(cx);
        self.end_film(cx);
        self.film = book.film.clone().map(Film::new);
        // Also with animations off in the system: that is about windows, and this is what the file has.
        self.is_paused = false;
        if let Some(old) = self.book.replace(Arc::new(book)) {
            forget(&old, cx);
        }
    }

    fn forget_drawn(&mut self, cx: &mut App) {
        for (_, drawn) in self.drawn.drain() {
            drop_images(&drawn.loaded, cx);
        }
    }

    fn end_film(&mut self, cx: &mut App) {
        self.playing = None;
        if let Some(now) = self.now.take() {
            drop_images(&now, cx);
        }
        if let Some(film) = self.film.take() {
            for image in film.images() {
                cx.drop_image(image.clone(), None);
            }
        }
    }

    /// The film goes on as long as somebody sees it.
    fn is_seen(&mut self, cx: &mut Context<Self>) {
        self.was_seen = true;
        if self.film.is_none() || self.is_paused || self.playing.is_some() {
            return;
        }
        self.playing = Some(cx.spawn(async move |view, cx| {
            let mut due = cx.background_executor().now();
            loop {
                let Ok(Some(lasts)) = view.update(cx, Self::show_next) else {
                    return;
                };
                let now = cx.background_executor().now();
                // Timers are late by some milliseconds, which would add up.
                due = (due + lasts).max(now.checked_sub(LATE).unwrap_or(now));
                cx.background_executor().timer(due.saturating_duration_since(now)).await;
            }
        }));
    }

    /// Until the one after it. `None`: there is none for now.
    fn show_next(&mut self, cx: &mut Context<Self>) -> Option<Duration> {
        let film = self.film.as_mut().filter(|_| self.was_seen);
        let Some(film) = film else {
            self.playing = None;
            return None;
        };
        match film.next() {
            Next::Show(loaded, lasts) => {
                self.was_seen = false;
                let old = self.now.replace(loaded).filter(|_| !film.keeps());
                for gone in film.take_gone().iter().chain(&old) {
                    drop_images(gone, cx);
                }
                cx.notify();
                Some(lasts)
            }
            Next::Wait => Some(SOON),
            Next::Over => {
                self.is_paused = true;
                self.playing = None;
                cx.notify();
                None
            }
        }
    }

    fn pause(&mut self, cx: &mut Context<Self>) {
        let Some(film) = &mut self.film else { return };
        self.is_paused = !self.is_paused;
        self.playing = None;
        film.again();
        cx.notify();
    }

    /// The pages in view, those that must be drawn first at the front.
    fn seen(&self) -> Vec<usize> {
        let Some(book) = &self.book else { return Vec::new() };
        let seen = self.stage.seen();
        let first = book.pages.partition_point(|page| page.place.bottom() < seen.y);
        let pages = book.pages.iter().enumerate().skip(first);
        pages
            .take_while(|(_, page)| page.place.y <= seen.bottom())
            .map(|(index, _)| index)
            .collect()
    }

    /// Draws what is seen and not sharp, one page at a time.
    fn draw(&mut self, screen: f32, cx: &mut Context<Self>) {
        let Some(book) = self.book.clone() else { return };
        if matches!(book.source, Source::Pixels(_)) {
            return;
        }
        let mut wanted = self.seen();
        self.frame += 1;
        for index in &wanted {
            if let Some(drawn) = self.drawn.get_mut(index) {
                drawn.frame = self.frame;
            }
        }
        // The next one before anybody asks for it.
        wanted.extend(
            wanted
                .last()
                .map(|last| last + 1)
                .filter(|next| *next < book.pages.len()),
        );
        let scale = |index: usize| {
            let place = book.pages[index].place;
            (self.stage.zoom * screen).min((MOST_PIXELS / (place.w * place.h).max(1.)).sqrt())
        };
        let next = wanted.into_iter().find(|index| {
            let sharp = self.drawn.get(index).map_or(0., |drawn| drawn.scale);
            let ratio = sharp / scale(*index);
            // A little less is not seen. Much more is only a waste, but the smaller pictures of it are there.
            !(0.95..=4.1).contains(&ratio) && !self.failed.contains(index)
        });
        let Some(index) = next else { return };
        let scale = scale(index);
        if self
            .work
            .as_ref()
            .is_some_and(|(at, sharp, _)| *at == index && *sharp == scale)
        {
            return;
        }
        // The first time at once, and while somebody zooms only when they stop.
        let delay = if self.drawn.contains_key(&index) {
            DELAY
        } else {
            Duration::ZERO
        };
        let task = cx.spawn(async move |view, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            let draw = move || {
                catch_unwind(AssertUnwindSafe(|| draw(&book, index, scale)))
                    .ok()
                    .flatten()
            };
            let loaded = cx.background_executor().spawn(async move { draw() }).await;
            view.update(cx, |view, cx| {
                view.work = None;
                let frame = view.frame;
                match loaded {
                    Some(loaded) => {
                        if let Some(old) = view.drawn.insert(index, Drawn { loaded, scale, frame }) {
                            drop_images(&old.loaded, cx);
                        }
                        view.make_room(cx);
                    }
                    None => view.failed.push(index),
                }
                cx.notify();
            })
            .ok();
        });
        self.work = Some((index, scale, task));
    }

    /// The pages that nobody has seen for the longest time go first.
    fn make_room(&mut self, cx: &mut App) {
        let mut used: usize = self.drawn.values().map(|drawn| drawn.loaded.bytes).sum();
        while used > MOST_KEPT {
            let kept = self.drawn.iter().filter(|(_, drawn)| drawn.frame != self.frame);
            let Some(oldest) = kept.min_by_key(|(_, drawn)| drawn.frame).map(|(index, _)| *index) else {
                return;
            };
            if let Some(drawn) = self.drawn.remove(&oldest) {
                used -= drawn.loaded.bytes;
                drop_images(&drawn.loaded, cx);
            }
        }
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if key.modifiers.control || key.modifiers.alt || key.modifiers.platform {
            return;
        }
        match key.key.as_str() {
            "space" if self.film.is_some() => self.pause(cx),
            key if self.stage.key(key) => {}
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn head(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let about = self.book.as_ref().map(|book| book.about.clone());
        let trouble = self.trouble.filter(|_| self.book.is_some()).map(message);
        let center = |view: &Self| view.stage.view.center();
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
                    .truncate()
                    .text_color(theme::faint_text())
                    .children(about),
            )
            .children(trouble.map(|text| div().flex_none().text_color(theme::danger()).child(text)))
            .when(self.film.is_some(), |head| {
                let text = if self.is_paused {
                    tr("Lire", "Play")
                } else {
                    tr("Pause", "Pause")
                };
                head.child(button("pause", text).on_click(cx.listener(|view, _, _, cx| view.pause(cx))))
            })
            .when(self.book.is_some(), |head| {
                let percent = format!("{} %", (self.stage.zoom * 100.).round());
                head.child(button("smaller", "−").on_click(cx.listener(move |view, _, _, cx| {
                    view.stage.zoom_by(0.8, center(view));
                    cx.notify();
                })))
                .child(button("all", percent).on_click(cx.listener(move |view, _, _, cx| {
                    // All of it, then as large as it is.
                    if view.stage.fits {
                        view.stage.zoom_by(1. / view.stage.zoom, center(view));
                    } else {
                        view.stage.fit();
                    }
                    cx.notify();
                })))
                .child(button("larger", "+").on_click(cx.listener(move |view, _, _, cx| {
                    view.stage.zoom_by(1.25, center(view));
                    cx.notify();
                })))
            })
    }

    fn paint(&self, window: &mut Window, cx: &mut App) {
        let Some(book) = &self.book else { return };
        let screen = window.scale_factor();
        for index in self.seen() {
            let page = &book.pages[index];
            let bounds = self.stage.on_screen(page.place);
            let loaded = match &book.source {
                Source::Pixels(pictures) => self.now.as_ref().or(Some(&pictures[index])),
                Source::Svg(_) => self.drawn.get(&index).map(|drawn| &drawn.loaded),
            };
            if let Some(loaded) = loaded {
                if loaded.is_clear {
                    self.paint_squares(bounds, window);
                }
                let image = loaded.fitting(f32::from(bounds.size.width) * screen).clone();
                _ = window.paint_image(bounds, bounds, Corners::default(), image, 0, false);
            }
            if let Some(name) = &page.name {
                let run = TextRun {
                    len: name.len(),
                    font: font(fonts::text()),
                    color: theme::faint_text().into(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let line = window
                    .text_system()
                    .shape_line(name.clone(), px(fonts::size()), &[run], None);
                let at = point(bounds.right() + px(12.), bounds.center().y - px(9.));
                _ = line.paint(at, px(18.), TextAlign::Left, None, window, cx);
            }
        }
    }

    /// Behind what is clear. They stay as large as they are when the picture grows.
    fn paint_squares(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        let side = px((SQUARE * SQUARES) as f32);
        let shown = bounds.intersect(&self.stage.view);
        window.with_content_mask(Some(ContentMask { bounds: shown }), |window| {
            // The first one that is seen, on the grid that begins at the corner of the picture.
            let first = |from: Pixels, seen: Pixels| from + side * ((seen - from) / side).floor();
            let mut top = first(bounds.top(), shown.top());
            while top < shown.bottom() {
                let mut left = first(bounds.left(), shown.left());
                while left < shown.right() {
                    let tile = Bounds::new(point(left, top), size(side, side));
                    _ = window.paint_image(tile, tile, Corners::default(), self.squares.clone(), 0, false);
                    left += side;
                }
                top += side;
            }
        });
    }
}

/// Light, in the hue of the program: dark drawings and light ones are both seen on it.
fn squares() -> Arc<RenderImage> {
    let side = (SQUARE * SQUARES) as u32;
    let colours = [theme::clear_light(), theme::clear_dark()].map(|colour| {
        let [red, green, blue, _] = u32::from(colour).to_be_bytes();
        // GPUI wants blue first.
        image::Rgba([blue, green, red, 255])
    });
    let square = SQUARE as u32;
    let pixels = RgbaImage::from_fn(side, side, |x, y| colours[((x / square + y / square) % 2) as usize]);
    Arc::new(RenderImage::new(vec![Frame::new(pixels)]))
}

fn message(trouble: Trouble) -> &'static str {
    match trouble {
        Trouble::Unreadable => tr("Ce fichier ne peut pas être affiché", "This file cannot be shown"),
        Trouble::TooLarge => tr("Trop grand pour une image (16 Mo)", "Too large for a picture (16 MB)"),
    }
}

fn drop_images(loaded: &Loaded, cx: &mut App) {
    for image in loaded.images() {
        cx.drop_image(image.clone(), None);
    }
}

fn forget(book: &Book, cx: &mut App) {
    if let Source::Pixels(pictures) = &book.source {
        for picture in pictures {
            drop_images(picture, cx);
        }
    }
}

fn size_text(width: f32, height: f32) -> String {
    format!("{} × {}", width.round(), height.round())
}

/// One below the other, in the middle.
fn stacked(sizes: impl Iterator<Item = (f32, f32)>) -> Vec<Page> {
    let mut top = 0.;
    let place = |(w, h): (f32, f32)| {
        let place = Rect {
            x: -w / 2.,
            y: top,
            w,
            h,
        };
        top += h + GAP;
        Page { place, name: None }
    };
    sizes.map(place).collect()
}

fn read_pixels(bytes: &[u8]) -> Result<Book, Trouble> {
    let format = image::guess_format(bytes).map_err(|_| Trouble::Unreadable)?;
    let sizes = if format == image::ImageFormat::Ico {
        icons(bytes)
    } else {
        Vec::new()
    };
    let mut pictures: Vec<Loaded> = sizes.iter().filter_map(|bytes| pictures::whole(bytes)).collect();
    if pictures.is_empty() {
        pictures = vec![pictures::whole(bytes).ok_or(Trouble::Unreadable)?];
    }
    pictures.sort_by(|a, b| b.width.total_cmp(&a.width));
    let mut pages = stacked(pictures.iter().map(|picture| (picture.width, picture.height)));
    let size = size_text(pictures[0].width, pictures[0].height);
    let kind = format.extensions_str().first().unwrap_or(&"").to_uppercase();
    let mut about = format!("{kind} · {size} px");
    if pictures.len() > 1 {
        for (page, picture) in pages.iter_mut().zip(&pictures) {
            page.name = Some(size_text(picture.width, picture.height).into());
        }
        about = format!(
            "{kind} · {} {}",
            pictures.len(),
            tr_count(pictures.len(), "taille|tailles", "size|sizes")
        );
    }
    Ok(Book {
        source: Source::Pixels(pictures),
        pages,
        about,
        film: None,
    })
}

/// Each size of an icon, as a file of its own.
fn icons(bytes: &[u8]) -> Vec<Vec<u8>> {
    let read = || {
        let count = usize::from(u16::from_le_bytes(bytes.get(4..6)?.try_into().ok()?));
        let one = |index: usize| {
            let entry = bytes.get(6 + index * 16..22 + index * 16)?;
            let number = |at: usize| Some(u32::from_le_bytes(entry.get(at..at + 4)?.try_into().ok()?) as usize);
            let (length, offset) = (number(8)?, number(12)?);
            let data = bytes.get(offset..offset.checked_add(length)?)?;
            let head = [&bytes[..4], &[1, 0], &entry[..12], &22_u32.to_le_bytes()].concat();
            Some([head, data.to_vec()].concat())
        };
        Some((0..count.min(64)).filter_map(one).collect())
    };
    read().unwrap_or_default()
}

fn read_svg(text: &str, renderer: SvgRenderer) -> Option<Book> {
    if !pictures::is_self_contained(text) {
        return None;
    }
    let svg = renderer.parse_svg(text.as_bytes()).ok()?;
    // Only the drawing knows its size.
    let (width, height) = pictures::svg_size(&renderer, &svg)?;
    Some(Book {
        pages: stacked([(width, height)].into_iter()),
        about: format!("SVG · {} px", size_text(width, height)),
        source: Source::Svg(Box::new((svg, renderer))),
        film: None,
    })
}

/// Slow. `scale`: pixels of the picture for each of the page.
fn draw(book: &Book, index: usize, scale: f32) -> Option<Loaded> {
    let place = book.pages.get(index)?.place;
    match &book.source {
        Source::Pixels(_) => None,
        Source::Svg(drawing) => {
            let (svg, renderer) = drawing.as_ref();
            let width = DevicePixels((place.w * scale).round().max(1.) as i32);
            let wanted = SvgSize::Size(size(width, width));
            let image = renderer.render_parsed(svg, wanted).ok()?;
            Some(Loaded::new(image, place.w, place.h))
        }
    }
}

impl Render for PagesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(pdf) = &self.pdf {
            return pdf.clone().into_any_element();
        }
        let (measured, painted) = (cx.entity(), cx.entity());
        let page = canvas(
            move |bounds, window, cx| {
                let screen = window.scale_factor();
                measured.update(cx, |view, cx| {
                    view.stage.set_view(bounds);
                    view.draw(screen, cx);
                    view.is_seen(cx);
                });
            },
            move |_, (), window, cx| {
                painted.update(cx, |view, cx| view.paint(window, cx));
            },
        )
        .size_full();
        let press = |view: &mut Self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>| {
            window.focus(&view.focus, cx);
            if event.click_count == 2 && event.button == MouseButton::Left {
                view.stage.fit();
            } else {
                view.stage.press(event.position);
            }
            cx.notify();
        };
        let release = |view: &mut Self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>| {
            view.stage.release();
            cx.notify();
        };
        let nothing = self.trouble.filter(|_| self.book.is_none()).map(|trouble| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .child(message(trouble))
                .child(div().text_color(theme::faint_text()).child(tr(
                    "Ctrl+Maj+M montre son contenu brut.",
                    "Ctrl+Shift+M shows what is in it.",
                )))
        });
        div()
            .key_context("PagesView")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::ground())
            .text_color(theme::text())
            .font_family(fonts::text())
            .text_size(px(fonts::size()))
            .child(self.head(cx))
            .child(
                div()
                    .id("pages")
                    .relative()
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
                        view.stage.wheel(event, true);
                        cx.notify();
                    }))
                    .on_mouse_down(MouseButton::Left, cx.listener(press))
                    .on_mouse_down(MouseButton::Middle, cx.listener(press))
                    .on_mouse_up(MouseButton::Left, cx.listener(release))
                    .on_mouse_up(MouseButton::Middle, cx.listener(release))
                    .on_mouse_move(cx.listener(|view, event: &MouseMoveEvent, _, cx| {
                        if view.stage.drag(event) {
                            cx.notify();
                        }
                    }))
                    .child(page)
                    .children(nothing),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    // Not the one of GPUI.
    use core::prelude::v1::test;

    use image::codecs::ico::{IcoEncoder, IcoFrame};

    use super::*;

    fn png(side: u32, alpha: u8) -> Vec<u8> {
        let mut bytes = std::io::Cursor::new(Vec::new());
        let pixels = RgbaImage::from_pixel(side, side, image::Rgba([10, 20, 30, alpha]));
        pixels.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        bytes.into_inner()
    }

    fn settle(cx: &mut VisualTestContext) {
        for _ in 0..4 {
            cx.executor().advance_clock(Duration::from_secs(1));
            cx.run_until_parked();
        }
    }

    #[test]
    fn knows_what_it_can_show() {
        assert!(is_picture(&png(2, 255)) && is_picture(b"%PDF-1.4"));
        assert!(is_picture(b"\0\0\x01\0\x01\0") && is_picture(b"\xff\xd8\xff\xe0"));
        assert!(!is_picture(b"MZ\x90\0") && !is_picture(b""));
    }

    #[test]
    fn a_picture_knows_when_it_is_clear() {
        for (alpha, is_clear) in [(255, false), (0, true), (254, true)] {
            let book = read_pixels(&png(4, alpha)).unwrap();
            let Source::Pixels(pictures) = &book.source else {
                panic!("not pixels")
            };
            assert_eq!(pictures[0].is_clear, is_clear);
            assert_eq!(book.about, "PNG · 4 × 4 px");
            // Whole squares from near.
            assert_eq!(pictures[0].fitting(100.).size(0).width.0, 32);
        }
        assert!(matches!(read_pixels(&png(4, 255)[..40]), Err(Trouble::Unreadable)));
    }

    #[test]
    fn an_icon_shows_each_of_its_sizes() {
        let pixels = |side: u32| vec![200_u8; (side * side * 4) as usize];
        let frame = |side| IcoFrame::as_png(&pixels(side), side, side, image::ExtendedColorType::Rgba8).unwrap();
        let mut bytes = Vec::new();
        IcoEncoder::new(&mut bytes)
            .encode_images(&[frame(16), frame(48), frame(32)])
            .unwrap();
        let book = read_pixels(&bytes).unwrap();
        let widths: Vec<f32> = book.pages.iter().map(|page| page.place.w).collect();
        assert_eq!(widths, [48., 32., 16.]);
        assert_eq!(book.pages[2].name.as_deref(), Some("16 × 16"));
        // A place outside of the file is not read.
        bytes[18..22].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(icons(&bytes).len(), 2);
    }

    #[gpui_kit::test]
    fn a_gif_moves_until_somebody_stops_it(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| PagesView::new(cx));
        let bytes = crate::film::tests::gif(
            &[(200, 100), (100, 100), (0, 100)],
            Some(image::codecs::gif::Repeat::Infinite),
        );
        view.update(cx, |view, cx| view.set_bytes(bytes, cx));
        settle(cx);
        let reds = |cx: &mut VisualTestContext| {
            let mut reds = std::collections::BTreeSet::new();
            for _ in 0..40 {
                // Its thread knows nothing of the clock of the test.
                std::thread::sleep(Duration::from_millis(2));
                cx.executor().advance_clock(Duration::from_millis(50));
                cx.run_until_parked();
                let red = view.read_with(cx, |view, _| Some(view.now.as_ref()?.image.as_bytes(0)?[2]));
                reds.extend(red);
            }
            reds.len()
        };
        assert_eq!(reds(cx), 3);
        cx.update(|window, cx| window.focus(&view.focus_handle(cx), cx));
        cx.simulate_keystrokes("space");
        assert!(view.read_with(cx, |view, _| view.is_paused));
        assert_eq!(reds(cx), 1);
        cx.simulate_keystrokes("space");
        assert_eq!(reds(cx), 3);
        // Another file in its place.
        view.update(cx, |view, cx| view.set_bytes(Arc::new(png(4, 255)), cx));
        settle(cx);
        view.read_with(cx, |view, _| assert!(view.film.is_none() && view.now.is_none()));
    }

    #[gpui_kit::test]
    fn an_svg_is_drawn_again_and_a_broken_one_keeps_the_last(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| PagesView::new(cx));
        let set = |text: &str, cx: &mut VisualTestContext| {
            view.update(cx, |view, cx| view.set_svg(Rope::from_str(text), cx));
            settle(cx);
        };
        let state = |cx: &mut VisualTestContext| {
            view.read_with(cx, |view, _| {
                let place = view
                    .book
                    .as_ref()
                    .map(|book| (book.pages[0].place.w, book.pages[0].place.h));
                (place, view.trouble, view.drawn.len())
            })
        };
        let svg =
            |inside: &str| format!("<svg xmlns='http://www.w3.org/2000/svg' width='30' height='20'>{inside}</svg>");
        set(&svg("<rect width='9' height='9'/>"), cx);
        assert_eq!(state(cx), (Some((30., 20.)), None, 1));
        set("<svg", cx);
        assert_eq!(state(cx), (Some((30., 20.)), Some(Trouble::Unreadable), 1));
        // Nothing outside of the text is opened.
        set(&svg("<image href='file:///c:/a.png'/>"), cx);
        assert_eq!(state(cx).1, Some(Trouble::Unreadable));
        set(&svg("<circle r='9'/>").replace("30", "60"), cx);
        assert_eq!(state(cx), (Some((60., 20.)), None, 1));
        // Sharp from near.
        cx.update(|window, cx| window.focus(&view.focus_handle(cx), cx));
        cx.simulate_keystrokes("+ + + + + +");
        settle(cx);
        view.read_with(cx, |view, _| {
            assert!(view.drawn[&0].scale > 3., "{}", view.drawn[&0].scale)
        });
    }
}
