//! A JSON text as a table with a colour for each column. A value that has values inside opens a table of its own.

use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{prelude::*, *};
use ropey::Rope;
use ui_kit::{fonts, theme, tr, tr_count};

use crate::find::{Finder, Finds, Look, MOST};
use crate::json::{Broken, Json, Kind, Level, Step, plain, title};
use crate::scroll::{Hold, Scrolled, scroll_bar};

/// Reading waits until the user stops typing.
const DELAY: Duration = Duration::from_millis(150);
/// A larger text would take several times its size.
const LARGEST: usize = 64 * 1024 * 1024;
/// Of a row, for a text of 1.
const ROW: f32 = 1.9;
/// Of a character, for a text of 1. The font is not one of equal cells.
const CHARACTER: f32 = 0.58;
/// Beside the text of a cell.
const BESIDE: f32 = 10.;

#[derive(Clone, Debug, PartialEq)]
pub enum TableEvent {
    /// A value was clicked, which is at this byte of the text.
    Show(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Trouble {
    Broken(Broken),
    TooLarge,
}

pub struct TableView {
    focus: FocusHandle,
    json: Option<Arc<Json>>,
    level: Arc<Level>,
    trouble: Option<Trouble>,
    /// The text is newer than the table.
    is_behind: bool,
    size: f32,
    /// Pixels that are out of view above and at the left.
    above: f64,
    left: f64,
    /// Of the rows, without the numbers.
    view: Size<f64>,
    reading: Task<()>,
    /// The row and the column.
    finder: Option<Finder<(usize, usize)>>,
}

impl EventEmitter<TableEvent> for TableView {}

impl Focusable for TableView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TableView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            json: None,
            level: Arc::default(),
            trouble: None,
            is_behind: true,
            size: 15.,
            above: 0.,
            left: 0.,
            view: Size::default(),
            reading: Task::ready(()),
            finder: None,
        }
    }

    pub fn set_text_size(&mut self, size: f32, cx: &mut Context<Self>) {
        self.size = size;
        cx.notify();
    }

    /// Shows this text soon.
    pub fn set_text(&mut self, text: Rope, cx: &mut Context<Self>) {
        self.is_behind = true;
        let delay = if self.json.is_some() { DELAY } else { Duration::ZERO };
        let path = self.json.is_some().then(|| self.level.path.clone());
        self.reading = cx.spawn(async move |view, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            let read = cx.background_executor().spawn(async move {
                if text.len() > LARGEST {
                    return Err(Trouble::TooLarge);
                }
                let json = Json::read(text.to_string()).map_err(Trouble::Broken)?;
                let level = json.level(&path.unwrap_or_else(|| json.start()));
                Ok((json, level))
            });
            let read = read.await;
            view.update(cx, |view, cx| {
                match read {
                    Ok((json, level)) => {
                        view.json = Some(Arc::new(json));
                        view.trouble = None;
                        view.is_behind = false;
                        view.show(level, false, cx);
                    }
                    // The last table stays: a text is not whole while somebody writes it.
                    Err(trouble) => view.trouble = Some(trouble),
                }
                cx.notify();
            })
            .ok();
        });
    }

    fn show(&mut self, level: Level, is_other: bool, cx: &mut Context<Self>) {
        self.level = Arc::new(level);
        if is_other {
            (self.above, self.left) = (0., 0.);
        }
        self.scroll_to(self.above, self.left, cx);
        self.search(false, cx);
    }

    /// The table of another value.
    fn open(&mut self, path: Vec<Step>, cx: &mut Context<Self>) {
        // A text that is being read has the old path: it would come back.
        let Some(json) = self.json.clone().filter(|_| !self.is_behind || self.trouble.is_some()) else {
            return;
        };
        self.reading = cx.spawn(async move |view, cx| {
            let level = cx.background_executor().spawn(async move { json.level(&path) }).await;
            view.update(cx, |view, cx| view.show(level, true, cx)).ok();
        });
    }

    /// The words in the cells are longer or shorter now.
    pub fn change_language(&mut self, cx: &mut Context<Self>) {
        // A text that is being read finds the new words by itself.
        let Some(json) = self.json.clone().filter(|_| !self.is_behind || self.trouble.is_some()) else {
            return;
        };
        let path = self.level.path.clone();
        self.reading = cx.spawn(async move |view, cx| {
            let level = cx.background_executor().spawn(async move { json.level(&path) }).await;
            view.update(cx, |view, cx| view.show(level, false, cx)).ok();
        });
    }

    fn up(&mut self, cx: &mut Context<Self>) {
        if let Some((_, path)) = self.level.path.split_last() {
            self.open(path.to_vec(), cx);
        }
    }

    fn click(&mut self, row: usize, column: usize, cx: &mut Context<Self>) {
        let target = self
            .json
            .as_ref()
            .and_then(|json| json.target(&self.level, row, column));
        match target {
            Some((_, Some(path))) => self.open(path, cx),
            Some((at, None)) if !self.is_behind => cx.emit(TableEvent::Show(at)),
            _ => {}
        }
    }

    fn row_height(&self) -> f64 {
        f64::from((self.size * ROW).round())
    }

    fn column_width(&self, column: usize) -> f64 {
        f64::from((self.level.widths[column] as f32 * self.size * CHARACTER + 2. * BESIDE).round())
    }

    fn numbers_width(&self) -> f32 {
        let digits = self.level.rows.max(10).ilog10() + 1;
        (digits as f32 * self.size * CHARACTER + 2. * BESIDE).round()
    }

    fn hidden(&self) -> (f64, f64) {
        // A little room at both ends, for the bars.
        let rows = self.level.rows as f64 * self.row_height() + 16.;
        let columns = (0..self.level.widths.len())
            .map(|column| self.column_width(column))
            .sum::<f64>()
            + 16.;
        ((rows - self.view.height).max(0.), (columns - self.view.width).max(0.))
    }

    fn scroll_to(&mut self, above: f64, left: f64, cx: &mut Context<Self>) {
        let (rows, columns) = self.hidden();
        (self.above, self.left) = (above.clamp(0., rows), left.clamp(0., columns));
        cx.notify();
    }

    /// What the search says. `None`: it is not open.
    pub fn find_outcome(&self, cx: &App) -> Option<ui_kit::find::Outcome> {
        Some(self.find_card()?.read(cx).outcome())
    }

    pub fn show_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_finder(window, cx);
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // The rest belongs to the field while somebody types in it.
        if self.find_key(event, window, cx) || !self.focus.is_focused(window) {
            return;
        }
        let key = &event.keystroke;
        if key.modifiers.control || key.modifiers.alt || key.modifiers.platform {
            return;
        }
        let row = self.row_height();
        let page = (self.view.height - row).max(row);
        let (above, left) = match key.key.as_str() {
            "down" => (self.above + row, self.left),
            "up" => (self.above - row, self.left),
            "left" => (self.above, self.left - row * 2.),
            "right" => (self.above, self.left + row * 2.),
            "pagedown" | "space" => (self.above + page, self.left),
            "pageup" => (self.above - page, self.left),
            "home" => (0., 0.),
            "end" => (f64::MAX, self.left),
            "backspace" => {
                cx.stop_propagation();
                return self.up(cx);
            }
            _ => return,
        };
        cx.stop_propagation();
        self.scroll_to(above, left, cx);
    }

    fn wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        // With Control the size of the text changes, which the program keeps.
        if event.modifiers.control {
            return;
        }
        let moved = event.delta.pixel_delta(px(self.row_height() as f32));
        let (mut side, mut down) = (f64::from(moved.x), f64::from(moved.y));
        if event.modifiers.shift && side == 0. {
            (side, down) = (down * 2., 0.);
        }
        self.scroll_to(self.above - down, self.left - side, cx);
        cx.stop_propagation();
    }

    /// The columns in view, and where the first one starts.
    fn columns_in_view(&self) -> (Range<usize>, f64) {
        let (mut first, mut start) = (0, 0.);
        let count = self.level.columns.len();
        while first < count && start + self.column_width(first) <= self.left {
            start += self.column_width(first);
            first += 1;
        }
        let (mut last, mut end) = (first, start);
        while last < count && end < self.left + self.view.width {
            end += self.column_width(last);
            last += 1;
        }
        (first..last, start - self.left)
    }

    /// The way to this table, and what is wrong with the text.
    fn head(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut way = vec![(tr("Tableau", "Table").to_owned(), 0)];
        way.extend(self.level.path.iter().enumerate().map(|(index, step)| {
            let name = match step {
                Step::Name(name) => plain(name),
                Step::Item(item) => format!("{}", item + 1),
            };
            (name, index + 1)
        }));
        let last = way.len() - 1;
        let steps = way.into_iter().enumerate().map(|(index, (name, length))| {
            div()
                .flex()
                .flex_none()
                .gap(px(6.))
                .children((index > 0).then(|| div().text_color(theme::faint_text()).child("›")))
                .child(
                    div()
                        .id(("step", index))
                        .max_w(px(220.))
                        .truncate()
                        .child(name)
                        .map(|step| {
                            if index == last {
                                return step.text_color(theme::accent());
                            }
                            step.cursor_pointer()
                                .hover(|step| step.text_color(theme::accent()))
                                .on_click(cx.listener(move |view, _, _, cx| {
                                    let path = view.level.path[..length.min(view.level.path.len())].to_vec();
                                    view.open(path, cx);
                                }))
                        }),
                )
        });
        let rows = self.level.rows;
        let count = format!("{rows} {}", tr_count(rows, "ligne|lignes", "row|rows"));
        let trouble = self.trouble.map(|trouble| match trouble {
            Trouble::Broken(Broken(line)) => {
                format!(
                    "{} {line}",
                    tr("Ce n’est plus du JSON à la ligne", "Not JSON any more at line")
                )
            }
            Trouble::TooLarge => tr("Trop grand pour un tableau (64 Mo)", "Too large for a table (64 MB)").into(),
        });
        let (right, colour) = match trouble {
            Some(trouble) => (trouble, theme::danger()),
            None if self.json.is_some() => (count, theme::faint_text()),
            None => (String::new(), theme::faint_text()),
        };
        div()
            .flex_none()
            .h(px(32.))
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(6.))
            .overflow_hidden()
            .bg(theme::panel())
            .children(steps)
            .child(div().flex_1())
            .child(div().flex_none().text_color(colour).child(right))
    }
}

