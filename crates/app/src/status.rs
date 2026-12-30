//! The status bar: where the caret is, what the file is, and the lists behind these words.

use files::{Encoding, LineEnding};
use gpui_kit::{prelude::*, *};
use ui_kit::{hint_view, theme, tr, tr_count};
use win::i18n::{self, Language};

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
                (1, count) => format!(
                    "{place}   ({count} {})",
                    tr_count(count, "sélectionné|sélectionnés", "selected|selected")
                ),
                (many, count) => format!(
                    "{many} {}   ({count} {})",
                    tr_count(many, "sélection|sélections", "selection|selections"),
                    tr_count(count, "caractère|caractères", "character|characters")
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
        let printing = self.printing_text().map(|text| {
            div().flex().items_center().gap(px(4.)).child(text).child(
                word("stop-printing")
                    .text_color(theme::accent())
                    .child(tr("Annuler", "Cancel"))
                    .on_click(cx.listener(|this, _, window, cx| this.run(Command::StopPrinting, window, cx))),
            )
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
        let tongue = word("tongue")
            .gap(px(5.))
            .aria_label(tr("Langue", "Language"))
            .child(globe())
            .child(i18n::language().code().to_uppercase())
            .tooltip(|_, cx| hint_view(tr("Langue", "Language").into(), None, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    // The list closes by itself when this is pressed again.
                    window.prevent_default();
                    cx.stop_propagation();
                    this.run(Command::ShowTongues, window, cx);
                }),
            );
        let is_open = self.settings.is_some();
        let settings = word("settings-button")
            .debug_selector(|| "settings-button".into())
            .aria_label(tr("Paramètres", "Settings"))
            .child(gear(if is_open { theme::accent() } else { theme::status_text() }))
            .tooltip(|_, cx| hint_view(tr("Paramètres", "Settings").into(), Some("Ctrl+,".into()), cx))
            .on_click(cx.listener(|this, _, window, cx| this.run(Command::ShowSettings, window, cx)));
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
                    .children(printing)
                    .children(update)
                    .children(preview)
                    .children(lists)
                    .child(tongue)
                    .child(settings)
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

/// Names each language in itself: who does not read the current one finds theirs.
pub fn tongue_items(chosen: Option<&str>) -> Vec<Item> {
    let system = format!(
        "{} ({})",
        if crate::add_on::is_running() {
            tr("Langue de rustyfiles", "Language of rustyfiles")
        } else {
            tr("Langue du PC", "Language of the PC")
        },
        win::i18n::by_default().name()
    );
    let mut items = vec![
        Item::new(system, "", Command::Tongue(None)).checked(chosen.is_none()),
        Item::Line,
    ];
    items.extend(Language::all().into_iter().map(|language| {
        let is_chosen = chosen == Some(language.code());
        Item::new(language.name(), "", Command::Tongue(Some(language))).checked(is_chosen)
    }));
    items
}

/// Drawn: a font may have it in colours, or not at all.
fn globe() -> impl IntoElement {
    let round = || {
        div()
            .absolute()
            .border_1()
            .border_color(theme::status_text())
            .rounded_full()
    };
    div()
        .relative()
        .flex_none()
        .size(px(13.))
        .child(round().inset_0())
        .child(round().top_0().bottom_0().left(px(3.5)).w(px(6.)))
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(6.))
                .h(px(1.))
                .bg(theme::status_text()),
        )
}

/// A ring with teeth.
fn gear(color: Rgba) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            const STEPS: usize = 64;
            let at = |step: usize, radius: f32| {
                let (sin, cos) = (step as f32 * std::f32::consts::TAU / STEPS as f32).sin_cos();
                bounds.center() + point(px(radius * cos), px(radius * sin))
            };
            let mut path = PathBuilder::stroke(px(1.2));
            // Eight teeth, each as wide as the gap after it.
            let outer = |step: usize| if (step / 4).is_multiple_of(2) { 6.2 } else { 4.6 };
            path.move_to(at(0, outer(0)));
            for step in 1..STEPS {
                path.line_to(at(step, outer(step)));
            }
            path.close();
            path.move_to(at(0, 2.));
            for step in 1..STEPS {
                path.line_to(at(step, 2.));
            }
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .flex_none()
    .size(px(14.))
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
