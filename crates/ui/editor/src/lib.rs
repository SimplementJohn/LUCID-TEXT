//! The view of a text: gutter, carets, colours, search bar. The text itself lives in `buffer`.

mod bar;
mod colours;
mod draw;
mod ink;
mod input;
mod keys;
mod layout;
#[cfg(test)]
mod tests;
mod view;

use std::{ops::Range, time::Duration};

pub use buffer::Rope;
use buffer::{Buffer, Indent, LF, Selection, Selections, motion};
use gpui_kit::*;
use syntax::Language;
use ui_kit::theme;

pub use crate::keys::{Copy, Cut, Find, GotoLine, Paste, Redo, Replace, SelectAll, Undo, init};
use crate::{
    bar::SearchBar,
    colours::Colours,
    draw::{Metrics, Shaped},
    ink::Ink,
    layout::Layouts,
    view::{Held, Scroll, View},
};

/// Of the text, in pixels.
const SIZES: (f32, f32) = (6., 60.);
const DEFAULT_SIZE: f32 = 14.;
/// Each half of a blink of the caret.
const BLINK: Duration = Duration::from_millis(600);

/// What the program has to know. The views do not know each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorEvent {
    /// The text.
    Changed,
    /// The caret or the selections.
    Moved,
    /// Another line is the first visible one, by a key or the mouse.
    Scrolled,
    /// Of a bare one: it wants another height.
    Resized,
    /// Of a bare one: the caret goes on above it (false) or below it (true).
    Past(bool),
}

/// Two brackets that belong together.
type Pair = Option<(usize, usize)>;

/// A text that is edited.
pub struct Editor {
    buffer: Buffer,
    indent: Indent,
    focus: FocusHandle,
    text_size: f32,
    wraps: bool,
    has_ink: bool,
    /// A part of a page: only the text, as high as it is.
    is_bare: bool,
    bare_rows: usize,

    layouts: Layouts,
    shaped: Shaped,
    colours: Colours,
    ink: Ink,
    /// Of the last frame.
    view: Option<View>,
    preparation: Duration,

    scroll: Scroll,
    /// Of the line at the top.
    top_rows: usize,
    /// The whole text is visible.
    fits: bool,
    /// The next frame brings the main caret into view.
    reveals: bool,
    /// The first visible line that the program knows of.
    told_line: usize,
    /// The widest row seen so far, in cells.
    widest: f64,

    held: Option<Held>,
    over_bar: bool,
    /// Scrolls while the mouse selects outside of the view.
    outside: Option<Task<()>>,
    /// Written by an input method, not typed yet.
    composed: String,

    /// The caret shows: not the dark half of a blink.
    lit: bool,
    blink: Option<Task<()>>,
    /// Where the caret was drawn last.
    caret_at: usize,
    /// For which version and caret they were looked for.
    brackets: Option<((u64, usize), Pair)>,

    bar: Option<SearchBar>,
}

impl EventEmitter<EditorEvent> for Editor {}

