// Not the one of GPUI, whose own needs it.
use core::prelude::v1::test;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::*;
use ropey::Rope;

use crate::document::Leaf;
use crate::part::Caret;
use crate::view::{Preview, PreviewEvent};

type Events = Rc<RefCell<Vec<PreviewEvent>>>;

fn open(cx: &mut TestAppContext) -> (Entity<Preview>, Events, &mut VisualTestContext) {
    let (view, cx) = cx.add_window_view(Preview::new);
    let events = Events::default();
    let log = events.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event: &PreviewEvent, _| {
            log.borrow_mut().push(event.clone());
        })
        .detach();
    });
    (view, events, cx)
}

fn show(view: &Entity<Preview>, text: &str, base: Option<&Path>, cx: &mut VisualTestContext) {
    let base = base.map(Path::to_owned);
    view.update(cx, |view, cx| view.set_text(Rope::from_str(text), base, cx));
    settle(cx);
}

fn settle(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
}

fn line(view: &Entity<Preview>, cx: &mut VisualTestContext) -> f32 {
    view.read_with(cx, |view, _| view.line().expect("a line"))
}

/// Sections of six lines.
fn sections(count: usize) -> String {
    (0..count)
        .map(|n| format!("## Part {n}\n\nSome text of part {n}.\n\n- an item\n\n"))
        .collect()
}

#[gpui_kit::test]
fn follows_the_editor_without_an_answer(cx: &mut TestAppContext) {
    let (view, events, cx) = open(cx);
    show(&view, &sections(300), None, cx);
    // Down, up again, and to rows that were never drawn.
    for wanted in [600., 605.5, 603.2, 12., 1_201.3, 0.] {
        view.update(cx, |view, cx| view.scroll_to_line(wanted, cx));
        settle(cx);
        let got = line(&view, cx);
        assert!((got - wanted).abs() < 0.1, "{wanted}: {got}");
    }
    assert_eq!(*events.borrow(), []);
}

#[gpui_kit::test]
fn a_line_can_be_wanted_before_the_text_is_read(cx: &mut TestAppContext) {
    let (view, events, cx) = open(cx);
    view.update(cx, |view, cx| {
        view.set_text(Rope::from_str(&sections(100)), None, cx);
        view.scroll_to_line(300., cx);
    });
    settle(cx);
    assert!((line(&view, cx) - 300.).abs() < 0.1);
    assert_eq!(*events.borrow(), []);
}

#[gpui_kit::test]
fn tells_where_the_user_scrolls(cx: &mut TestAppContext) {
    let (view, events, cx) = open(cx);
    show(&view, &sections(100), None, cx);
    view.update_in(cx, |view, window, cx| {
        window.focus(&view.focus_handle(cx), cx);
    });
    cx.simulate_keystrokes("pagedown");
    settle(cx);
    let first = events.borrow().last().cloned();
    let Some(PreviewEvent::Scrolled(first)) = first else {
        panic!("no event: {first:?}")
    };
    assert!(first > 5. && (first - line(&view, cx)).abs() < 0.1);
    cx.simulate_event(ScrollEvent {
        position: point(px(100.), px(100.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(-300.))),
        ..ScrollEvent::default()
    });
    settle(cx);
    let Some(PreviewEvent::Scrolled(second)) = events.borrow().last().cloned() else {
        panic!("no event")
    };
    assert!(second > first);
    cx.simulate_keystrokes("home");
    settle(cx);
    assert_eq!(events.borrow().last(), Some(&PreviewEvent::Scrolled(0.)));
}

#[gpui_kit::test]
fn typing_keeps_the_place(cx: &mut TestAppContext) {
    let (view, events, cx) = open(cx);
    let text = sections(300);
    show(&view, &text, None, cx);
    view.update(cx, |view, cx| view.scroll_to_line(902.4, cx));
    settle(cx);
    let before = view.read_with(cx, |view, _| view.list_place());

    // In the very row that is at the top.
    let typed = text.replace("text of part 150.", "text of part 150, and more");
    show(&view, &typed, None, cx);
    assert_eq!(view.read_with(cx, |view, _| view.list_place()), before);

    // A new row far above moves the number of the row, not the picture.
    show(&view, &format!("New\n\n{typed}"), None, cx);
    let after = view.read_with(cx, |view, _| view.list_place());
    assert_eq!(after, (before.0 + 1, before.1));
    assert_eq!(*events.borrow(), []);
}

