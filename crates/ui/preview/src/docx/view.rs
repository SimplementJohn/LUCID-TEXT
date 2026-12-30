//! The pages of a Word document, one below the other. They are only read.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::{prelude::*, *};
use ui_kit::{fonts, theme, tr};

use super::flow::lay;
use super::look::Shades;
use super::model::{Document, Link, LinkId};
use super::page::{Item, Lead, Pages, Text};
use super::paint::{Painter, Spot, shaped};
use super::read::read;
use super::shown::{self, Shown};
use super::zip::{Old, Zip, old};
use crate::address::Address;
use crate::contents::{Entry, LightEvent, contents, moon};
use crate::find::{Finder, Finds, Look, MOST};
use crate::print::{self, Printable, WordPages};
use crate::route::{P, Rect};
use crate::stage::{Fit, Stage, button};

/// Between two pages.
const GAP: f32 = 16.;
/// Around the pages, as [`Stage`] has it.
const MARGIN: f32 = 24.;
/// The contents are shown at first in a window that is at least this wide.
const WIDE: f32 = 1_000.;
/// Pages of the first look. The next one is seen below the first.
const FIRST_PAGES: usize = 2;
/// Pixels that a mouse moves by accident.
const STILL: f32 = 3.;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Trouble {
    Unreadable,
    Locked,
    Old,
}

/// What the user did in the pages.
#[derive(Clone, Debug, PartialEq)]
pub enum DocxEvent {
    /// A link was clicked: http, https, or a path on this computer.
    Open(String),
}

/// A document that was read, and where its things are.
struct Book {
    document: Arc<Document>,
    zip: Arc<Zip>,
    pages: Arc<Pages>,
    places: Vec<Rect>,
    about: String,
}

pub struct DocxView {
    focus: FocusHandle,
    stage: Stage,
    book: Option<Book>,
    trouble: Option<Trouble>,
    reading: Task<()>,
    /// The folder of the file, for links to its neighbours.
    base: Option<PathBuf>,
    /// Pages as on paper.
    is_light: bool,
    entries: Arc<[Entry]>,
    list: UniformListScrollHandle,
    current: Option<usize>,
    /// `None`: whatever suits the window.
    shows_contents: Option<bool>,
    /// A place that is on a page which is not there yet.
    pending: Option<Arc<str>>,
    pictures: Shown,
    loading: Option<Task<()>>,
    /// Where the selection began, and where it is now.
    selection: Option<(Spot, Spot)>,
    /// The button is down since then.
    pressed: Option<Point<Pixels>>,
    has_moved: bool,
    pointed: Option<LinkId>,
    finder: Option<Finder<(Spot, Spot)>>,
}

impl EventEmitter<LightEvent> for DocxView {}
impl EventEmitter<DocxEvent> for DocxView {}

impl Focusable for DocxView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// The view and its first pages, or what is wrong. Slow.
fn open(bytes: Arc<Vec<u8>>, text: Arc<TextSystem>) -> Result<Book, Trouble> {
    match old(&bytes) {
        Some(Old::Word) => return Err(Trouble::Old),
        Some(Old::Locked) => return Err(Trouble::Locked),
        None => {}
    }
    let zip = Zip::open(bytes).ok_or(Trouble::Unreadable)?;
    let document = read(&zip).ok_or(Trouble::Unreadable)?;
    let pages = lay(&document, text, Some(FIRST_PAGES));
    let book = Book::new(Arc::new(document), Arc::new(zip), pages);
    if book.pages.pages.is_empty() {
        Err(Trouble::Unreadable)
    } else {
        Ok(book)
    }
}

impl Book {
    fn new(document: Arc<Document>, zip: Arc<Zip>, pages: Pages) -> Self {
        let mut top = 0.;
        let places = pages.pages.iter().map(|page| {
            let place = Rect {
                x: -page.width / 2.,
                y: top,
                w: page.width,
                h: page.height,
            };
            top += page.height + GAP;
            place
        });
        let places: Vec<Rect> = places.collect();
        // In millimetres, as paper is sold.
        let about = places.first().map_or_else(String::new, |first| {
            let [wide, high] = [first.w, first.h].map(|side| (side * 25.4 / 96.).round());
            format!("Word · {wide} × {high} mm")
        });
        Self {
            document,
            zip,
            pages: Arc::new(pages),
            places,
            about,
        }
    }

