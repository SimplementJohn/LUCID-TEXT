//! What a button says while the mouse rests on it.

use gpui_kit::{prelude::*, *};

use crate::{fonts, theme};

struct Hint {
    title: SharedString,
    explanation: Option<SharedString>,
}

pub fn hint_view(title: SharedString, explanation: Option<SharedString>, cx: &mut App) -> AnyView {
    cx.new(|_| Hint { title, explanation }).into()
}

impl Render for Hint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .mt(px(8.))
            .px(px(8.))
            .py(px(4.))
            .max_w(px(if self.explanation.is_some() { 300. } else { 600. }))
            .rounded(px(4.))
            .border_1()
            .border_color(theme::border())
            .bg(theme::menu())
            .text_color(theme::menu_text())
            .font_family(fonts::text())
            .text_size(px(fonts::size()))
            .child(self.title.clone())
            .children(
                self.explanation
                    .clone()
                    .map(|text| div().mt(px(2.)).text_color(theme::menu_faint()).child(text)),
            )
    }
}
