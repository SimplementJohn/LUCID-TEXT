//! The bytes of a file that is no text.

use std::sync::Arc;

use gpui_kit::*;
use ui_kit::{fonts, theme, tr, tr_count};

use crate::scroll::{Hold, Scrolled, scroll_bar};

const COLUMNS: usize = 16;
const ROW: f64 = 20.;
const SIZE: f32 = 13.;

/// Shows bytes, and changes nothing. Scrolls by itself: the height of a large file is more than
/// the `f32` of a list can tell apart.
pub struct HexView {
    focus: FocusHandle,
    bytes: Arc<Vec<u8>>,
    /// Pixels above the view.
    above: f64,
    height: f64,
}

impl Focusable for HexView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl HexView {
    pub fn new(bytes: Arc<Vec<u8>>, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            bytes,
            above: 0.,
            height: 0.,
        }
    }

    pub fn bytes(&self) -> Arc<Vec<u8>> {
        self.bytes.clone()
    }

    fn hidden(&self) -> f64 {
        // A little room below the last row.
        let rows = self.bytes.len().div_ceil(COLUMNS) as f64 * ROW + ROW;
        (rows - self.height).max(0.)
    }

    fn scroll_to(&mut self, above: f64, cx: &mut Context<Self>) {
        self.above = above.clamp(0., self.hidden());
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if key.modifiers.control || key.modifiers.alt || key.modifiers.platform {
            return;
        }
        let page = (self.height / ROW - 1.).floor().max(1.) * ROW;
        let above = match key.key.as_str() {
            "down" => self.above + ROW,
            "up" => self.above - ROW,
            "pagedown" | "space" => self.above + page,
            "pageup" => self.above - page,
            "home" => 0.,
            "end" => f64::MAX,
            _ => return,
        };
        cx.stop_propagation();
        self.scroll_to(above, cx);
    }

    fn wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let moved = event.delta.pixel_delta(px(ROW as f32)).y;
        self.scroll_to(self.above - f64::from(moved), cx);
        cx.stop_propagation();
    }
}

/// Offset, hexadecimal with a gap in the middle, characters.
fn row(index: usize, bytes: &[u8], digits: usize) -> (String, String, String) {
    let mut hexadecimal = String::with_capacity(COLUMNS * 3 + 1);
    let mut characters = String::with_capacity(COLUMNS);
    for (column, byte) in bytes.iter().enumerate() {
        if column > 0 {
            hexadecimal.push_str(if column == COLUMNS / 2 { "  " } else { " " });
        }
        hexadecimal.push_str(&format!("{byte:02x}"));
        characters.push(match byte {
            0x20..=0x7e => char::from(*byte),
            _ => '·',
        });
    }
    let offset = format!("{:0digits$x}", index * COLUMNS);
    (offset, hexadecimal, characters)
}

fn size_text(bytes: usize) -> String {
    let (value, unit) = match bytes {
        0..1_024 => return format!("{bytes} {}", tr_count(bytes, "octet|octets", "byte|bytes")),
        1_024..1_048_576 => (bytes as f64 / 1_024., tr("Ko", "KB")),
        _ => (bytes as f64 / 1_048_576., tr("Mo", "MB")),
    };
    format!("{value:.1} {unit}")
}