impl Render for TableView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (height, numbers) = (self.row_height(), self.numbers_width());
        let (columns, shift) = self.columns_in_view();
        let cell = |column: usize| {
            div()
                .flex_none()
                .w(px(self.column_width(column) as f32))
                .h_full()
                .px(px(BESIDE))
                .flex()
                .items_center()
                .border_r_1()
                .border_color(theme::preview_line())
        };
        let titles = columns.clone().map(|column| {
            let colour = theme::column(column);
            cell(column)
                .bg(Rgba { a: 0.16, ..colour })
                .border_b_2()
                .border_color(colour)
                .text_color(colour)
                .font_weight(FontWeight::BOLD)
                .child(div().truncate().child(title(&self.level.columns[column])))
        });
        let line = || div().flex().flex_none().w_full().h(px(height as f32));
        let number = || {
            div()
                .flex_none()
                .w(px(numbers))
                .h_full()
                .px(px(BESIDE))
                .flex()
                .items_center()
                .justify_end()
                .text_color(theme::faint_text())
        };
        let first = (self.above / height) as usize;
        let last = (((self.above + self.view.height) / height) as usize + 1).min(self.level.rows);
        let json = self.json.clone();
        let marks: Vec<_> = self.finder.as_ref().map_or_else(Vec::new, |finder| {
            let found = finder.within(|place| place.0 < first, |place| place.0 < last);
            let colour = |is_current| {
                if is_current {
                    theme::found_current()
                } else {
                    theme::found()
                }
            };
            found.map(|(place, is_current)| (*place, colour(is_current))).collect()
        });
        let mut rows = Vec::new();
        for row in first..last.max(first) {
            let cells: Vec<_> = columns
                .clone()
                .map(|column| {
                    let shown = json.as_ref().and_then(|json| json.cell(&self.level, row, column));
                    let place = cell(column).id(("cell", column));
                    let Some(shown) = shown else { return place };
                    let text = div().truncate().child(shown.text);
                    let mark = marks.iter().find(|(place, _)| *place == (row, column));
                    place
                        .when_some(mark, |place, (_, colour)| place.bg(*colour))
                        .cursor_pointer()
                        .on_click(cx.listener(move |view, _, _, cx| view.click(row, column, cx)))
                        .child(match shown.kind {
                            Kind::Null => text.text_color(theme::faint_text()).italic(),
                            Kind::Simple => text.text_color(theme::column(column)),
                            Kind::Inside => text
                                .px(px(7.))
                                .rounded(px(4.))
                                .bg(theme::button())
                                .text_color(theme::text())
                                .hover(|pill| pill.bg(theme::button_hover())),
                        })
                })
                .collect();
            rows.push(
                line()
                    .id(("row", row))
                    .when(row % 2 == 1, |line| line.bg(theme::stripe()))
                    .hover(|line| line.bg(theme::active_line()))
                    .child(number().child((row + 1).to_string()))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_hidden()
                            .child(div().flex().h_full().ml(px(shift as f32)).children(cells)),
                    ),
            );
        }
        let above = self.above - first as f64 * height;
        let view = cx.entity();
        let measured = view.clone();
        let measure = canvas(
            move |bounds, _, cx| {
                measured.update(cx, |view, cx| {
                    let size = size(
                        f64::from(bounds.size.width) - f64::from(numbers),
                        f64::from(bounds.size.height),
                    );
                    if view.view != size {
                        view.view = size;
                        let view = cx.entity().downgrade();
                        cx.defer(move |cx| {
                            view.update(cx, |view, cx| view.scroll_to(view.above, view.left, cx))
                                .ok();
                        });
                    }
                });
            },
            |_, (), _, _| (),
        )
        .absolute()
        .size_full();
        let bar = |id, axis, window: &mut Window, cx: &mut Context<Self>| {
            let (asked, held) = (view.clone(), view.clone());
            let is_down = axis == Axis::Vertical;
            scroll_bar(
                id,
                axis,
                move |cx| {
                    let view = asked.read(cx);
                    let (rows, columns) = view.hidden();
                    if is_down {
                        Scrolled {
                            view: view.view.height,
                            hidden: rows,
                            above: view.above,
                        }
                    } else {
                        Scrolled {
                            view: view.view.width,
                            hidden: columns,
                            above: view.left,
                        }
                    }
                },
                move |hold, _, cx| {
                    if let Hold::To(to) = hold {
                        held.update(cx, |view, cx| {
                            let (above, left) = if is_down { (to, view.left) } else { (view.above, to) };
                            view.scroll_to(above, left, cx);
                        });
                    }
                },
                window,
                cx,
            )
        };
        let bars = [
            bar("table-down", Axis::Vertical, window, cx),
            bar("table-side", Axis::Horizontal, window, cx),
        ];
        let is_empty = self.json.is_some() && self.level.rows == 0;
        div()
            .key_context("TableView")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::ground())
            .text_color(theme::text())
            .font_family(fonts::text())
            .text_size(px(fonts::size()))
            .child(self.head(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .text_size(px(self.size))
                    .on_scroll(cx.listener(Self::wheel))
                    .child(
                        line().child(number()).child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .h_full()
                                .overflow_hidden()
                                .child(div().flex().h_full().ml(px(shift as f32)).children(titles)),
                        ),
                    )
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .overflow_hidden()
                            .child(measure)
                            .child(
                                div()
                                    .absolute()
                                    .top(px(-above as f32))
                                    .left_0()
                                    .w_full()
                                    .flex()
                                    .flex_col()
                                    .children(rows),
                            )
                            .children(is_empty.then(|| {
                                div()
                                    .p(px(16.))
                                    .text_color(theme::faint_text())
                                    .child(tr("Rien dans ce tableau", "Nothing in this table"))
                            }))
                            .children(bars)
                            .children(self.find_card()),
                    ),
            )
    }
}

