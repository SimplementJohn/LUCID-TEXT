//! The pages of a PDF file, one below the other. They are only read. What is seen is drawn as sharp as the screen can show it.

mod drawing;
mod file;
mod finder;
mod night;
mod scan;
#[cfg(test)]
mod tests;
mod text;

use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{prelude::*, *};
use ui_kit::{fonts, hint_view, theme, tr};

use self::drawing::{LARGEST_SIDE, Looks};
pub(crate) use self::file::Paper;
use self::file::{Link, Spot, Target, Trouble, describe};
use self::finder::Finder;
use self::scan::Letters;
use self::text::{Caret, Shelf};
use crate::contents::{LightEvent, contents, moon};
use crate::print::{self, PdfPages, Printable};
use crate::route::{P, Rect};
use crate::stage::{Fit, Stage, button};
use crate::view::PreviewEvent;

/// After the last step of a zoom.
const DELAY: Duration = Duration::from_millis(120);
/// Pixels of a page that is drawn whole. From nearer, only the part in view is as sharp as the screen.
const MOST_PIXELS: f32 = 12e6;
/// Bytes of the pages that are kept.
const MOST_KEPT: usize = 160 << 20;
/// Pages that are drawn at the same time.
const MOST_WORK: usize = 3;
/// Pages whose links and letters are kept beside those in view.
const MOST_READ: usize = 24;
/// Bytes that are copied.
const MOST_COPIED: usize = 32 << 20;
/// Pixels of the window from which the table of contents is there at first.
const WIDE: f32 = 1_000.;
/// Pixels that a mouse may move while it clicks.
const STILL: f32 = 4.;
/// Places to go back to.
const MOST_TRAIL: usize = 100;

/// A page, or a part of one, as it was last drawn.
struct Drawn {
    image: Arc<RenderImage>,
    /// In pixels of the page.
    part: Rect,
    /// Pixels for each of its own.
    scale: f32,
    is_light: bool,
    /// The frame that showed it last.
    frame: u64,
}

impl Drawn {
    fn bytes(&self) -> usize {
        self.image.as_bytes(0).map_or(0, <[u8]>::len)
    }
}

/// What is being drawn.
struct Work {
    part: Rect,
    scale: f32,
    _task: Task<()>,
}

/// A page, whole or the part in view.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Piece {
    page: usize,
    is_near: bool,
}

/// What can be clicked and chosen on a page.
struct Read {
    links: Vec<Link>,
    letters: Arc<Letters>,
    frame: u64,
}

pub struct PdfView {
    focus: FocusHandle,
    stage: Stage,
    /// Until it is open.
    bytes: Option<Arc<Vec<u8>>>,
    paper: Option<Arc<Paper>>,
    trouble: Option<Trouble>,
    /// The field for the password, once the file asks for one.
    password: Option<(Entity<InputState>, Subscription)>,
    /// The one that was tried is not right.
    is_wrong: bool,
    looks: Arc<Looks>,
    drawn: HashMap<Piece, Drawn>,
    work: HashMap<Piece, Work>,
    /// Pages that could not be drawn.
    failed: HashSet<usize>,
    read: HashMap<usize, Read>,
    reading: Option<Task<()>>,
    shelf: Arc<Shelf>,
    opening: Task<()>,
    frame: u64,
    is_light: bool,
    /// `None`: as the window has room.
    contents: Option<bool>,
    contents_scroll: UniformListScrollHandle,
    /// Where the entries lead, from the top, and which ones they are.
    order: Vec<(f32, usize)>,
    /// The entry that was clicked, for as long as nobody moves.
    clicked: Option<(usize, P)>,
    /// The entry that was marked last.
    marked: Option<usize>,
    /// Where the user was before each jump.
    trail: Vec<P>,
    chosen: Option<(Caret, Caret)>,
    is_choosing: bool,
    /// The mouse is over a letter.
    is_over_text: bool,
    pressed: Point<Pixels>,
    copying: Task<()>,
    finder: Option<Finder>,
}

impl EventEmitter<LightEvent> for PdfView {}
impl EventEmitter<PreviewEvent> for PdfView {}

impl Focusable for PdfView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Slow. As it is on paper, for a printer.
pub(crate) fn draw_on_paper(paper: &Paper, page: usize, part: Rect, scale: f32) -> Option<Arc<RenderImage>> {
    safely(|| drawing::draw(paper, &Looks::default(), page, part, scale, true)).flatten()
}

pub fn is_pdf(bytes: &[u8]) -> bool {
    bytes.starts_with(b"%PDF-")
}