#[gpui_kit::test]
fn the_newest_text_wins(cx: &mut TestAppContext) {
    let (view, _, cx) = open(cx);
    show(&view, "# old\n", None, cx);
    view.update(cx, |view, cx| {
        for n in 0..20 {
            view.set_text(Rope::from_str(&format!("# {n}\n\nx")), None, cx);
        }
    });
    settle(cx);
    view.read_with(cx, |view, _| {
        assert_eq!(view.document().rows.len(), 2);
        assert!(view.document().anchors.contains_key("19"));
    });
}

#[gpui_kit::test]
fn code_that_did_not_change_is_kept(cx: &mut TestAppContext) {
    let (view, _, cx) = open(cx);
    show(&view, "a\n\n```rust\nlet a = 1;\n```\n", None, cx);
    let code = |view: &Entity<Preview>, cx: &mut VisualTestContext| {
        view.read_with(cx, |view, _| match &view.document().rows[1].leaf {
            Leaf::Code { code, .. } => code.clone(),
            _ => panic!("no code"),
        })
    };
    let before = code(&view, cx);
    assert!(before.colours().is_some_and(|lines| !lines[0].is_empty()));
    show(&view, "ab\n\n```rust\nlet a = 1;\n```\n", None, cx);
    assert!(std::sync::Arc::ptr_eq(&before, &code(&view, cx)));
    show(&view, "ab\n\n```rust\nlet ab = 1;\n```\n", None, cx);
    assert!(code(&view, cx).colours().is_some());
}

#[gpui_kit::test]
fn a_click_on_a_link_only_tells(cx: &mut TestAppContext) {
    let (view, events, cx) = open(cx);
    let base = std::env::temp_dir();
    let text = format!(
        "[wwwwwwwwwwwwwwwwwwww](https://a.b/c)\n\n{}\n# Far away\n",
        "text\n\n".repeat(200)
    );
    show(&view, &text, Some(&base), cx);
    let window = cx.update(|window, _| window.viewport_size());
    let left = (window.width - px(820.)).max(px(56.)) / 2.;
    cx.simulate_click(point(left + px(30.), px(38.)), Modifiers::none());
    settle(cx);
    assert_eq!(*events.borrow(), [PreviewEvent::Open("https://a.b/c".into())]);
    events.borrow_mut().clear();

    view.update(cx, |view, cx| {
        view.follow("other%20one.md#part", cx);
        view.follow(r"\\server\share\a.md", cx);
        view.follow("javascript:alert(1)", cx);
    });
    settle(cx);
    let other = base.join("other one.md").to_string_lossy().into_owned();
    assert_eq!(*events.borrow(), [PreviewEvent::Open(other)]);
    events.borrow_mut().clear();

    view.update(cx, |view, cx| view.follow("#Far-Away", cx));
    settle(cx);
    assert!(
        matches!(events.borrow()[..], [PreviewEvent::Scrolled(line)] if line > 100.),
        "{events:?}"
    );
}

#[gpui_kit::test]
fn reads_only_pictures_of_this_computer(cx: &mut TestAppContext) {
    let (view, _, cx) = open(cx);
    let folder = tempfile::tempdir().unwrap();
    image::RgbaImage::new(30, 20)
        .save(folder.path().join("a b.png"))
        .unwrap();
    let text =
        "![one](a%20b.png)\n\n![two](https://a.b/c.png)\n\n![three](//server/share/c.png)\n\n<img src=\"none.png\">\n";
    show(&view, text, Some(folder.path()), cx);
    view.read_with(cx, |view, _| {
        let mut asked = view.picture_paths();
        asked.sort();
        assert_eq!(
            asked,
            [
                (folder.path().join("a b.png"), true),
                (folder.path().join("none.png"), false)
            ]
        );
    });
}