impl Finds for TableView {
    type Place = (usize, usize);

    fn finder(&self) -> Option<&Finder<Self::Place>> {
        self.finder.as_ref()
    }

    fn finder_mut(&mut self) -> &mut Option<Finder<Self::Place>> {
        &mut self.finder
    }

    /// Of the table that is open. A cell with a table of its own has all the words inside.
    fn look(&self) -> Option<Look<Self::Place>> {
        let (json, level) = (self.json.clone()?, self.level.clone());
        Some(Box::new(move |search| {
            let columns = level.columns.len();
            let places = (0..level.rows).flat_map(|row| (0..columns).map(move |column| (row, column)));
            let has_words = |&(row, column): &(usize, usize)| {
                let Some(shown) = json.cell(&level, row, column) else {
                    return false;
                };
                let inside = match shown.kind {
                    Kind::Inside => json.written(&level, row, column).unwrap_or_default(),
                    _ => &shown.text,
                };
                search.within(inside).next().is_some()
            };
            places.filter(has_words).take(MOST).collect()
        }))
    }

    fn nearest(&self, found: &[Self::Place]) -> usize {
        let first = (self.above / self.row_height()) as usize;
        let nearest = found.partition_point(|(row, _)| *row < first);
        if nearest == found.len() { 0 } else { nearest }
    }

