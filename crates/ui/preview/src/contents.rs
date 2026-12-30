//! What the views of whole documents share: the table of contents at their side, and the moon.

use std::sync::Arc;

use gpui_kit::{prelude::*, *};
use ui_kit::{hint_view, theme, tr};

const WIDTH: f32 = 260.;
const ROW: f32 = 26.;

/// The user wants pages as they are on paper, or in the dark colours of the program.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightEvent(pub bool);

/// A heading.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// 0 for those that are in no other.
    pub level: usize,
    pub title: SharedString,
}

/// All headings, one for each row. `go` gets the index of the one that is clicked.
pub fn contents<V: Render>(
    entries: Arc<[Entry]>,
    current: Option<usize>,
    scroll: &UniformListScrollHandle,
    go: fn(&mut V, usize, &mut Window, &mut Context<V>),
    cx: &mut Context<V>,
) -> impl IntoElement + use<V> {
    let view = cx.entity();
    let count = entries.len();
    let rows = uniform_list("contents", count, move |range, _, _| {
        let row = |index: usize| {
            let (entry, view) = (&entries[index], view.clone());
            let is_current = current == Some(index);
            div()
                .id(index)
                .debug_selector(move || format!("heading-{index}"))
                .w_full()
                .h(px(ROW))
                .pl(px(12. + 14. * entry.level.min(6) as f32))
                .pr(px(10.))
                .flex()
                .items_center()
                .cursor_pointer()
                .text_color(match (is_current, entry.level) {
                    (true, _) => theme::accent(),
                    (false, 0) => theme::text(),
                    (false, _) => theme::faint_text(),
                })
                .hover(|row| row.bg(theme::button_hover()))
                .child(div().min_w_0().truncate().child(entry.title.clone()))
                .on_click(move |_, window, cx| view.update(cx, |view, cx| go(view, index, window, cx)))
        };
        range.map(row).collect::<Vec<_>>()
    });
    div()
        .flex_none()
        .w(px(WIDTH))
        .h_full()
        .py(px(6.))
        .bg(theme::panel())
        .child(rows.track_scroll(scroll).size_full())
}

/// The button that goes from the dark colours of the program to those of the file, and back.
pub fn moon<V: Render>(
    is_light: bool,
    set: fn(&mut V, bool, &mut Context<V>),
    cx: &mut Context<V>,
) -> impl IntoElement + use<V> {
    let colour = if is_light { theme::faint_text() } else { theme::accent() };
    let (title, explanation) = if is_light {
        (
            tr("Couleurs du fichier", "Colours of the file"),
            tr(
                "Cliquez pour le thème sombre de l'application.",
                "Click for the dark theme of the program.",
            ),
        )
    } else {
        (
            tr("Thème de l'application", "Theme of the program"),
            tr(
                "Cliquez pour les couleurs du fichier, sur blanc.",
                "Click for the colours of the file, on white.",
            ),
        )
    };
    div()
        .id("moon")
        .debug_selector(|| "moon".into())
        .role(Role::Button)
        .aria_label(title)
        .relative()
        .flex_none()
        .size(px(24.))
        .rounded(px(4.))
        .cursor_pointer()
        .hover(|button| button.bg(theme::button_hover()))
        .child(crescent(colour))
        .tooltip(move |_, cx| hint_view(title.into(), Some(explanation.into()), cx))
        .on_click(cx.listener(move |view, _, _, cx| set(view, !is_light, cx)))
}

/// In the middle of its parent, which has a position.
fn crescent(colour: Rgba) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            // An arc of a round, back along the one that covers it.
            let arc = |x: f32, radius: f32, from: f32, to: f32| {
                (0..=24).map(move |step| {
                    let (sin, cos) = (from + (to - from) * step as f32 / 24.).to_radians().sin_cos();
                    (x + radius * cos, radius * sin)
                })
            };
            let (sin, cos) = (-30_f32).to_radians().sin_cos();
            let points: Vec<_> = arc(0., 6.5, 50., 310.)
                .chain(arc(4.9, 5.03, 262., 98.))
                .map(|(x, y)| bounds.center() + point(px(x * cos - y * sin), px(x * sin + y * cos)))
                .collect();
            let mut path = PathBuilder::fill();
            path.add_polygon(&points, true);
            if let Ok(path) = path.build() {
                window.paint_path(path, colour);
            }
        },
    )
    .absolute()
    .inset_0()
}
