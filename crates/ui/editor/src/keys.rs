//! The keys of the editor, and what they do.

use buffer::{LF, Selection, Selections, motion};
use gpui_kit::*;

use crate::{Editor, EditorEvent, layout::Place};

/// Where the text has the keyboard.
pub const CONTEXT: &str = "Editor";
/// The search bar.
pub const BAR: &str = "EditorBar";
/// Beside the text in the clipboard: whole lines, copied without a selection.
const LINES: &str = "lucid-text:lines";

gpui_kit::actions!(
    editor,
    [
        Undo,
        Redo,
        Cut,
        Copy,
        Paste,
        SelectAll,
        /// Opens the search bar.
        Find,
        /// Opens the search bar with the row to replace.
        Replace,
        GotoLine,
        FindNext,
        FindPrevious,
        ReplaceOne,
        ReplaceAll,
        CloseBar,
        NewLine,
        Tab,
        Outdent,
        /// The word at the caret, then the next one like it.
        SelectNext,
        SelectLine,
        MoveLinesUp,
        MoveLinesDown,
        DuplicateLine,
        DeleteLine,
        CaretAbove,
        CaretBelow,
        OneCaret,
        ScrollUp,
        ScrollDown,
    ]
);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    Left,
    Right,
    WordLeft,
    WordRight,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    /// The start of the line, then of the one before.
    LineUp,
    /// The start of the next line.
    LineDown,
    Start,
    Finish,
}

/// Moves every caret.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = editor, no_json)]
pub struct Move {
    way: Way,
    extend: bool,
}

/// Erases the selections, or up to there.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = editor, no_json)]
pub struct Erase(Way);

/// Binds the keys of the editor and of its search bar. Once, after `gpui_kit::init`.
pub fn init(cx: &mut App) {
    // The key, with Shift, and where it goes.
    let ways = [
        ("left", "shift-left", Way::Left),
        ("right", "shift-right", Way::Right),
        ("ctrl-left", "ctrl-shift-left", Way::WordLeft),
        ("ctrl-right", "ctrl-shift-right", Way::WordRight),
        ("up", "shift-up", Way::Up),
        ("down", "shift-down", Way::Down),
        ("pageup", "shift-pageup", Way::PageUp),
        ("pagedown", "shift-pagedown", Way::PageDown),
        ("home", "shift-home", Way::Home),
        ("end", "shift-end", Way::End),
        ("ctrl-home", "ctrl-shift-home", Way::Start),
        ("ctrl-end", "ctrl-shift-end", Way::Finish),
    ];
    for (key, with_shift, way) in ways {
        cx.bind_keys([
            KeyBinding::new(key, Move { way, extend: false }, Some(CONTEXT)),
            KeyBinding::new(with_shift, Move { way, extend: true }, Some(CONTEXT)),
        ]);
    }
    let text = Some(CONTEXT);
    cx.bind_keys([
        // Without Shift, these scroll.
        KeyBinding::new(
            "ctrl-shift-up",
            Move {
                way: Way::LineUp,
                extend: true,
            },
            text,
        ),
        KeyBinding::new(
            "ctrl-shift-down",
            Move {
                way: Way::LineDown,
                extend: true,
            },
            text,
        ),
        KeyBinding::new("backspace", Erase(Way::Left), text),
        KeyBinding::new("shift-backspace", Erase(Way::Left), text),
        KeyBinding::new("delete", Erase(Way::Right), text),
        KeyBinding::new("ctrl-backspace", Erase(Way::WordLeft), text),
        KeyBinding::new("ctrl-delete", Erase(Way::WordRight), text),
        KeyBinding::new("enter", NewLine, text),
        KeyBinding::new("shift-enter", NewLine, text),
        KeyBinding::new("tab", Tab, text),
        KeyBinding::new("shift-tab", Outdent, text),
        KeyBinding::new("ctrl-z", Undo, text),
        KeyBinding::new("ctrl-y", Redo, text),
        KeyBinding::new("ctrl-shift-z", Redo, text),
        KeyBinding::new("ctrl-x", Cut, text),
        KeyBinding::new("shift-delete", Cut, text),
        KeyBinding::new("ctrl-c", Copy, text),
        KeyBinding::new("ctrl-insert", Copy, text),
        KeyBinding::new("ctrl-v", Paste, text),
        KeyBinding::new("shift-insert", Paste, text),
        KeyBinding::new("ctrl-a", SelectAll, text),
        KeyBinding::new("ctrl-d", SelectNext, text),
        KeyBinding::new("ctrl-l", SelectLine, text),
        KeyBinding::new("ctrl-alt-up", CaretAbove, text),
        KeyBinding::new("ctrl-alt-down", CaretBelow, text),
        KeyBinding::new("alt-up", MoveLinesUp, text),
        KeyBinding::new("alt-down", MoveLinesDown, text),
        KeyBinding::new("ctrl-shift-d", DuplicateLine, text),
        KeyBinding::new("ctrl-shift-k", DeleteLine, text),
        KeyBinding::new("ctrl-up", ScrollUp, text),
        KeyBinding::new("ctrl-down", ScrollDown, text),
        KeyBinding::new("escape", OneCaret, text),
    ]);
    // The fields of the bar have keys of their own, which would go first.
    let fields = format!("{BAR} > Input");
    for context in [CONTEXT, &fields, BAR] {
        cx.bind_keys([
            KeyBinding::new("ctrl-f", Find, Some(context)),
            KeyBinding::new("ctrl-h", Replace, Some(context)),
            KeyBinding::new("ctrl-g", GotoLine, Some(context)),
            KeyBinding::new("f3", FindNext, Some(context)),
            KeyBinding::new("shift-f3", FindPrevious, Some(context)),
        ]);
    }
    for context in [&fields, BAR] {
        cx.bind_keys([
            KeyBinding::new("escape", CloseBar, Some(context)),
            KeyBinding::new("ctrl-alt-enter", ReplaceAll, Some(context)),
        ]);
    }
}