    /// Around all pages. As wide as the widest one from the start, also when that one is not there yet.
    fn place(&self) -> Rect {
        let wide = self.document.sections.iter().map(|section| section.width);
        let wide = wide.fold(0., f32::max);
        Rect {
            x: -wide / 2.,
            y: 0.,
            w: wide,
            h: self.places.last().map_or(0., Rect::bottom),
        }
    }

    /// The page at this height, or the one above.
    fn page_at(&self, y: f32) -> usize {
        let index = self.places.partition_point(|place| place.y <= y);
        index.saturating_sub(1)
    }

    fn mark(&self, name: &str) -> Option<P> {
        let (page, y) = *self.pages.marks.get(name)?;
        let place = self.places.get(page)?;
        Some(P::new(place.x, place.y + y))
    }

    fn text(&self, spot: Spot) -> Option<&Text> {
        match self.pages.pages.get(spot.page)?.items.get(spot.item)? {
            Item::Text(text) if !text.is_filling => Some(text),
            _ => None,
        }
    }

    /// The letters between two places, as other programs want them.
    fn copy(&self, from: Spot, to: Spot) -> String {
        let mut copied = String::new();
        let pages = self.pages.pages.iter().enumerate();
        for (page, shown) in pages.take(to.page.saturating_add(1)).skip(from.page) {
            for (item, one) in shown.items.iter().enumerate() {
                let Item::Text(text) = one else { continue };
                let start = Spot { page, item, at: 0 };
                let end = Spot {
                    at: text.text.len(),
                    ..start
                };
                if text.is_filling || end < from || start >= to {
                    continue;
                }
                if !copied.is_empty() {
                    match text.lead {
                        Lead::Nothing => {}
                        Lead::Tab => copied.push('\t'),
                        Lead::Line => copied.push('\n'),
                    }
                }
                let first = if start < from { from.at } else { 0 };
                let last = if end > to { to.at } else { end.at };
                let letters = text.text.get(first..last).unwrap_or_default().chars();
                copied.extend(letters.filter(|letter| *letter != '\u{200b}'));
            }
        }
        copied
    }
}

