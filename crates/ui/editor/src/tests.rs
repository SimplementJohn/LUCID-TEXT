use buffer::{Rope, Selection, Selections};
use gpui_kit::{
    AppContext as _, ClipboardItem, Entity, EntityInputHandler as _, Focusable as _, Modifiers, MouseButton, Pixels,
    Point, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point,
};

use crate::{Editor, EditorEvent};

fn opened<'a>(text: &str, cx: &'a mut TestAppContext) -> (Entity<Editor>, &'a mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::init(cx);
    });
    let text = Rope::from_str(text);
    let mut editor = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| Editor::new(text, window, cx));
        view.focus_handle(cx).focus(window, cx);
        editor = Some(view.clone());
        gpui_kit::base::Root::new(view, window, cx)
    });
    cx.run_until_parked();
    (editor.unwrap(), cx)
}

/// `|` is a caret, `[` and `]` are the ends of a selection.
fn shown(editor: &Entity<Editor>, cx: &mut VisualTestContext) -> String {
    editor.read_with(cx, |editor, _| {
        let mut text = editor.text().to_string();
        for selection in editor.buffer.selections().all().iter().rev() {
            if selection.is_empty() {
                text.insert(selection.head, '|');
            } else {
                text.insert(selection.end(), ']');
                text.insert(selection.start(), '[');
            }
        }
        text
    })
}

fn after(text: &str, keys: &str, cx: &mut TestAppContext) -> String {
    let (editor, cx) = opened(text, cx);
    cx.simulate_keystrokes(keys);
    shown(&editor, cx)
}

/// The middle of a cell, or its left edge with `part` 0.
fn at(editor: &Entity<Editor>, line: usize, column: f32, cx: &mut VisualTestContext) -> Point<Pixels> {
    editor.read_with(cx, |editor, _| {
        let view = editor.view.unwrap();
        let cell = view.metrics.cell;
        point(
            view.bounds.left() + view.gutter + cell.width * column,
            view.bounds.top() + cell.height * (line as f32 + 0.5),
        )
    })
}

#[gpui_kit::test]
fn types_and_moves(cx: &mut TestAppContext) {
    let (editor, cx) = opened("", cx);
    cx.simulate_input("héllo wörld");
    cx.simulate_keystrokes("ctrl-left enter home shift-end");
    assert_eq!(shown(&editor, cx), "héllo \n[wörld]");
    cx.simulate_keystrokes("ctrl-home delete ctrl-delete");
    assert_eq!(shown(&editor, cx), "| \nwörld");
    editor.read_with(cx, |editor, _| assert!(editor.is_modified()));
    cx.simulate_keystrokes("ctrl-end ctrl-backspace");
    assert_eq!(shown(&editor, cx), " \n|");
    assert_eq!(editor.read_with(cx, |editor, _| editor.caret()), (1, 0));
}

#[gpui_kit::test]
fn up_and_down_keep_the_column(cx: &mut TestAppContext) {
    assert_eq!(after("abcdef\nx\nabcdef", "end down down", cx), "abcdef\nx\nabcdef|");
}

#[gpui_kit::test]
fn the_caret_stops_at_the_ends_of_the_text(cx: &mut TestAppContext) {
    let (editor, cx) = opened("abc\ndef", cx);
    cx.simulate_keystrokes("right up");
    assert_eq!(shown(&editor, cx), "|abc\ndef");
    cx.simulate_keystrokes("pagedown shift-pageup");
    assert_eq!(shown(&editor, cx), "[abc\n]def");
}

#[gpui_kit::test]
fn home_goes_to_the_text_first(cx: &mut TestAppContext) {
    let (editor, cx) = opened("    abc", cx);
    cx.simulate_keystrokes("end home");
    assert_eq!(shown(&editor, cx), "    |abc");
    cx.simulate_keystrokes("home");
    assert_eq!(shown(&editor, cx), "|    abc");
}

#[gpui_kit::test]
fn several_carets_type_together(cx: &mut TestAppContext) {
    let (editor, cx) = opened("ab ab ab\nx\n", cx);
    cx.simulate_keystrokes("ctrl-d ctrl-d");
    assert_eq!(shown(&editor, cx), "[ab] [ab] ab\nx\n");
    cx.simulate_input("c");
    assert_eq!(shown(&editor, cx), "c| c| ab\nx\n");
    cx.simulate_keystrokes("escape");
    assert_eq!(shown(&editor, cx), "c c| ab\nx\n");
    cx.simulate_keystrokes("ctrl-home ctrl-alt-down");
    assert_eq!(shown(&editor, cx), "|c c ab\n|x\n");
    cx.simulate_keystrokes("ctrl-z");
    assert_eq!(shown(&editor, cx), "[ab] [ab] ab\nx\n");
    cx.simulate_keystrokes("ctrl-shift-z");
    assert_eq!(shown(&editor, cx), "c| c| ab\nx\n");
}

