//! The little window that finds words, over the corner of a text or a document. It knows nothing of what it looks in.

use gpui_kit::{
    component::{
        Sizable as _,
        input::{Input, InputEvent, InputState},
    },
    prelude::*,
    *,
};

use crate::{fonts, hint_view, theme, tr, tr_count};

const WIDTH: f32 = 440.;
/// From the right, so that it stays beside a scroll bar.
const BESIDE: f32 = 18.;

/// What is looked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    pub text: String,
    pub regex: bool,
    pub case: bool,
    /// Whole words only.
    pub word: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FindEvent {
    /// Another text or another option.
    Changed,
    /// To the next one, or to the one before.
    Go(bool),
    Closed,
}

/// What became of the search.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Outcome {
    /// There is nothing to look for.
    #[default]
    Nothing,
    Invalid,
    Searching,
    Found {
        count: usize,
        /// The one that is looked at, from 0.
        current: Option<usize>,
        more: bool,
    },
}

impl Outcome {
    /// And whether that is good news.
    pub fn text(self) -> (String, bool) {
        match self {
            Self::Nothing => (String::new(), true),
            Self::Invalid => (tr("Expression invalide", "Not a valid expression").into(), false),
            Self::Searching => (tr("Recherche…", "Searching…").into(), true),
            Self::Found { count: 0, more, .. } => match more {
                true => Self::Searching.text(),
                false => (tr("Aucun résultat", "No match").into(), false),
            },
            Self::Found { count, current, more } => {
                let more = if more { "+" } else { "" };
                let text = match current {
                    Some(index) => format!("{} / {count}{more}", index + 1),
                    None => format!(
                        "{count}{more} {}",
                        tr_count(count, "résultat|résultats", "match|matches")
                    ),
                };
                (text, true)
            }
        }
    }
}

pub struct FindBox {
    field: Entity<InputState>,
    wanted: Wanted,
    outcome: Outcome,
    _typed: Subscription,
}

impl EventEmitter<FindEvent> for FindBox {}

impl Focusable for FindBox {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.field.focus_handle(cx)
    }
}

impl FindBox {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Rechercher", "Find")));
        let typed = cx.subscribe(&field, |this, field, event: &InputEvent, cx| match event {
            InputEvent::Change => {
                let text = field.read(cx).value();
                // The field also says so for Enter, which changes nothing.
                if text != this.wanted.text {
                    this.wanted.text = text.to_string();
                    cx.emit(FindEvent::Changed);
                }
            }
            InputEvent::PressEnter { shift, .. } => cx.emit(FindEvent::Go(!shift)),
            _ => {}
        });
        Self {
            field,
            wanted: Wanted::default(),
            outcome: Outcome::default(),
            _typed: typed,
        }
    }

    /// With the words that are selected in the document, if there are any.
    pub fn open(&mut self, selected: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.field.clone().update(cx, |field, cx| {
            field.set_placeholder(tr("Rechercher", "Find"), window, cx);
            if let Some(selected) =
                selected.filter(|text| !text.is_empty() && text.len() <= 200 && !text.contains('\n'))
            {
                field.set_value(selected, window, cx);
            }
            field.focus(window, cx);
            field.select_all(window, cx);
        });
        let text = self.field.read(cx).value().to_string();
        if text != self.wanted.text {
            self.wanted.text = text;
            cx.emit(FindEvent::Changed);
        }
        cx.notify();
    }

    pub fn wanted(&self) -> &Wanted {
        &self.wanted
    }

    pub fn show(&mut self, outcome: Outcome, cx: &mut Context<Self>) {
        if self.outcome != outcome {
            self.outcome = outcome;
            cx.notify();
        }
    }

    pub fn outcome(&self) -> Outcome {
        self.outcome
    }

    fn option(
        &self,
        id: &'static str,
        caption: &'static str,
        hint: &'static str,
        option: fn(&mut Wanted) -> &mut bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let is_on = *option(&mut self.wanted.clone());
        find_button(id, caption, hint, is_on).on_click(cx.listener(move |this, _, _, cx| {
            let option = option(&mut this.wanted);
            *option = !*option;
            cx.emit(FindEvent::Changed);
            cx.notify();
        }))
    }
}