impl DocxView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.on_release(|view, cx| view.pictures.clear(cx)).detach();
        Self {
            focus: cx.focus_handle(),
            stage: Stage::new(Fit::Width),
            book: None,
            trouble: None,
            reading: Task::ready(()),
            base: None,
            is_light: false,
            entries: Arc::new([]),
            list: UniformListScrollHandle::new(),
            current: None,
            shows_contents: None,
            pending: None,
            pictures: Shown::default(),
            loading: None,
            selection: None,
            pressed: None,
            has_moved: false,
            pointed: None,
            finder: None,
        }
    }

    pub fn set_light(&mut self, light: bool, cx: &mut Context<Self>) {
        if self.is_light != light {
            self.is_light = light;
            cx.notify();
        }
    }

    /// The bytes of a file that [`super::is_docx`], and its folder. The first pages are there first, then all of them.
    pub fn set_bytes(&mut self, bytes: Arc<Vec<u8>>, base: Option<PathBuf>, cx: &mut Context<Self>) {
        self.base = base;
        let system = cx.text_system().clone();
        self.reading = cx.spawn(async move |view, cx| {
            let text = system.clone();
            let read = move || {
                let read = catch_unwind(AssertUnwindSafe(|| open(bytes, text)));
                read.unwrap_or(Err(Trouble::Unreadable))
            };
            let read = cx.background_executor().spawn(async move { read() }).await;
            let mut rest = None;
            let is_there = view.update(cx, |view, cx| {
                match read {
                    Ok(book) => {
                        if !book.pages.is_whole {
                            rest = Some((book.document.clone(), book.zip.clone()));
                        }
                        view.show(book, cx);
                    }
                    Err(trouble) => view.trouble = Some(trouble),
                }
                cx.notify();
            });
            let Some((document, zip)) = rest.filter(|_| is_there.is_ok()) else {
                return;
            };
            let lay = move || {
                let pages = catch_unwind(AssertUnwindSafe(|| lay(&document, system, None))).ok()?;
                Some(Book::new(document, zip, pages))
            };
            let whole = cx.background_executor().spawn(async move { lay() }).await;
            view.update(cx, |view, cx| {
                if let Some(whole) = whole {
                    view.replace(whole, cx);
                }
                cx.notify();
            })
            .ok();
        });
    }

    fn show(&mut self, book: Book, cx: &mut Context<Self>) {
        self.trouble = None;
        self.pictures.clear(cx);
        self.loading = None;
        self.selection = None;
        let headings = &book.document.headings;
        let least = headings.iter().map(|heading| heading.level).min().unwrap_or(0);
        let entry = |heading: &super::model::Heading| Entry {
            level: heading.level - least,
            title: heading.title.clone().into(),
        };
        self.entries = headings.iter().map(entry).collect();
        self.replace(book, cx);
    }

    fn replace(&mut self, book: Book, cx: &mut Context<Self>) {
        // Nobody has moved while it still follows the window.
        self.stage.set_place(book.place());
        let is_whole = book.pages.is_whole;
        if let Some(old) = self.book.replace(book) {
            // So many small things are freed elsewhere.
            cx.background_executor().spawn(async move { drop(old) }).detach();
        }
        // More pages may have more of the words.
        self.search(false, cx);
        if let Some(name) = self.pending.take()
            && !self.go_to(&name)
            && !is_whole
        {
            self.pending = Some(name);
        }
    }

    /// `false`: there is no such place yet.
    fn go_to(&mut self, name: &str) -> bool {
        let Some(at) = self.book.as_ref().and_then(|book| book.mark(name)) else {
            return false;
        };
        self.stage
            .move_to(P::new(self.stage.corner.x, at.y - 12. / self.stage.zoom));
        true
    }

    fn go(&mut self, name: Arc<str>) {
        if !self.go_to(&name) && self.book.as_ref().is_some_and(|book| !book.pages.is_whole) {
            self.pending = Some(name);
        }
    }

    fn follow(&mut self, link: LinkId, cx: &mut Context<Self>) {
        let Some(book) = &self.book else { return };
        let links = &book.document.links;
        match links.get(link as usize) {
            Some(Link::Inside(name)) => {
                let name = name.clone();
                self.go(name);
            }
            Some(Link::Outside(address)) => match Address::new(address, self.base.as_deref()) {
                Address::Web(address) => cx.emit(DocxEvent::Open(address)),
                Address::File(path) => cx.emit(DocxEvent::Open(path.to_string_lossy().into_owned())),
                Address::Anchor(name) => self.go(name.into()),
                Address::Refused => {}
            },
            // The notes come after the links.
            None => self.go(super::flow::note_mark(link as usize - links.len())),
        }
        cx.notify();
    }

    fn page(&self) -> usize {
        let line = self.stage.reading();
        self.book.as_ref().map_or(0, |book| book.page_at(line))
    }

    fn turn(&mut self, page: usize) {
        let Some(book) = &self.book else { return };
        if let Some(place) = book.places.get(page.min(book.places.len().saturating_sub(1))) {
            let above = 12. / self.stage.zoom;
            self.stage.move_to(P::new(self.stage.corner.x, place.y - above));
        }
    }

    /// The last heading above the top quarter of the view.
    fn heading(&self) -> Option<usize> {
        let book = self.book.as_ref()?;
        let seen = self.stage.seen();
        let line = seen.y + (seen.h / 4.).min(200.);
        let page = book.page_at(line);
        let y = line - book.places.get(page)?.y;
        let headings = &book.pages.headings;
        let is_above =
            |place: &Option<(usize, f32)>| place.is_some_and(|(at, top)| at < page || (at == page && top <= y));
        headings.iter().rposition(is_above)
    }

    fn has_contents(&self, window: &Window) -> bool {
        let fits = || f32::from(window.viewport_size().width) >= WIDE;
        self.entries.len() > 1 && self.shows_contents.unwrap_or_else(fits)
    }

    /// The pages stay in the middle when the window or the contents change.
    fn set_view(&mut self, view: Bounds<Pixels>) {
        let old = self.stage.view;
        let was_moved = !self.stage.fits;
        self.stage.set_view(view);
        let (before, now) = (f32::from(old.size.width), f32::from(view.size.width));
        let Some(book) = self.book.as_ref().filter(|_| was_moved && before > 0. && before != now) else {
            return;
        };
        let place = book.place();
        let wanted = |width: f32| (width / (place.w + 2. * MARGIN)).clamp(0.02, 1.5);
        if (self.stage.zoom - wanted(before)).abs() < 0.001 {
            self.stage.zoom = wanted(now);
            self.stage.corner.x = place.center().x - now / self.stage.zoom / 2.;
        } else {
            self.stage.corner.x -= (now - before) / self.stage.zoom / 2.;
        }
    }

    /// Asks for the pictures that are seen and not there.
    fn load(&mut self, cx: &mut Context<Self>) {
        let Some(book) = &self.book else { return };
        let seen = self.stage.seen();
        let mut keys = Vec::new();
        // The next page before anybody asks for it.
        let (first, last) = (book.page_at(seen.y), book.page_at(seen.bottom()) + 1);
        for page in book.pages.pages.iter().take(last + 1).skip(first) {
            for item in page.behind.iter().chain(&page.items).chain(&page.front) {
                if let Item::Picture { id, turns, .. } = item {
                    keys.push((*id, *turns));
                }
            }
        }
        let missing = self.pictures.missing(keys);
        if self.loading.is_some() {
            return;
        }
        let Some(key) = missing.first().copied() else { return };
        let (document, zip, svg) = (book.document.clone(), book.zip.clone(), cx.svg_renderer());
        self.loading = Some(cx.spawn(async move |view, cx| {
            let load = move || {
                let picture = document.pictures.get(key.0)?;
                let load = AssertUnwindSafe(|| shown::load(&zip, picture, key.1, &svg));
                catch_unwind(load).ok().flatten()
            };
            let ready = cx.background_executor().spawn(async move { load() }).await;
            view.update(cx, |view, cx| {
                view.loading = None;
                view.pictures.add(key, ready, cx);
                cx.notify();
            })
            .ok();
        }));
    }

    /// The point of the pages under the mouse.
    fn point(&self, at: Point<Pixels>) -> P {
        let within = at - self.stage.view.origin;
        self.stage.corner
            + P::new(
                f32::from(within.x) / self.stage.zoom,
                f32::from(within.y) / self.stage.zoom,
            )
    }

    fn link_at(&self, at: Point<Pixels>) -> Option<LinkId> {
        let book = self.book.as_ref()?;
        let at = self.point(at);
        let index = book.page_at(at.y);
        let (page, place) = (book.pages.pages.get(index)?, book.places.get(index)?);
        let (x, y) = (at.x - place.x, at.y - place.y);
        let is_in = |place: &Rect| (place.x..=place.right()).contains(&x) && (place.y..=place.bottom()).contains(&y);
        let mut items = page.behind.iter().chain(&page.items).chain(&page.front).rev();
        items.find_map(|item| match item {
            Item::Link(place, link) if is_in(place) => Some(*link),
            Item::Text(text)
                if (text.x..=text.x + text.width).contains(&x) && (text.top..=text.bottom).contains(&y) =>
            {
                text.link
            }
            _ => None,
        })
    }

    /// The letter that is nearest to the mouse.
    fn spot(&self, at: Point<Pixels>, window: &Window) -> Option<Spot> {
        let book = self.book.as_ref()?;
        let point = self.point(at);
        let index = book.page_at(point.y);
        let (page, place) = (book.pages.pages.get(index)?, book.places.get(index)?);
        let (x, y) = (point.x - place.x, point.y - place.y);
        let away = |from: f32, to: f32, at: f32| (from - at).max(at - to).max(0.);
        let mut best: Option<(f32, usize, &Text)> = None;
        for (item, one) in page.items.iter().enumerate() {
            let Item::Text(text) = one else { continue };
            if text.is_filling {
                continue;
            }
            // The line first, then the place in it.
            let far = away(text.top, text.bottom, y) * 1_000. + away(text.x, text.x + text.width, x);
            if best.is_none_or(|(least, ..)| far < least) {
                best = Some((far, item, text));
            }
        }
        let (_, item, text) = best?;
        let shaped = shaped(&book.document, &book.pages, text, self.stage.zoom, 0, window);
        Some(Spot {
            page: index,
            item,
            at: shaped.at(px((x - text.x) * self.stage.zoom)),
        })
    }

    /// The word at a place.
    fn word(&self, spot: Spot) -> Option<(Spot, Spot)> {
        let text = &self.book.as_ref()?.text(spot)?.text;
        let is_part = |letter: char| letter.is_alphanumeric() || letter == '_' || letter == '\'' || letter == '’';
        let before = text.get(..spot.at)?;
        let from = before.trim_end_matches(is_part).len();
        let after = text.get(spot.at..)?;
        let to = text.len() - after.trim_start_matches(is_part).len();
        (from < to).then_some((Spot { at: from, ..spot }, Spot { at: to, ..spot }))
    }

    fn select_all(&mut self) {
        let Some(book) = &self.book else { return };
        let last = Spot {
            page: book.pages.pages.len(),
            item: 0,
            at: 0,
        };
        self.selection = Some((Spot::default(), last));
    }

    fn selected(&self) -> Option<(Spot, Spot)> {
        let (a, b) = self.selection?;
        (a != b).then(|| (a.min(b), a.max(b)))
    }

    fn copy(&self, cx: &mut Context<Self>) {
        if let (Some(book), Some((from, to))) = (&self.book, self.selected()) {
            let copied = book.copy(from, to);
            if !copied.is_empty() {
                cx.write_to_clipboard(ClipboardItem::new_string(copied));
            }
        }
    }

    pub fn print(&self, cx: &App) -> Printable {
        let book = self.book.as_ref().ok_or_else(print::nothing)?;
        Ok(Box::new(WordPages {
            document: book.document.clone(),
            zip: book.zip.clone(),
            pages: book.pages.clone(),
            text: cx.text_system().clone(),
            svg: cx.svg_renderer(),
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
        if key.modifiers.alt || key.modifiers.platform {
            return;
        }
        let high = f32::from(self.stage.view.size.height) * 0.9;
        match (key.modifiers.control, key.key.as_str()) {
            (true, "c") => self.copy(cx),
            (true, "a") => self.select_all(),
            (true, "home") | (false, "home") => self.turn(0),
            (true, "end") | (false, "end") => self.turn(usize::MAX),
            (true, _) => return,
            (false, "pagedown") => self.stage.move_by(0., high),
            (false, "space") if key.modifiers.shift => self.stage.move_by(0., -high),
            (false, "space") => self.stage.move_by(0., high),
            (false, "pageup") => self.stage.move_by(0., -high),
            (false, "escape") if self.selection.is_some() => self.selection = None,
            (false, key) if self.stage.key(key) => {}
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        if event.button == MouseButton::Middle {
            self.stage.press(event.position);
            cx.notify();
            return;
        }
        let spot = self.spot(event.position, window);
        self.pressed = Some(event.position);
        self.has_moved = false;
        self.selection = match (spot, self.selection) {
            (Some(spot), Some((from, _))) if event.modifiers.shift => Some((from, spot)),
            (Some(spot), _) if event.click_count == 2 => self.word(spot),
            (Some(spot), _) => Some((spot, spot)),
            (None, _) => None,
        };
        cx.notify();
    }

    fn release(&mut self, event: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.stage.release();
        let was_pressed = self.pressed.take().is_some();
        if was_pressed
            && !self.has_moved
            && event.click_count == 1
            && let Some(link) = self.link_at(event.position)
        {
            self.follow(link, cx);
        }
        cx.notify();
    }

    fn moved(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.stage.drag(event) {
            cx.notify();
            return;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            self.pressed = None;
        }
        let Some(pressed) = self.pressed else {
            let pointed = self.link_at(event.position);
            if pointed != self.pointed {
                self.pointed = pointed;
                cx.notify();
            }
            return;
        };
        if !self.has_moved && (event.position - pressed).magnitude() < f64::from(STILL) {
            return;
        }
        self.has_moved = true;
        // Beyond the edge the pages go on.
        let view = self.stage.view;
        let above = f32::from(view.top() - event.position.y).max(0.);
        let below = f32::from(event.position.y - view.bottom()).max(0.);
        if above + below > 0. {
            self.stage.move_by(0., (below - above).clamp(-80., 80.));
        }
        if let (Some(spot), Some((from, _))) = (self.spot(event.position, window), self.selection) {
            self.selection = Some((from, spot));
        }
        cx.notify();
    }

    /// Where the link under the mouse leads.
    fn address(&self) -> Option<String> {
        let link = self.pointed? as usize;
        match self.book.as_ref()?.document.links.get(link)? {
            Link::Outside(address) => Some(address.clone()),
            Link::Inside(_) => None,
        }
    }

    fn head(&self, shows_contents: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let about = self.address().or(self.book.as_ref().map(|book| book.about.clone()));
        let count = self.book.as_ref().map_or(0, |book| book.places.len());
        let is_whole = self.book.as_ref().is_some_and(|book| book.pages.is_whole);
        let turns = self.book.is_some().then(|| {
            // The number of the last page is known when all of them are there.
            let count = if is_whole { count.to_string() } else { "…".to_owned() };
            let text = format!("{} {} / {count}", tr("Page", "Page"), self.page() + 1);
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
        let center = |view: &Self| view.stage.view.center();
        div()
            .flex_none()
            .h(px(32.))
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(4.))
            .bg(theme::panel())
            .when(self.entries.len() > 1, |head| {
                let list = button("show-contents", tr("Sommaire", "Contents"));
                let colour = if shows_contents { theme::accent() } else { theme::text() };
                head.child(list.text_color(colour).on_click(cx.listener(move |view, _, _, cx| {
                    view.shows_contents = Some(!shows_contents);
                    cx.notify();
                })))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(theme::faint_text())
                    .children(about),
            )
            .children(turns)
            .when(self.book.is_some(), |head| {
                let percent = format!("{} %", (self.stage.zoom * 100.).round());
                head.child(button("smaller", "−").on_click(cx.listener(move |view, _, _, cx| {
                    view.stage.zoom_by(0.8, center(view));
                    cx.notify();
                })))
                .child(button("all", percent).on_click(cx.listener(move |view, _, _, cx| {
                    view.wide_or_real();
                    cx.notify();
                })))
                .child(button("larger", "+").on_click(cx.listener(move |view, _, _, cx| {
                    view.stage.zoom_by(1.25, center(view));
                    cx.notify();
                })))
                .child(moon(
                    self.is_light,
                    |_: &mut Self, light, cx| cx.emit(LightEvent(light)),
                    cx,
                ))
            })
    }

    /// As wide as the view, then as large as on paper. The page stays.
    fn wide_or_real(&mut self) {
        let Some(book) = &self.book else { return };
        let place = book.place();
        let width = f32::from(self.stage.view.size.width);
        let wide = (width / (place.w + 2. * MARGIN)).clamp(0.02, 1.5);
        let zoom = if (self.stage.zoom - wide).abs() < 0.001 {
            1.
        } else {
            wide
        };
        let center = self.stage.view.center();
        self.stage.zoom_by(zoom / self.stage.zoom, center);
        let x = place.center().x - width / zoom / 2.;
        self.stage.move_to(P::new(x, self.stage.corner.y));
    }

    fn paint(&self, window: &mut Window, cx: &mut App) {
        let Some(book) = &self.book else { return };
        let seen = self.stage.seen();
        let shades = Shades::new(self.is_light, u32::from(theme::sheet()), book.document.ground);
        for index in book.page_at(seen.y)..book.places.len() {
            let place = book.places[index];
            if place.y > seen.bottom() {
                break;
            }
            let mut marks: Vec<(Spot, Spot, Rgba)> = Vec::new();
            if let Some(finder) = &self.finder {
                let found = finder.within(|(from, _)| from.page < index, |(from, _)| from.page == index);
                marks.extend(found.map(|((from, to), is_current)| {
                    let colour = if is_current {
                        theme::found_current()
                    } else {
                        theme::found()
                    };
                    (*from, *to, colour)
                }));
            }
            let painter = Painter {
                marks: &marks,
                document: &book.document,
                pages: &book.pages,
                shades,
                zoom: self.stage.zoom,
                view: self.stage.view,
                corner: self.stage.on_screen(place).origin,
                selected: self.selected(),
            };
            painter.page(&book.pages.pages[index], index, &self.pictures, window, cx);
        }
    }
}

fn message(trouble: Trouble) -> (&'static str, &'static str) {
    match trouble {
        Trouble::Unreadable => (
            tr("Ce document ne peut pas être affiché", "This document cannot be shown"),
            tr("Il est abîmé, ou incomplet.", "It is damaged, or not complete."),
        ),
        Trouble::Locked => (
            tr(
                "Ce document est protégé par un mot de passe",
                "This document is protected by a password",
            ),
            tr(
                "Enregistrez-le sans mot de passe pour le voir ici.",
                "Save it without a password to see it here.",
            ),
        ),
        Trouble::Old => (
            tr(
                "Ce document est dans l'ancien format de Word (.doc)",
                "This document has the old format of Word (.doc)",
            ),
            tr(
                "Enregistrez-le en .docx pour le voir ici.",
                "Save it as .docx to see it here.",
            ),
        ),
    }
}

impl Render for DocxView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (measured, painted) = (cx.entity(), cx.entity());
        let current = self.heading();
        if current != self.current {
            self.current = current;
            if let Some(current) = current {
                self.list.scroll_to_item(current, ScrollStrategy::Center);
            }
        }
        let page = canvas(
            move |bounds, window, cx| {
                measured.update(cx, |view, cx| {
                    let zoom = view.stage.zoom;
                    view.set_view(bounds);
                    if view.stage.zoom != zoom {
                        // The strip above has shown the one from before.
                        cx.on_next_frame(window, |_, _, cx| cx.notify());
                    }
                    view.load(cx);
                });
            },
            move |_, (), window, cx| {
                painted.update(cx, |view, cx| view.paint(window, cx));
            },
        )
        .size_full();
        let nothing = self.trouble.filter(|_| self.book.is_none()).map(|trouble| {
            let (title, hint) = message(trouble);
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .child(title)
                .child(div().text_color(theme::faint_text()).child(hint))
                .child(div().text_color(theme::faint_text()).child(tr(
                    "Ctrl+Maj+M montre son contenu brut.",
                    "Ctrl+Shift+M shows what is in it.",
                )))
        });
        let shows_contents = self.has_contents(window);
        let list = shows_contents.then(|| {
            contents(
                self.entries.clone(),
                self.current,
                &self.list,
                |view: &mut Self, index, window, cx| {
                    window.focus(&view.focus, cx);
                    view.go(super::read::heading_mark(index));
                    cx.notify();
                },
                cx,
            )
        });
        div()
            .key_context("DocxView")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::desk())
            .text_color(theme::text())
            .font_family(fonts::text())
            .text_size(px(fonts::size()))
            .child(self.head(shows_contents, cx))
            .child(
                div().flex_1().min_h_0().flex().children(list).child(
                    div()
                        .id("docx-pages")
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .overflow_hidden()
                        .map(|page| {
                            if self.stage.is_dragged() {
                                page.cursor_grabbing()
                            } else if self.pointed.is_some() && !self.has_moved {
                                page.cursor_pointer()
                            } else {
                                page.cursor_text()
                            }
                        })
                        .on_scroll(cx.listener(|view, event: &ScrollEvent, _, cx| {
                            cx.stop_propagation();
                            view.stage.wheel(event, false);
                            cx.notify();
                        }))
                        .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
                        .on_mouse_down(MouseButton::Middle, cx.listener(Self::press))
                        .on_mouse_up(MouseButton::Left, cx.listener(Self::release))
                        .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release))
                        .on_mouse_up(MouseButton::Middle, cx.listener(Self::release))
                        .on_mouse_move(cx.listener(Self::moved))
                        .child(page)
                        .children(nothing)
                        .children(self.find_card()),
                ),
            )
    }
}