#[gpui_kit::test]
fn lines_are_moved_copied_and_deleted(cx: &mut TestAppContext) {
    let (editor, cx) = opened("a\nb\nc", cx);
    cx.simulate_keystrokes("alt-down");
    assert_eq!(shown(&editor, cx), "b\n|a\nc");
    cx.simulate_keystrokes("alt-up alt-down");
    assert_eq!(shown(&editor, cx), "b\n|a\nc");
    cx.simulate_keystrokes("ctrl-shift-d ctrl-shift-k");
    assert_eq!(shown(&editor, cx), "b\na\n|c");
    // Without a selection: whole lines.
    cx.simulate_keystrokes("ctrl-c up ctrl-v");
    assert_eq!(shown(&editor, cx), "b\nc\n|a\nc");
    cx.simulate_keystrokes("ctrl-l tab");
    assert_eq!(shown(&editor, cx), "b\nc\n[    a\n]c");
    cx.write_to_clipboard(ClipboardItem::new_string("1\r\n2".into()));
    cx.simulate_keystrokes("ctrl-a ctrl-v");
    assert_eq!(shown(&editor, cx), "1\n2|");
}

#[gpui_kit::test]
fn ctrl_shift_and_an_arrow_select_and_move_nothing(cx: &mut TestAppContext) {
    let text = "one two\nthree\n\nfour";
    let (editor, cx) = opened(text, cx);
    let selected = |cx: &mut VisualTestContext| {
        editor.read_with(cx, |editor, _| {
            let main = editor.buffer.selections().main();
            (main.anchor, main.head)
        })
    };
    cx.simulate_keystrokes("ctrl-right");
    let (_, word) = selected(cx);
    let mut seen = Vec::new();
    for keys in ["down", "down", "down", "down", "down", "up", "up", "up", "up", "up"] {
        cx.simulate_keystrokes(&format!("ctrl-shift-{keys}"));
        let (anchor, head) = selected(cx);
        assert_eq!(anchor, word);
        seen.push(head);
    }
    assert_eq!(seen, [8, 14, 15, 19, 19, 15, 14, 8, 0, 0]);
    cx.simulate_keystrokes("ctrl-shift-right");
    assert_eq!(selected(cx), (word, word));
    assert_eq!(editor.read_with(cx, |editor, _| editor.text().to_string()), text);
}

#[gpui_kit::test]
fn the_mouse_selects(cx: &mut TestAppContext) {
    let (editor, cx) = opened("one two\nthree", cx);
    let none = Modifiers::none();
    let place = at(&editor, 0, 4.2, cx);
    cx.simulate_click(place, none);
    assert_eq!(shown(&editor, cx), "one |two\nthree");
    let shift = at(&editor, 1, 1.9, cx);
    cx.simulate_click(shift, Modifiers::shift());
    assert_eq!(shown(&editor, cx), "one [two\nth]ree");
    cx.simulate_click(place, none);
    let other = at(&editor, 1, 0., cx);
    cx.simulate_click(other, Modifiers::control());
    assert_eq!(shown(&editor, cx), "one |two\n|three");
    let (from, to) = (at(&editor, 0, 1., cx), at(&editor, 1, 3., cx));
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    cx.simulate_mouse_move(to, MouseButton::Left, none);
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    assert_eq!(shown(&editor, cx), "o[ne two\nthr]ee");
    let gutter = at(&editor, 0, -3., cx);
    cx.simulate_click(gutter, none);
    assert_eq!(shown(&editor, cx), "[one two\n]three");
}

