//! The view of the pages, in a window that is not there.

// Not the one of GPUI.
use core::prelude::v1::test;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::*;

use super::drawing::{Looks, draw};
use super::file::{Paper, Spot, Trouble};
use super::{PdfView, Piece};
use crate::contents::LightEvent;
use crate::route::Rect;
use crate::view::PreviewEvent;

/// A file of these objects. The first one is the catalog.
pub fn file(objects: &[String]) -> Vec<u8> {
    let mut text = String::from("%PDF-1.4\n");
    let mut places = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        places.push(text.len());
        text += &format!("{} 0 obj\n{object}\nendobj\n", index + 1);
    }
    let start = text.len();
    text += &format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for place in places {
        text += &format!("{place:010} 00000 n \n");
    }
    text += &format!(
        "trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{start}\n%%EOF",
        objects.len() + 1
    );
    text.into_bytes()
}

pub fn read(bytes: &[u8]) -> Paper {
    Paper::read(Arc::new(bytes.to_vec()), "").unwrap_or_else(|trouble| panic!("{trouble:?}"))
}

fn stream(content: &str, dict: &str) -> String {
    format!("<<{dict}/Length {}>>stream\n{content}\nendstream", content.len())
}

/// Pages of 600 × 300 points. Each has a red square at the bottom left, a text, and links to the last page and to the web.
/// The table of contents has an entry for every third page.
fn book(count: usize) -> Vec<u8> {
    let first_page = 6;
    let kids: String = (0..count).map(|index| format!("{} 0 R ", first_page + index)).collect();
    let entries = count.div_ceil(3);
    let first_entry = first_page + count;
    let content =
        "1 0 0 rg 0 0 50 50 re f 0 0 0 rg BT /F 20 Tf 100 200 Td (Quiet window) Tj 0 -40 Td (paper lantern) Tj ET";
    let mut objects = vec![
        "<</Type/Catalog/Pages 2 0 R/Outlines 5 0 R>>".to_owned(),
        format!("<</Type/Pages/Count {count}/Kids[{kids}]>>"),
        stream(content, ""),
        "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>".to_owned(),
        format!("<</First {first_entry} 0 R>>"),
    ];
    let last = count - 1;
    objects.extend((0..count).map(|_| {
        format!(
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 600 300]/Contents 3 0 R/Resources<</Font<</F 4 0 R>>>>/Annots[\
             <</Subtype/Link/Rect[300 200 400 250]/Dest[{last}/Fit]>>\
             <</Subtype/Link/Rect[450 200 550 250]/A<</S/URI/URI(https://example.org/)>>>>]>>"
        )
    }));
    objects.extend((0..entries).map(|index| {
        let next = if index + 1 < entries {
            format!("/Next {} 0 R", first_entry + index + 1)
        } else {
            String::new()
        };
        format!("<</Title(Part {index})/Dest[{}/XYZ 0 200 0]{next}>>", index * 3)
    }));
    file(&objects)
}

fn whole(paper: &Paper, page: usize) -> Rect {
    Rect {
        x: 0.,
        y: 0.,
        ..paper.pages[page]
    }
}

/// Blue first, as GPUI has it.
fn pixel(image: &RenderImage, x: usize, y: usize) -> [u8; 3] {
    let at = (y * image.size(0).width.0 as usize + x) * 4;
    let pixels = image.as_bytes(0).unwrap();
    [pixels[at], pixels[at + 1], pixels[at + 2]]
}

fn paint(content: &str, resources: &str, more: &[String], is_light: bool) -> Arc<RenderImage> {
    let mut objects = vec![
        "<</Type/Catalog/Pages 2 0 R>>".to_owned(),
        "<</Type/Pages/Count 1/Kids[3 0 R]>>".to_owned(),
        format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 150 75]/Contents 4 0 R/Resources<<{resources}>>>>"),
        stream(content, ""),
    ];
    objects.extend_from_slice(more);
    let paper = read(&file(&objects));
    draw(&paper, &Looks::default(), 0, whole(&paper, 0), 1., is_light).unwrap()
}

const NIGHT: [u8; 3] = [0x49, 0x3f, 0x36];

