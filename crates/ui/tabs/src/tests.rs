// Not everything: GPUI has a `test` macro of its own.
use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    Bounds, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent,
    TestAppContext, VisualTestContext, point, px, size,
};

use crate::{HEIGHT, Tab, TabBar, TabEvent};

type Events = Rc<RefCell<Vec<TabEvent>>>;

fn tabs(ids: impl IntoIterator<Item = u64>) -> Vec<Tab> {
    let tab = |id| Tab {
        id,
        title: format!("A long title for the text {id}.md").into(),
        hint: format!("/folder/{id}").into(),
        modified: id == 2,
    };
    ids.into_iter().map(tab).collect()
}

/// 800 pixels wide, with the tabs 1 to `count`; the first is active.
fn open(count: u64, cx: &mut TestAppContext) -> (Entity<TabBar>, Events, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let (bar, cx) = cx.add_window_view(|_, cx| TabBar::new(cx));
    cx.simulate_resize(size(px(800.), px(400.)));
    let events = Events::default();
    let seen = events.clone();
    cx.update(|_, cx| {
        cx.subscribe(&bar, move |_, event, _| seen.borrow_mut().push(event.clone()))
            .detach();
        bar.update(cx, |bar, cx| bar.set_tabs(tabs(1..=count), 1, cx));
    });
    cx.run_until_parked();
    (bar, events, cx)
}

fn bounds(name: impl Into<String>, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    let name: String = name.into();
    cx.debug_bounds(name.clone().leak())
        .unwrap_or_else(|| panic!("no {name}"))
}

fn middle(name: impl Into<String>, cx: &mut VisualTestContext) -> Point<Pixels> {
    bounds(name, cx).center()
}

fn click(name: impl Into<String>, cx: &mut VisualTestContext) {
    let place = middle(name, cx);
    cx.simulate_click(place, Modifiers::default());
}

/// The whole tab is between the arrows and the buttons.
fn is_in_view(id: u64, cx: &mut VisualTestContext) -> bool {
    let (tab, strip) = (bounds(format!("tab {id}"), cx), bounds("strip", cx));
    tab.left() >= strip.left() - px(0.5) && tab.right() <= strip.right() + px(0.5)
}

#[gpui_kit::test]
fn a_press_selects(cx: &mut TestAppContext) {
    let (_, events, cx) = open(3, cx);
    let second = middle("tab 2", cx);
    cx.simulate_mouse_down(second, MouseButton::Left, Modifiers::default());
    assert_eq!(*events.borrow(), [TabEvent::Select(2)]);
    cx.simulate_mouse_up(second, MouseButton::Left, Modifiers::default());
    // The active one stays.
    click("tab 1", cx);
    assert_eq!(events.borrow().len(), 1);
}

