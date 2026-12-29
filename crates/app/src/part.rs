//! Writing in the preview: a small editor stands in place of one block, and each letter goes into the text at once.

use std::ops::Range;

use buffer::{LF, Rope};
use editor::{Editor, EditorEvent};
use gpui_kit::*;
use preview::{Caret, Preview, place_in_source};

use crate::{
    document::{Document, View},
    workspace::Workspace,
};

pub struct Part {
    document: u64,
    preview: Entity<Preview>,
    main: Entity<Editor>,
    pub editor: Entity<Editor>,
    /// In the text, with `lead`.
    range: Range<usize>,
    /// Between the text before and a new block at its end.
    lead: &'static str,
    /// Of the text, after the last letter that came from here.
    version: u64,
    _subscriptions: [Subscription; 2],
}

impl Workspace {
    /// The editor of a block has the keyboard, or would have it.
    pub fn part_editor(&self) -> Option<Entity<Editor>> {
        let part = self.part.as_ref().filter(|part| part.document == self.active)?;
        Some(part.editor.clone())
    }

    /// `lines`: a block of the text, or nothing behind its last line.
    pub fn write_in_preview(
        &mut self,
        id: u64,
        lines: Range<usize>,
        caret: &Caret,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(part) = &self.part {
            // The numbers are those from before this block was changed.
            let line = lines.start;
            let line = if part.document == id && line >= part.first_line(cx) {
                line.saturating_add_signed(part.more_lines(cx))
            } else {
                line
            };
            return self.go_on_writing(line, caret.clone(), cx);
        }
        let Some(document) = self.document(id).filter(|document| document.view != View::Text) else {
            return;
        };
        let (Some(main), Some(preview)) = (document.editor().cloned(), document.preview.clone()) else {
            return;
        };
        let (text, language) = (main.read(cx).text(), main.read(cx).language());
        let range = block(&text, &lines);
        let lead = if lines.is_empty() { lead(&text) } else { "" };
        let source = text.slice(range.clone()).to_string();
        let preferences = &self.preferences;
        let editor = cx.new(|cx| {
            let mut editor = Editor::new(Rope::from_str(&source), window, cx);
            editor.set_bare(cx);
            editor.set_text_size(preferences.text_size, cx);
            editor.set_ink(preferences.ink, cx);
            editor.set_language(language, cx);
            editor.set_caret_offset(place_in_source(&source, caret), cx);
            editor
        });
        let subscription = cx.subscribe_in(&editor, window, |this, _, event, _, cx| this.on_part(*event, cx));
        // The text beside it takes the keyboard: the block is done.
        let left = cx.on_focus(&main.focus_handle(cx), window, |this, _, cx| {
            this.end_part(cx);
        });
        main.update(cx, |main, _| main.end_part());
        window.focus(&editor.focus_handle(cx), cx);
        preview.update(cx, |preview, cx| {
            preview.show_part(lines, editor.clone().into(), cx);
        });
        self.part = Some(Part {
            document: id,
            version: main.read(cx).version(),
            preview,
            main,
            editor,
            range,
            lead,
            _subscriptions: [subscription, left],
        });
        cx.notify();
    }

    fn on_part(&mut self, event: EditorEvent, cx: &mut Context<Self>) {
        let Some(part) = &mut self.part else { return };
        match event {
            EditorEvent::Changed => part.pass_on(cx),
            EditorEvent::Resized => part.preview.update(cx, |preview, cx| preview.part_changed(cx)),
            EditorEvent::Past(down) => {
                let text = part.main.read(cx).text();
                let is_blank = |line: &usize| text.line(*line, LF).chars().all(char::is_whitespace);
                let first = part.first_line(cx);
                let next = if down {
                    let end = text.byte_to_line_idx(part.range.end, LF);
                    (end + 1..text.len_lines(LF)).find(|line| !is_blank(line))
                } else {
                    (0..first).rev().find(|line| !is_blank(line))
                };
                let caret = if down { Caret::Start } else { Caret::End };
                if let Some(line) = next {
                    self.go_on_writing(line, caret, cx);
                }
            }
            EditorEvent::Moved | EditorEvent::Scrolled => {}
        }
    }

    /// The block with this line is next, once the preview knows the text of now.
    fn go_on_writing(&mut self, line: usize, caret: Caret, cx: &mut Context<Self>) {
        if let Some(preview) = self.end_part(cx) {
            preview.update(cx, |preview, cx| preview.write_at(line, caret, cx));
        }
    }