/// The words of a page in one text, and for each byte the letter it comes from: its item, its start and its end.
fn words_of(items: &[Item]) -> (String, Vec<(u32, u32, u32)>) {
    let (mut words, mut from) = (String::new(), Vec::new());
    for (index, item) in items.iter().enumerate() {
        let Item::Text(text) = item else { continue };
        if text.is_filling {
            continue;
        }
        let index = index as u32;
        // A phrase goes on in the next line.
        if text.lead != Lead::Nothing && !words.is_empty() && !words.ends_with(' ') {
            words.push(' ');
            from.push((index, 0, 0));
        }
        for (at, letter) in text.text.char_indices() {
            // Where a word may be cut, unseen.
            if matches!(letter, '\u{200b}' | '\u{ad}') {
                continue;
            }
            let letter = if letter == '\u{a0}' { ' ' } else { letter };
            words.push(letter);
            let end = at + text.text[at..].chars().next().map_or(1, char::len_utf8);
            from.resize(words.len(), (index, at as u32, end as u32));
        }
    }
    (words, from)
}

impl Finds for DocxView {
    type Place = (Spot, Spot);

    fn finder(&self) -> Option<&Finder<Self::Place>> {
        self.finder.as_ref()
    }

    fn finder_mut(&mut self) -> &mut Option<Finder<Self::Place>> {
        &mut self.finder
    }