#[gpui_kit::test]
fn the_cross_and_the_middle_button_close(cx: &mut TestAppContext) {
    let (_, events, cx) = open(3, cx);
    click("close 2", cx);
    let third = middle("tab 3", cx);
    cx.simulate_mouse_down(third, MouseButton::Middle, Modifiers::default());
    cx.simulate_mouse_up(third, MouseButton::Middle, Modifiers::default());
    // The right button does nothing.
    cx.simulate_mouse_down(third, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(third, MouseButton::Right, Modifiers::default());
    assert_eq!(*events.borrow(), [TabEvent::Close(2), TabEvent::Close(3)]);
}

#[gpui_kit::test]
fn the_arrows_go_around(cx: &mut TestAppContext) {
    let (bar, events, cx) = open(3, cx);
    click("next", cx);
    click("previous", cx);
    assert_eq!(*events.borrow(), [TabEvent::Select(2), TabEvent::Select(3)]);
    bar.update(cx, |bar, cx| bar.set_tabs(tabs([1]), 1, cx));
    cx.run_until_parked();
    click("next", cx);
    bar.update(cx, |bar, cx| bar.set_tabs(Vec::new(), 0, cx));
    cx.run_until_parked();
    click("previous", cx);
    click("all", cx);
    assert_eq!(events.borrow().len(), 2);
}

fn drag(from: Point<Pixels>, to: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(from + point(px(8.), px(0.)), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
}

#[gpui_kit::test]
fn a_dragged_tab_moves(cx: &mut TestAppContext) {
    let (bar, events, cx) = open(3, cx);
    let places = [1, 2, 3].map(|id| middle(format!("tab {id}"), cx));
    let side = point(px(20.), px(0.));
    for (from, to, expected) in [
        (0, places[2] + side, Some((1, 2))),
        (0, places[2] - side, Some((1, 1))),
        (2, places[0] - side, Some((3, 0))),
        // On either side of itself.
        (1, places[1] + side, None),
        (1, places[0] + side, None),
        (1, places[2] - side, None),
    ] {
        drag(places[from], to, cx);
        bar.read_with(cx, |bar, _| assert!(bar.landing.is_some()));
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        let moved = events.borrow_mut().drain(..).find_map(|event| match event {
            TabEvent::Move { id, to } => Some((id, to)),
            _ => None,
        });
        assert_eq!(moved, expected);
        bar.read_with(cx, |bar, _| assert_eq!(bar.landing, None));
    }
}

#[gpui_kit::test]
fn a_tab_dropped_elsewhere_stays(cx: &mut TestAppContext) {
    let (bar, events, cx) = open(3, cx);
    let (first, third) = (middle("tab 1", cx), middle("tab 3", cx));
    drag(first, third, cx);
    let below = third + point(px(0.), px(200.));
    cx.simulate_mouse_move(below, MouseButton::Left, Modifiers::default());
    bar.read_with(cx, |bar, _| assert_eq!(bar.landing, None));
    cx.simulate_mouse_up(below, MouseButton::Left, Modifiers::default());
    assert!(events.borrow().is_empty());
}

#[gpui_kit::test]
fn the_active_tab_comes_into_view(cx: &mut TestAppContext) {
    let (bar, _, cx) = open(30, cx);
    assert!(is_in_view(1, cx) && !is_in_view(30, cx));
    for active in [30, 1, 15] {
        bar.update(cx, |bar, cx| bar.set_tabs(tabs(1..=30), active, cx));
        cx.run_until_parked();
        assert!(is_in_view(active, cx), "{active}");
    }
    // A new one at the end, in the same step.
    bar.update(cx, |bar, cx| bar.set_tabs(tabs(1..=31), 31, cx));
    cx.run_until_parked();
    assert!(is_in_view(31, cx));
    // Still after the window became smaller.
    cx.simulate_resize(size(px(500.), px(400.)));
    cx.run_until_parked();
    assert!(is_in_view(31, cx));
}

#[gpui_kit::test]
fn the_wheel_scrolls_and_a_change_of_the_text_does_not(cx: &mut TestAppContext) {
    let (bar, _, cx) = open(30, cx);
    let position = middle("strip", cx);
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(-400.))),
        ..Default::default()
    });
    assert!(!is_in_view(1, cx));
    bar.update(cx, |bar, cx| {
        let mut changed = tabs(1..=30);
        changed[0].modified = true;
        bar.set_tabs(changed, 1, cx);
    });
    cx.run_until_parked();
    assert!(!is_in_view(1, cx));
}