/// Slow, on a thread of its own. A file that breaks the library is only a page that cannot be shown.
fn safely<T>(work: impl FnOnce() -> T) -> Option<T> {
    catch_unwind(AssertUnwindSafe(work)).ok()
}

impl PdfView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.on_release(|view, cx| {
            for (_, drawn) in view.drawn.drain() {
                cx.drop_image(drawn.image, None);
            }
        })
        .detach();
        Self {
            focus: cx.focus_handle(),
            stage: Stage::new(Fit::Width),
            bytes: None,
            paper: None,
            trouble: None,
            password: None,
            is_wrong: false,
            looks: Arc::default(),
            drawn: HashMap::new(),
            work: HashMap::new(),
            failed: HashSet::new(),
            read: HashMap::new(),
            reading: None,
            shelf: Arc::default(),
            opening: Task::ready(()),
            frame: 0,
            is_light: false,
            contents: None,
            contents_scroll: UniformListScrollHandle::new(),
            order: Vec::new(),
            clicked: None,
            marked: None,
            trail: Vec::new(),
            chosen: None,
            is_choosing: false,
            is_over_text: false,
            pressed: Point::default(),
            copying: Task::ready(()),
            finder: None,
        }
    }

    pub fn set_light(&mut self, light: bool, cx: &mut Context<Self>) {
        if self.is_light == light {
            return;
        }
        self.is_light = light;
        self.work.clear();
        self.failed.clear();
        // Those in view stay until the new ones are there. The others would come back in the wrong colours.
        let seen = self.seen();
        self.drop_drawn(|piece, _| piece.is_near || !seen.contains(&piece.page), cx);
        cx.notify();
    }

    pub fn set_bytes(&mut self, bytes: Arc<Vec<u8>>, cx: &mut Context<Self>) {
        self.bytes = Some(bytes);
        self.open(String::new(), cx);
    }

    /// The password is not kept here, nor written anywhere.
    fn open(&mut self, password: String, cx: &mut Context<Self>) {
        let Some(bytes) = self.bytes.clone() else { return };
        self.opening = cx.spawn(async move |view, cx| {
            let is_tried = !password.is_empty();
            let read = move || safely(|| Paper::read(bytes, &password)).unwrap_or(Err(Trouble::Unreadable));
            let paper = cx.background_executor().spawn(async move { read() }).await;
            view.update(cx, |view, cx| {
                match paper {
                    Ok(paper) => view.show(paper),
                    Err(trouble) => {
                        view.trouble = Some(trouble);
                        view.is_wrong = is_tried && trouble == Trouble::Locked;
                    }
                }
                cx.notify();
            })
            .ok();
        });
    }

    fn show(&mut self, paper: Paper) {
        (self.bytes, self.trouble, self.password) = (None, None, None);
        self.is_wrong = false;
        let place = paper.pages.iter().copied().reduce(|all, page| all.with(page));
        // Its first line, whatever the margin is.
        self.stage.corner.y = f32::MIN;
        self.stage.set_place(place.unwrap_or_default());
        let spots = paper.spots.iter().enumerate();
        self.order = spots
            .filter_map(|(index, spot)| {
                let spot = (*spot)?;
                Some((paper.pages[spot.page].y + spot.y.unwrap_or(0.), index))
            })
            .collect();
        self.order.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.paper = Some(Arc::new(paper));
    }

    fn count(&self) -> usize {
        self.paper.as_ref().map_or(0, |paper| paper.pages.len())
    }

    fn drop_drawn(&mut self, goes: impl Fn(&Piece, &Drawn) -> bool, cx: &mut App) {
        self.drawn.retain(|piece, drawn| {
            let goes = goes(piece, drawn);
            if goes {
                cx.drop_image(drawn.image.clone(), None);
            }
            !goes
        });
    }

    /// The pages in view.
    fn seen(&self) -> Vec<usize> {
        let Some(paper) = &self.paper else { return Vec::new() };
        let seen = self.stage.seen();
        let first = paper.pages.partition_point(|page| page.bottom() < seen.y);
        let pages = paper.pages.iter().enumerate().skip(first);
        pages
            .take_while(|(_, page)| page.y <= seen.bottom())
            .map(|(index, _)| index)
            .collect()
    }

    /// Draws what is seen and not sharp.
    fn draw(&mut self, screen: f32, cx: &mut Context<Self>) {
        let Some(paper) = self.paper.clone() else { return };
        self.frame += 1;
        let (frame, light) = (self.frame, self.is_light);
        let pages = self.seen();
        for page in &pages {
            for is_near in [false, true] {
                if let Some(drawn) = self.drawn.get_mut(&Piece { page: *page, is_near }) {
                    drawn.frame = frame;
                }
            }
            if let Some(read) = self.read.get_mut(page) {
                read.frame = frame;
            }
        }
        let sharp = self.stage.zoom * screen;
        let seen = self.stage.seen();
        // Which piece, its part of the page, how sharp, and what of it is needed.
        let mut wanted: Vec<(Piece, Rect, f32, Rect)> = Vec::new();
        let whole = |page: usize| {
            let own = paper.pages[page];
            let all = Rect { x: 0., y: 0., ..own };
            let most = (MOST_PIXELS / (own.w * own.h))
                .sqrt()
                .min(LARGEST_SIDE / own.w.max(own.h));
            (Piece { page, is_near: false }, all, sharp.min(most), all)
        };
        wanted.extend(pages.iter().map(|page| whole(*page)));
        for page in &pages {
            if wanted
                .iter()
                .any(|(piece, _, scale, _)| piece.page == *page && *scale >= sharp)
            {
                continue;
            }
            let own = paper.pages[*page];
            // With something around it, so that not every step of a move draws again.
            let around = |more: f32| {
                let (wide, high) = (seen.w * more, seen.h * more);
                let (left, right) = ((seen.x - wide).max(own.x), (seen.right() + wide).min(own.right()));
                let (top, bottom) = ((seen.y - high).max(own.y), (seen.bottom() + high).min(own.bottom()));
                Rect {
                    x: left - own.x,
                    y: top - own.y,
                    w: right - left,
                    h: bottom - top,
                }
            };
            let (needed, part) = (around(0.), around(0.25));
            if needed.w > 0. && needed.h > 0. && part.w.max(part.h) * sharp <= LARGEST_SIDE {
                let piece = Piece {
                    page: *page,
                    is_near: true,
                };
                wanted.push((piece, part, sharp, needed));
            }
        }
        // The neighbours before anybody asks for them.
        let next = pages
            .last()
            .map(|last| last + 1)
            .filter(|next| *next < paper.pages.len());
        let before = pages.first().and_then(|first| first.checked_sub(1));
        wanted.extend(next.into_iter().chain(before).map(whole));
        wanted.retain(|(piece, ..)| !self.failed.contains(&piece.page));

        self.work
            .retain(|piece, _| wanted.iter().any(|(wanted, ..)| wanted == piece));
        for (piece, part, scale, needed) in wanted {
            let is_same = |other: f32| (other / scale - 1.).abs() < 0.002;
            let covers = |part: &Rect| {
                part.x <= needed.x + 0.1
                    && part.y <= needed.y + 0.1
                    && part.right() >= needed.right() - 0.1
                    && part.bottom() >= needed.bottom() - 0.1
            };
            let old = self.drawn.get(&piece);
            let old_scale = old.filter(|old| old.is_light == light).map(|old| old.scale);
            if old_scale.is_some_and(is_same) && old.is_some_and(|old| covers(&old.part)) {
                self.work.remove(&piece);
                continue;
            }
            if let Some(work) = self.work.get(&piece) {
                if is_same(work.scale) && covers(&work.part) {
                    continue;
                }
            } else if self.work.len() >= MOST_WORK {
                break;
            }
            // While somebody zooms only when they stop, and else at once.
            let waits = old_scale.is_some_and(|old| !is_same(old)) || (piece.is_near && old.is_none());
            let (paper, looks) = (paper.clone(), self.looks.clone());
            let task = cx.spawn(async move |view, cx| {
                if waits {
                    cx.background_executor().timer(DELAY).await;
                }
                let draw = move || safely(|| drawing::draw(&paper, &looks, piece.page, part, scale, light)).flatten();
                let image = cx.background_executor().spawn(async move { draw() }).await;
                view.update(cx, |view, cx| view.put(piece, part, scale, light, image, cx))
                    .ok();
            });
            let work = Work {
                part,
                scale,
                _task: task,
            };
            self.work.insert(piece, work);
        }
        if self.work.is_empty() {
            self.read_pages(&pages, cx);
        }
    }

    fn put(
        &mut self,
        piece: Piece,
        part: Rect,
        scale: f32,
        is_light: bool,
        image: Option<Arc<RenderImage>>,
        cx: &mut Context<Self>,
    ) {
        self.work.remove(&piece);
        if let Some(image) = image {
            let drawn = Drawn {
                image,
                part,
                scale,
                is_light,
                frame: self.frame,
            };
            if let Some(old) = self.drawn.insert(piece, drawn) {
                cx.drop_image(old.image, None);
            }
            self.make_room(cx);
        } else {
            self.failed.insert(piece.page);
        }
        cx.notify();
    }

    /// The pages that nobody has seen for the longest time go first.
    fn make_room(&mut self, cx: &mut App) {
        let mut used: usize = self.drawn.values().map(Drawn::bytes).sum();
        while used > MOST_KEPT {
            let kept = self.drawn.iter().filter(|(_, drawn)| drawn.frame != self.frame);
            let Some((oldest, bytes)) = kept
                .min_by_key(|(_, drawn)| drawn.frame)
                .map(|(piece, drawn)| (*piece, drawn.bytes()))
            else {
                return;
            };
            used -= bytes;
            self.drop_drawn(|piece, _| *piece == oldest, cx);
        }
    }

    /// The links and letters of what is seen, once it is drawn.
    fn read_pages(&mut self, pages: &[usize], cx: &mut Context<Self>) {
        if self.reading.is_some() {
            return;
        }
        let (Some(page), Some(paper)) = (
            pages.iter().find(|page| !self.read.contains_key(page)).copied(),
            self.paper.clone(),
        ) else {
            return;
        };
        let shelf = self.shelf.clone();
        self.reading = Some(cx.spawn(async move |view, cx| {
            let read = move || {
                let links = safely(|| paper.links(page)).unwrap_or_default();
                let letters = safely(|| shelf.letters(&paper, page)).unwrap_or_default();
                (links, letters)
            };
            let (links, letters) = cx.background_executor().spawn(async move { read() }).await;
            view.update(cx, |view, cx| {
                view.reading = None;
                let frame = view.frame;
                view.read.insert(page, Read { links, letters, frame });
                while view.read.len() > MOST_READ {
                    let unseen = view.read.iter().filter(|(_, read)| read.frame != frame);
                    let Some(oldest) = unseen.min_by_key(|(_, read)| read.frame).map(|(page, _)| *page) else {
                        break;
                    };
                    view.read.remove(&oldest);
                }
                cx.notify();
            })
            .ok();
        }));
    }

    // Moving about.

    fn page(&self) -> usize {
        let line = self.stage.reading();
        let above = |page: &Rect| page.bottom() < line;
        let page = self
            .paper
            .as_ref()
            .map_or(0, |paper| paper.pages.partition_point(above));
        page.min(self.count().saturating_sub(1))
    }

    fn turn(&mut self, page: usize) {
        let page = page.min(self.count().saturating_sub(1));
        self.show_spot(Spot { page, x: None, y: None });
    }

    fn show_spot(&mut self, spot: Spot) {
        let Some(page) = self.paper.as_ref().and_then(|paper| paper.pages.get(spot.page)) else {
            return;
        };
        let above = 12. / self.stage.zoom;
        let mut corner = P::new(self.stage.corner.x, page.y + spot.y.unwrap_or(0.) - above);
        if let Some(x) = spot.x {
            let (x, seen) = (page.x + x, self.stage.seen());
            if !(seen.x..seen.right()).contains(&x) {
                corner.x = x - above;
            }
        }
        self.stage.move_to(corner);
    }

    /// Goes there, and remembers where it was.
    fn jump(&mut self, spot: Spot) {
        let from = self.stage.corner;
        self.show_spot(spot);
        if self.stage.corner != from {
            if self.trail.len() >= MOST_TRAIL {
                self.trail.remove(0);
            }
            self.trail.push(from);
        }
    }

    fn back(&mut self) {
        if let Some(corner) = self.trail.pop() {
            self.stage.move_to(corner);
        }
    }

    fn go_to_entry(&mut self, index: usize, _: &mut Window, cx: &mut Context<Self>) {
        let spot = self.paper.as_ref().and_then(|paper| *paper.spots.get(index)?);
        if let Some(spot) = spot {
            self.jump(spot);
            // The last page may have no room to bring it to the top.
            self.clicked = Some((index, self.stage.corner));
            cx.notify();
        }
    }

    /// The entry that is being read.
    fn current(&self) -> Option<usize> {
        if let Some((index, corner)) = self.clicked
            && corner == self.stage.corner
        {
            return Some(index);
        }
        let seen = self.stage.seen();
        let line = seen.y + seen.h * 0.25;
        let next = self.order.partition_point(|(y, _)| *y <= line);
        Some(self.order.get(next.checked_sub(1)?)?.1)
    }

    fn follow(&mut self, link: (usize, usize), cx: &mut Context<Self>) {
        let Some(link) = self.read.get(&link.0).and_then(|read| read.links.get(link.1)) else {
            return;
        };
        match link.target.clone() {
            Target::Spot(spot) => self.jump(spot),
            Target::Web(address) => cx.emit(PreviewEvent::Open(address)),
        }
        cx.notify();
    }

    fn has_contents(&self) -> bool {
        self.paper.as_ref().is_some_and(|paper| !paper.entries.is_empty())
    }

    fn shows_contents(&self, window: &Window) -> bool {
        self.has_contents()
            && self
                .contents
                .unwrap_or_else(|| f32::from(window.viewport_size().width) >= WIDE)
    }

    // Choosing text.

    /// The page there, and the place on it.
    fn at(&self, position: Point<Pixels>) -> Option<(usize, f32, f32)> {
        let within = position - self.stage.view.origin;
        let x = self.stage.corner.x + f32::from(within.x) / self.stage.zoom;
        let y = self.stage.corner.y + f32::from(within.y) / self.stage.zoom;
        let pages = &self.paper.as_ref()?.pages;
        let page = pages
            .partition_point(|page| page.bottom() < y)
            .min(pages.len().checked_sub(1)?);
        Some((page, x - pages[page].x, y - pages[page].y))
    }

    fn caret_at(&self, position: Point<Pixels>) -> Option<Caret> {
        let (page, x, y) = self.at(position)?;
        let byte = self.read.get(&page)?.letters.closest(x, y);
        Some(Caret { page, byte })
    }

    fn is_text(&self, position: Point<Pixels>) -> bool {
        self.at(position)
            .and_then(|(page, x, y)| self.read.get(&page)?.letters.under(x, y))
            .is_some()
    }

    fn choose_word(&mut self, position: Point<Pixels>) {
        let word = self.at(position).and_then(|(page, x, y)| {
            let letters = &self.read.get(&page)?.letters;
            let word = letters.word(letters.under(x, y)?);
            let caret = |byte| Caret { page, byte };
            Some((caret(word.start), caret(word.end)))
        });
        self.chosen = word;
    }

    /// Of one page, in its text.
    fn chosen_on(&self, page: usize) -> Option<std::ops::Range<usize>> {
        let (a, b) = self.chosen?;
        let (from, to) = (a.min(b), a.max(b));
        if from == to || !(from.page..=to.page).contains(&page) {
            return None;
        }
        let start = if page == from.page { from.byte } else { 0 };
        let end = if page == to.page { to.byte } else { usize::MAX };
        Some(start..end)
    }

    pub fn print(&self) -> Printable {
        let pdf = self.paper.clone().ok_or_else(print::nothing)?;
        if !pdf.may_print() {
            return Err(tr(
                "L’auteur de ce PDF interdit de l’imprimer",
                "The author of this PDF does not allow printing it",
            ));
        }
        Ok(Box::new(PdfPages { pdf, paper: None }))
    }

    /// Those that are chosen, when they are on one page.
    fn chosen_words(&self) -> Option<String> {
        let page = self.chosen?.0.page;
        let range = self.chosen_on(page)?;
        self.read.get(&page)?.letters.text.get(range).map(str::to_owned)
    }

    fn choose_all(&mut self) {
        let last = Caret {
            page: self.count().saturating_sub(1),
            byte: usize::MAX,
        };
        self.chosen = Some((Caret { page: 0, byte: 0 }, last));
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        let (Some((a, b)), Some(paper)) = (self.chosen, self.paper.clone()) else {
            return;
        };
        let pages: Vec<_> = (a.min(b).page..=a.max(b).page)
            .filter_map(|page| Some((page, self.chosen_on(page)?)))
            .collect();
        let shelf = self.shelf.clone();
        self.copying = cx.spawn(async move |_, cx| {
            let gather = move || {
                let mut all = String::new();
                for (page, range) in pages {
                    let letters = safely(|| shelf.letters(&paper, page)).unwrap_or_default();
                    let end = range.end.min(letters.text.len());
                    let part = letters.text.get(range.start.min(end)..end).unwrap_or_default();
                    if all.len() + part.len() > MOST_COPIED {
                        break;
                    }
                    if !all.is_empty() {
                        all.push('\n');
                    }
                    all.push_str(part);
                }
                all
            };
            let text = cx.background_executor().spawn(async move { gather() }).await;
            if !text.is_empty() {
                cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(text)));
            }
        });
    }

    // Keys and the mouse.

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if self.paper.is_none() || key.modifiers.platform {
            return;
        }
        let (control, alt, shift) = (key.modifiers.control, key.modifiers.alt, key.modifiers.shift);
        let name = key.key.as_str();
        match name {
            "f" if control && !alt => self.open_finder(window, cx),
            "f3" if !control && !alt => self.find(!shift, window, cx),
            "escape" if self.is_finding() => self.close_finder(window, cx),
            // The rest belongs to the field while somebody types in it.
            _ if !self.focus.is_focused(window) => return,
            "c" | "insert" if control && self.chosen.is_some() => self.copy(cx),
            "a" if control && !alt => self.choose_all(),
            "escape" if self.chosen.is_some() => self.chosen = None,
            "left" if alt && !control => self.back(),
            _ if control || alt => return,
            "backspace" => self.back(),
            "pagedown" | "space" => self.stage.move_by(0., self.screenful()),
            "pageup" => self.stage.move_by(0., -self.screenful()),
            "home" => self.turn(0),
            "end" => self.turn(usize::MAX),
            _ if self.stage.key(name) => {}
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn screenful(&self) -> f32 {
        f32::from(self.stage.view.size.height) * 0.9
    }

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.pressed = event.position;
        let is_left = event.button == MouseButton::Left;
        if is_left && self.is_text(event.position) {
            if event.click_count == 2 {
                self.choose_word(event.position);
            } else {
                let caret = self.caret_at(event.position);
                // From where it began to here.
                let from = self.chosen.filter(|_| event.modifiers.shift).map(|(from, _)| from);
                self.chosen = from.or(caret).zip(caret);
                self.is_choosing = true;
            }
        } else if is_left && event.click_count == 2 {
            self.stage.fit();
        } else {
            if is_left {
                self.chosen = None;
            }
            self.stage.press(event.position);
        }
        cx.notify();
    }

    fn release(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.stage.release();
        self.is_choosing = false;
        cx.notify();
    }

    fn moved(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        // The button may have been let go outside of the window.
        self.is_choosing &= event.pressed_button == Some(MouseButton::Left);
        if self.is_choosing {
            let view = self.stage.view;
            let edge = px(24.);
            if event.position.y < view.top() + edge {
                self.stage.move_by(0., -24.);
            } else if event.position.y > view.bottom() - edge {
                self.stage.move_by(0., 24.);
            }
            if let (Some((from, _)), Some(to)) = (self.chosen, self.caret_at(event.position)) {
                self.chosen = Some((from, to));
            }
            return cx.notify();
        }
        if self.stage.drag(event) {
            return cx.notify();
        }
        let is_over_text = self.is_text(event.position);
        if self.is_over_text != is_over_text {
            self.is_over_text = is_over_text;
            cx.notify();
        }
    }

    // What is shown.

    fn head(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let is_open = self.shows_contents(window);
        let open = self.has_contents().then(|| {
            button("contents", tr("Sommaire", "Contents"))
                .when(is_open, |button| button.text_color(theme::accent()))
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.contents = Some(!is_open);
                    cx.notify();
                }))
        });
        let about = self.paper.as_ref().map(|paper| paper.about.clone());
        let hint = |text: &'static str, keys: &'static str| {
            move |_: &mut Window, cx: &mut App| hint_view(text.into(), Some(keys.into()), cx)
        };
        let back = (!self.trail.is_empty()).then(|| {
            let keys = tr("Alt+Gauche ou Retour arrière", "Alt+Left or Backspace");
            button("back", "←")
                .tooltip(hint(tr("Revenir avant le saut", "Back to before the jump"), keys))
                .on_click(cx.listener(|view, _, _, cx| {
                    view.back();
                    cx.notify();
                }))
        });
        let turns = self.paper.is_some().then(|| {
            let text = format!("{} {} / {}", tr("Page", "Page"), self.page() + 1, self.count());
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
            .children(open)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .px(px(4.))
                    .truncate()
                    .text_color(theme::faint_text())
                    .children(about),
            )
            .children(back)
            .children(turns)
            .when(self.paper.is_some(), |head| {
                let percent = format!("{} %", (self.stage.zoom * 100.).round());
                head.child(button("smaller", "−").on_click(cx.listener(move |view, _, _, cx| {
                    view.stage.zoom_by(0.8, center(view));
                    cx.notify();
                })))
                .child(button("all", percent).on_click(cx.listener(move |view, _, _, cx| {
                    // As wide as the view, then as large as it is.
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
                .child(moon(
                    self.is_light,
                    |view: &mut Self, light, cx| {
                        view.set_light(light, cx);
                        cx.emit(LightEvent(light));
                    },
                    cx,
                ))
            })
    }

    fn paint(&self, window: &mut Window) {
        let Some(paper) = &self.paper else { return };
        let screen = window.scale_factor();
        let sharp = self.stage.zoom * screen;
        let ground = if self.is_light {
            theme::paper()
        } else {
            theme::night_paper()
        };
        // On whole pixels of the screen: letters that lie between two of them are not sharp.
        let snap = |at: Pixels| px((f32::from(at) * screen).round() / screen);
        for page in self.seen() {
            let own = paper.pages[page];
            let part_on_screen = |part: Rect| {
                let bounds = self.stage.on_screen(Rect {
                    x: own.x + part.x,
                    y: own.y + part.y,
                    ..part
                });
                let origin = bounds.origin.map(snap);
                let end = bounds.bottom_right().map(snap);
                Bounds::from_corners(origin, end)
            };
            let whole = part_on_screen(Rect { x: 0., y: 0., ..own });
            window.paint_quad(fill(whole, ground));
            for is_near in [false, true] {
                let Some(drawn) = self.drawn.get(&Piece { page, is_near }) else {
                    continue;
                };
                // The whole page is there as well, and closer to what the screen shows.
                if is_near && drawn.scale > sharp * 1.5 {
                    continue;
                }
                let mut bounds = part_on_screen(drawn.part);
                if (drawn.scale / sharp - 1.).abs() < 0.002 {
                    let pixels = drawn.image.size(0);
                    bounds.size = pixels.map(|side| px(side.0 as f32 / screen));
                }
                _ = window.paint_image(bounds, whole, Corners::default(), drawn.image.clone(), 0, false);
            }
            let Some(read) = self.read.get(&page) else { continue };
            for (range, colour) in self.lit_on(page) {
                for row in read.letters.rows(range) {
                    window.paint_quad(fill(part_on_screen(row), colour));
                }
            }
        }
    }

    /// What is found and what is chosen on a page.
    fn lit_on(&self, page: usize) -> Vec<(std::ops::Range<usize>, Rgba)> {
        let found = self.found_on(page).into_iter().map(|(range, is_current)| {
            let colour = if is_current {
                theme::found_current()
            } else {
                theme::found()
            };
            (range, colour)
        });
        let chosen = self.chosen_on(page).map(|range| (range, theme::page_selection()));
        found.chain(chosen).collect()
    }

    /// Over the pages: a hand, and where each one leads.
    fn links(&self, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let Some(paper) = &self.paper else { return Vec::new() };
        let (corner, zoom) = (self.stage.corner, self.stage.zoom);
        let seen = self.stage.seen();
        let mut found = Vec::new();
        for page in self.seen() {
            let own = paper.pages[page];
            let links = self.read.get(&page).map_or(&[][..], |read| &read.links);
            for (index, link) in links.iter().enumerate() {
                let (x, y) = (own.x + link.place.x, own.y + link.place.y);
                if y > seen.bottom() || y + link.place.h < seen.y || found.len() >= 500 {
                    continue;
                }
                let hint = describe(&link.target);
                let element = div()
                    .id(("link", page * 10_000 + index))
                    .debug_selector(move || format!("link-{page}-{index}"))
                    .absolute()
                    .left(px((x - corner.x) * zoom))
                    .top(px((y - corner.y) * zoom))
                    .w(px(link.place.w * zoom))
                    .h(px(link.place.h * zoom))
                    .cursor_pointer()
                    .tooltip(move |_, cx| hint_view(hint.clone(), None, cx))
                    .on_click(cx.listener(move |view, event: &ClickEvent, _, cx| {
                        let away = event.position() - view.pressed;
                        // Text was chosen, or the page was moved.
                        if f32::from(away.x).hypot(away.y.into()) <= STILL {
                            view.follow((page, index), cx);
                        }
                    }));
                found.push(element);
            }
        }
        found
    }

    /// In place of the pages.
    fn nothing(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let trouble = self.trouble?;
        let column = div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.));
        if trouble != Trouble::Locked {
            let text = match trouble {
                Trouble::Strange => tr(
                    "Ce PDF est protégé d'une façon inconnue",
                    "This PDF is protected in an unknown way",
                ),
                _ => tr("Ce fichier ne peut pas être affiché", "This file cannot be shown"),
            };
            return Some(column.child(text).child(div().text_color(theme::faint_text()).child(tr(
                "Ctrl+Maj+M montre son contenu brut.",
                "Ctrl+Shift+M shows what is in it.",
            ))));
        }
        let field = match &self.password {
            Some((field, _)) => field.clone(),
            None => {
                let field = cx.new(|cx| {
                    InputState::new(window, cx)
                        .masked(true)
                        .placeholder(tr("Mot de passe", "Password"))
                });
                let subscription = cx.subscribe(&field, |view, _, event, cx| {
                    if let InputEvent::PressEnter { .. } = event {
                        view.try_password(cx);
                    }
                });
                if self.focus.is_focused(window) {
                    field.update(cx, |field, cx| field.focus(window, cx));
                }
                self.password = Some((field.clone(), subscription));
                field
            }
        };
        let border = if self.is_wrong {
            theme::danger()
        } else {
            theme::border()
        };
        let input = div()
            .debug_selector(|| "password".into())
            .w(px(240.))
            .h(px(28.))
            .flex()
            .items_center()
            .rounded(px(4.))
            .border_1()
            .border_color(border)
            .bg(theme::field())
            .child(Input::new(&field).appearance(false).small().text_color(theme::text()));
        let open = button("unlock", tr("Ouvrir", "Open"))
            .h(px(28.))
            .px(px(12.))
            .bg(theme::button())
            .on_click(cx.listener(|view, _, _, cx| view.try_password(cx)));
        let wrong = self.is_wrong.then(|| {
            div().text_color(theme::danger()).child(tr(
                "Ce mot de passe n'est pas le bon",
                "This password is not the right one",
            ))
        });
        Some(
            column
                .child(tr(
                    "Ce PDF est protégé par un mot de passe",
                    "This PDF is protected by a password",
                ))
                .child(div().flex().gap(px(8.)).child(input).child(open))
                // Its place is there before, so that nothing jumps.
                .child(div().h(px(20.)).children(wrong)),
        )
    }

    fn try_password(&mut self, cx: &mut Context<Self>) {
        let Some((field, _)) = &self.password else { return };
        let password = field.read(cx).value().to_string();
        if !password.is_empty() {
            self.open(password, cx);
        }
    }
}

impl Render for PdfView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (measured, painted) = (cx.entity(), cx.entity());
        let page = canvas(
            move |bounds, window, cx| {
                let screen = window.scale_factor();
                measured.update(cx, |view, cx| {
                    view.stage.set_view(bounds);
                    view.draw(screen, cx);
                });
            },
            move |_, (), window, cx| painted.read(cx).paint(window),
        )
        .size_full();
        let side = self.shows_contents(window).then(|| {
            let current = self.current();
            if self.marked != current {
                self.marked = current;
                if let Some(current) = current {
                    self.contents_scroll.scroll_to_item(current, ScrollStrategy::Center);
                }
            }
            let entries = self.paper.as_ref().map(|paper| paper.entries.clone());
            contents(
                entries.unwrap_or_default(),
                current,
                &self.contents_scroll,
                Self::go_to_entry,
                cx,
            )
        });
        let nothing = self.nothing(window, cx);
        div()
            .key_context("PagesView")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::desk())
            .text_color(theme::text())
            .font_family(fonts::text())
            .text_size(px(fonts::size()))
            .child(self.head(window, cx))
            .child(
                div().flex_1().min_h_0().flex().children(side).child(
                    div()
                        .id("pages")
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .overflow_hidden()
                        .map(|page| {
                            if self.is_choosing || (self.is_over_text && !self.stage.is_dragged()) {
                                page.cursor_text()
                            } else if self.stage.is_dragged() {
                                page.cursor_grabbing()
                            } else if self.paper.is_some() {
                                page.cursor_grab()
                            } else {
                                page
                            }
                        })
                        .on_scroll(cx.listener(|view, event: &ScrollEvent, _, cx| {
                            cx.stop_propagation();
                            view.stage.wheel(event, false);
                            cx.notify();
                        }))
                        .when(self.paper.is_some(), |page| {
                            page.on_mouse_down(MouseButton::Left, cx.listener(Self::press))
                                .on_mouse_down(MouseButton::Middle, cx.listener(Self::press))
                        })
                        .on_mouse_up(MouseButton::Left, cx.listener(Self::release))
                        .on_mouse_up(MouseButton::Middle, cx.listener(Self::release))
                        .on_mouse_move(cx.listener(Self::moved))
                        .child(page)
                        .children(self.links(cx))
                        .children(self.find_card())
                        .children(nothing),
                ),
            )
    }
}