/// While the text has the keyboard.
pub fn on_actions(text: Div, cx: &mut Context<Editor>) -> Div {
    text.key_context(CONTEXT)
        .on_action(cx.listener(|editor, action: &Move, _, cx| editor.go(action.way, action.extend, cx)))
        .on_action(cx.listener(|editor, action: &Erase, _, cx| editor.erase(action.0, cx)))
        .on_action(cx.listener(|editor, _: &NewLine, _, cx| editor.edit(true, cx, |buffer| buffer.new_line())))
        .on_action(cx.listener(|editor, _: &Tab, _, cx| {
            let indent = editor.indent;
            editor.edit(true, cx, |buffer| buffer.tab(indent));
        }))
        .on_action(cx.listener(|editor, _: &Outdent, _, cx| {
            let indent = editor.indent;
            editor.edit(true, cx, |buffer| buffer.outdent(indent));
        }))
        .on_action(cx.listener(|editor, _: &Undo, window, cx| editor.undo(window, cx)))
        .on_action(cx.listener(|editor, _: &Redo, window, cx| editor.redo(window, cx)))
        .on_action(cx.listener(|editor, _: &Cut, window, cx| editor.cut(window, cx)))
        .on_action(cx.listener(|editor, _: &Copy, window, cx| editor.copy(window, cx)))
        .on_action(cx.listener(|editor, _: &Paste, window, cx| editor.paste(window, cx)))
        .on_action(cx.listener(|editor, _: &SelectAll, window, cx| editor.select_all(window, cx)))
        .on_action(cx.listener(|editor, _: &SelectNext, _, cx| editor.edit(false, cx, |buffer| buffer.select_next())))
        .on_action(cx.listener(|editor, _: &SelectLine, _, cx| editor.edit(false, cx, |buffer| buffer.select_lines())))
        .on_action(
            cx.listener(|editor, _: &MoveLinesUp, _, cx| editor.edit(false, cx, |buffer| buffer.move_lines(true))),
        )
        .on_action(
            cx.listener(|editor, _: &MoveLinesDown, _, cx| editor.edit(false, cx, |buffer| buffer.move_lines(false))),
        )
        .on_action(cx.listener(|editor, _: &DuplicateLine, _, cx| editor.edit(false, cx, |buffer| buffer.duplicate())))
        .on_action(cx.listener(|editor, _: &DeleteLine, _, cx| editor.edit(false, cx, |buffer| buffer.delete_lines())))
        .on_action(cx.listener(|editor, _: &CaretAbove, _, cx| editor.add_carets(-1, cx)))
        .on_action(cx.listener(|editor, _: &CaretBelow, _, cx| editor.add_carets(1, cx)))
        .on_action(cx.listener(|editor, _: &OneCaret, window, cx| editor.one_caret(window, cx)))
        .on_action(cx.listener(|editor, _: &ScrollUp, _, cx| {
            editor.scroll_rows(-1.);
            cx.notify();
        }))
        .on_action(cx.listener(|editor, _: &ScrollDown, _, cx| {
            editor.scroll_rows(1.);
            cx.notify();
        }))
}

