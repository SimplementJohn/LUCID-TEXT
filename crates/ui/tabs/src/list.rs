//! The list of all the tabs, for when they do not fit in the bar.

use gpui_kit::{prelude::FluentBuilder, *};
use ui_kit::theme;

use crate::{
    HEIGHT, TabBar, TabEvent,
    icon::{self, Icon},
};

const ROW: f32 = 26.;
const WIDTH: f32 = 380.;

impl TabBar {
    pub(crate) fn open_list(&mut self, cx: &mut Context<Self>) {
        if self.tabs.is_empty() {
            return;
        }
        let scroll = ScrollHandle::new();
        if let Some(index) = self.active_index() {
            scroll.scroll_to_item(index);
        }
        self.list = Some(scroll);
        cx.notify();
    }

    fn close_list(&mut self, cx: &mut Context<Self>) {
        self.list = None;
        cx.notify();
    }

    /// To put in the button that opens it.
    pub(crate) fn list(&self, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let scroll = self.list.as_ref()?;
        let size = window.viewport_size();
        let rows = self.tabs.iter().map(|tab| {
            let (id, active) = (tab.id, tab.id == self.active);
            div()
                .id(("row", id))
                .debug_selector(|| format!("row {id}"))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.))
                .h(px(ROW))
                .pr(px(10.))
                .rounded(px(4.))
                .when(active, |this| this.bg(theme::menu_hover()))
                .hover(|style| style.bg(theme::menu_hover()))
                .child(
                    div()
                        .flex_none()
                        .relative()
                        .size(px(ROW))
                        .when(tab.modified, |this| this.child(icon::draw(Icon::Dot, theme::accent()))),
                )
                .child(
                    div()
                        .flex_none()
                        .max_w(px(WIDTH * 0.6))
                        .truncate()
                        .child(tab.title.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(theme::menu_faint())
                        .child(tab.hint.clone()),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.close_list(cx);
                    if this.active != id {
                        cx.emit(TabEvent::Select(id));
                    }
                    cx.stop_propagation();
                }))
        });
        let list = div()
            .id("list")
            .debug_selector(|| "list".into())
            .occlude()
            .flex()
            .flex_col()
            .w(px(WIDTH).min(size.width - px(8.)))
            .max_h((size.height - px(HEIGHT + 8.)).max(px(ROW)))
            .overflow_y_scroll()
            .track_scroll(scroll)
            .p(px(4.))
            .rounded(px(6.))
            .border_1()
            .border_color(theme::border())
            .bg(theme::menu())
            .text_color(theme::menu_text())
            .shadow_lg()
            .children(rows);
        // Takes every click outside of the list, also the one on the button, and only closes it.
        let around = div()
            .id("around")
            .occlude()
            .size_full()
            .on_any_mouse_down(cx.listener(|this, _, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
                this.close_list(cx);
            }));
        let around = anchored()
            .position(point(px(0.), px(0.)))
            .child(div().w(size.width).h(size.height).child(around));
        let list = anchored()
            .anchor(Anchor::TopRight)
            .snap_to_window_with_margin(px(4.))
            .child(list);
        Some(
            div()
                .absolute()
                .right_0()
                .bottom(px(-4.))
                .child(deferred(around).with_priority(1))
                .child(deferred(list).with_priority(2)),
        )
    }
}