impl Render for HexView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let first = (self.above / ROW) as usize;
        let shift = self.above - first as f64 * ROW;
        let last = (((self.above + self.height) / ROW) as usize + 1).min(self.bytes.len().div_ceil(COLUMNS));
        let digits = format!("{:x}", self.bytes.len()).len().max(8);
        let rows = (first..last).map(|index| {
            let start = index * COLUMNS;
            let end = (start + COLUMNS).min(self.bytes.len());
            let (offset, hexadecimal, characters) = row(index, &self.bytes[start..end], digits);
            let character = SIZE * 0.55;
            div()
                .flex()
                .flex_none()
                .h(px(ROW as f32))
                .whitespace_nowrap()
                .child(
                    div()
                        .flex_none()
                        .w(px((digits + 3) as f32 * character))
                        .text_color(theme::faint_text())
                        .child(offset),
                )
                .child(
                    div()
                        .flex_none()
                        .w(px((COLUMNS * 3 + 3) as f32 * character))
                        .child(hexadecimal),
                )
                .child(div().flex_none().text_color(theme::code_string()).child(characters))
        });
        let notice = format!(
            "{} · {}",
            tr(
                "Ce fichier n’est pas un texte : lecture seule",
                "This file is not a text: read only",
            ),
            size_text(self.bytes.len())
        );
        let view = cx.entity();
        let (measured, bar, held) = (view.clone(), view.clone(), view);
        div()
            .key_context("HexView")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::ground())
            .text_color(theme::text())
            .child(
                div()
                    .flex_none()
                    .px(px(16.))
                    .py(px(7.))
                    .bg(theme::panel())
                    .font_family(fonts::text())
                    .text_size(px(fonts::size()))
                    .text_color(theme::accent())
                    .child(notice),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .on_scroll(cx.listener(Self::wheel))
                    .child(
                        canvas(
                            move |bounds, _, cx| {
                                measured.update(cx, |view, cx| {
                                    let height = f64::from(bounds.size.height);
                                    if view.height != height {
                                        view.height = height;
                                        let measured = cx.entity().downgrade();
                                        cx.defer(move |cx| {
                                            measured.update(cx, |view, cx| view.scroll_to(view.above, cx)).ok();
                                        });
                                    }
                                });
                            },
                            |_, (), _, _| (),
                        )
                        .absolute()
                        .size_full(),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(px(-shift as f32))
                            .left(px(16.))
                            .pt(px(4.))
                            .flex()
                            .flex_col()
                            .font_family(fonts::MONO)
                            .text_size(px(SIZE))
                            .line_height(px(ROW as f32))
                            .children(rows),
                    )
                    .child(scroll_bar(
                        "hex-bar",
                        Axis::Vertical,
                        move |cx| {
                            let view = bar.read(cx);
                            Scrolled {
                                view: view.height,
                                hidden: view.hidden(),
                                above: view.above,
                            }
                        },
                        move |hold, _, cx| {
                            if let Hold::To(above) = hold {
                                held.update(cx, |view, cx| view.scroll_to(above, cx));
                            }
                        },
                        window,
                        cx,
                    )),
            )
    }
}

#[cfg(test)]
mod tests {
    // Not the one of GPUI.
    use core::prelude::v1::test;

    use super::*;

    #[test]
    fn writes_bytes() {
        let (offset, hexadecimal, characters) = row(1, b"Lucid\0\xff text", 8);
        assert_eq!(offset, "00000010");
        assert_eq!(hexadecimal, "4c 75 63 69 64 00 ff 20  74 65 78 74");
        assert_eq!(characters, "Lucid·· text");
    }

    #[gpui_kit::test]
    fn scrolls_to_the_end_of_a_large_file(cx: &mut TestAppContext) {
        let bytes: Vec<u8> = vec![7; 100_000_001];
        let (view, cx) = cx.add_window_view(|_, cx| HexView::new(Arc::new(bytes), cx));
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| {
            assert!(view.height > 0.);
            window.focus(&view.focus, cx);
        });
        cx.simulate_keystrokes("end");
        view.read_with(cx, |view, _| {
            let rows = 100_000_001_usize.div_ceil(COLUMNS) as f64;
            assert_eq!(view.above, (rows + 1.) * ROW - view.height);
        });
        cx.simulate_keystrokes("up");
        let end = view.read_with(cx, |view, _| view.hidden() - view.above);
        assert_eq!(end, ROW);
        cx.simulate_keystrokes("home");
        view.read_with(cx, |view, _| assert_eq!(view.above, 0.));
    }
}