#[test]
fn a_page_is_white_or_a_slate() {
    let content = "1 0 0 rg 0 0 30 30 re f 0 g 60 0 30 30 re f";
    let light = paint(content, "", &[], true);
    assert_eq!((light.size(0).width.0, light.size(0).height.0), (200, 100));
    assert_eq!(pixel(&light, 10, 90), [0, 0, 255]);
    assert_eq!(pixel(&light, 100, 90), [0; 3]);
    assert_eq!(pixel(&light, 190, 10), [255; 3]);
    let dark = paint(content, "", &[], false);
    let close = |a: [u8; 3], b: [u8; 3]| (0..3).all(|part| a[part].abs_diff(b[part]) <= 2);
    assert!(close(pixel(&dark, 190, 10), NIGHT), "{:?}", pixel(&dark, 190, 10));
    assert!(pixel(&dark, 100, 90).iter().all(|part| *part > 220));
    let [blue, green, red] = pixel(&dark, 10, 90);
    assert!(red > 230 && blue < 150 && green < 150, "{red} {green} {blue}");
    // A page that is dark on paper stays as it is.
    let slide = paint("0 0 0.2 rg 0 0 150 75 re f 1 g 60 30 30 10 re f", "", &[], false);
    assert_eq!((pixel(&slide, 5, 5), pixel(&slide, 100, 53)), ([51, 0, 0], [255; 3]));
}

#[test]
fn pictures_keep_their_colours_and_scans_do_not() {
    let picture = |colour: &str| {
        let dict = "/Type/XObject/Subtype/Image/Width 2/Height 1/ColorSpace/DeviceRGB/BitsPerComponent 8/Filter/ASCIIHexDecode";
        stream(&format!("{}>", colour.repeat(2)), dict)
    };
    let resources = "/XObject<</P 5 0 R>>";
    let small = "q 40 0 0 40 0 0 cm /P Do Q 1 g 0 0 10 10 re f";
    let dark = paint(small, resources, &[picture("f0f0e0")], false);
    // The picture, a white box over it, and the paper.
    assert_eq!(pixel(&dark, 40, 60), [0xe0, 0xf0, 0xf0]);
    assert!(pixel(&dark, 5, 95)[0] < 90 && pixel(&dark, 150, 20)[0] < 90);
    // As large as the page, and light: it is paper.
    let all = "q 150 0 0 75 0 0 cm /P Do Q";
    assert!(pixel(&paint(all, resources, &[picture("f0f0e0")], false), 100, 50)[0] < 100);
    let photo = paint(all, resources, &[picture("4080c0")], false);
    assert_eq!(pixel(&photo, 100, 50), [0xc0, 0x80, 0x40]);
    // Through a round hole, only the hole has it.
    let clipped = "q 0 0 20 20 re W n 40 0 0 40 0 0 cm /P Do Q";
    let clipped = paint(clipped, resources, &[picture("f0f0e0")], false);
    assert_eq!(pixel(&clipped, 10, 90), [0xe0, 0xf0, 0xf0]);
    assert!(pixel(&clipped, 40, 60)[0] < 90);
}

#[test]
fn a_part_fits_into_its_page() {
    let paper = read(&book(1));
    let looks = Looks::default();
    let part = Rect {
        x: 20.,
        y: 320.,
        w: 60.,
        h: 70.,
    };
    for is_light in [true, false] {
        let near = draw(&paper, &looks, 0, part, 4., is_light).unwrap();
        assert_eq!((near.size(0).width.0, near.size(0).height.0), (240, 280));
        let all = draw(&paper, &looks, 0, whole(&paper, 0), 1., is_light).unwrap();
        for (x, y) in [(5, 5), (30, 60), (55, 60)] {
            assert_eq!(
                pixel(&near, x * 4 + 2, y * 4 + 2),
                pixel(&all, 20 + x, 320 + y),
                "{x} {y}"
            );
        }
    }
    assert!(draw(&paper, &looks, 9, part, 1., true).is_none());
}

#[test]
fn a_broken_file_is_only_a_message() {
    let trouble = |bytes: &[u8]| Paper::read(Arc::new(bytes.to_vec()), "").err();
    assert_eq!(trouble(b"%PDF-1.4 nothing"), Some(Trouble::Unreadable));
    let whole = book(3);
    // Cut anywhere, or with other bytes in it: never a crash.
    for cut in (0..whole.len()).step_by(97) {
        let mut broken = whole.clone();
        broken[cut] = b'<';
        for bytes in [&whole[..cut], &broken] {
            if let Ok(paper) = Paper::read(Arc::new(bytes.to_vec()), "") {
                for page in 0..paper.pages.len().min(2) {
                    draw(
                        &paper,
                        &Looks::default(),
                        page,
                        whole_or_small(&paper, page),
                        0.2,
                        false,
                    );
                    paper.links(page);
                }
            }
        }
    }
}

fn whole_or_small(paper: &Paper, page: usize) -> Rect {
    let own = whole(paper, page);
    Rect {
        w: own.w.min(2_000.),
        h: own.h.min(2_000.),
        ..own
    }
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..8 {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    }
}

