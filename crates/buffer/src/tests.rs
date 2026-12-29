#![allow(clippy::single_range_in_vec_init)]

use std::ops::Range;

use crate::{
    Buffer, Indent, LF, Position, Rope, Selection, Selections,
    motion::{brackets, home, next_character, next_word, previous_character, previous_word, word_at},
    search::{Found, Query, next_same},
};

/// `|` is a caret, `[` and `]` are the ends of a selection.
fn buffer(marked: &str) -> Buffer {
    let (mut text, mut list, mut open) = (String::new(), Vec::new(), None);
    for c in marked.chars() {
        match c {
            '|' => list.push(Selection::caret(text.len())),
            '[' => open = Some(text.len()),
            ']' => list.push(Selection::new(open.take().unwrap(), text.len())),
            c => text.push(c),
        }
    }
    let mut buffer = Buffer::new(Rope::from_str(&text));
    let main = list.len() - 1;
    buffer.select(Selections::new(list, main));
    buffer
}

fn marked(buffer: &Buffer) -> String {
    let mut text = buffer.text().to_string();
    for selection in buffer.selections().all().iter().rev() {
        if selection.is_empty() {
            text.insert(selection.head, '|');
        } else {
            text.insert(selection.end(), ']');
            text.insert(selection.start(), '[');
        }
    }
    text
}

fn after(before: &str, edit: impl FnOnce(&mut Buffer)) -> String {
    let mut buffer = buffer(before);
    let old = buffer.text().to_string();
    edit(&mut buffer);
    // Whoever keeps something about the text has to come to the same one.
    let mut followed = Rope::from_str(&old);
    let new = buffer.text().clone();
    let shown = marked(&buffer);
    let changes = buffer.take_changes();
    if let [change] = changes[..] {
        followed.remove(change.start..change.old_end);
        followed.insert(change.start, &new.slice(change.start..change.new_end).to_string());
        assert_eq!(followed, new);
    }
    shown
}

#[test]
fn types_and_erases_at_every_caret() {
    assert_eq!(after("a|b\nc|d", |b| b.insert("xy", true)), "axy|b\ncxy|d");
    assert_eq!(after("[one] [two]", |b| b.insert("x", true)), "x| x|");
    assert_eq!(after("ab|\ncd|", |b| b.erase(previous_character)), "a|\nc|");
    assert_eq!(after("|ab|", |b| b.erase(next_character)), "|b|");
    assert_eq!(after("|a|b", |b| b.erase(next_character)), "|");
    assert_eq!(after("one two|", |b| b.erase(previous_word)), "one |");
    assert_eq!(after("e\u{301}|", |b| b.erase(previous_character)), "|");
}

#[test]
fn backspace_goes_back_to_the_tab_stop() {
    let back = |b: &mut Buffer| b.erase_back(Indent::Spaces(4));
    assert_eq!(after("        |x", back), "    |x");
    assert_eq!(after("      |x", back), "    |x");
    assert_eq!(after("a   |x", back), "a  |x");
    assert_eq!(after("a\n|x", back), "a|x");
}

#[test]
fn selections_become_one_when_they_touch() {
    let ranges = |list: &[(usize, usize)]| -> Vec<Range<usize>> {
        let list: Vec<_> = list.iter().map(|(a, b)| Selection::new(*a, *b)).collect();
        Selections::new(list, 0).all().iter().map(Selection::range).collect()
    };
    assert_eq!(ranges(&[(5, 8), (0, 6)]), [0..8]);
    assert_eq!(ranges(&[(0, 3), (3, 3)]), [0..3]);
    assert_eq!(ranges(&[(3, 3), (3, 3)]), [3..3]);
    assert_eq!(ranges(&[(0, 2), (2, 4)]), [0..2, 2..4]);
    let main = Selections::new(vec![Selection::caret(9), Selection::caret(1), Selection::caret(4)], 0);
    assert_eq!(main.main(), Selection::caret(9));
}

#[test]
fn undo_takes_a_word_and_gives_the_selection_back() {
    let mut buffer = buffer("[old]");
    for c in "one two".chars() {
        buffer.insert(&c.to_string(), true);
    }
    assert!(buffer.is_modified());
    buffer.undo();
    assert_eq!(marked(&buffer), "one |");
    buffer.undo();
    assert_eq!(marked(&buffer), "[old]");
    assert!(!buffer.is_modified() && !buffer.undo());
    buffer.redo();
    buffer.redo();
    assert_eq!(marked(&buffer), "one two|");
    // Moving away ends the run.
    buffer.insert("a", true);
    buffer.select(Selections::one(Selection::caret(0)));
    buffer.select(Selections::one(Selection::caret(8)));
    buffer.insert("b", true);
    buffer.undo();
    assert_eq!(marked(&buffer), "one twoa|");
    assert!(!buffer.redo() || buffer.text() == "one twoab");
}