/// From the text and from the bar.
pub fn on_bar_actions(whole: Div, cx: &mut Context<Editor>) -> Div {
    whole
        .on_action(cx.listener(|editor, _: &Find, window, cx| editor.show_find(false, window, cx)))
        .on_action(cx.listener(|editor, _: &Replace, window, cx| editor.show_find(true, window, cx)))
        .on_action(cx.listener(|editor, _: &GotoLine, window, cx| editor.show_goto(window, cx)))
        .on_action(cx.listener(|editor, _: &FindNext, window, cx| editor.find(true, window, cx)))
        .on_action(cx.listener(|editor, _: &FindPrevious, window, cx| editor.find(false, window, cx)))
        .on_action(cx.listener(|editor, _: &ReplaceOne, window, cx| editor.replace_one(window, cx)))
        .on_action(cx.listener(|editor, _: &ReplaceAll, _, cx| editor.replace_all(cx)))
        .on_action(cx.listener(|editor, _: &CloseBar, window, cx| editor.close_bar(window, cx)))
}

impl Editor {
    pub fn undo(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.edit(true, cx, |buffer| _ = buffer.undo());
    }

    pub fn redo(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.edit(true, cx, |buffer| _ = buffer.redo());
    }

    /// The selections, or the whole line of each caret.
    pub fn copy(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let copied = self.buffer.copy();
        cx.write_to_clipboard(if copied.lines {
            ClipboardItem::new_string_with_metadata(copied.text, LINES.into())
        } else {
            ClipboardItem::new_string(copied.text)
        });
    }

