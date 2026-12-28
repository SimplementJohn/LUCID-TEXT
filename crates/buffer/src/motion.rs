//! Where a caret goes from a place in the text.

use std::ops::Range;

use ropey::Rope;
use unicode_segmentation::UnicodeSegmentation;

use crate::LF;

/// What is read around a place to see where a character ends. The longest emoji have about 30 bytes.
const AROUND: usize = 128;
/// How far the other bracket is looked for, in bytes.
const BRACKETS: usize = 1 << 18;

pub fn line_start(text: &Rope, offset: usize) -> usize {
    text.line_to_byte_idx(text.byte_to_line_idx(offset, LF), LF)
}

/// Before the line break.
pub fn line_end(text: &Rope, offset: usize) -> usize {
    end_of_line(text, text.byte_to_line_idx(offset, LF))
}

pub fn end_of_line(text: &Rope, line: usize) -> usize {
    if line + 1 < text.len_lines(LF) {
        whole_break(text, text.line_to_byte_idx(line + 1, LF) - 1)
    } else {
        text.len()
    }
}

/// The start of the next line, or the end of the text.
pub fn next_line(text: &Rope, offset: usize) -> usize {
    let line = text.byte_to_line_idx(offset, LF) + 1;
    if line < text.len_lines(LF) {
        text.line_to_byte_idx(line, LF)
    } else {
        text.len()
    }
}

/// A text with several kinds of line endings has its `\r\n` as they are. They are one character: never between them.
pub fn whole_break(text: &Rope, offset: usize) -> usize {
    let is_inside = offset > 0 && text.get_byte(offset) == Some(b'\n') && text.byte(offset - 1) == b'\r';
    offset - usize::from(is_inside)
}

/// The first character of the line that is no space, or the end of the line.
pub fn first_non_blank(text: &Rope, offset: usize) -> usize {
    let start = line_start(text, offset);
    let blank = text.chars_at(start).take_while(|c| matches!(c, ' ' | '\t'));
    start + blank.count()
}

/// The first text, then column 0.
pub fn home(text: &Rope, offset: usize) -> usize {
    match first_non_blank(text, offset) {
        first if first == offset => line_start(text, offset),
        first => first,
    }
}

pub fn next_character(text: &Rope, offset: usize) -> usize {
    if offset >= text.len() {
        return text.len();
    }
    let (first, second) = (text.byte(offset), text.get_byte(offset + 1));
    if first == b'\r' && second == Some(b'\n') {
        return offset + 2;
    }
    if first == b'\n' || first < 0x80 && second.is_none_or(|byte| byte < 0x80) {
        return offset + 1;
    }
    let end = text.floor_char_boundary((offset + AROUND).min(line_end(text, offset)));
    let around = text.slice(offset..end.max(offset)).to_string();
    offset + around.graphemes(true).next().map_or(1, str::len)
}

pub fn previous_character(text: &Rope, offset: usize) -> usize {
    if offset == 0 {
        return 0;
    }
    if text.byte(offset - 1) < 0x80 {
        return whole_break(text, offset - 1);
    }
    let start = text.ceil_char_boundary(offset.saturating_sub(AROUND).max(line_start(text, offset)));
    let around = text.slice(start..offset).to_string();
    offset - around.graphemes(true).next_back().map_or(1, str::len)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Space,
    Word,
    Sign,
}

fn class(c: char) -> Class {
    // Accents of their own belong to the letter before them.
    let is_mark = matches!(c, '\u{300}'..='\u{36f}' | '\u{200c}' | '\u{200d}');
    if c.is_whitespace() {
        Class::Space
    } else if c.is_alphanumeric() || c == '_' || is_mark {
        Class::Word
    } else {
        Class::Sign
    }
}

/// The end of the word, after the spaces before it. A line break is a stop of its own.
pub fn next_word(text: &Rope, offset: usize) -> usize {
    if text.get_byte(offset) == Some(b'\r') && text.get_byte(offset + 1) == Some(b'\n') {
        return offset + 2;
    }
    whole_break(text, next_word_or_break(text, offset))
}

fn next_word_or_break(text: &Rope, offset: usize) -> usize {
    let mut at = offset;
    let mut characters = text.chars_at(offset).take_while(|c| *c != '\n').peekable();
    while let Some(c) = characters.next_if(|c| class(*c) == Class::Space) {
        at += c.len_utf8();
    }
    let Some(kind) = characters.peek().map(|c| class(*c)) else {
        return if at == offset { (offset + 1).min(text.len()) } else { at };
    };
    at + characters
        .take_while(|c| class(*c) == kind)
        .map(char::len_utf8)
        .sum::<usize>()
}

/// The start of the word, before the spaces after it.
pub fn previous_word(text: &Rope, offset: usize) -> usize {
    let mut at = offset;
    let before = text.chars_at(offset).reversed();
    let mut characters = before.take_while(|c| *c != '\n').peekable();
    while let Some(c) = characters.next_if(|c| class(*c) == Class::Space) {
        at -= c.len_utf8();
    }
    let Some(kind) = characters.peek().map(|c| class(*c)) else {
        return if at == offset {
            whole_break(text, offset.saturating_sub(1))
        } else {
            at
        };
    };
    at - characters
        .take_while(|c| class(*c) == kind)
        .map(char::len_utf8)
        .sum::<usize>()
}

/// The word around a place, else the spaces or the signs there. A word on either side wins.
pub fn word_at(text: &Rope, offset: usize) -> Range<usize> {
    let next = text.get_char(offset).ok().filter(|c| *c != '\n').map(class);
    let previous = text.chars_at(offset).reversed().next();
    let previous = previous.filter(|c| *c != '\n').map(class);
    let kind = match (previous, next) {
        (Some(Class::Word), _) | (_, Some(Class::Word)) => Class::Word,
        (_, Some(kind)) | (Some(kind), None) => kind,
        (None, None) => return offset..offset,
    };
    let same = |c: &char| *c != '\n' && class(*c) == kind;
    let before = text.chars_at(offset).reversed().take_while(same);
    let after = text.chars_at(offset).take_while(same);
    let length = |c: char| c.len_utf8();
    let end = whole_break(text, offset + after.map(length).sum::<usize>());
    offset - before.map(length).sum::<usize>()..end.max(offset)
}

/// The bracket beside the caret, and the one that belongs to it.
pub fn brackets(text: &Rope, caret: usize) -> Option<(usize, usize)> {
    let before = caret.checked_sub(1).and_then(|at| other_bracket(text, at));
    before.or_else(|| other_bracket(text, caret))
}

fn other_bracket(text: &Rope, at: usize) -> Option<(usize, usize)> {
    let one = text.get_byte(at)?;
    let (other, forward) = match one {
        b'(' => (b')', true),
        b'[' => (b']', true),
        b'{' => (b'}', true),
        b')' => (b'(', false),
        b']' => (b'[', false),
        b'}' => (b'{', false),
        _ => return None,
    };
    let mut depth = 0usize;
    let mut closes = |byte: u8| {
        if byte == one {
            depth += 1;
        } else if byte == other {
            depth -= 1;
        }
        depth == 0
    };
    if forward {
        let mut bytes = text.bytes_at(at).take(BRACKETS);
        bytes.position(&mut closes).map(|far| (at, at + far))
    } else {
        let mut bytes = text.bytes_at(at + 1).reversed().take(BRACKETS);
        bytes.position(&mut closes).map(|far| (at, at - far))
    }
}
