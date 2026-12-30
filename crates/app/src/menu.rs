//! The menu bar and every list that opens over the window.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui_kit::{prelude::*, *};
use ui_kit::theme;

use crate::command::Command;

const ROW: f32 = 24.;
const WIDTH: f32 = 286.;

#[derive(Clone)]
pub enum Item {
    Do {
        label: SharedString,
        keys: &'static str,
        command: Command,
        enabled: bool,
        checked: bool,
    },
    More {
        label: SharedString,
        items: Vec<Item>,
    },
    Title(SharedString),
    Line,
}

impl Item {
    pub fn new(label: impl Into<SharedString>, keys: &'static str, command: Command) -> Self {
        Self::Do {
            label: label.into(),
            keys,
            command,
            enabled: true,
            checked: false,
        }
    }

    pub fn enabled(mut self, on: bool) -> Self {
        if let Self::Do { enabled, .. } = &mut self {
            *enabled = on;
        }
        self
    }

    pub fn checked(mut self, on: bool) -> Self {
        if let Self::Do { checked, .. } = &mut self {
            *checked = on;
        }
        self
    }

    fn can_be_chosen(&self) -> bool {
        match self {
            Self::Do { enabled, .. } => *enabled,
            Self::More { items, .. } => !items.is_empty(),
            _ => false,
        }
    }
}

pub enum MenuEvent {
    Chosen(Command),
    Closed,
    /// Left or right of the menu bar.
    Beside(isize),
}

/// One open list.
pub struct Menu {
    items: Vec<Item>,
    at: Point<Pixels>,
    anchor: Anchor,
    selected: Option<usize>,
    /// The open list beside a row, with its own selection.
    inside: Option<(usize, Option<usize>)>,
    /// Where that list was drawn: a click there is not outside.
    inside_at: Rc<Cell<Bounds<Pixels>>>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    /// A long list stands in two columns: nothing of it hides under its edge.
    two_columns: bool,
}

impl EventEmitter<MenuEvent> for Menu {}

impl Focusable for Menu {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn step(items: &[Item], from: Option<usize>, by: isize) -> Option<usize> {
    let count = items.len() as isize;
    let first = from.map_or(if by > 0 { -1 } else { count }, |from| from as isize);
    (1..=count)
        .map(|steps| (first + by * steps).rem_euclid(count) as usize)
        .find(|index| items[*index].can_be_chosen())
}

impl Menu {
    pub fn new(items: Vec<Item>, at: Point<Pixels>, anchor: Anchor, cx: &mut Context<Self>) -> Self {
        let scroll = ScrollHandle::new();
        let checked = items
            .iter()
            .position(|item| matches!(item, Item::Do { checked: true, .. }));
        if let Some(index) = checked.filter(|index| *index > 12) {
            scroll.scroll_to_item(index);
        }
        Self {
            items,
            at,
            anchor,
            selected: None,
            inside: None,
            inside_at: Rc::default(),
            focus: cx.focus_handle(),
            scroll,
            two_columns: false,
        }
    }

    pub fn in_two_columns(mut self) -> Self {
        self.two_columns = true;
        self
    }

    fn show(&self, index: usize) {
        if self.two_columns {
            // The scrolled children are the columns, not the rows.
            let row = index % self.items.len().div_ceil(2);
            let below = px((row + 2) as f32 * ROW) - self.scroll.bounds().size.height;
            self.scroll.set_offset(point(px(0.), -below.max(px(0.))));
        } else {
            self.scroll.scroll_to_item(index);
        }
    }

    fn choose(&mut self, item: Item, cx: &mut Context<Self>) {
        if let Item::Do {
            command, enabled: true, ..
        } = item
        {
            cx.emit(MenuEvent::Chosen(command));
        }
    }

