//! A question over the window. Nothing else can be done until it is answered.

use gpui_kit::{prelude::*, *};
use ui_kit::theme;

type Answer = Box<dyn FnOnce(&mut Window, &mut App)>;

pub struct Choice {
    label: SharedString,
    answer: Option<Answer>,
}

impl Choice {
    pub fn new(label: impl Into<SharedString>, answer: impl FnOnce(&mut Window, &mut App) + 'static) -> Self {
        Self {
            label: label.into(),
            answer: Some(Box::new(answer)),
        }
    }

    /// Only closes the dialog.
    pub fn nothing(label: impl Into<SharedString>) -> Self {
        Self::new(label, |_, _| ())
    }
}

pub struct Dialog {
    title: SharedString,
    text: SharedString,
    logo: bool,
    /// The first one is what Enter does, the last one what Escape does.
    choices: Vec<Choice>,
    selected: usize,
    focus: FocusHandle,
}

/// Answered, whatever the answer.
pub struct Closed;

impl EventEmitter<Closed> for Dialog {}

impl Focusable for Dialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Dialog {
    pub fn new(
        title: impl Into<SharedString>,
        text: impl Into<SharedString>,
        choices: Vec<Choice>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            title: title.into(),
            text: text.into(),
            logo: false,
            choices,
            selected: 0,
            focus: cx.focus_handle(),
        }
    }

    pub fn with_logo(mut self) -> Self {
        self.logo = true;
        self
    }

    fn answer(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let answer = self.choices.get_mut(index).and_then(|choice| choice.answer.take());
        if let Some(answer) = answer {
            cx.emit(Closed);
            // After the window has its focus back.
            window.defer(cx, answer);
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.choices.len();
        match event.keystroke.key.as_str() {
            "enter" | "space" => self.answer(self.selected, window, cx),
            "escape" => self.answer(count - 1, window, cx),
            "tab" if event.keystroke.modifiers.shift => self.selected = (self.selected + count - 1) % count,
            "tab" | "right" => self.selected = (self.selected + 1) % count,
            "left" => self.selected = (self.selected + count - 1) % count,
            _ => {}
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for Dialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let buttons = self.choices.iter().enumerate().map(|(index, choice)| {
            let is_selected = index == self.selected;
            div()
                .id(index)
                .px(px(14.))
                .py(px(6.))
                .rounded(px(4.))
                .border_1()
                .border_color(if is_selected { theme::accent() } else { theme::button() })
                .bg(theme::button())
                .hover(|button| button.bg(theme::button_hover()))
                .text_color(theme::menu_text())
                .child(choice.label.clone())
                .on_click(cx.listener(move |dialog, _, window, cx| dialog.answer(index, window, cx)))
        });
        let logo = self
            .logo
            .then(|| img(crate::logo()).size(px(96.)).flex_none().mr(px(18.)));
        div()
            .absolute()
            .size_full()
            .occlude()
            .bg(theme::veil())
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(Self::on_key))
                    .max_w(px(560.))
                    .m(px(20.))
                    .p(px(20.))
                    .rounded(px(8.))
                    .bg(theme::panel())
                    .border_1()
                    .border_color(theme::border())
                    .shadow_lg()
                    .flex()
                    .children(logo)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w(px(300.))
                            .gap(px(10.))
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .text_color(theme::menu_text())
                                    .child(self.title.clone()),
                            )
                            .child(div().text_color(theme::status_text()).child(self.text.clone()))
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .justify_end()
                                    .gap(px(8.))
                                    .mt(px(8.))
                                    .children(buttons),
                            ),
                    ),
            )
    }
}
