//! The status bar: where the caret is, what the file is, and the lists behind these words.

use files::{Encoding, LineEnding};
use gpui_kit::{prelude::*, *};
use ui_kit::{theme, tr};

use crate::{
    command::Command,
    document::{Body, View},
    menu::Item,
    workspace::{Opened, Workspace},
};

impl Workspace {
    pub fn status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let editor = self.editor();
        let place = editor.as_ref().map(|editor| {
            let editor = editor.read(cx);
            let (line, column) = editor.caret();
            let place = format!(
                "{} {}, {} {}",
                tr("Ligne", "Line"),
                line + 1,
                tr("colonne", "Column"),
                column + 1
            );
            match editor.selected() {
                (_, 0) => place,
                (1, count) => format!("{place}   ({count} {})", tr("sélectionnés", "selected")),
                (many, count) => format!(
                    "{many} {}   ({count} {})",
                    tr("sélections", "selections"),
                    tr("caractères", "characters")
                ),
            }
        });
        let said = self.said.as_ref().map(|(text, is_good, _)| {
            div()
                .overflow_hidden()
                .text_ellipsis()
                .text_color(if *is_good { theme::success() } else { theme::danger() })
                .child(text.clone())
        });
        let update = self.updates.shown().map(|text| {
            word("update")
                .text_color(theme::accent())
                .child(text)
                .on_click(cx.listener(|this, _, window, cx| this.run(Command::PostponeUpdate(false), window, cx)))
        });
        let version = word("version")
            .text_color(theme::faint_text())
            .child(format!("v{}", crate::version()))
            .on_click(cx.listener(|this, _, window, cx| this.run(Command::About, window, cx)));
        let document = self.active();
        let is_text = document.is_some_and(|document| matches!(document.body, Body::Text(_)));
        let language = editor.map(|editor| editor.read(cx).language());
        let is_json = language.as_ref().is_some_and(syntax::Language::is_json);
        let is_diagram = document.is_some_and(|document| document.is_diagram(cx));
        let is_picture = document.is_some_and(|document| document.is_picture(cx));
        let is_drawing = is_picture || document.is_some_and(|document| document.is_svg(cx));
        let has_preview =
            is_drawing || is_diagram || is_json || language.as_ref().is_some_and(syntax::Language::is_markdown);
        let view = document.map(|document| document.view).unwrap_or_default();
        let preview = (has_preview || view != View::Text).then(|| {
            let text = match view {
                View::Text if is_picture => tr("Octets", "Bytes"),
                View::Preview if document.is_some_and(|document| document.has_pages(cx)) => tr("Document", "Document"),
                View::Preview if is_picture => tr("Image", "Picture"),
                View::Text if is_drawing => tr("Image", "Picture"),
                View::Text if is_diagram => tr("Schéma", "Diagram"),
                View::Text if is_json => tr("Tableau", "Table"),
                View::Text => tr("Aperçu", "Preview"),
                View::Side => tr("Côte à côte", "Side by side"),
                View::Preview if is_drawing => tr("Image seule", "Picture only"),
                View::Preview if is_diagram => tr("Schéma seul", "Diagram only"),
                View::Preview if is_json => tr("Tableau seul", "Table only"),
                View::Preview => tr("Aperçu seul", "Preview only"),
            };
            word("preview")
                .text_color(if view == View::Text {
                    theme::status_text()
                } else {
                    theme::accent()
                })
                .child(text)
                .on_click(cx.listener(|this, _, window, cx| this.run(Command::NextPreview, window, cx)))
        });
        let list = |id: &'static str, text: SharedString, opened: Opened, cx: &mut Context<Self>| {
            word(id).child(text).on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    // The list closes by itself when its own word is pressed.
                    window.prevent_default();
                    cx.stop_propagation();
                    let top = window.viewport_size().height - px(24.);
                    this.open_menu(opened, Some(point(event.position.x, top)), window, cx);
                }),
            )
        };
        let mut lists = Vec::new();
        if let Some(document) = document.filter(|_| is_text) {
            let ending = document.line_ending.name().into();
            lists.push(list("encoding", document.encoding.name().into(), Opened::Encodings, cx));
            lists.push(list("ending", ending, Opened::LineEndings, cx));
        }
        if let Some(language) = language {
            lists.push(list(
                "language",
                language.name().to_owned().into(),
                Opened::Languages,
                cx,
            ));
        }
        div()
            .flex_none()
            .h(px(24.))
            .px(px(8.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .whitespace_nowrap()
            .bg(theme::status())
            .text_color(theme::status_text())
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .gap(px(18.))
                    .px(px(6.))
                    .children(place)
                    .children(said),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .gap(px(4.))
                    .items_center()
                    .children(update)
                    .children(preview)
                    .children(lists)
                    .child(version),
            )
    }

    pub fn encoding_items(&self, cx: &App) -> Vec<Item> {
        let Some(document) = self.active() else {
            return Vec::new();
        };
        // Reading again would lose what is not saved.
        let can_read = document.path.is_some() && document.stamp.is_some() && !document.is_modified(cx);
        let mut items = vec![Item::Title(tr("Rouvrir en", "Reopen in").into())];
        // Whether there is a byte order mark is found out by reading.
        let read = [
            Encoding::Utf8,
            Encoding::Utf16LeNoBom,
            Encoding::Utf16BeNoBom,
            Encoding::Windows1252,
        ];
        items.extend(read.map(|encoding| Item::new(encoding.name(), "", Command::ReadAs(encoding)).enabled(can_read)));
        items.push(Item::Line);
        items.push(Item::Title(tr("Enregistrer en", "Save in").into()));
        items.extend(Encoding::all().iter().copied().map(|encoding| {
            Item::new(encoding.name(), "", Command::SaveIn(encoding)).checked(encoding == document.encoding)
        }));
        items
    }

    pub fn line_ending_items(&self) -> Vec<Item> {
        let now = self.active().map(|document| document.line_ending);
        [LineEnding::CrLf, LineEnding::Lf]
            .map(|ending| Item::new(ending.name(), "", Command::EndLines(ending)).checked(now == Some(ending)))
            .into()
    }

    pub fn language_items(&self, cx: &App) -> Vec<Item> {
        let now = self.editor().map(|editor| editor.read(cx).language());
        syntax::Language::all()
            .into_iter()
            .map(|language| {
                let is_now = now.as_ref() == Some(&language);
                Item::new(language.name().to_owned(), "", Command::Speak(language)).checked(is_now)
            })
            .collect()
    }
}

fn word(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .px(px(8.))
        .h(px(20.))
        .flex()
        .items_center()
        .rounded(px(3.))
        .hover(|word| word.bg(theme::button()))
}