    pub fn cut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.copy(window, cx);
        self.edit(false, cx, |buffer| buffer.cut());
    }

    pub fn paste(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else { return };
        let Some(text) = item.text().filter(|text| !text.is_empty()) else {
            return;
        };
        let lines = item.metadata().is_some_and(|metadata| metadata == LINES);
        let text = if text.contains('\r') {
            text.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            text
        };
        self.edit(false, cx, |buffer| buffer.paste(&text, lines));
    }

    pub fn select_all(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let all = Selections::one(Selection::new(0, self.buffer.text().len()));
        self.ink.at_once();
        self.set_selections(all, false, cx);
    }

    fn erase(&mut self, way: Way, cx: &mut Context<Self>) {
        let indent = self.indent;
        self.edit(true, cx, |buffer| match way {
            Way::Right => buffer.erase(motion::next_character),
            Way::WordLeft => buffer.erase(motion::previous_word),
            Way::WordRight => buffer.erase(motion::next_word),
            _ => buffer.erase_back(indent),
        });
    }

    /// Rows of a page, one stays visible.
    fn page(&self) -> isize {
        self.view.map_or(20, |view| (view.rows as isize - 1).max(1))
    }

    fn go(&mut self, way: Way, extend: bool, cx: &mut Context<Self>) {
        let rows = match way {
            Way::Up => Some(-1),
            Way::Down => Some(1),
            Way::PageUp => Some(-self.page()),
            Way::PageDown => Some(self.page()),
            _ => None,
        };
        let selections = self.buffer.selections().clone();
        if self.is_bare && !extend && matches!(way, Way::Up | Way::Down) && selections.main().is_empty() {
            let text = self.buffer.text();
            let at = self.layouts.place(text, selections.main().head);
            let by = if way == Way::Up { -1 } else { 1 };
            if self.layouts.walk(text, at.line, at.row, by).2 == 0 {
                return cx.emit(EditorEvent::Past(way == Way::Down));
            }
        }
        let moved = selections.map(|selection| match rows {
            Some(rows) => self.by_rows(selection, rows, extend),
            None => {
                let to = self.target(selection, way, extend);
                selection.moved(to, extend)
            }
        });
        if matches!(way, Way::PageUp | Way::PageDown) {
            self.scroll_rows(rows.unwrap_or_default() as f64);
        }
        self.ink.key();
        self.set_selections(moved, true, cx);
    }

    fn target(&mut self, selection: &Selection, way: Way, extend: bool) -> usize {
        let text = self.buffer.text();
        let head = selection.head;
        let collapses = !extend && !selection.is_empty();
        match way {
            Way::Left if collapses => selection.start(),
            Way::Right if collapses => selection.end(),
            Way::Left => motion::previous_character(text, head),
            Way::Right => motion::next_character(text, head),
            Way::WordLeft => motion::previous_word(text, head),
            Way::WordRight => motion::next_word(text, head),
            Way::LineUp => match motion::line_start(text, head) {
                start if start < head => start,
                _ => motion::line_start(text, head.saturating_sub(1)),
            },
            Way::LineDown => motion::next_line(text, head),
            Way::Start => 0,
            Way::Finish => text.len(),
            // First the row, then the line.
            Way::Home => {
                let at = self.layouts.place(text, head);
                let start = self.layouts.offset(text, at.line, at.row, 0.);
                if at.row > 0 && start < head {
                    start
                } else {
                    motion::home(text, head)
                }
            }
            Way::End => {
                let at = self.layouts.place(text, head);
                let end = self.layouts.offset(text, at.line, at.row, f64::INFINITY);
                if end > head { end } else { motion::line_end(text, head) }
            }
            Way::Up | Way::Down | Way::PageUp | Way::PageDown => head,
        }
    }

    /// The caret keeps its column over shorter lines. Beyond the first and the last row it goes to the end.
    fn by_rows(&mut self, selection: &Selection, rows: isize, extend: bool) -> Selection {
        let text = self.buffer.text();
        let Place { line, row, column } = self.layouts.place(text, selection.head);
        let goal = selection.goal.unwrap_or(column);
        let (line, row, went) = self.layouts.walk(text, line, row, rows);
        if went == 0 {
            return selection.moved(if rows < 0 { 0 } else { text.len() }, extend);
        }
        let head = self.layouts.offset(text, line, row, goal as f64);
        Selection {
            goal: Some(goal),
            ..selection.moved(head, extend)
        }
    }

    /// One more caret above or below each one, in the same column.
    fn add_carets(&mut self, rows: isize, cx: &mut Context<Self>) {
        let selections = self.buffer.selections().clone();
        let text = self.buffer.text().clone();
        let mut list = selections.all().to_vec();
        for selection in selections.all() {
            let at = self.layouts.place(&text, selection.head);
            let goal = selection.goal.unwrap_or(at.column);
            let line = at.line.saturating_add_signed(rows).min(text.len_lines(LF) - 1);
            if line != at.line {
                list.push(Selection {
                    goal: Some(goal),
                    ..Selection::caret(self.layouts.offset(&text, line, 0, goal as f64))
                });
            }
        }
        // The view follows the one that is new at the edge.
        let edge = if rows < 0 {
            list.iter().enumerate().min_by_key(|(_, one)| one.head)
        } else {
            list.iter().enumerate().max_by_key(|(_, one)| one.head)
        };
        let main = edge.map_or(0, |(index, _)| index);
        self.ink.at_once();
        self.set_selections(Selections::new(list, main), true, cx);
    }

    /// Escape closes the bar first, then leaves one caret, then lets go of the selection.
    fn one_caret(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_open_bar() {
            return self.close_bar(window, cx);
        }
        let selections = self.buffer.selections();
        let main = selections.main();
        let next = if selections.all().len() > 1 {
            main
        } else if !main.is_empty() {
            Selection::caret(main.head)
        } else {
            return cx.propagate();
        };
        self.set_selections(Selections::one(next), false, cx);
    }
}
