//! Where the preview is: beside the text, or above or below it. Its handle is dragged to another side, and the place it
//! would take is shown meanwhile.

use files::Side;
use gpui_kit::{prelude::*, *};
use ui_kit::{fonts, theme, tr};

use crate::workspace::Workspace;

/// The preview, while it is dragged.
pub struct Moved;

/// Under the mouse meanwhile.
struct Ghost;

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(12.))
            .py(px(6.))
            .rounded(px(4.))
            .bg(theme::strip_button())
            .text_color(theme::strip_button_text())
            .font_family(fonts::text())
            .text_size(px(fonts::size()))
            .child(tr("Aperçu", "Preview"))
    }
}

struct Hint(&'static str);

impl Render for Hint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .mt(px(8.))
            .px(px(8.))
            .py(px(4.))
            .rounded(px(4.))
            .border_1()
            .border_color(theme::border())
            .bg(theme::menu())
            .text_color(theme::menu_text())
            .font_family(fonts::text())
            .text_size(px(fonts::size()))
            .child(self.0)
    }
}

/// The side whose edge is the nearest. `x` and `y` from 0 to 1.
fn nearest(x: f32, y: f32) -> Side {
    let (x, y) = (x - 0.5, y - 0.5);
    match (x.abs() > y.abs(), x > 0., y > 0.) {
        (true, true, _) => Side::Right,
        (true, false, _) => Side::Left,
        (false, _, true) => Side::Below,
        (false, _, false) => Side::Above,
    }
}

impl Workspace {
    /// Where the preview of the tab is.
    pub fn side(&self, cx: &App) -> Side {
        let kind = self.active().and_then(|document| document.kind(cx));
        kind.and_then(|kind| self.opening(kind).side)
            .unwrap_or(self.preferences.preview_side)
    }

    fn move_preview(&mut self, side: Side, cx: &mut Context<Self>) {
        self.landing = None;
        if self.side(cx) != side {
            match self.active().and_then(|document| document.kind(cx)) {
                Some(kind) => self.preferences.openings.entry(kind.code().into()).or_default().side = Some(side),
                None => self.preferences.preview_side = side,
            }
            self.save_preferences(cx);
        }
        cx.notify();
    }

    /// The handle at the top of the preview.
    pub fn handle(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let dots = (0..5).map(|_| div().size(px(3.)).rounded_full().bg(theme::menu_text()));
        div().absolute().top(px(4.)).left_0().w_full().flex().justify_center().child(
            div()
                .id("move-preview")
                .debug_selector(|| "move-preview".into())
                .h(px(16.))
                .px(px(14.))
                .flex()
                .items_center()
                .gap(px(4.))
                .rounded(px(8.))
                .bg(theme::button())
                .opacity(0.75)
                .hover(|handle| handle.opacity(1.).bg(theme::button_hover()))
                .cursor_grab()
                .occlude()
                .children(dots)
                .tooltip(|_, cx| {
                    let text = tr(
                        "Glissez pour placer l'aperçu à droite, dessous, à gauche ou dessus. Cliquez pour passer de droite à dessous.",
                        "Drag to put the preview right, below, left or above. Click to go from right to below.",
                    );
                    cx.new(|_| Hint(text)).into()
                })
                .on_drag(Moved, |_, _, _, cx| cx.new(|_| Ghost))
                .on_click(cx.listener(|this, _, _, cx| {
                    let next = match this.side(cx) {
                        Side::Below => Side::Right,
                        _ => Side::Below,
                    };
                    this.move_preview(next, cx);
                })),
        )
    }

    /// Over the text and the preview while the handle is dragged.
    pub fn landing_view(&mut self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if !cx.has_active_drag() {
            self.landing = None;
        }
        let shown = self.landing.map(|side| {
            let half = |place: Div| match side {
                Side::Right => place.top_0().right_0().h_full().w(relative(0.5)),
                Side::Left => place.top_0().left_0().h_full().w(relative(0.5)),
                Side::Below => place.bottom_0().left_0().w_full().h(relative(0.5)),
                Side::Above => place.top_0().left_0().w_full().h(relative(0.5)),
            };
            let label = match side {
                Side::Right => tr("Aperçu à droite", "Preview on the right"),
                Side::Left => tr("Aperçu à gauche", "Preview on the left"),
                Side::Below => tr("Aperçu dessous", "Preview below"),
                Side::Above => tr("Aperçu dessus", "Preview above"),
            };
            half(div().absolute())
                .flex()
                .items_center()
                .justify_center()
                .bg(theme::landing())
                .border_2()
                .border_color(theme::accent())
                .child(
                    div()
                        .px(px(14.))
                        .py(px(8.))
                        .rounded(px(6.))
                        .bg(theme::panel())
                        .text_color(theme::menu_text())
                        .child(label),
                )
        });
        cx.has_active_drag().then(|| {
            div()
                .absolute()
                .size_full()
                .on_drag_move(cx.listener(|this, event: &DragMoveEvent<Moved>, _, cx| {
                    let (at, bounds) = (event.event.position - event.bounds.origin, event.bounds.size);
                    let is_over = event.bounds.contains(&event.event.position);
                    let side = is_over.then(|| nearest(at.x / bounds.width, at.y / bounds.height));
                    if this.landing != side {
                        this.landing = side;
                        cx.notify();
                    }
                }))
                .on_drop(cx.listener(|this, _: &Moved, _, cx| {
                    if let Some(side) = this.landing {
                        this.move_preview(side, cx);
                    }
                }))
                .children(shown)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Side, nearest};

    #[test]
    fn the_nearest_edge_wins() {
        assert_eq!(nearest(0.9, 0.5), Side::Right);
        assert_eq!(nearest(0.1, 0.4), Side::Left);
        assert_eq!(nearest(0.5, 0.95), Side::Below);
        assert_eq!(nearest(0.45, 0.), Side::Above);
    }
}