#[gpui_kit::test]
fn finds_goes_around_and_replaces(cx: &mut TestAppContext) {
    let (editor, cx) = opened("cat dog\ncat Cat", cx);
    cx.simulate_keystrokes("ctrl-f");
    cx.simulate_input("cat");
    cx.run_until_parked();
    assert_eq!(shown(&editor, cx), "[cat] dog\ncat Cat");
    cx.simulate_keystrokes("enter");
    assert_eq!(shown(&editor, cx), "cat dog\n[cat] Cat");
    cx.simulate_keystrokes("f3");
    assert_eq!(shown(&editor, cx), "cat dog\ncat [Cat]");
    cx.simulate_keystrokes("f3 shift-f3 shift-f3");
    assert_eq!(shown(&editor, cx), "cat dog\n[cat] Cat");
    cx.simulate_keystrokes("escape");
    cx.simulate_input("x");
    assert_eq!(shown(&editor, cx), "cat dog\nx| Cat");

    cx.simulate_keystrokes("ctrl-home ctrl-h");
    let with = editor.read_with(cx, |editor, _| editor.bar.as_ref().unwrap().with.clone());
    with.update_in(cx, |field, window, cx| {
        field.set_value("bird", window, cx);
        field.focus(window, cx);
    });
    cx.run_until_parked();
    // The first one only goes to the match.
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(shown(&editor, cx), "bird dog\nx [Cat]");
    cx.simulate_keystrokes("ctrl-alt-enter");
    cx.run_until_parked();
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.text().to_string()),
        "bird dog\nx bird"
    );
    cx.simulate_keystrokes("escape ctrl-z");
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.text().to_string()),
        "bird dog\nx Cat"
    );
}

#[gpui_kit::test]
fn goes_to_a_line_and_back(cx: &mut TestAppContext) {
    let (editor, cx) = opened(&"line\n".repeat(500), cx);
    cx.simulate_keystrokes("ctrl-g");
    cx.simulate_input("300:3");
    let caret = |cx: &mut VisualTestContext| editor.read_with(cx, |editor, _| (editor.caret(), editor.top_line()));
    let (at, top) = caret(cx);
    assert_eq!(at, (299, 2));
    assert!((200. ..299.).contains(&top), "{top}");
    cx.simulate_keystrokes("escape");
    assert_eq!(caret(cx).0, (0, 0));
    cx.simulate_keystrokes("ctrl-g");
    cx.simulate_input("9999");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("end");
    assert_eq!(caret(cx).0, (500, 3));
}

#[gpui_kit::test]
fn tells_what_happened_and_not_what_was_asked(cx: &mut TestAppContext) {
    let (editor, cx) = opened(&"line\n".repeat(500), cx);
    let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let told = events.clone();
    cx.update(|_, cx| {
        cx.subscribe(&editor, move |_, event: &EditorEvent, _| told.borrow_mut().push(*event))
            .detach();
    });
    editor.update(cx, |editor, cx| editor.set_top_line(100.5, cx));
    cx.run_until_parked();
    assert!(events.borrow().is_empty());
    assert_eq!(editor.read_with(cx, |editor, _| editor.top_line()), 100.5);
    cx.simulate_keystrokes("pagedown");
    assert!(events.borrow().contains(&EditorEvent::Moved) && events.borrow().contains(&EditorEvent::Scrolled));
    events.borrow_mut().clear();
    cx.simulate_input("x");
    assert_eq!(events.borrow()[..2], [EditorEvent::Changed, EditorEvent::Moved]);
}

#[gpui_kit::test]
fn long_lines_go_on_below(cx: &mut TestAppContext) {
    let (editor, cx) = opened(&"word ".repeat(400), cx);
    editor.update(cx, |editor, cx| editor.set_wrap(true, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("down end");
    let (line, column) = editor.read_with(cx, |editor, _| editor.caret());
    let columns = editor.read_with(cx, |editor, _| editor.layouts.wrap().unwrap());
    assert!(
        line == 0 && (columns..2 * columns + 5).contains(&column),
        "{column} of {columns}"
    );
    cx.simulate_keystrokes("home");
    let start = editor.read_with(cx, |editor, _| editor.caret_offset());
    assert!(start < column && start.is_multiple_of(5));
}

#[gpui_kit::test]
fn a_reload_can_be_undone_and_counts_as_saved(cx: &mut TestAppContext) {
    let (editor, cx) = opened("one\ntwo", cx);
    cx.simulate_keystrokes("down end");
    editor.update(cx, |editor, cx| editor.replace_all_text(Rope::from_str("one\n2"), cx));
    assert_eq!(shown(&editor, cx), "one\n2|");
    assert!(!editor.read_with(cx, |editor, _| editor.is_modified()));
    cx.simulate_keystrokes("ctrl-z");
    assert_eq!(shown(&editor, cx), "one\ntwo|");
    assert!(editor.read_with(cx, |editor, _| editor.is_modified()));
}

#[gpui_kit::test]
fn only_visible_text_is_prepared(cx: &mut TestAppContext) {
    let long = "x".repeat(1 << 20);
    let (editor, cx) = opened(&format!("{}{long}\nend", "a\n".repeat(100_000)), cx);
    cx.simulate_keystrokes("ctrl-end up");
    cx.run_until_parked();
    let caret = editor.read_with(cx, |editor, _| editor.caret());
    assert_eq!(caret, (100_000, 3));
    cx.simulate_keystrokes("end");
    cx.run_until_parked();
    cx.simulate_input("y");
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.caret(), (100_000, (1 << 20) + 1));
        assert!(editor.scroll.left > 1_000_000.);
    });
}

