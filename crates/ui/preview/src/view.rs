//! The preview: reads the text in the background, and draws the rows that are visible.

use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::*;
use ropey::{LineType, Rope};
use ui_kit::{fonts, theme, tr};

use crate::address::Address;
use crate::document::{Change, Document, Leaf, Piece};
use crate::find::{Finder, Finds, Look, MOST};
use crate::parse::parse;
use crate::part::{Caret, Part};
use crate::pictures::{self, Loaded};
use crate::print::{self, MarkdownPages, Printable};
use crate::scroll::{Hold, Scrolled, scroll_bar};

/// From the last change of the text to the start of the work.
const DELAY: Duration = Duration::from_millis(60);
/// To colour changed code before it is shown, so that it does not blink while typing.
const COLOUR_TIME: Duration = Duration::from_millis(40);
/// Rows beyond the visible ones that are laid out, in pixels.
const OVERDRAW: f32 = 400.;
/// Bytes of pictures that are kept.
const MOST_PICTURES: usize = 200 << 20;
/// Of a row that was never laid out, in the size of the text.
const USUAL_HEIGHT: f32 = 2.6;

/// What the user did in the preview.
#[derive(Clone, Debug, PartialEq)]
pub enum PreviewEvent {
    /// The line of the source that is at the top now.
    Scrolled(f32),
    /// A link was clicked: http, https, or a path on this computer.
    Open(String),
    /// The user wants to write in these lines of the source. Empty: behind the last one.
    Write { lines: Range<usize>, caret: Caret },
    /// The box of a task in this line was clicked.
    Check(usize),
}

pub(crate) enum Seen {
    Loading,
    Missing,
    Loaded(Loaded),
}

struct Kept {
    /// `None` while it is read. `Some(None)` when there is nothing to show.
    loaded: Option<Option<Loaded>>,
    /// The frame that showed it last.
    frame: u64,
}

/// A Markdown text as it is meant to look.
pub struct Preview {
    focus: FocusHandle,
    finder: Option<Finder<Found>>,
    /// The row that is being laid out.
    pub(crate) drawn_row: usize,
    list: ListState,
    document: Arc<Document>,
    base: Option<PathBuf>,
    size: f32,
    /// Dropped by a newer one.
    reading: Task<()>,
    is_read: bool,
    /// Of the rows, 0 when not known.
    heights: Vec<f32>,
    pictures: HashMap<PathBuf, Kept>,
    frame: u64,

    /// Where the list was after the last frame, to tell when the user scrolls.
    place: (usize, Pixels),
    view: Size<Pixels>,
    /// The next move of the list is not one of the user.
    quiet: bool,
    /// The line that was asked for, until something else moves the list. A picture that is read
    /// later changes what fits below it.
    wanted: Option<f32>,
    /// A line to scroll to once the height of its row is known.
    target: Option<f32>,
    is_second_try: bool,

    part: Option<Part>,
    /// A line to write in, once the text that has it is read.
    asked: Option<(usize, Caret)>,
    /// Newer than the document.
    is_behind: bool,
    source_lines: usize,
    /// The letters before the mouse, where it was pressed.
    pub(crate) pressed: Option<Caret>,
}

impl EventEmitter<PreviewEvent> for Preview {}

impl Focusable for Preview {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Preview {
    pub fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.on_release(|view, cx| {
            for (_, kept) in view.pictures.drain() {
                if let Some(Some(loaded)) = kept.loaded {
                    cx.drop_image(loaded.image, None);
                }
            }
        })
        .detach();
        Self {
            focus: cx.focus_handle(),
            finder: None,
            drawn_row: 0,
            // One more: the room behind the text.
            list: ListState::new(1, ListAlignment::Top, px(OVERDRAW)),
            document: Arc::default(),
            base: None,
            size: 15.,
            reading: Task::ready(()),
            is_read: false,
            heights: Vec::new(),
            pictures: HashMap::new(),
            frame: 0,
            place: (0, px(0.)),
            view: Size::default(),
            quiet: true,
            wanted: None,
            target: None,
            is_second_try: false,
            part: None,
            asked: None,
            is_behind: false,
            source_lines: 0,
            pressed: None,
        }
    }