    /// The page shows the block again. Nothing is left to keep: the text has it already.
    pub fn end_part(&mut self, cx: &mut Context<Self>) -> Option<Entity<Preview>> {
        let part = self.part.take()?;
        part.main.update(cx, |main, _| main.end_part());
        part.preview.update(cx, |preview, cx| preview.end_part(cx));
        self.feed_preview(part.document, cx);
        cx.notify();
        Some(part.preview)
    }

    /// Whether the text changed because of the block. Any other change ends it: its place may be another now.
    pub fn follows_part(&mut self, id: u64, cx: &mut Context<Self>) -> bool {
        let Some(part) = self.part.as_ref().filter(|part| part.document == id) else {
            return false;
        };
        if part.main.read(cx).version() == part.version {
            return true;
        }
        self.end_part(cx);
        false
    }

    pub fn has_part(&self, id: u64) -> bool {
        self.part.as_ref().is_some_and(|part| part.document == id)
    }

    /// The box of a task.
    pub fn check_task(&mut self, id: u64, line: usize, cx: &mut Context<Self>) {
        self.end_part(cx);
        let Some(editor) = self.document(id).and_then(Document::editor).cloned() else {
            return;
        };
        let text = editor.read(cx).text();
        if line >= text.len_lines(LF) {
            return;
        }
        let start = text.line_to_byte_idx(line, LF);
        let source = text.line(line, LF).to_string();
        let boxes = [("[ ]", "[x]"), ("[x]", "[ ]"), ("[X]", "[ ]")];
        let found = boxes.iter().filter_map(|(old, new)| Some((source.find(old)?, new)));
        if let Some((at, new)) = found.min_by_key(|(at, _)| *at) {
            let at = start + at;
            editor.update(cx, |editor, cx| {
                editor.end_part();
                editor.replace_part(at..at + new.len(), new, cx);
                editor.end_part();
            });
        }
    }
}

impl Part {
    fn first_line(&self, cx: &App) -> usize {
        let text = self.main.read(cx).text();
        text.byte_to_line_idx(self.range.start.min(text.len()), LF)
    }

    /// How many lines there are now, against those the page has for it.
    fn more_lines(&self, cx: &App) -> isize {
        self.main.read(cx).text().len_lines(LF) as isize - self.preview.read(cx).line_count() as isize
    }

    fn pass_on(&mut self, cx: &mut App) {
        let mut text = self.editor.read(cx).text().to_string();
        if !text.is_empty() {
            text.insert_str(0, self.lead);
        }
        let old = self.range.clone();
        self.range.end = old.start + text.len();
        self.main.update(cx, |main, cx| main.replace_part(old, &text, cx));
        self.version = self.main.read(cx).version();
    }
}

/// Without the empty lines that follow.
fn block(text: &Rope, lines: &Range<usize>) -> Range<usize> {
    let last = text.len_lines(LF);
    if lines.is_empty() || lines.start >= last {
        return text.len()..text.len();
    }
    let start = text.line_to_byte_idx(lines.start, LF);
    let end = text.line_to_byte_idx(lines.end.min(last), LF);
    let source = text.slice(start..end).to_string();
    start..start + source.trim_end().len()
}

/// What a new block needs before it.
fn lead(text: &Rope) -> &'static str {
    let mut last = text.chars_at(text.len()).reversed().filter(|letter| *letter != '\r');
    match (last.next(), last.next()) {
        (None, _) | (Some('\n'), None | Some('\n')) => "",
        (Some('\n'), _) => "\n",
        _ => "\n\n",
    }
}

#[cfg(test)]
mod tests {
    use super::{Rope, block, lead};

    #[test]
    fn a_block_ends_with_its_last_letter() {
        let text = Rope::from_str("one\n\ntwo\nmore\n\n\nthree");
        assert_eq!(block(&text, &(2..6)), 5..13);
        assert_eq!(block(&text, &(6..7)), 16..21);
        assert_eq!(block(&text, &(7..7)), 21..21);
        assert_eq!(block(&text, &(90..91)), 21..21);
    }

    #[test]
    fn a_new_block_has_an_empty_line_before_it() {
        for (text, wanted) in [("", ""), ("\n", ""), ("a", "\n\n"), ("a\n", "\n"), ("a\r\n\r\n", "")] {
            assert_eq!(lead(&Rope::from_str(text)), wanted, "{text:?}");
        }
    }
}