#[gpui_kit::test]
fn selections_out_of_the_text_are_put_into_it(cx: &mut TestAppContext) {
    let (editor, cx) = opened("é", cx);
    editor.update(cx, |editor, cx| {
        editor.set_selections(Selections::one(Selection::new(1, 99)), true, cx);
        assert_eq!(editor.selected(), (1, 1));
        editor.set_top_line(1e9, cx);
        editor.set_text_size(f32::NAN, cx);
    });
    cx.run_until_parked();
    assert_eq!(shown(&editor, cx), "[é]");
}

#[gpui_kit::test]
fn an_input_method_types_only_what_is_chosen(cx: &mut TestAppContext) {
    let (editor, cx) = opened("a\nb", cx);
    cx.simulate_keystrokes("ctrl-alt-down");
    editor.update_in(cx, |editor, window, cx| {
        editor.replace_and_mark_text_in_range(None, "^", None, window, cx);
        assert_eq!(editor.text(), "a\nb");
        assert_eq!(editor.marked_text_range(window, cx), Some(2..3));
        editor.replace_text_in_range(Some(2..3), "ê", window, cx);
        assert_eq!(editor.marked_text_range(window, cx), None);
    });
    assert_eq!(shown(&editor, cx), "ê|a\nê|b");
    cx.simulate_keystrokes("ctrl-z");
    assert_eq!(shown(&editor, cx), "|a\n|b");
}

#[gpui_kit::test]
fn the_wheel_and_the_bar_scroll(cx: &mut TestAppContext) {
    let (editor, cx) = opened(&"line\n".repeat(1000), cx);
    let top = |cx: &mut VisualTestContext| editor.read_with(cx, |editor, _| editor.top_line());
    let position = at(&editor, 1, 1., cx);
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Lines(point(0., -1.)),
        ..ScrollEvent::default()
    });
    assert_eq!(top(cx), 3.);
    let (track, thumb) = editor.read_with(cx, |editor, _| editor.view.unwrap().down.unwrap());
    let end = point(thumb.center().x, track.bottom());
    cx.simulate_mouse_down(thumb.center(), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
    assert_eq!(top(cx), 1000.);
    // The caret did not move, and comes back with a key.
    cx.simulate_keystrokes("right");
    assert_eq!(top(cx), 0.);
}

#[gpui_kit::test]
fn a_bare_one_is_as_high_as_its_text_and_can_be_left(cx: &mut TestAppContext) {
    let (editor, cx) = opened("one\ntwo", cx);
    let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let log = events.clone();
    cx.update(|_, cx| {
        cx.subscribe(&editor, move |_, event: &EditorEvent, _| log.borrow_mut().push(*event))
            .detach();
        editor.update(cx, |editor, cx| editor.set_bare(cx));
    });
    cx.run_until_parked();
    let height = |cx: &mut VisualTestContext| {
        editor.read_with(cx, |editor, _| {
            let view = editor.view.unwrap();
            view.bounds.size.height / view.metrics.cell.height
        })
    };
    assert!((2.0..2.3).contains(&height(cx)));
    cx.simulate_keystrokes("end enter x");
    cx.run_until_parked();
    assert!((3.0..3.3).contains(&height(cx)));
    assert!(events.borrow().contains(&EditorEvent::Resized));
    events.borrow_mut().clear();
    cx.simulate_keystrokes("up");
    assert!(
        !events
            .borrow()
            .iter()
            .any(|event| matches!(event, EditorEvent::Past(_)))
    );
    cx.simulate_keystrokes("up down down down");
    let past: Vec<_> = events
        .borrow()
        .iter()
        .copied()
        .filter(|event| matches!(event, EditorEvent::Past(_)))
        .collect();
    assert_eq!(past, [EditorEvent::Past(false), EditorEvent::Past(true)]);
}