fn open(bytes: Vec<u8>, cx: &mut TestAppContext) -> (Entity<PdfView>, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let (view, cx) = cx.add_window_view(|_, cx| PdfView::new(cx));
    cx.simulate_resize(size(px(1_200.), px(700.)));
    cx.update(|window, cx| window.focus(&view.focus_handle(cx), cx));
    view.update(cx, |view, cx| view.set_bytes(Arc::new(bytes), cx));
    settle(cx);
    (view, cx)
}

fn click(id: &'static str, cx: &mut VisualTestContext) {
    let place = cx.debug_bounds(id).unwrap_or_else(|| panic!("no {id}")).center();
    cx.simulate_click(place, Modifiers::none());
    settle(cx);
}

#[gpui_kit::test]
fn a_long_file_draws_only_what_is_seen(cx: &mut TestAppContext) {
    let (view, cx) = open(book(400), cx);
    let drawn = |cx: &mut VisualTestContext| view.read_with(cx, |view, _| (view.page(), view.drawn.len()));
    assert!(drawn(cx).1 > 0 && drawn(cx).1 < 8, "{:?}", drawn(cx));
    cx.simulate_keystrokes("end");
    settle(cx);
    assert!(drawn(cx).0 > 396 && drawn(cx).1 < 16, "{:?}", drawn(cx));
    cx.simulate_keystrokes("home");
    assert_eq!(drawn(cx).0, 0);
    // From very near only a part is drawn, as sharp as the screen.
    view.update(cx, |view, cx| {
        let at = view.stage.view.center();
        view.stage.zoom_by(100., at);
        cx.notify();
    });
    settle(cx);
    view.read_with(cx, |view, _| {
        let near = view.drawn.iter().find(|(piece, _)| piece.is_near).unwrap().1;
        assert_eq!(near.scale, view.stage.zoom * 2.);
        let all: usize = view.drawn.values().map(super::Drawn::bytes).sum();
        assert!(all < 300 << 20, "{all}");
    });
}

#[gpui_kit::test]
fn the_moon_changes_what_is_seen_first(cx: &mut TestAppContext) {
    let (view, cx) = open(book(30), cx);
    let told = Rc::new(RefCell::new(Vec::new()));
    let events = told.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event: &LightEvent, _| events.borrow_mut().push(event.0))
            .detach();
    });
    let looks = |cx: &mut VisualTestContext| {
        view.read_with(cx, |view, _| {
            let seen = view.seen();
            let ok = |page: &usize| {
                let piece = Piece {
                    page: *page,
                    is_near: false,
                };
                view.drawn[&piece].is_light == view.is_light
            };
            assert!(seen.iter().all(ok) && view.drawn.values().all(|drawn| drawn.is_light == view.is_light));
            view.is_light
        })
    };
    assert!(!looks(cx));
    click("moon", cx);
    assert!(looks(cx));
    assert_eq!(*told.borrow(), [true]);
}

#[gpui_kit::test]
fn the_contents_lead_and_follow(cx: &mut TestAppContext) {
    let (view, cx) = open(book(30), cx);
    let state = |cx: &mut VisualTestContext| {
        view.read_with(cx, |view, _| {
            let seen = view.stage.seen();
            (
                view.current(),
                (seen.y / (400. + super::file::GAP)).floor(),
                view.trail.len(),
            )
        })
    };
    // Nothing is marked above the first one.
    assert_eq!(state(cx).0, None);
    click("heading-4", cx);
    let (current, page, trail) = state(cx);
    assert_eq!((current, page, trail), (Some(4), 12., 1));
    // Reading on goes to the next one.
    for _ in 0..3 {
        cx.simulate_keystrokes("pagedown");
    }
    assert!(state(cx).0 > Some(4), "{:?}", state(cx));
    click("heading-9", cx);
    assert_eq!(state(cx).0, Some(9));
    cx.simulate_keystrokes("alt-left backspace");
    assert_eq!((state(cx).1, state(cx).2), (-1., 0));
    // The button puts it away, and brings it back. In a small window it is not there at first.
    click("contents", cx);
    assert!(cx.debug_bounds("heading-0").is_none());
    click("contents", cx);
    assert!(cx.debug_bounds("heading-0").is_some());
    view.update(cx, |view, _| view.contents = None);
    cx.simulate_resize(size(px(700.), px(700.)));
    settle(cx);
    assert!(cx.debug_bounds("heading-0").is_none());
}