    fn look(&self) -> Option<Look<Self::Place>> {
        let pages = self.book.as_ref()?.pages.clone();
        Some(Box::new(move |search| {
            let mut found = Vec::new();
            for (page, shown) in pages.pages.iter().enumerate() {
                let (words, from) = words_of(&shown.items);
                for range in search.within(&words) {
                    let ((first, at, _), (last, _, end)) = (from[range.start], from[range.end - 1]);
                    let spot = |item: u32, at: u32| Spot {
                        page,
                        item: item as usize,
                        at: at as usize,
                    };
                    found.push((spot(first, at), spot(last, end)));
                }
                if found.len() >= MOST {
                    found.truncate(MOST);
                    break;
                }
            }
            found
        }))
    }

    fn nearest(&self, found: &[Self::Place]) -> usize {
        let Some(book) = &self.book else { return 0 };
        let (seen, page) = (self.stage.seen(), book.page_at(self.stage.seen().y));
        let is_above = |(from, _): &Self::Place| {
            let top = || Some(book.places.get(from.page)?.y + book.text(*from)?.bottom);
            from.page < page || (from.page == page && top().is_some_and(|top| top < seen.y))
        };
        let nearest = found.partition_point(is_above);
        if nearest == found.len() { 0 } else { nearest }
    }