    fn go_to_found(&mut self, &(row, column): &Self::Place, cx: &mut Context<Self>) {
        let high = self.row_height();
        let top = row as f64 * high;
        let is_there = top >= self.above && top + high <= self.above + self.view.height;
        let above = if is_there {
            self.above
        } else {
            top - self.view.height / 3.
        };
        let start: f64 = (0..column).map(|column| self.column_width(column)).sum();
        let is_across = start >= self.left && start + self.column_width(column) <= self.left + self.view.width;
        self.scroll_to(above, if is_across { self.left } else { start }, cx);
    }
}

#[cfg(test)]
mod tests {
    // Not the one of GPUI.
    use core::prelude::v1::test;
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    const TEXT: &str = r#"[{"id": 1, "tags": {"a": true, "b": 2}}, {"id": 2}]"#;

    fn open<'a>(text: &str, cx: &'a mut TestAppContext) -> (Entity<TableView>, &'a mut VisualTestContext) {
        let (view, cx) = cx.add_window_view(|_, cx| TableView::new(cx));
        view.update(cx, |view, cx| view.set_text(Rope::from_str(text), cx));
        settle(cx);
        (view, cx)
    }

    fn settle(cx: &mut VisualTestContext) {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    }

    /// The middle of the start of a cell.
    fn at(view: &Entity<TableView>, row: usize, column: usize, cx: &mut VisualTestContext) -> Point<Pixels> {
        view.read_with(cx, |view, _| {
            let before: f64 = (0..column).map(|column| view.column_width(column)).sum();
            let row = 32. + view.row_height() * (row as f64 + 1.5);
            point(px(view.numbers_width() + before as f32 + 16.), px(row as f32))
        })
    }

    #[gpui_kit::test]
    fn a_click_shows_a_value_or_opens_it(cx: &mut TestAppContext) {
        let (view, cx) = open(TEXT, cx);
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = events.clone();
        cx.update(|window, cx| {
            cx.subscribe(&view, move |_, event: &TableEvent, _| {
                log.borrow_mut().push(event.clone())
            })
            .detach();
            window.focus(&view.focus_handle(cx), cx);
        });
        let one = at(&view, 1, 0, cx);
        cx.simulate_click(one, Modifiers::none());
        assert_eq!(*events.borrow(), [TableEvent::Show(TEXT.rfind('2').unwrap())]);
        let tags = at(&view, 0, 1, cx);
        cx.simulate_click(tags, Modifiers::none());
        settle(cx);
        let path = |cx: &mut VisualTestContext| view.read_with(cx, |view, _| (view.level.path.len(), view.level.rows));
        assert_eq!(path(cx), (2, 2));
        // The same table after a change of the text, and the last one while the text is broken.
        view.update(cx, |view, cx| {
            view.set_text(Rope::from_str(&TEXT.replace("\"b\": 2", "\"b\": 2, \"c\": 3")), cx);
        });
        settle(cx);
        assert_eq!(path(cx), (2, 3));
        view.update(cx, |view, cx| view.set_text(Rope::from_str("[\n{"), cx));
        settle(cx);
        assert_eq!(path(cx), (2, 3));
        view.read_with(cx, |view, _| {
            assert_eq!(view.trouble, Some(Trouble::Broken(Broken(2))));
        });
        cx.simulate_keystrokes("backspace backspace");
        settle(cx);
        assert_eq!(path(cx).0, 1);
    }

    #[gpui_kit::test]
    fn scrolls_a_long_and_wide_table(cx: &mut TestAppContext) {
        let fields: Vec<_> = (0..300).map(|n| format!("\"name {n}\":{n}")).collect();
        let row = format!("{{{}}}", fields.join(","));
        let text = format!("[{}]", vec![row; 3000].join(","));
        let (view, cx) = open(&text, cx);
        cx.update(|window, cx| window.focus(&view.focus_handle(cx), cx));
        cx.simulate_keystrokes("end right right");
        view.read_with(cx, |view, _| {
            assert_eq!((view.level.rows, view.level.columns.len()), (3000, 300));
            assert_eq!(view.above, view.hidden().0);
            assert!(view.above > 50_000. && view.left > 50.);
            // Only what is seen is drawn.
            assert!(view.columns_in_view().0.len() < 40);
        });
        cx.simulate_keystrokes("home");
        view.read_with(cx, |view, _| assert_eq!((view.above, view.left), (0., 0.)));
    }
}