/// The card that floats over the corner of the view.
pub fn find_card() -> Div {
    div()
        .absolute()
        .top(px(8.))
        .right(px(BESIDE))
        .w(px(WIDTH))
        // A narrow view keeps all of its buttons.
        .max_w(relative(0.96))
        .p(px(8.))
        .flex()
        .flex_col()
        .gap(px(6.))
        .rounded(px(8.))
        .border_1()
        .border_color(theme::border())
        .bg(theme::panel())
        .shadow_lg()
        .font_family(fonts::text())
        .text_size(px(fonts::size()))
        .text_color(theme::text())
        // What is under it is not clicked and does not scroll.
        .occlude()
        .cursor_default()
}

pub fn find_field(state: &Entity<InputState>, is_wrong: bool) -> Div {
    let border = if is_wrong { theme::danger() } else { theme::field() };
    div()
        .flex_1()
        .min_w(px(80.))
        .h(px(26.))
        .flex()
        .items_center()
        .rounded(px(4.))
        .border_1()
        .border_color(border)
        .bg(theme::field())
        .child(Input::new(state).appearance(false).small().text_color(theme::text()))
}

pub fn find_button(id: &'static str, caption: &'static str, hint: &'static str, is_on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .flex_none()
        .h(px(26.))
        .min_w(px(26.))
        .px(px(5.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .cursor_pointer()
        .hover(|style| style.bg(theme::button_hover()))
        .when(is_on, |button| button.bg(theme::button()).text_color(theme::accent()))
        .child(caption)
        .tooltip(move |_, cx| hint_view(hint.into(), None, cx))
}

/// The number of matches, or why there is none.
pub fn find_count(outcome: Outcome) -> Div {
    let (text, is_good) = outcome.text();
    let colour = if is_good { theme::faint_text() } else { theme::danger() };
    div()
        .debug_selector(|| "find-count".into())
        .flex_none()
        .min_w(px(64.))
        .text_right()
        .text_color(colour)
        .child(text)
}

impl Render for FindBox {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_wrong = !self.outcome.text().1;
        let options = [
            self.option(
                "find-case",
                "Aa",
                tr("Respecter la casse", "Match case"),
                |wanted| &mut wanted.case,
                cx,
            )
            .into_any_element(),
            self.option(
                "find-word",
                "“”",
                tr("Mot entier", "Whole word"),
                |wanted| &mut wanted.word,
                cx,
            )
            .into_any_element(),
            self.option(
                "find-regex",
                ".*",
                tr("Expression régulière", "Regular expression"),
                |wanted| &mut wanted.regex,
                cx,
            )
            .into_any_element(),
        ];
        let go = |forward: bool| cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(FindEvent::Go(forward)));
        find_card()
            .capture_key_down(cx.listener(|_, event: &KeyDownEvent, _, cx| {
                let key = &event.keystroke;
                let event = match key.key.as_str() {
                    "escape" => FindEvent::Closed,
                    "f3" => FindEvent::Go(!key.modifiers.shift),
                    _ => return,
                };
                cx.stop_propagation();
                cx.emit(event);
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(find_field(&self.field, is_wrong))
                    .children(options),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(4.))
                    .child(find_count(self.outcome).flex_1().text_left().pl(px(8.)))
                    .child(
                        find_button(
                            "find-previous",
                            "↑",
                            tr("Précédent (Maj+F3)", "Previous (Shift+F3)"),
                            false,
                        )
                        .on_click(go(false)),
                    )
                    .child(find_button("find-next", "↓", tr("Suivant (F3)", "Next (F3)"), false).on_click(go(true)))
                    .child(
                        find_button("find-close", "×", tr("Fermer (Échap)", "Close (Esc)"), false)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(FindEvent::Closed))),
                    ),
            )
    }
}
