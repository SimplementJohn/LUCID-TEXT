//! Text that is typed: letters, accents, AltGr, input methods. Offsets are in UTF-16 there.

use std::ops::Range;

use buffer::{Selection, Selections};
use gpui_kit::*;

use crate::Editor;

/// What an input method may read at once.
const MOST: usize = 1 << 16;

impl Editor {
    fn bytes_of(&self, range: &Range<usize>) -> Range<usize> {
        let text = self.buffer.text();
        let most = text.len_utf16();
        let byte = |unit: usize| text.floor_char_boundary(text.utf16_to_byte_idx(unit.min(most)));
        byte(range.start)..byte(range.end.max(range.start))
    }

    fn units_of(&self, range: Range<usize>) -> Range<usize> {
        let text = self.buffer.text();
        text.byte_to_utf16_idx(range.start)..text.byte_to_utf16_idx(range.end)
    }
}

impl EntityInputHandler for Editor {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.bytes_of(&range);
        let text = self.buffer.text();
        let end = text.floor_char_boundary(range.end.min(range.start + MOST));
        *adjusted = Some(self.units_of(range.start..end));
        Some(text.slice(range.start..end).to_string())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        let main = self.buffer.selections().main();
        let mut range = self.units_of(main.range());
        if !self.composed.is_empty() {
            let end = range.start + self.composed.encode_utf16().count();
            range = end..end;
        }
        Some(UTF16Selection {
            range,
            reversed: main.head < main.anchor,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let start = self.units_of(self.buffer.selections().main().range()).start;
        (!self.composed.is_empty()).then(|| start..start + self.composed.encode_utf16().count())
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.composed.clear();
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The range of what was composed is that of the carets.
        let was_composing = !std::mem::take(&mut self.composed).is_empty();
        if let Some(range) = range.filter(|_| !was_composing) {
            let range = self.bytes_of(&range);
            self.buffer
                .select(Selections::one(Selection::new(range.start, range.end)));
        }
        // The keys that send control characters came as keys.
        let typed: String = text.chars().filter(|c| !c.is_control()).collect();
        if typed.is_empty() && !text.is_empty() {
            return cx.notify();
        }
        self.edit(true, cx, |buffer| buffer.insert(&typed, true));
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Shown over the text until it is typed: undo never sees half a word.
        text.clone_into(&mut self.composed);
        self.reveals = true;
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        caret: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(caret)
    }

    fn character_index_for_point(&mut self, _: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        None
    }
}