impl Focusable for Editor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Editor {
    /// The text counts as saved.
    pub fn new(text: Rope, _: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            indent: Indent::of(&text),
            buffer: Buffer::new(text),
            focus: cx.focus_handle(),
            text_size: DEFAULT_SIZE,
            wraps: false,
            has_ink: true,
            is_bare: false,
            bare_rows: 1,
            layouts: Layouts::default(),
            shaped: Shaped::default(),
            colours: Colours::new(Language::plain()),
            ink: Ink::default(),
            view: None,
            preparation: Duration::ZERO,
            scroll: Scroll::default(),
            top_rows: 1,
            fits: false,
            reveals: false,
            told_line: 0,
            widest: 0.,
            held: None,
            over_bar: false,
            outside: None,
            composed: String::new(),
            lit: true,
            blink: None,
            caret_at: 0,
            brackets: None,
            bar: None,
        }
    }

    /// Costs nothing: ropes share their text.
    pub fn text(&self) -> Rope {
        self.buffer.text().clone()
    }

    /// Another one for each text. Undo gives the older one back.
    pub fn version(&self) -> u64 {
        self.buffer.version()
    }

    pub fn is_modified(&self) -> bool {
        self.buffer.is_modified()
    }

    /// The version that was written, which may be older than the text by now.
    pub fn mark_saved(&mut self, version: u64, cx: &mut Context<Self>) {
        self.buffer.mark_saved(version);
        cx.notify();
    }

    /// For a text that was kept but never saved.
    pub fn mark_modified(&mut self, cx: &mut Context<Self>) {
        self.buffer.mark_modified();
        cx.notify();
    }

    /// The file changed on disk. One step of undo; the caret stays near its place; the new text counts as saved.
    pub fn replace_all_text(&mut self, text: Rope, cx: &mut Context<Self>) {
        self.widest = 0.;
        self.indent = Indent::of(&text);
        self.ink.at_once();
        self.edit(false, cx, |buffer| {
            buffer.replace_text(text);
            buffer.mark_saved(buffer.version());
        });
    }

    pub fn set_language(&mut self, language: Language, cx: &mut Context<Self>) {
        if self.colours.language() != language {
            self.colours = Colours::new(language);
            cx.notify();
        }
    }

    pub fn language(&self) -> Language {
        self.colours.language()
    }

    /// Whether lines go on below when they are too long.
    pub fn set_wrap(&mut self, wraps: bool, cx: &mut Context<Self>) {
        self.wraps = wraps;
        self.ink.at_once();
        cx.notify();
    }

    /// In pixels.
    pub fn set_text_size(&mut self, size: f32, cx: &mut Context<Self>) {
        self.text_size = if size.is_finite() {
            size.clamp(SIZES.0, SIZES.1)
        } else {
            DEFAULT_SIZE
        };
        cx.notify();
    }

    /// Whether typed letters appear softly. The system may forbid it anyway.
    pub fn set_ink(&mut self, has_ink: bool, cx: &mut Context<Self>) {
        self.has_ink = has_ink;
        cx.notify();
    }

    /// Without line numbers, scroll bars and search, and as high as its text.
    pub fn set_bare(&mut self, cx: &mut Context<Self>) {
        self.is_bare = true;
        self.bare_rows = self.buffer.text().len_lines(LF);
        self.set_wrap(true, cx);
    }

    /// A part of the text was written in another view. One step of undo for all of it, until [`Self::end_part`].
    pub fn replace_part(&mut self, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        self.edit(false, cx, |buffer| buffer.replace_range(range, text));
    }

    pub fn end_part(&mut self) {
        self.buffer.end_run();
    }

    /// Line and column from 0, the column in characters.
    pub fn caret(&self) -> (usize, usize) {
        let (text, head) = (self.buffer.text(), self.caret_offset());
        let at = self.buffer.position(head);
        (at.line, buffer::characters(text, head - at.column..head))
    }

    /// In bytes.
    pub fn caret_offset(&self) -> usize {
        self.buffer.selections().main().head
    }

    pub fn set_caret_offset(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.ink.at_once();
        self.set_selections(Selections::one(Selection::caret(offset)), true, cx);
    }

    /// How many selections there are, and the characters in them.
    pub fn selected(&self) -> (usize, usize) {
        (self.buffer.selections().all().len(), self.buffer.selected_characters())
    }

    /// The first visible line, with the part of it that is above.
    pub fn top_line(&self) -> f32 {
        (self.scroll.line as f64 + self.part_of_line()) as f32
    }

    /// Emits nothing.
    pub fn set_top_line(&mut self, line: f32, cx: &mut Context<Self>) {
        let line = f64::from(line.max(0.));
        let text = self.buffer.text();
        // Saturates.
        self.scroll.line = (line as usize).min(text.len_lines(LF) - 1);
        let rows = match self.layouts.wrap() {
            Some(_) => self.layouts.line(text, self.scroll.line).rows(),
            None => 1,
        };
        self.scroll.row = line.fract() * rows as f64;
        self.keep_in_text();
        self.told_line = self.scroll.line;
        self.reveals = false;
        cx.notify();
    }

    /// How long the work before the drawing of the last frame took, for measurements.
    pub fn preparation(&self) -> Duration {
        self.preparation
    }

    // For the other parts of this crate.

    /// Every change of the text goes through here. `typed`: letters come and go softly.
    fn edit(&mut self, typed: bool, cx: &mut Context<Self>, change: impl FnOnce(&mut Buffer)) {
        let (version, selections) = (self.buffer.version(), self.buffer.selections().clone());
        change(&mut self.buffer);
        if typed {
            self.ink.key();
        } else {
            self.ink.at_once();
        }
        let changes = self.buffer.take_changes();
        self.colours.changed(&changes);
        self.reveals = true;
        self.stay_lit();
        if self.buffer.version() != version {
            self.text_changed(&changes, cx);
            cx.emit(EditorEvent::Changed);
        }
        if *self.buffer.selections() != selections {
            cx.emit(EditorEvent::Moved);
        }
        cx.notify();
    }

    fn set_selections(&mut self, selections: Selections, reveals: bool, cx: &mut Context<Self>) {
        let old = self.buffer.selections().clone();
        self.buffer.select(selections);
        self.reveals |= reveals;
        self.stay_lit();
        if *self.buffer.selections() != old {
            cx.emit(EditorEvent::Moved);
        }
        cx.notify();
    }

    /// Whole again, until the next drawing makes it blink from the start.
    fn stay_lit(&mut self) {
        self.lit = true;
        self.blink = None;
    }

    /// Before each drawing. `waits`: the keyboard is here.
    fn follow_blink(&mut self, waits: bool, at: usize, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.caret_at, at) != at || !waits {
            self.stay_lit();
        }
        if waits && self.blink.is_none() && win::window::caret_blinks() {
            self.blink = Some(cx.spawn(async move |editor, cx| {
                loop {
                    cx.background_executor().timer(BLINK).await;
                    let toggled = editor.update(cx, |editor, cx| {
                        editor.lit = !editor.lit;
                        cx.notify();
                    });
                    if toggled.is_err() {
                        break;
                    }
                }
            }));
        }
    }

    fn brackets(&mut self) -> Pair {
        let main = self.buffer.selections().main();
        if !main.is_empty() {
            return None;
        }
        let key = (self.buffer.version(), main.head);
        match self.brackets {
            Some((known, brackets)) if known == key => brackets,
            _ => {
                let brackets = motion::brackets(self.buffer.text(), main.head);
                self.brackets = Some((key, brackets));
                brackets
            }
        }
    }

    /// The text and its scroll bars, over the whole room there is.
    fn canvas(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (view, prepared) = (cx.entity(), cx.entity());
        let focus = self.focus.clone();
        canvas(
            move |bounds, window, cx| {
                let frame = prepared.update(cx, |editor, cx| editor.prepare(bounds, window, cx));
                (frame, window.insert_hitbox(bounds, HitboxBehavior::Normal))
            },
            move |bounds, (frame, hitbox), window, cx| {
                let is_bar = view.read(cx).over_bar;
                let style = if is_bar { CursorStyle::Arrow } else { CursorStyle::IBeam };
                window.set_cursor_style(style, &hitbox);
                let height = frame.metrics.map_or(px(16.), |metrics| metrics.cell.height);
                let caret = Bounds::new(frame.main, size(draw::CARET, height));
                window.handle_input(&focus, ElementInputHandler::new(caret, view.clone()), cx);
                window.with_content_mask(Some(ContentMask { bounds }), |window| frame.paint(window, cx));

                let area = hitbox.id;
                let (down, moved, up, wheel) = (view.clone(), view.clone(), view.clone(), view);
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble && area.is_hovered(window) {
                        down.update(cx, |editor, cx| editor.mouse_down(event, window, cx));
                    }
                });
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        moved.update(cx, |editor, cx| editor.mouse_moved(event, cx));
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                        up.update(cx, |editor, cx| editor.mouse_up(cx));
                    }
                });
                window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                    let scrolls = !wheel.read(cx).is_bare;
                    if scrolls && phase == DispatchPhase::Bubble && area.should_handle_scroll(window) {
                        wheel.update(cx, |editor, cx| editor.wheel(event, cx));
                    }
                });
            },
        )
        .absolute()
        .size_full()
    }
}

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let text = div().track_focus(&self.focus).relative().flex_1().min_h_0().w_full();
        let text = keys::on_actions(text, cx).child(self.canvas(cx));
        if self.is_bare {
            // A little more, or rounding could hide a row.
            let height = Metrics::new(self.text_size, window).cell.height * self.bare_rows as f32 + px(2.);
            return div().w_full().h(height).flex().flex_col().child(text);
        }
        let whole = div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(theme::ground());
        keys::on_bar_actions(whole, cx)
            .child(text)
            .children(self.bar(window, cx))
    }
}