#[gpui_kit::test]
fn links_go_there_or_ask_for_the_web(cx: &mut TestAppContext) {
    let (view, cx) = open(book(30), cx);
    let told = Rc::new(RefCell::new(Vec::new()));
    let events = told.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event: &PreviewEvent, _| {
            if let PreviewEvent::Open(address) = event {
                events.borrow_mut().push(address.clone());
            }
        })
        .detach();
    });
    click("link-0-1", cx);
    assert_eq!(*told.borrow(), ["https://example.org/"]);
    assert_eq!(view.read_with(cx, |view, _| view.page()), 0);
    click("link-0-0", cx);
    assert!(view.read_with(cx, |view, _| view.page()) >= 28);
    click("back", cx);
    assert_eq!(view.read_with(cx, |view, _| view.page()), 0);
    assert!(cx.debug_bounds("back").is_none());
}

#[gpui_kit::test]
fn text_is_chosen_copied_and_found(cx: &mut TestAppContext) {
    let (view, cx) = open(book(30), cx);
    let copied = |cx: &mut VisualTestContext| {
        cx.simulate_keystrokes("ctrl-c");
        settle(cx);
        cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()))
    };
    // In points of the first page, from its bottom.
    let at = |x: f32, y: f32, cx: &mut VisualTestContext| {
        view.read_with(cx, |view, _| {
            let place = Rect {
                x: -400. + x * super::file::POINT,
                y: (300. - y) * super::file::POINT,
                w: 0.,
                h: 0.,
            };
            view.stage.on_screen(place).origin
        })
    };
    let (from, to) = (at(101., 205., cx), at(140., 165., cx));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    assert_eq!(copied(cx).as_deref(), Some("Quiet window\npape"));
    cx.simulate_keystrokes("ctrl-a");
    let all = copied(cx).unwrap();
    assert_eq!(all.matches("Quiet window\npaper lantern").count(), 30);
    cx.simulate_keystrokes("escape ctrl-f");
    cx.simulate_input("WINDOW paper");
    settle(cx);
    let found = |cx: &mut VisualTestContext| {
        view.read_with(cx, |view, _| {
            let lit = view.found_on(0).len() + view.found_on(29).len();
            (view.is_finding(), lit, view.page())
        })
    };
    assert_eq!(found(cx), (true, 2, 0));
    // Back from the first one is the last one. Letters go into the field, and move nothing.
    cx.simulate_keystrokes("shift-enter");
    settle(cx);
    assert!(found(cx).2 >= 28);
    cx.simulate_keystrokes("f3");
    assert_eq!(found(cx).2, 0);
    cx.simulate_keystrokes("escape");
    assert_eq!(found(cx), (false, 0, 0));
}

/// Of 40 bits, made with reportlab: the password is `lamp`.
const LOCKED: &[u8] = include_bytes!("locked.pdf");

#[gpui_kit::test]
fn a_locked_file_asks_for_its_password(cx: &mut TestAppContext) {
    let (view, cx) = open(LOCKED.to_vec(), cx);
    let state = |cx: &mut VisualTestContext| view.read_with(cx, |view, _| (view.trouble, view.is_wrong, view.count()));
    assert_eq!(state(cx), (Some(Trouble::Locked), false, 0));
    click("password", cx);
    cx.simulate_input("candle");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(state(cx), (Some(Trouble::Locked), true, 0));
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input("lamp");
    click("unlock", cx);
    assert_eq!(state(cx), (None, false, 1));
    assert!(view.read_with(cx, |view, _| view.password.is_none() && view.bytes.is_none()));
}

#[gpui_kit::test]
fn the_width_follows_the_window_and_the_line_stays(cx: &mut TestAppContext) {
    let (view, cx) = open(book(30), cx);
    view.update(cx, |view, cx| {
        view.jump(Spot {
            page: 7,
            x: None,
            y: Some(50.),
        });
        cx.notify();
    });
    settle(cx);
    let state = |cx: &mut VisualTestContext| {
        view.read_with(cx, |view, _| {
            (
                view.stage.fits,
                view.stage.zoom,
                view.stage.corner.y,
                view.stage.seen().w,
            )
        })
    };
    let before = state(cx);
    cx.simulate_resize(size(px(600.), px(700.)));
    settle(cx);
    let after = state(cx);
    assert!(before.0 && after.0 && after.1 < before.1);
    assert!((before.2 - after.2).abs() < 1. && (before.3 - after.3).abs() < 1.);
}

#[test]
fn a_file_that_must_not_be_printed_is_known() {
    let may_print = |bytes: &[u8]| Paper::read(Arc::new(bytes.to_vec()), "").unwrap().may_print();
    assert!(!may_print(include_bytes!("forbidden.pdf")));
    assert!(may_print(include_bytes!("../../../../app/assets/demo/lamps.pdf")));
    // This one has its rights in an object of its own.
    let locked = Paper::read(Arc::new(LOCKED.to_vec()), "lamp").unwrap();
    assert_eq!(locked.rights(), Some(-4));
}
