//! The bar that shows where a long content is, for what scrolls itself.

use std::rc::Rc;

use gpui_kit::{prelude::*, *};
use ui_kit::theme;

const BAR: f32 = 12.;
/// The shortest thumb that can still be held.
const SHORTEST: f32 = 28.;

/// What of a content is in view. `f64`, because a file of 100 MB is higher than `f32` can count.
#[derive(Clone, Copy, Debug)]
pub struct Scrolled {
    pub view: f64,
    /// All that is not in view.
    pub hidden: f64,
    /// The part of it above the view.
    pub above: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hold {
    Start,
    To(f64),
    End,
}

/// From the top of the thumb to the mouse, while the user holds it.
#[derive(Default)]
struct Drag(Option<Pixels>);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Thumb {
    top: f64,
    length: f64,
}

impl Thumb {
    /// `None` when everything is in view.
    fn new(track: f64, place: Scrolled) -> Option<Self> {
        let shortest = f64::from(SHORTEST);
        if place.hidden < 1. || track <= shortest {
            return None;
        }
        let length = (track * place.view / (place.view + place.hidden)).clamp(shortest, track);
        let top = (track - length) * (place.above / place.hidden).clamp(0., 1.);
        Some(Self { top, length })
    }

    /// How much of the content is above when the thumb is there.
    fn above(self, top: f64, track: f64, hidden: f64) -> f64 {
        (top / (track - self.length).max(1.)).clamp(0., 1.) * hidden
    }
}

/// At the right or at the bottom of its `relative()` parent. `place` is asked once the content has its place.
pub fn scroll_bar(
    id: &'static str,
    axis: Axis,
    place: impl Fn(&App) -> Scrolled + 'static,
    go: impl Fn(Hold, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let drag = window.use_keyed_state(id, cx, |_, _| Drag::default());
    let go = Rc::new(go);
    canvas(
        |_, _, _| (),
        move |bounds, (), window, cx| {
            let place = place(cx);
            let track = f64::from(bounds.size.along(axis));
            let Some(thumb) = Thumb::new(track, place) else {
                return;
            };
            let area = Bounds::new(
                bounds.origin.apply_along(axis, |start| start + px(thumb.top as f32)),
                bounds.size.apply_along(axis, |_| px(thumb.length as f32)),
            );
            let lit = drag.read(cx).0.is_some() || area.contains(&window.mouse_position());
            let (width, colour) = if lit {
                (px(8.), theme::scroll_thumb_active())
            } else {
                (px(6.), theme::scroll_thumb())
            };
            let shown = Bounds::new(
                area.center() - lay(axis, area.size.along(axis) / 2. - px(2.), width / 2.),
                lay(axis, area.size.along(axis) - px(4.), width).into(),
            );
            window.paint_quad(fill(shown, colour).corner_radii(width / 2.));

            let (press, pressed) = (go.clone(), drag.clone());
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                let mouse = event.position;
                if phase != DispatchPhase::Bubble || event.button != MouseButton::Left || !bounds.contains(&mouse) {
                    return;
                }
                cx.stop_propagation();
                if area.contains(&mouse) {
                    pressed.update(cx, |drag, _| drag.0 = Some((mouse - area.origin).along(axis)));
                    press(Hold::Start, window, cx);
                } else {
                    // A page towards the mouse.
                    let page = place.view * 0.9;
                    let page = if mouse.along(axis) < area.origin.along(axis) {
                        -page
                    } else {
                        page
                    };
                    let above = (place.above + page).clamp(0., place.hidden);
                    press(Hold::To(above), window, cx);
                }
                window.refresh();
            });
            let go = go.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                let Some(grabbed) = drag.read(cx).0 else {
                    if area.contains(&event.position) != lit {
                        window.refresh();
                    }
                    return;
                };
                // The button may have been released outside of the window.
                if event.pressed_button == Some(MouseButton::Left) {
                    let top = f64::from((event.position - bounds.origin).along(axis) - grabbed);
                    go(Hold::To(thumb.above(top, track, place.hidden)), window, cx);
                } else {
                    drag.update(cx, |drag, _| drag.0 = None);
                    go(Hold::End, window, cx);
                }
                window.refresh();
            });
        },
    )
    .absolute()
    .bottom_0()
    .right_0()
    .map(|bar| match axis {
        Axis::Vertical => bar.top_0().w(px(BAR)),
        Axis::Horizontal => bar.left_0().h(px(BAR)),
    })
    .into_any_element()
}

fn lay(axis: Axis, along: Pixels, across: Pixels) -> Point<Pixels> {
    match axis {
        Axis::Vertical => point(across, along),
        Axis::Horizontal => point(along, across),
    }
}

#[cfg(test)]
mod tests {
    // Not the one of GPUI.
    use core::prelude::v1::test;

    use super::*;

    #[test]
    fn the_thumb_is_the_part_in_view() {
        let place = |view, hidden, above| Scrolled { view, hidden, above };
        assert_eq!(Thumb::new(100., place(100., 0., 0.)), None);
        assert_eq!(Thumb::new(10., place(100., 50., 0.)), None);
        let half = Thumb::new(100., place(100., 100., 50.)).unwrap();
        assert_eq!((half.top, half.length), (25., 50.));
        assert_eq!(half.above(25., 100., 100.), 50.);
        let long = Thumb::new(100., place(100., 1e9, 1e9)).unwrap();
        assert_eq!((long.top, long.length), (72., 28.));
        assert_eq!(long.above(-30., 100., 1e9), 0.);
        assert_eq!(long.above(300., 100., 1e9), 1e9);
    }
}