#[gpui_kit::test]
fn a_double_click_beside_the_tabs_opens_one(cx: &mut TestAppContext) {
    let (_, events, cx) = open(1, cx);
    let position = middle("empty", cx);
    cx.simulate_click(position, Modifiers::default());
    assert!(events.borrow().is_empty());
    cx.simulate_event(MouseDownEvent {
        position,
        button: MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
    cx.simulate_event(MouseUpEvent {
        position,
        button: MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
    click("new", cx);
    assert_eq!(*events.borrow(), [TabEvent::New, TabEvent::New]);
}

#[gpui_kit::test]
fn the_middle_button_beside_the_tabs_opens_one(cx: &mut TestAppContext) {
    let (bar, events, cx) = open(2, cx);
    let (tab, empty) = (middle("tab 2", cx), middle("empty", cx));
    let press = |button, from, to, cx: &mut VisualTestContext| {
        cx.simulate_mouse_down(from, button, Modifiers::default());
        cx.simulate_mouse_up(to, button, Modifiers::default());
    };
    press(MouseButton::Middle, empty, empty, cx);
    assert_eq!(*events.borrow(), [TabEvent::New]);
    // Neither the other button, nor a press that starts or ends on a tab.
    press(MouseButton::Right, empty, empty, cx);
    press(MouseButton::Middle, tab, empty, cx);
    press(MouseButton::Middle, empty, tab, cx);
    assert_eq!(events.borrow().len(), 1);
    // On a tab it closes that one and opens none.
    press(MouseButton::Middle, tab, tab, cx);
    assert_eq!(*events.borrow(), [TabEvent::New, TabEvent::Close(2)]);
    // There is room for it at the end of a full bar.
    bar.update(cx, |bar, cx| bar.set_tabs(tabs(1..=30), 30, cx));
    cx.run_until_parked();
    assert!(bounds("empty", cx).size.width >= px(20.));
}

#[gpui_kit::test]
fn the_list_goes_to_a_tab(cx: &mut TestAppContext) {
    let (bar, events, cx) = open(30, cx);
    click("all", cx);
    let list = bounds("list", cx);
    assert!(list.top() >= px(HEIGHT - 1.) && list.right() <= px(800.) && list.bottom() <= px(400.));
    click("row 4", cx);
    assert_eq!(*events.borrow(), [TabEvent::Select(4)]);
    assert!(cx.debug_bounds("list").is_none());
    // It opens at the active tab.
    bar.update(cx, |bar, cx| bar.set_tabs(tabs(1..=30), 30, cx));
    cx.run_until_parked();
    click("all", cx);
    let (list, row) = (bounds("list", cx), bounds("row 30", cx));
    assert!(row.bottom() <= list.bottom());
    // The button closes it, and so does a click beside it, which does nothing else.
    click("all", cx);
    assert!(cx.debug_bounds("list").is_none());
    click("all", cx);
    click("new", cx);
    assert!(cx.debug_bounds("list").is_none());
    assert_eq!(events.borrow().len(), 1);
}

#[gpui_kit::test]
fn the_button_to_forget_turns_on_and_off(cx: &mut TestAppContext) {
    let (bar, events, cx) = open(3, cx);
    click("forget", cx);
    click("forget", cx);
    assert_eq!(*events.borrow(), [TabEvent::Forget(true), TabEvent::Forget(false)]);
    // What the program says is no event.
    bar.update(cx, |bar, cx| bar.set_forget(true, cx));
    cx.run_until_parked();
    assert_eq!(events.borrow().len(), 2);
    click("forget", cx);
    assert_eq!(events.borrow().last(), Some(&TabEvent::Forget(false)));
}

#[gpui_kit::test]
fn the_button_to_save_turns_on_and_off(cx: &mut TestAppContext) {
    let (bar, events, cx) = open(3, cx);
    click("auto-save", cx);
    assert!(bar.read_with(cx, |bar, _| bar.auto_save && !bar.forget));
    click("auto-save", cx);
    assert_eq!(*events.borrow(), [TabEvent::AutoSave(true), TabEvent::AutoSave(false)]);
}

#[gpui_kit::test]
fn the_button_asks_for_updates(cx: &mut TestAppContext) {
    let (bar, events, cx) = open(3, cx);
    click("update", cx);
    bar.update(cx, |bar, cx| bar.set_update(Some("Version 9".into()), cx));
    cx.run_until_parked();
    click("update", cx);
    assert_eq!(*events.borrow(), [TabEvent::Update, TabEvent::Update]);
}
