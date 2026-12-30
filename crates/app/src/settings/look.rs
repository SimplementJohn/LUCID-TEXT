//! How the page of the settings is drawn: its cards, its small pictures, the samples of the themes.

use std::f32::consts::{PI, TAU};

use gpui_kit::{
    component::{
        Sizable as _,
        input::{Input, InputState},
    },
    prelude::*,
    *,
};
use ui_kit::theme::{self, Sample};

use super::{Group, Page, Row, words::Words};

#[derive(Clone, Copy, PartialEq)]
pub enum Sign {
    Page(Page),
    Lens,
    Cross,
}

/// Drawn rather than taken from a font: Linux has none with these.
pub fn sign(sign: Sign, colour: Rgba) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let centre = bounds.center();
            let at = |x: f32, y: f32| centre + point(px(x), px(y));
            let arc = |x: f32, y: f32, radius: f32, from: f32, to: f32| -> Vec<Point<Pixels>> {
                (0..=32)
                    .map(|step| (from + (to - from) * step as f32 / 32.).sin_cos())
                    .map(|(sin, cos)| at(x + radius * cos, y + radius * sin))
                    .collect()
            };
            let lines = match sign {
                // Half in the light, half in the dark.
                Sign::Page(Page::Look) => {
                    let mut half = PathBuilder::fill();
                    half.add_polygon(&arc(0., 0., 5.8, -PI / 2., PI / 2.), true);
                    if let Ok(half) = half.build() {
                        window.paint_path(half, colour);
                    }
                    vec![arc(0., 0., 5.8, 0., TAU)]
                }
                // A pen.
                Sign::Page(Page::Writing) => vec![
                    vec![
                        at(-5.5, 5.5),
                        at(-4.5, 1.8),
                        at(2.8, -5.5),
                        at(5.5, -2.8),
                        at(-1.8, 4.5),
                        at(-5.5, 5.5),
                    ],
                    vec![at(0.8, -3.5), at(3.5, -0.8)],
                ],
                // A sheet with a folded corner.
                Sign::Page(Page::Files) => vec![
                    vec![
                        at(1., -6.),
                        at(-4.5, -6.),
                        at(-4.5, 6.),
                        at(4.5, 6.),
                        at(4.5, -2.5),
                        at(1., -6.),
                    ],
                    vec![at(1., -6.), at(1., -2.5), at(4.5, -2.5)],
                ],
                // Something that comes from elsewhere.
                Sign::Page(Page::Updates) => vec![
                    vec![at(0., -6.), at(0., 1.5)],
                    vec![at(-3., -1.5), at(0., 1.5), at(3., -1.5)],
                    vec![at(-5.5, 2.), at(-5.5, 5.5), at(5.5, 5.5), at(5.5, 2.)],
                ],
                Sign::Lens => vec![arc(-1., -1., 4.2, 0., TAU), vec![at(2., 2.), at(5.5, 5.5)]],
                Sign::Cross => vec![vec![at(-3.5, -3.5), at(3.5, 3.5)], vec![at(-3.5, 3.5), at(3.5, -3.5)]],
            };
            let mut path = PathBuilder::stroke(px(1.3));
            for line in &lines {
                path.move_to(line[0]);
                for point in &line[1..] {
                    path.line_to(*point);
                }
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, colour);
            }
        },
    )
    .flex_none()
    .size(px(16.))
}

/// A field to type in, with a picture before it. The button to empty it comes from the page.
pub fn field(state: &Entity<InputState>, before: Option<Sign>, is_focused: bool) -> Div {
    let border = if is_focused { theme::accent() } else { theme::border() };
    div()
        .flex()
        .items_center()
        .rounded(px(6.))
        .border_1()
        .border_color(border)
        .bg(theme::field())
        .children(before.map(|before| div().pl(px(8.)).child(sign(before, theme::faint_text()))))
        .child(Input::new(state).appearance(false).small().text_color(theme::text()))
}

/// A small window in the colours of a theme.
pub fn sample(colours: Sample) -> impl IntoElement {
    let line = |width: f32, colour: Rgba, alpha: f32| {
        div()
            .h(px(4.))
            .w(relative(width))
            .rounded_full()
            .bg(Rgba { a: alpha, ..colour })
    };
    div()
        .w_full()
        .h(px(66.))
        .rounded(px(5.))
        .overflow_hidden()
        .flex()
        .flex_col()
        .bg(colours.page)
        .child(
            div().h(px(14.)).px(px(8.)).flex().items_end().bg(colours.bar).child(
                div()
                    .w(px(38.))
                    .h(px(10.))
                    .rounded_t(px(3.))
                    .bg(colours.page)
                    .border_t_1()
                    .border_color(colours.accent),
            ),
        )
        .child(
            div()
                .flex_1()
                .px(px(10.))
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(6.))
                .child(line(0.45, colours.accent, 1.))
                .child(line(0.85, colours.text, 0.75))
                .child(line(0.6, colours.text, 0.4)),
        )
}

/// The text, with the words that were typed marked in it.
fn marked(text: SharedString, words: &Words) -> StyledText {
    let mark = HighlightStyle {
        background_color: Some(theme::found_current().into()),
        ..Default::default()
    };
    let places = words.places(&text);
    StyledText::new(text).with_highlights(places.into_iter().map(|range| (range, mark)))
}

/// The name of a page over what was found in it.
pub fn page_head(page: Page) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .text_color(theme::accent())
        .font_weight(FontWeight::SEMIBOLD)
        .child(sign(Sign::Page(page), theme::accent()))
        .child(page.name())
}

fn line(row: Row, is_first: bool, words: &Words) -> impl IntoElement + use<> {
    let says = div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(div().text_color(theme::menu_text()).child(marked(row.label, words)))
        .when(!row.about.is_empty(), |says| {
            says.child(div().text_color(theme::panel_faint()).child(marked(row.about, words)))
        });
    div()
        .w_full()
        .min_h(px(52.))
        .px(px(16.))
        .py(px(10.))
        .flex()
        .gap(px(10.))
        .when(!is_first, |line| line.border_t_1().border_color(theme::border()))
        .map(|line| {
            if row.is_wide {
                line.flex_col().child(says).child(row.control)
            } else {
                // The choice goes below its name where the window is narrow.
                line.flex_wrap()
                    .items_center()
                    .justify_between()
                    .child(says.flex_1().min_w(px(190.)))
                    .child(div().max_w_full().child(row.control))
            }
        })
}

pub fn card(group: Group, words: &Words) -> impl IntoElement + use<> {
    let badge = group.badge.map(|(ending, colour)| {
        div()
            .px(px(7.))
            .py(px(1.))
            .rounded(px(4.))
            .bg(Rgba { a: 0.16, ..colour })
            .text_color(colour)
            .child(marked(ending.into(), words))
    });
    let head = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(marked(group.title, words)),
        )
        .children(badge)
        .when(!group.about.is_empty(), |head| {
            head.child(div().text_color(theme::faint_text()).child(marked(group.about, words)))
        });
    let rows = group.rows.into_iter().enumerate();
    div()
        .flex_none()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(head)
        .child(
            div()
                .w_full()
                .rounded(px(8.))
                .bg(theme::panel())
                .border_1()
                .border_color(theme::border())
                .children(rows.map(|(index, row)| line(row, index == 0, words))),
        )
}