#[gpui_kit::test]
fn a_picture_that_comes_late_does_not_move_the_line(cx: &mut TestAppContext) {
    let (view, events, cx) = open(cx);
    let folder = tempfile::tempdir().unwrap();
    image::RgbaImage::new(500, 5_000)
        .save(folder.path().join("a.png"))
        .unwrap();
    let text = format!("{}![a](a.png)\n", sections(30));
    view.update(cx, |view, cx| {
        view.set_text(Rope::from_str(&text), Some(folder.path().into()), cx);
        // There is less than one page after it, without the picture.
        view.scroll_to_line(178., cx);
    });
    settle(cx);
    settle(cx);
    view.read_with(cx, |view, _| assert!(view.picture_paths()[0].1));
    assert!((line(&view, cx) - 178.).abs() < 0.1);
    assert_eq!(*events.borrow(), []);
}

#[gpui_kit::test]
fn a_long_text_draws_only_what_is_visible(cx: &mut TestAppContext) {
    let (view, _, cx) = open(cx);
    let text = sections(30_000);
    assert!(text.len() > 1 << 20);
    show(&view, &text, None, cx);
    view.read_with(cx, |view, _| {
        assert_eq!(view.document().rows.len(), 90_000);
        assert!(view.measured() < 200, "{}", view.measured());
    });
}

#[gpui_kit::test]
fn every_kind_of_row_can_be_drawn(cx: &mut TestAppContext) {
    let (view, _, cx) = open(cx);
    let text = include_str!("../examples/everything.md");
    show(&view, text, None, cx);
    let lines = text.lines().count();
    for line in (0..lines).step_by(5) {
        view.update(cx, |view, cx| view.scroll_to_line(line as f32, cx));
        settle(cx);
    }
    view.update(cx, |view, cx| view.set_text_size(30., cx));
    settle(cx);
    show(&view, "", None, cx);
    view.read_with(cx, |view, _| assert!(view.document().rows.is_empty()));
}

/// What stands in the page for the editor.
struct Written;

impl Render for Written {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w_full().h(px(77.))
    }
}

#[gpui_kit::test]
fn a_click_asks_to_write_in_its_block(cx: &mut TestAppContext) {
    let (view, events, cx) = open(cx);
    show(&view, "# Title\n\nSome text\nof two lines\n\n- [ ] task\n", None, cx);
    let middle = |view: &Entity<Preview>, row: usize, cx: &mut VisualTestContext| {
        view.read_with(cx, |view, _| view.row_bounds(row).expect("a visible row").center())
    };
    let at = middle(&view, 1, cx);
    cx.simulate_click(at, Modifiers::none());
    let Some(PreviewEvent::Write { lines, caret }) = events.borrow_mut().pop() else {
        panic!("no event")
    };
    assert_eq!(lines, 2..5);
    assert!(matches!(caret, Caret::After(..)), "{caret:?}");

    // The row makes room for the editor, and comes back.
    let view_of = cx.update(|_, cx| cx.new(|_| Written));
    let before = middle(&view, 2, cx).y;
    view.update(cx, |view, cx| view.show_part(lines, view_of.into(), cx));
    settle(cx);
    assert!(middle(&view, 2, cx).y > before);
    view.update(cx, |view, cx| view.end_part(cx));
    settle(cx);
    assert_eq!(middle(&view, 2, cx).y, before);

    // The box of the task, not its text. The page is 820 wide, in the middle.
    let row = view.read_with(cx, |view, _| view.row_bounds(2).unwrap());
    events.borrow_mut().clear();
    cx.simulate_click(
        point(row.center().x - px(410. - 17.), row.bottom() - px(12.)),
        Modifiers::none(),
    );
    assert_eq!(*events.borrow(), [PreviewEvent::Check(5)]);

    // Behind the text.
    events.borrow_mut().clear();
    let below = middle(&view, 3, cx);
    cx.simulate_click(below, Modifiers::none());
    let wanted = PreviewEvent::Write {
        lines: 6..6,
        caret: Caret::Start,
    };
    assert_eq!(*events.borrow(), [wanted]);
}

#[gpui_kit::test]
fn a_line_that_is_not_read_yet_is_written_in_later(cx: &mut TestAppContext) {
    let (view, events, cx) = open(cx);
    view.update(cx, |view, cx| {
        view.set_text(Rope::from_str("one\n\ntwo\n"), None, cx);
        view.write_at(2, Caret::End, cx);
    });
    assert!(events.borrow().is_empty());
    settle(cx);
    let wanted = PreviewEvent::Write {
        lines: 2..3,
        caret: Caret::End,
    };
    assert_eq!(*events.borrow(), [wanted]);
}