#[test]
fn knows_the_text_that_was_saved() {
    let mut buffer = buffer("|");
    buffer.insert("a", true);
    let written = buffer.version();
    buffer.insert("b", true);
    buffer.mark_saved(written);
    assert!(buffer.is_modified(), "typed while it was written");
    buffer.mark_saved(buffer.version());
    buffer.insert("c", true);
    assert!(buffer.is_modified());
    buffer.undo();
    assert_eq!(buffer.text(), "ab");
    assert!(!buffer.is_modified());
    buffer.mark_modified();
    assert!(buffer.is_modified());
}

#[test]
fn tells_every_change_with_its_lines() {
    let mut buffer = buffer("a|\nb|\nc");
    buffer.insert("\n", false);
    let changes = buffer.take_changes();
    let at = |line, column| Position { line, column };
    let places: Vec<_> = changes
        .iter()
        .map(|c| (c.start_at, c.old_end_at, c.new_end_at))
        .collect();
    assert_eq!(places, [(at(1, 1), at(1, 1), at(2, 0)), (at(0, 1), at(0, 1), at(1, 0))]);
    buffer.undo();
    let undone = buffer.take_changes();
    assert_eq!(undone[0].old_end_at, at(1, 0));
    assert_eq!(undone[0].new_end_at, at(0, 1));
}

#[test]
fn many_changes_are_told_as_one() {
    let mut text = Buffer::new(Rope::from_str(&"ab\n".repeat(1000)));
    let carets = (0..1000).map(|line| Selection::caret(line * 3 + 1)).collect();
    text.select(Selections::new(carets, 0));
    text.insert("x", true);
    text.insert("y", true);
    let changes = text.take_changes();
    assert_eq!(changes.len(), 2);
    assert_eq!(
        (changes[0].start, changes[0].old_end, changes[0].new_end),
        (1, 2998, 3998)
    );
    text.undo();
    let undone = text.take_changes();
    let ends = |change: &crate::Change| (change.start, change.old_end, change.new_end);
    assert_eq!(
        undone.iter().map(ends).collect::<Vec<_>>(),
        [(2, 4998, 3998), (1, 3998, 2998)]
    );
}

#[test]
fn enter_keeps_the_indent() {
    assert_eq!(after("    a|b", Buffer::new_line), "    a\n    |b");
    assert_eq!(after("  |  a", Buffer::new_line), "  \n  |  a");
    assert_eq!(after("\ta|", Buffer::new_line), "\ta\n\t|");
}

#[test]
fn indents_lines_and_fills_to_the_stop() {
    let four = Indent::Spaces(4);
    assert_eq!(after("ab|c", |b| b.tab(four)), "ab  |c");
    assert_eq!(after("[a\nb]\nc", |b| b.tab(four)), "[    a\n    b]\nc");
    assert_eq!(after("[a\n\nb\n]c", |b| b.tab(Indent::Tab)), "[\ta\n\n\tb\n]c");
    assert_eq!(after("      a|\n\tb|\nc|", |b| b.outdent(four)), "  a|\nb|\nc|");
}

#[test]
fn sees_how_a_text_is_indented() {
    let of = |text: &str| Indent::of(&Rope::from_str(text));
    assert_eq!(of("a\n\tb\n"), Indent::Tab);
    assert_eq!(of("a:\n  b:\n    c\n"), Indent::Spaces(2));
    assert_eq!(of("a\n    b\n        c"), Indent::Spaces(4));
    assert_eq!(of(""), Indent::Spaces(4));
}

#[test]
fn moves_lines_up_and_down() {
    let up = |b: &mut Buffer| b.move_lines(true);
    let down = |b: &mut Buffer| b.move_lines(false);
    assert_eq!(after("a\nb|b\nc", up), "b|b\na\nc");
    assert_eq!(after("a\n[b\nc]", up), "[b\nc]\na");
    assert_eq!(after("a|\nb", down), "b\na|");
    assert_eq!(after("|a\nb\nc|\nd", down), "b\n|a\nd\nc|");
    assert_eq!(after("[a\n]b\nc", down), "b\n[a]\nc");
    assert_eq!(after("|a\nb|", up), "|a\nb|");
}