    fn inner(&self) -> Option<&[Item]> {
        match self.items.get(self.inside?.0)? {
            Item::More { items, .. } => Some(items),
            _ => None,
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let by = match event.keystroke.key.as_str() {
            "down" => 1,
            "up" => -1,
            "escape" => {
                if self.inside.take().is_none() {
                    cx.emit(MenuEvent::Closed);
                }
                0
            }
            "left" => {
                if self.inside.take().is_none() {
                    cx.emit(MenuEvent::Beside(-1));
                }
                0
            }
            "right" => {
                match self.selected {
                    Some(index) if self.inside.is_none() && matches!(self.items[index], Item::More { .. }) => {
                        let Item::More { items, .. } = &self.items[index] else {
                            return;
                        };
                        self.inside = Some((index, step(items, None, 1)));
                    }
                    _ => cx.emit(MenuEvent::Beside(1)),
                }
                0
            }
            "enter" => {
                let item = match self.inside {
                    Some((_, inner)) => inner.and_then(|index| self.inner()?.get(index).cloned()),
                    None => self.selected.and_then(|index| self.items.get(index).cloned()),
                };
                if let Some(item) = item {
                    self.choose(item, cx);
                }
                0
            }
            _ => 0,
        };
        if by != 0 {
            if let Some((row, inner)) = self.inside {
                let next = self.inner().and_then(|items| step(items, inner, by));
                self.inside = Some((row, next));
            } else {
                self.selected = step(&self.items, self.selected, by);
                if let Some(index) = self.selected {
                    self.show(index);
                }
            }
        }
        cx.notify();
    }

    fn rows(&self, items: &[Item], selected: Option<usize>, is_inner: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let row = |index: usize, item: &Item, cx: &mut Context<Self>| {
            let is_lit = selected == Some(index) && item.can_be_chosen();
            let chosen = item.clone();
            div()
                .id((if is_inner { "inner" } else { "item" }, index))
                .relative()
                .flex_none()
                .h(px(ROW))
                .mx(px(4.))
                .pl(px(28.))
                .pr(px(10.))
                .rounded(px(3.))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(24.))
                .whitespace_nowrap()
                .text_color(if item.can_be_chosen() {
                    theme::menu_text()
                } else {
                    theme::menu_faint()
                })
                .when(is_lit, |row| row.bg(theme::menu_hover()))
                .on_mouse_move(cx.listener(move |menu, _, _, cx| {
                    let before = (menu.selected, menu.inside);
                    if is_inner {
                        if let Some((_, inner)) = &mut menu.inside {
                            *inner = Some(index);
                        }
                    } else {
                        menu.selected = Some(index);
                        if menu.inside.is_none_or(|(row, _)| row != index) {
                            let opens = matches!(menu.items[index], Item::More { .. });
                            menu.inside = opens.then_some((index, None));
                        }
                    }
                    if before != (menu.selected, menu.inside) {
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |menu, _, _, cx| menu.choose(chosen.clone(), cx)))
        };
        let rows = items.iter().enumerate().map(|(index, item)| match item {
            Item::Line => div()
                .flex_none()
                .h(px(1.))
                .mx(px(8.))
                .my(px(5.))
                .bg(theme::border())
                .into_any_element(),
            Item::Title(title) => div()
                .flex_none()
                .px(px(12.))
                .pt(px(6.))
                .pb(px(3.))
                .text_color(theme::menu_faint())
                .child(title.clone())
                .into_any_element(),
            Item::Do {
                label, keys, checked, ..
            } => row(index, item, cx)
                .when(*checked, |row| {
                    row.child(div().absolute().left(px(10.)).text_color(theme::accent()).child("✓"))
                })
                .child(div().overflow_hidden().text_ellipsis().child(label.clone()))
                .child(div().flex_none().child(*keys))
                .into_any_element(),
            Item::More { label, .. } => {
                let list = self
                    .inside
                    .filter(|(open, _)| !is_inner && *open == index)
                    .map(|(_, inner)| self.inner_list(inner, cx));
                row(index, item, cx)
                    .child(label.clone())
                    .child("›")
                    .children(list)
                    .into_any_element()
            }
        });
        rows.collect()
    }

    fn inner_list(&self, selected: Option<usize>, cx: &mut Context<Self>) -> AnyElement {
        let items = self.inner().unwrap_or_default().to_vec();
        let at = self.inside_at.clone();
        let place = canvas(move |bounds, _, _| at.set(bounds), |_, (), _, _| ())
            .absolute()
            .top_0()
            .left_0()
            .size_full();
        let list = sheet()
            .relative()
            .max_w(px(560.))
            .child(place)
            .children(self.rows(&items, selected, true, cx));
        div()
            .absolute()
            .top(px(-5.))
            .left(relative(1.))
            .child(deferred(anchored().snap_to_window().child(list)).with_priority(3))
            .into_any_element()
    }
}

fn sheet() -> Div {
    div()
        .occlude()
        .py(px(4.))
        .min_w(px(180.))
        .flex()
        .flex_col()
        .bg(theme::menu())
        .border_1()
        .border_color(theme::border())
        .rounded(px(6.))
        .shadow_lg()
}

impl Render for Menu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let items = self.items.clone();
        let most = window.viewport_size().height - px(60.);
        let mut rows = self.rows(&items, self.selected, false, cx);
        let second = if self.two_columns {
            rows.split_off(rows.len().div_ceil(2))
        } else {
            Vec::new()
        };
        let list = sheet()
            .id("menu")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .on_mouse_down_out(cx.listener(|menu, event: &MouseDownEvent, _, cx| {
                if menu.inside.is_none() || !menu.inside_at.get().contains(&event.position) {
                    cx.emit(MenuEvent::Closed);
                }
            }))
            .min_w(px(WIDTH))
            .max_h(most)
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .map(|list| {
                if second.is_empty() {
                    return list.children(rows);
                }
                let column = |rows: Vec<AnyElement>| div().flex_1().flex().flex_col().children(rows);
                list.child(div().flex_none().flex().child(column(rows)).child(column(second)))
            });
        deferred(
            anchored()
                .anchor(self.anchor)
                .position(self.at)
                .snap_to_window()
                .child(list),
        )
        .with_priority(2)
    }
}

/// Under each title of the bar, as last drawn.
pub type Places = Rc<RefCell<Vec<Point<Pixels>>>>;

/// The titles of the bar. `open`: the one whose list is shown. `on_open` also gets whether it was a click.
pub fn bar(
    titles: [&'static str; 4],
    open: Option<usize>,
    places: &Places,
    on_open: impl Fn(usize, bool, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let on_open = Rc::new(on_open);
    places.borrow_mut().resize(titles.len(), Point::default());
    let titles = titles.into_iter().enumerate().map(|(index, title)| {
        let (pressed, moved) = (on_open.clone(), on_open.clone());
        let places = places.clone();
        div()
            .id(index)
            .relative()
            .h_full()
            .px(px(8.))
            .flex()
            .items_center()
            .rounded(px(3.))
            .when(open == Some(index), |title| title.bg(theme::menu_hover()))
            .hover(|title| title.bg(theme::menu_hover()))
            .child(
                canvas(
                    move |bounds, _, _| places.borrow_mut()[index] = bounds.bottom_left(),
                    |_, (), _, _| (),
                )
                .absolute()
                .size_full()
                .left_0(),
            )
            .child(title)
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
                pressed(index, true, window, cx);
            })
            // The next menu opens when one is open already.
            .on_mouse_move(move |_, window, cx| moved(index, false, window, cx))
    });
    div()
        .flex_none()
        .h(px(26.))
        .px(px(4.))
        .py(px(2.))
        .flex()
        .items_center()
        .bg(theme::menu_bar())
        .text_color(theme::menu_text())
        .children(titles)
}

#[cfg(test)]
mod tests {
    // Not everything: GPUI has a `test` macro of its own.
    use super::{Command, Item, step};

    #[test]
    fn the_arrows_pass_over_what_cannot_be_chosen() {
        let items = [
            Item::new("a", "", Command::New),
            Item::Line,
            Item::new("b", "", Command::Save).enabled(false),
            Item::new("c", "", Command::Quit),
        ];
        assert_eq!(step(&items, None, 1), Some(0));
        assert_eq!(step(&items, Some(0), 1), Some(3));
        assert_eq!(step(&items, Some(3), 1), Some(0));
        assert_eq!(step(&items, None, -1), Some(3));
        assert_eq!(step(&[Item::Line], None, 1), None);
    }
}