    fn go_to_found(&mut self, (from, _): &Self::Place, _: &mut Context<Self>) {
        let place = self.book.as_ref().and_then(|book| {
            let (page, text) = (book.places.get(from.page)?, book.text(*from)?);
            Some(Rect {
                x: page.x + text.x,
                y: page.y + text.top,
                w: text.width,
                h: text.bottom - text.top,
            })
        });
        if let Some(place) = place {
            self.stage.reveal(place);
        }
    }

    fn selected_words(&self) -> Option<String> {
        let (from, to) = self.selected()?;
        Some(self.book.as_ref()?.copy(from, to))
    }
}

/// What only the tests ask for.
#[cfg(test)]
impl DocxView {
    pub fn count(&self) -> usize {
        self.book.as_ref().map_or(0, |book| book.places.len())
    }

    pub fn page_shown(&self) -> usize {
        self.page()
    }

    pub fn current(&self) -> Option<usize> {
        self.current
    }

    pub fn trouble_name(&self) -> String {
        self.trouble.map_or_else(String::new, |trouble| format!("{trouble:?}"))
    }

    /// The middle of a word on the screen.
    pub fn place_of(&self, word: &str) -> Option<Point<Pixels>> {
        let book = self.book.as_ref()?;
        let pages = book.pages.pages.iter().zip(&book.places);
        let mut items = pages.flat_map(|(page, place)| page.items.iter().map(move |item| (item, place)));
        let place = items.find_map(|(item, place)| match item {
            Item::Text(text) if text.text == word => Some(Rect {
                x: place.x + text.x,
                y: place.y + text.top,
                w: text.width,
                h: text.bottom - text.top,
            }),
            _ => None,
        });
        Some(self.stage.on_screen(place?).center())
    }
}