#[test]
fn duplicates_and_deletes_lines() {
    assert_eq!(after("a|b\nc", Buffer::duplicate), "ab\na|b\nc");
    assert_eq!(after("x[ab]", Buffer::duplicate), "xab[ab]");
    assert_eq!(after("a\nb|\nc", Buffer::delete_lines), "a\n|c");
    assert_eq!(after("a\nb|", Buffer::delete_lines), "a|");
    assert_eq!(after("[a\nb]", Buffer::delete_lines), "|");
}

#[test]
fn copies_whole_lines_without_a_selection() {
    let mut text = buffer("one\ntw|o\nthree");
    let copied = text.copy();
    assert_eq!((copied.text.as_str(), copied.lines), ("two\n", true));
    text.cut();
    assert_eq!(marked(&text), "one\n|three");
    text.paste(&copied.text, copied.lines);
    assert_eq!(marked(&text), "one\ntwo\n|three");

    let mut text = buffer("[a]-[b]");
    let copied = text.copy();
    assert_eq!((copied.text.as_str(), copied.lines), ("a\nb", false));
    text.paste("1\n2", false);
    assert_eq!(marked(&text), "1|-2|");
}

#[test]
fn selects_the_word_then_the_next_ones() {
    let mut text = buffer("a|b x ab ab");
    text.select_next();
    assert_eq!(marked(&text), "[ab] x ab ab");
    text.select_next();
    text.select_next();
    assert_eq!(marked(&text), "[ab] x [ab] [ab]");
    text.select_next();
    assert_eq!(text.selections().all().len(), 3);
    assert_eq!(after("a|\nb\nc", Buffer::select_lines), "[a\n]b\nc");
    assert_eq!(
        after("a|\nb\nc", |b| {
            b.select_lines();
            b.select_lines();
        }),
        "[a\nb\n]c"
    );
}

#[test]
fn goes_by_characters_and_words() {
    let text = Rope::from_str("é👨‍👩‍👧x fn(a_b)  \n  y");
    let family = "é".len() + "👨‍👩‍👧".len();
    assert_eq!(next_character(&text, 2), family);
    assert_eq!(previous_character(&text, family), 2);
    let text = Rope::from_str("fn(a_b)  \n  y");
    assert_eq!(next_word(&text, 0), 2);
    assert_eq!(next_word(&text, 3), 6);
    assert_eq!(next_word(&text, 7), 9);
    assert_eq!(next_word(&text, 9), 10);
    assert_eq!(next_word(&text, 10), 13);
    assert_eq!(previous_word(&text, 13), 12);
    assert_eq!(previous_word(&text, 10), 9);
    assert_eq!(previous_word(&text, 9), 6);
    assert_eq!(word_at(&text, 6), 3..6);
    assert_eq!(word_at(&text, 0), 0..2);
    assert_eq!(home(&text, 13), 12);
    assert_eq!(home(&text, 12), 10);
}

#[test]
fn finds_the_other_bracket() {
    let text = Rope::from_str("a(b[c](d))");
    assert_eq!(brackets(&text, 1), Some((1, 9)));
    assert_eq!(brackets(&text, 10), Some((9, 1)));
    assert_eq!(brackets(&text, 6), Some((5, 3)));
    assert_eq!(brackets(&text, 0), None);
    assert_eq!(brackets(&Rope::from_str("(("), 0), None);
}

fn found(text: &str, query: &Query) -> Vec<Range<usize>> {
    let search = query.compile().unwrap();
    search.all(&Rope::from_str(text), 100, || true).unwrap().matches
}

#[test]
fn finds_plain_text_words_and_expressions() {
    let mut query = Query {
        text: "a.".into(),
        ..Query::default()
    };
    assert_eq!(found("A. ab a.", &query), [0..2, 6..8]);
    query.case = true;
    assert_eq!(found("A. ab a.", &query), [6..8]);
    query.regex = true;
    assert_eq!(found("A. ab a.", &query), [3..5, 6..8]);
    query.text = "^b$".into();
    assert_eq!(found("a\nb\nc", &query), [2..3]);
    query = Query {
        text: "ab".into(),
        word: true,
        ..Query::default()
    };
    assert_eq!(found("ab abc ab", &query), [0..2, 7..9]);
    query.text = "$x".into();
    assert_eq!(found("$x $xy", &query), [0..2]);
    query.text = String::new();
    assert!(query.compile().is_none());
    query.text = "(".into();
    query.regex = true;
    assert!(query.compile().is_none());
}

