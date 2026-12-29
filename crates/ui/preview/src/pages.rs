//! A picture, or the pages of a PDF file. They are only read. What is seen is drawn as sharp as the screen can show it.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{prelude::*, *};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::{LoadPdfError, Pdf};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use image::{Frame, RgbaImage};
use ropey::Rope;
use ui_kit::{fonts, theme, tr};

use crate::pictures::{self, Loaded};
use crate::route::{P, Rect};
use crate::stage::{Fit, Stage, button};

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
/// Pixels of a PDF file for each of its points, as at 96 dots per inch.
const POINT: f32 = 96. / 72.;
/// Pixels of the screen of one square behind what is clear.
const SQUARE: usize = 8;
const SQUARES: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Trouble {
    Unreadable,
    Locked,
    TooLarge,
}

enum Source {
    /// With all their pixels.
    Pixels(Vec<Loaded>),
    Svg(Box<(ParsedSvg, SvgRenderer)>),
    Pdf(Box<Pdf>),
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
}

impl Focusable for PagesView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Whether [`PagesView`] can show a file that begins like this.
pub fn is_picture(bytes: &[u8]) -> bool {
    bytes.starts_with(b"%PDF-")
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
        }
    }

    /// The bytes of a file that [`is_picture`].
    pub fn set_bytes(&mut self, bytes: Arc<Vec<u8>>, cx: &mut Context<Self>) {
        self.read(Duration::ZERO, cx, move |_| {
            if bytes.starts_with(b"%PDF-") {
                read_pdf(bytes)
            } else {
                read_pixels(&bytes)
            }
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
        if self.book.is_none() && matches!(book.source, Source::Pdf(_)) {
            let view = self.stage.view;
            self.stage = Stage::new(Fit::Width);
            self.stage.set_view(view);
        }
        self.stage.set_place(place.unwrap_or_default());
        self.trouble = None;
        self.work = None;
        self.failed.clear();
        self.forget_drawn(cx);
        if let Some(old) = self.book.replace(Arc::new(book)) {
            forget(&old, cx);
        }
    }

    fn forget_drawn(&mut self, cx: &mut App) {
        for (_, drawn) in self.drawn.drain() {
            drop_images(&drawn.loaded, cx);
        }
    }

    fn is_pdf(&self) -> bool {
        self.book
            .as_ref()
            .is_some_and(|book| matches!(book.source, Source::Pdf(_)))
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

    /// The one at the middle of the view.
    fn page(&self) -> usize {
        let seen = self.stage.seen();
        let middle = seen.center().y;
        let count = self.book.as_ref().map_or(0, |book| book.pages.len());
        let above = |page: &Page| page.place.bottom() < middle;
        let page = self.book.as_ref().map_or(0, |book| book.pages.partition_point(above));
        page.min(count.saturating_sub(1))
    }

    fn turn(&mut self, page: usize) {
        let Some(book) = &self.book else { return };
        if let Some(page) = book.pages.get(page.min(book.pages.len().saturating_sub(1))) {
            let above = 12. / self.stage.zoom;
            self.stage.move_to(P::new(self.stage.corner.x, page.place.y - above));
        }
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if key.modifiers.control || key.modifiers.alt || key.modifiers.platform {
            return;
        }
        let high = f32::from(self.stage.view.size.height) * 0.9;
        match key.key.as_str() {
            "pagedown" | "space" if self.is_pdf() => self.stage.move_by(0., high),
            "pageup" if self.is_pdf() => self.stage.move_by(0., -high),
            "home" if self.is_pdf() => self.turn(0),
            "end" if self.is_pdf() => self.turn(usize::MAX),
            key if self.stage.key(key) => {}
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn head(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let about = self.book.as_ref().map(|book| book.about.clone());
        let count = self.book.as_ref().map_or(0, |book| book.pages.len());
        let turns = self.is_pdf().then(|| {
            let page = self.page();
            let text = format!("{} {} / {count}", tr("Page", "Page"), page + 1);
            div()
                .flex()
                .flex_none()
                .items_center()
                .child(button("earlier", "‹").on_click(cx.listener(|view, _, _, cx| {
                    view.turn(view.page().saturating_sub(1));
                    cx.notify();
                })))
                .child(div().px(px(4.)).child(text))
                .child(button("later", "›").on_click(cx.listener(|view, _, _, cx| {
                    view.turn(view.page() + 1);
                    cx.notify();
                })))
        });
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
            .children(turns)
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
                Source::Pixels(pictures) => Some(&pictures[index]),
                Source::Pdf(_) => {
                    window.paint_quad(fill(bounds, theme::paper()));
                    self.drawn.get(&index).map(|drawn| &drawn.loaded)
                }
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
                    font: font(fonts::TEXT),
                    color: theme::faint_text().into(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let line = window
                    .text_system()
                    .shape_line(name.clone(), px(fonts::SIZE), &[run], None);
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
        Trouble::Locked => tr(
            "Ce PDF est protégé par un mot de passe",
            "This PDF is protected by a password",
        ),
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
        about = format!("{kind} · {} {}", pictures.len(), tr("tailles", "sizes"));
    }
    Ok(Book {
        source: Source::Pixels(pictures),
        pages,
        about,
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
    })
}

fn read_pdf(bytes: Arc<Vec<u8>>) -> Result<Book, Trouble> {
    let pdf = Pdf::new(bytes).map_err(|error| match error {
        LoadPdfError::Decryption(_) => Trouble::Locked,
        LoadPdfError::Invalid => Trouble::Unreadable,
    })?;
    let sizes = pdf.pages().iter().map(|page| {
        let (width, height) = page.render_dimensions();
        // One without a size would stop everything.
        ((width * POINT).clamp(1., 20_000.), (height * POINT).clamp(1., 20_000.))
    });
    let pages = stacked(sizes);
    let first = pages.first().ok_or(Trouble::Unreadable)?.place;
    // In millimetres, as paper is sold.
    let paper = size_text(first.w * 25.4 / 96., first.h * 25.4 / 96.);
    let about = format!("PDF · {paper} mm");
    Ok(Book {
        source: Source::Pdf(Box::new(pdf)),
        pages,
        about,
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
        Source::Pdf(pdf) => {
            let page = pdf.pages().get(index)?;
            let scale = scale * POINT;
            let settings = PixmapSettings {
                x_scale: scale,
                y_scale: scale,
                bg_color: WHITE,
            };
            let pixmap = hayro::render(
                page,
                &RenderCache::new(),
                &InterpreterSettings::default(),
                &RenderSettings::default(),
                &settings,
            );
            let (width, height) = (u32::from(pixmap.width()), u32::from(pixmap.height()));
            let mut pixels = pixmap.data_as_u8_slice().to_vec();
            for pixel in pixels.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            let image = RenderImage::new(vec![Frame::new(RgbaImage::from_raw(width, height, pixels)?)]);
            Some(Loaded::new(Arc::new(image), place.w, place.h))
        }
    }
}

impl Render for PagesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (measured, painted) = (cx.entity(), cx.entity());
        let page = canvas(
            move |bounds, window, cx| {
                let screen = window.scale_factor();
                measured.update(cx, |view, cx| {
                    view.stage.set_view(bounds);
                    view.draw(screen, cx);
                });
            },
            move |_, (), window, cx| {
                painted.update(cx, |view, cx| view.paint(window, cx));
            },
        )
        .size_full();
        let zooms = !self.is_pdf();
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
            .font_family(fonts::TEXT)
            .text_size(px(fonts::SIZE))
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
                    .on_scroll(cx.listener(move |view, event: &ScrollEvent, _, cx| {
                        cx.stop_propagation();
                        view.stage.wheel(event, zooms);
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
    }
}

#[cfg(test)]
mod tests {
    // Not the one of GPUI.
    use core::prelude::v1::test;

    use image::codecs::ico::{IcoEncoder, IcoFrame};

    use super::*;

    /// Pages of 200 × 100 points, each with a red square in its corner at the bottom left.
    fn pdf(count: usize) -> Vec<u8> {
        let kids: String = (0..count).map(|index| format!("{} 0 R ", 4 + index)).collect();
        let drawing = "1 0 0 rg 0 0 50 50 re f";
        let mut objects = vec![
            "<</Type/Catalog/Pages 2 0 R>>".to_owned(),
            format!("<</Type/Pages/Count {count}/Kids[{kids}]>>"),
            format!("<</Length {}>>stream\n{drawing}\nendstream", drawing.len()),
        ];
        let page = "<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 100]/Contents 3 0 R/Resources<<>>>>";
        objects.extend((0..count).map(|_| page.to_owned()));
        let mut text = String::from("%PDF-1.4\n");
        let mut places = Vec::new();
        for (index, object) in objects.iter().enumerate() {
            places.push(text.len());
            text += &format!("{} 0 obj\n{object}\nendobj\n", index + 1);
        }
        let start = text.len();
        text += &format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
        for place in places {
            text += &format!("{place:010} 00000 n \n");
        }
        text += &format!(
            "trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{start}\n%%EOF",
            objects.len() + 1
        );
        text.into_bytes()
    }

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
        assert!(is_picture(&png(2, 255)) && is_picture(&pdf(1)));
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

    #[test]
    fn a_pdf_has_its_pages_one_below_the_other() {
        let book = read_pdf(Arc::new(pdf(3))).unwrap();
        assert_eq!(book.pages.len(), 3);
        assert_eq!(book.pages[1].place.y, 100. * POINT + GAP);
        let page = draw(&book, 0, 1.).unwrap();
        let size = page.image.size(0);
        assert_eq!((size.width.0, size.height.0), (266, 133));
        let pixels = page.image.as_bytes(0).unwrap();
        let at = |x: usize, y: usize| &pixels[(y * 266 + x) * 4..][..4];
        assert_eq!(at(10, 120), [0, 0, 255, 255]);
        assert_eq!(at(200, 20), [255; 4]);
        assert!(draw(&book, 3, 1.).is_none());
        assert!(read_pdf(Arc::new(b"%PDF-1.4 nothing".to_vec())).is_err());
    }

    #[gpui_kit::test]
    fn a_long_pdf_draws_only_what_is_seen(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| PagesView::new(cx));
        view.update(cx, |view, cx| view.set_bytes(Arc::new(pdf(400)), cx));
        settle(cx);
        cx.update(|window, cx| window.focus(&view.focus_handle(cx), cx));
        let drawn = |cx: &mut VisualTestContext| view.read_with(cx, |view, _| (view.page(), view.drawn.len()));
        assert!(drawn(cx).1 > 0 && drawn(cx).1 < 40, "{:?}", drawn(cx));
        cx.simulate_keystrokes("end");
        settle(cx);
        assert!(drawn(cx).0 > 390 && drawn(cx).1 < 80, "{:?}", drawn(cx));
        cx.simulate_keystrokes("home");
        assert!(drawn(cx).0 < 10);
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