    /// Shows this text soon. `base` is the folder that relative links and pictures start from.
    pub fn set_text(&mut self, text: Rope, base: Option<PathBuf>, cx: &mut Context<Self>) {
        let old = self.document.clone();
        self.is_behind = true;
        let source_lines = text.len_lines(LineType::LF);
        // The first text has nobody typing in it.
        let delay = if old.rows.is_empty() { Duration::ZERO } else { DELAY };
        self.reading = cx.spawn(async move |view, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            let read = cx.background_executor().spawn(async move { read(&text, &old) }).await;
            view.update(cx, |view, cx| {
                view.base = base;
                view.is_read = true;
                view.is_behind = false;
                view.source_lines = source_lines;
                if let Some((document, change)) = read {
                    view.show(document, change);
                    view.search(false, cx);
                }
                if let Some((line, caret)) = view.asked.take() {
                    view.write_at(line, caret, cx);
                }
                cx.notify();
            })
            .ok();
        });
    }

    fn show(&mut self, document: Document, change: Change) {
        let old_place = self.list.logical_scroll_top();
        let Change {
            start,
            old_end,
            new_end,
        } = change;
        self.list.splice(start..old_end, new_end - start);
        // The list goes to the start of what changed, but the user looks at the row they write.
        if (start..old_end).contains(&old_place.item_ix) {
            let place = ListOffset {
                item_ix: old_place.item_ix.min(new_end.max(1) - 1),
                offset_in_item: old_place.offset_in_item,
            };
            self.list.scroll_to(place);
        }
        let changed = std::iter::repeat_n(0., new_end - start);
        self.heights.splice(start..old_end, changed);
        let _ = self.list.clone().with_uniform_item_height(px(self.size * USUAL_HEIGHT));
        self.document = Arc::new(document);
        self.quiet = true;
        // Unless it was asked for while this text was read.
        self.wanted = self.target;
    }

    /// Asks for the block that this line is in, as a click on it does.
    pub fn write_at(&mut self, line: usize, caret: Caret, cx: &mut Context<Self>) {
        if self.is_behind {
            self.asked = Some((line, caret));
            return;
        }
        let is_behind = self.document.lines.last().is_none_or(|last| line >= *last);
        let row = match self.document.row_at(line as f32) {
            Some((row, _)) if !is_behind => row,
            _ => self.document.rows.len(),
        };
        self.write_in(row, caret, cx);
    }

    pub(crate) fn write_in(&mut self, row: usize, caret: Caret, cx: &mut Context<Self>) {
        // Nobody sees what is behind.
        if self.document.rows.get(row).is_some_and(|row| row.leaf == Leaf::Cut) {
            return;
        }
        let lines = self.document.block(row);
        cx.emit(PreviewEvent::Write { lines, caret });
    }

    /// This view stands in place of these lines until [`Self::end_part`]. The text must not change meanwhile.
    pub fn show_part(&mut self, lines: Range<usize>, view: AnyView, cx: &mut Context<Self>) {
        self.part = Some(Part { lines, view });
        self.part_changed(cx);
        let row = self.part_rows().start;
        self.list.scroll_to_reveal_item(row);
    }

    /// Another height, or it came or went.
    pub fn part_changed(&mut self, cx: &mut Context<Self>) {
        let place = self.list.logical_scroll_top();
        let rows = self.part_rows();
        self.list.splice(rows.clone(), rows.len());
        self.list.scroll_to(place);
        if let Some(heights) = self.heights.get_mut(rows.start..rows.end.min(self.document.rows.len())) {
            heights.fill(0.);
        }
        self.quiet = true;
        cx.notify();
    }

    pub fn end_part(&mut self, cx: &mut Context<Self>) {
        if self.part.is_some() {
            self.part_changed(cx);
            self.part = None;
        }
    }

    /// Of the text that is shown.
    pub fn line_count(&self) -> usize {
        self.source_lines
    }

    pub(crate) fn part(&self) -> Option<&Part> {
        self.part.as_ref()
    }

    pub(crate) fn part_rows(&self) -> Range<usize> {
        self.part
            .as_ref()
            .map_or(0..0, |part| self.document.rows_of(&part.lines))
    }

    /// Puts this line of the source at the top, without an event.
    pub fn scroll_to_line(&mut self, line: f32, cx: &mut Context<Self>) {
        self.quiet = true;
        self.wanted = Some(line);
        self.target = None;
        if !self.go_to(line) {
            self.target = Some(line);
        }
        cx.notify();
    }

    /// False when the row has to be laid out first.
    fn go_to(&mut self, line: f32) -> bool {
        let Some((row, within)) = self.document.row_at(line) else {
            // Before the text is read.
            return self.is_read;
        };
        let height = self.heights.get(row).copied().unwrap_or(0.);
        self.list.scroll_to(ListOffset {
            item_ix: row,
            offset_in_item: px(height * within),
        });
        height > 0. || within == 0.
    }

    /// In pixels, 15 at first.
    pub fn set_text_size(&mut self, size: f32, cx: &mut Context<Self>) {
        let size = size.clamp(6., 72.);
        if size != self.size {
            self.size = size;
            self.measure_again();
            cx.notify();
        }
    }

    fn measure_again(&mut self) {
        self.list.remeasure();
        self.heights.fill(0.);
        self.quiet = true;
        self.target = self.target.or(self.wanted);
    }

    pub(crate) fn document(&self) -> &Arc<Document> {
        &self.document
    }

    pub(crate) fn base(&self) -> Option<&Path> {
        self.base.as_deref()
    }

    pub(crate) fn text_size(&self) -> f32 {
        self.size
    }

    /// A link was clicked.
    pub(crate) fn follow(&mut self, link: &str, cx: &mut Context<Self>) {
        match Address::new(link, self.base()) {
            Address::Web(address) => cx.emit(PreviewEvent::Open(address)),
            Address::File(path) => {
                cx.emit(PreviewEvent::Open(path.to_string_lossy().into_owned()));
            }
            Address::Anchor(name) => {
                let anchors = &self.document.anchors;
                let row = anchors.get(&name).or_else(|| anchors.get(&name.to_lowercase()));
                if let Some(row) = row {
                    self.list.scroll_to(ListOffset {
                        item_ix: *row,
                        offset_in_item: px(0.),
                    });
                    cx.notify();
                }
            }
            Address::Refused => {}
        }
    }

    /// A picture that is visible now. Reads it when it is seen for the first time.
    pub(crate) fn see(&mut self, path: PathBuf, cx: &mut Context<Self>) -> Seen {
        if let Some(kept) = self.pictures.get_mut(&path) {
            kept.frame = self.frame;
            return match &kept.loaded {
                None => Seen::Loading,
                Some(None) => Seen::Missing,
                Some(Some(loaded)) => Seen::Loaded(loaded.clone()),
            };
        }
        self.pictures.insert(
            path.clone(),
            Kept {
                loaded: None,
                frame: self.frame,
            },
        );
        let svg = cx.svg_renderer();
        cx.spawn(async move |view, cx| {
            let from = path.clone();
            let loaded = cx
                .background_executor()
                .spawn(async move {
                    catch_unwind(AssertUnwindSafe(|| pictures::load(&from, svg)))
                        .ok()
                        .flatten()
                })
                .await;
            view.update(cx, |view, cx| {
                if let Some(kept) = view.pictures.get_mut(&path) {
                    kept.loaded = Some(loaded);
                }
                view.forget_pictures(cx);
                view.measure_again();
                cx.notify();
            })
            .ok();
        })
        .detach();
        Seen::Loading
    }

    /// The ones that are not visible, when there are too many.
    fn forget_pictures(&mut self, cx: &mut Context<Self>) {
        let size = |kept: &Kept| match &kept.loaded {
            Some(Some(loaded)) => loaded.bytes,
            _ => 0,
        };
        if self.pictures.values().map(size).sum::<usize>() <= MOST_PICTURES {
            return;
        }
        let frame = self.frame;
        for (_, kept) in self.pictures.extract_if(|_, kept| kept.frame < frame && size(kept) > 0) {
            if let Some(Some(loaded)) = kept.loaded {
                cx.drop_image(loaded.image, None);
            }
        }
    }

    /// The line of the source at the top.
    pub(crate) fn line(&self) -> Option<f32> {
        let place = self.list.logical_scroll_top();
        let height = self.heights.get(place.item_ix).copied()?;
        let within = if height > 0. {
            f32::from(place.offset_in_item) / height
        } else {
            0.
        };
        Some(self.document.line_at(place.item_ix, within))
    }

    /// The rows have their places now.
    fn after_layout(&mut self, cx: &mut Context<Self>) {
        let view = self.list.viewport_bounds();
        if view.size.width != self.view.width {
            self.heights.fill(0.);
            self.target = self.target.or(self.wanted);
        }
        if view.size != self.view {
            self.view = view.size;
            self.quiet = true;
        }
        let top = self.list.logical_scroll_top();
        for row in top.item_ix..self.document.rows.len() {
            let Some(bounds) = self.list.bounds_for_item(row) else {
                break;
            };
            self.heights[row] = bounds.size.height.into();
            if bounds.top() > view.bottom() {
                break;
            }
        }
        if let Some(line) = self.target
            && self.is_read
        {
            let is_second = std::mem::replace(&mut self.is_second_try, true);
            let is_there = self.go_to(line);
            // Else its row has a height in the next frame.
            if is_there || is_second {
                self.target = None;
                self.is_second_try = false;
            }
            self.quiet = true;
            self.draw_again(cx);
            return;
        }
        let place = (top.item_ix, top.offset_in_item);
        let is_quiet = std::mem::take(&mut self.quiet);
        if place != self.place {
            self.place = place;
            if !is_quiet {
                self.wanted = None;
                if let Some(line) = self.line() {
                    cx.emit(PreviewEvent::Scrolled(line));
                }
            }
        }
    }

    /// Once this frame is drawn.
    fn draw_again(&self, cx: &mut Context<Self>) {
        let view = cx.entity().downgrade();
        cx.defer(move |cx| {
            view.update(cx, |_, cx| cx.notify()).ok();
        });
    }

    /// `name`: of the file, below each page.
    pub fn print(&self, name: String, cx: &App) -> Printable {
        if self.document.rows.is_empty() {
            return Err(print::nothing());
        }
        Ok(Box::new(MarkdownPages::new(
            self.document.clone(),
            self.base().map(PathBuf::from),
            name,
            cx.text_system().clone(),
            cx.svg_renderer(),
        )))
    }

    /// What the search says. `None`: it is not open.
    pub fn find_outcome(&self, cx: &App) -> Option<ui_kit::find::Outcome> {
        Some(self.find_card()?.read(cx).outcome())
    }

    pub fn show_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_finder(window, cx);
    }

    /// What was found in one text of the row that is being laid out.
    pub(crate) fn marks(&self, part: usize) -> Vec<(Range<usize>, Hsla)> {
        let Some(finder) = &self.finder else { return Vec::new() };
        let row = self.drawn_row;
        let found = finder.within(|one| one.row < row, |one| one.row == row);
        found
            .filter(|(one, _)| one.part == part)
            .map(|(one, is_current)| {
                let colour = if is_current {
                    theme::found_current()
                } else {
                    theme::found()
                };
                (one.range.clone(), colour.into())
            })
            .collect()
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
        let line = px(self.size * 3.);
        let page = self.view.height * 0.9;
        match key.key.as_str() {
            "down" => self.list.scroll_by(line),
            "up" => self.list.scroll_by(-line),
            "pageup" => self.list.scroll_by(-page),
            "pagedown" => self.list.scroll_by(page),
            "space" if key.modifiers.shift => self.list.scroll_by(-page),
            "space" => self.list.scroll_by(page),
            "home" => self.list.scroll_to(ListOffset {
                item_ix: 0,
                offset_in_item: px(0.),
            }),
            "end" => self.list.scroll_to_end(),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

#[cfg(test)]
impl Preview {
    pub(crate) fn list_place(&self) -> (usize, f32) {
        let place = self.list.logical_scroll_top();
        (place.item_ix, place.offset_in_item.into())
    }

    pub(crate) fn row_bounds(&self, row: usize) -> Option<Bounds<Pixels>> {
        self.list.bounds_for_item(row)
    }

    /// And whether there is something to show.
    pub(crate) fn picture_paths(&self) -> Vec<(PathBuf, bool)> {
        let shown = |kept: &Kept| matches!(kept.loaded, Some(Some(_)));
        self.pictures
            .iter()
            .map(|(path, kept)| (path.clone(), shown(kept)))
            .collect()
    }

    /// Rows that were laid out.
    pub(crate) fn measured(&self) -> usize {
        self.heights.iter().filter(|height| **height > 0.).count()
    }
}

/// `None` when the parser failed: then the old text stays.
fn read(text: &Rope, old: &Document) -> Option<(Document, Change)> {
    let mut document = catch_unwind(|| parse(&text.to_string()))
        .inspect_err(|_| log::warn!("the preview could not read this text"))
        .ok()?;
    let change = document.change_from(old);
    // The same code keeps its colours.
    let ends = document.rows.len() - change.new_end;
    let (starts, rest) = document.rows.split_at_mut(change.start);
    let changed = change.new_end - change.start;
    let (changed, after) = rest.split_at_mut(changed);
    let same_before = starts.iter_mut().zip(&old.rows);
    let same_after = after.iter_mut().zip(&old.rows[old.rows.len() - ends..]);
    for (new, old) in same_before.chain(same_after) {
        if let (Leaf::Code { code: new, .. }, Leaf::Code { code: old, .. }) = (&mut new.leaf, &old.leaf) {
            new.clone_from(old);
        }
    }
    if !old.rows.is_empty() {
        let start = Instant::now();
        for row in changed {
            if let Leaf::Code { code, .. } = &row.leaf
                && start.elapsed() < COLOUR_TIME
                && code.needs_colours()
            {
                code.colour();
            }
        }
    }
    Some((document, change))
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.frame += 1;
        let page = div()
            .key_context("Preview")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(theme::ground())
            .text_color(theme::text())
            .font_family(fonts::text());
        if self.document.rows.is_empty() && self.part.is_none() {
            return page.children(self.is_read.then(|| {
                div()
                    .id("empty")
                    .size_full()
                    .cursor_text()
                    .on_click(cx.listener(|view, _, _, cx| view.write_in(0, Caret::Start, cx)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(self.size))
                    .text_color(theme::faint_text())
                    .child(tr("Cliquez pour écrire", "Click to write"))
            }));
        }
        let after_layout = {
            let view = cx.entity();
            canvas(
                move |_, _, cx| {
                    view.update(cx, |view, cx| view.after_layout(cx));
                },
                |_, (), _, _| (),
            )
            .absolute()
            .size_0()
        };
        let place = self.list.clone();
        let held = self.list.clone();
        page.child(list(self.list.clone(), cx.processor(Self::row)).size_full())
            .child(after_layout)
            .child(scroll_bar(
                "preview-bar",
                Axis::Vertical,
                move |_| Scrolled {
                    view: place.viewport_bounds().size.height.into(),
                    hidden: place.max_offset_for_scrollbar().y.into(),
                    above: (-place.scroll_px_offset_for_scrollbar().y).into(),
                },
                move |hold, _, _| match hold {
                    Hold::Start => held.scrollbar_drag_started(),
                    Hold::To(above) => held.set_offset_from_scrollbar(point(px(0.), px(-above as f32))),
                    Hold::End => held.scrollbar_drag_ended(),
                },
                window,
                cx,
            ))
            .children(self.find_card())
    }
}

/// Words in one of the texts of a row.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    row: usize,
    /// Which of its texts, as they are drawn.
    part: usize,
    range: Range<usize>,
}

/// The texts of a row, with the numbers they are drawn with.
fn texts_of(leaf: &Leaf) -> Vec<(usize, Cow<'_, str>)> {
    match leaf {
        Leaf::Text(pieces) | Leaf::Heading { pieces, .. } => {
            let words = pieces.iter().enumerate().filter_map(|(index, piece)| match piece {
                Piece::Words(words) => Some((index, Cow::from(&words.text))),
                Piece::Picture(_) => None,
            });
            words.collect()
        }
        Leaf::Code { code, lines } => vec![(0, code.lines[lines.clone()].join("\n").into())],
        Leaf::Cells { cells, .. } => {
            let cells = cells.iter().enumerate();
            cells.map(|(index, words)| (index, Cow::from(&words.text))).collect()
        }
        Leaf::FrontMatter(text) => vec![(0, Cow::from(&**text))],
        Leaf::AlertTitle(_) | Leaf::Rule | Leaf::Cut => Vec::new(),
    }
}

impl Finds for Preview {
    type Place = Found;

    fn finder(&self) -> Option<&Finder<Found>> {
        self.finder.as_ref()
    }

    fn finder_mut(&mut self) -> &mut Option<Finder<Found>> {
        &mut self.finder
    }

    fn look(&self) -> Option<Look<Found>> {
        let document = self.document.clone();
        Some(Box::new(move |search| {
            let rows = document.rows.iter().enumerate();
            let found = rows.flat_map(|(row, one)| {
                let texts = texts_of(&one.leaf).into_iter();
                texts.flat_map(move |(part, text)| {
                    let found = search.within(&text).map(|range| Found { row, part, range });
                    found.collect::<Vec<_>>()
                })
            });
            found.take(MOST).collect()
        }))
    }

    fn nearest(&self, found: &[Found]) -> usize {
        let first = self.list.logical_scroll_top().item_ix;
        let nearest = found.partition_point(|one| one.row < first);
        if nearest == found.len() { 0 } else { nearest }
    }

    fn go_to_found(&mut self, found: &Found, _: &mut Context<Self>) {
        self.list.scroll_to_reveal_item(found.row);
    }
}