#[test]
fn a_search_can_be_cut_short() {
    let query = Query {
        text: "a".into(),
        ..Query::default()
    };
    let (search, text) = (query.compile().unwrap(), Rope::from_str("aaa"));
    let two = search.all(&text, 2, || true);
    assert_eq!(
        two,
        Some(Found {
            matches: vec![0..1, 1..2],
            more: true
        })
    );
    assert_eq!(search.all(&text, 2, || false), None);
}

#[test]
fn replaces_one_and_all() {
    let query = Query {
        text: r"(\w+)=(\w+)".into(),
        regex: true,
        ..Query::default()
    };
    let (search, text) = (query.compile().unwrap(), Rope::from_str("x\na=1 b=2"));
    assert_eq!(search.replacement(&text, 6..9, r"$2_\1\n"), Some("2_b\n".into()));
    assert_eq!(search.replacement(&text, 5..9, "x"), None);
    let (new, count) = search.replace_all(&text, "$2x", || true).unwrap();
    assert_eq!((new.to_string().as_str(), count), ("x\n1x 2x", 2));
    let mut text = buffer("a|\nb a");
    let plain = Query {
        text: "a".into(),
        ..Query::default()
    };
    let (new, _) = plain
        .compile()
        .unwrap()
        .replace_all(text.text(), "$1", || true)
        .unwrap();
    text.replace_text(new);
    assert_eq!(marked(&text), "$|1\nb $1");
    text.undo();
    assert_eq!(marked(&text), "a|\nb a");
}

#[test]
fn a_big_text_is_searched_over_its_pieces() {
    let line = "0123456789 needle\n";
    let text = Rope::from_str(&line.repeat(150_000));
    let query = Query {
        text: "needle".into(),
        ..Query::default()
    };
    let search = query.compile().unwrap();
    let all = search.all(&text, usize::MAX, || true).unwrap().matches;
    assert_eq!(all.len(), 150_000);
    assert!(
        all.iter()
            .enumerate()
            .all(|(index, one)| one.start == index * line.len() + 11)
    );
    let (new, count) = search.replace_all(&text, "x", || true).unwrap();
    assert_eq!((count, new.len_lines(LF)), (150_000, 150_001));
    // From the last one around to the first.
    assert_eq!(next_same(&text, "needle", text.len() - 3), Some(11..17));
    assert_eq!(next_same(&text, "nothing", 5), None);
}

#[test]
fn a_text_from_disk_keeps_the_caret_and_can_be_undone() {
    let mut text = buffer("one\ntwo|\nthree");
    text.replace_text(Rope::from_str("one\nt\nthree"));
    assert_eq!(marked(&text), "one\nt|\nthree");
    let change = text.take_changes()[0];
    assert_eq!((change.start, change.old_end), (5, 7));
    text.undo();
    assert_eq!(marked(&text), "one\ntwo|\nthree");
}

/// A text with several kinds of line endings has them as they are.
#[test]
fn a_return_and_its_line_feed_stay_together() {
    let text = Rope::from_str("one\r\n\r\ntwo\nx\r\nlast");
    assert_eq!(next_character(&text, 3), 5);
    assert_eq!(previous_character(&text, 5), 3);
    assert_eq!(next_word(&text, 3), 5);
    assert_eq!(previous_word(&text, 5), 3);
    assert_eq!([word_at(&text, 3), word_at(&text, 5)], [0..3, 5..5]);
    let after = |marked: &str, change: fn(&mut Buffer)| {
        let mut buffer = buffer(marked);
        change(&mut buffer);
        buffer.text().to_string()
    };
    assert_eq!(after("a\r\nb|", Buffer::delete_lines), "a");
    assert_eq!(after("a|\r\nb\r\nc", |it| it.move_lines(false)), "b\na\r\nc");
    assert_eq!(after("a\r\nb|\r\nc", |it| it.move_lines(true)), "b\na\r\nc");
    let mut lines = buffer("a|\r\nb");
    lines.select_lines();
    assert_eq!(lines.selections().main().range(), 0..3);
}

#[test]
fn a_part_written_elsewhere_is_one_step() {
    let mut buffer = buffer("one two three|");
    buffer.end_run();
    buffer.replace_range(4..7, "2");
    buffer.replace_range(4..5, "2é");
    assert_eq!(marked(&buffer), "one 2é| three");
    buffer.end_run();
    // Never in the middle of a letter, nor after the end.
    buffer.replace_range(6..999, "");
    assert_eq!(marked(&buffer), "one 2|");
    buffer.undo();
    buffer.undo();
    assert_eq!(buffer.text().to_string(), "one two three");
}
