//! The page of the settings, in place of the text. Every choice counts at once: there is nothing to confirm.

use std::{collections::BTreeMap, path::Path, rc::Rc};

use files::{Rule, Side, View};
use gpui_kit::{
    component::{
        Sizable as _,
        input::{Input, InputEvent, InputState},
    },
    prelude::*,
    *,
};
use syntax::Language;
use ui_kit::{host::Material, theme, tr};

use crate::{
    add_on,
    command::Command,
    document::{Body, Kind, first_line},
    workspace::{Opened, Workspace},
};

type Rules = BTreeMap<String, Rule>;

/// In small letters, without its dot. Empty when there is none.
pub fn extension_of(path: Option<&Path>) -> String {
    path.and_then(Path::extension)
        .map(|extension| extension.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

pub fn rule_of<'a>(rules: &'a Rules, path: Option<&Path>) -> Option<&'a Rule> {
    rules.get(&extension_of(path))
}

/// The one that the user wants for this extension, or the one the program finds.
pub fn language_of(rules: &Rules, path: Option<&Path>, first_line: &str) -> Language {
    rule_of(rules, path)
        .and_then(|rule| Language::named(rule.language.as_deref()?))
        .unwrap_or_else(|| Language::of(path, first_line))
}

/// `*.LOG`, `.log` and `log` are the same. `None`: no extension can be this.
fn typed_extension(text: &str) -> Option<String> {
    let text = text.trim().trim_start_matches('*').trim_start_matches('.');
    let is_one = |letter: char| !letter.is_whitespace() && !letter.is_control() && !"./\\:*?\"<>|".contains(letter);
    (!text.is_empty() && text.len() <= 32 && text.chars().all(is_one)).then(|| text.to_lowercase())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Look,
    Writing,
    Files,
    Updates,
}

impl Page {
    fn all() -> impl Iterator<Item = Self> {
        [Self::Look, Self::Writing, Self::Files, Self::Updates]
            .into_iter()
            // rustyfiles updates its add-ons.
            .filter(|page| *page != Self::Updates || !add_on::is_running())
    }

    fn name(self) -> &'static str {
        match self {
            Self::Look => tr("Apparence", "Appearance"),
            Self::Writing => tr("Écriture", "Writing"),
            Self::Files => tr("Types de fichiers", "File types"),
            Self::Updates => tr("Mises à jour", "Updates"),
        }
    }
}

/// One choice of the user.
struct Row {
    label: SharedString,
    control: AnyElement,
}

/// Rows that belong together, on one card.
struct Group {
    title: SharedString,
    about: SharedString,
    rows: Vec<Row>,
}

impl Group {
    fn new(title: impl Into<SharedString>, about: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            about: about.into(),
            rows: Vec::new(),
        }
    }

    fn row(mut self, label: impl Into<SharedString>, control: impl IntoElement) -> Self {
        self.rows.push(Row {
            label: label.into(),
            control: control.into_any_element(),
        });
        self
    }

    /// Only what has these words. All of it when they are in the title.
    fn with(mut self, words: &str) -> Option<Self> {
        let has = |text: &str| text.to_lowercase().contains(words);
        if !has(&self.title) && !has(&self.about) {
            self.rows.retain(|row| has(&row.label));
        }
        (!self.rows.is_empty()).then_some(self)
    }
}

pub struct Settings {
    workspace: WeakEntity<Workspace>,
    page: Page,
    search: Entity<InputState>,
    extension: Entity<InputState>,
    scroll: ScrollHandle,
    _subscriptions: [Subscription; 3],
}

impl Focusable for Settings {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.search.focus_handle(cx)
    }
}

fn search_hint() -> &'static str {
    tr("Rechercher un réglage", "Search the settings")
}

type Press = Rc<dyn Fn(&mut Workspace, &ClickEvent, &mut Window, &mut Context<Workspace>)>;

impl Settings {
    fn new(workspace: &Entity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(search_hint()));
        let extension = cx.new(|cx| InputState::new(window, cx).placeholder(".log"));
        let subscriptions = [
            // What a menu or a key changes meanwhile.
            cx.observe(workspace, |_, _, cx| cx.notify()),
            cx.subscribe(&search, |settings, _, event: &InputEvent, cx| {
                if let InputEvent::Change = event {
                    settings.scroll.set_offset(Point::default());
                    cx.notify();
                }
            }),
            cx.subscribe_in(
                &extension,
                window,
                |settings, _, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { .. } => settings.add_extension(window, cx),
                    InputEvent::Change => cx.notify(),
                    _ => {}
                },
            ),
        ];
        Self {
            workspace: workspace.downgrade(),
            page: Page::Look,
            search,
            extension,
            scroll: ScrollHandle::new(),
            _subscriptions: subscriptions,
        }
    }

    pub fn change_language(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search
            .update(cx, |field, cx| field.set_placeholder(search_hint(), window, cx));
        cx.notify();
    }

    pub fn show(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        self.scroll.set_offset(Point::default());
        cx.notify();
    }

    fn add_extension(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(extension) = typed_extension(&self.extension.read(cx).value()) else {
            return;
        };
        self.extension.update(cx, |field, cx| field.set_value("", window, cx));
        _ = self.workspace.update(cx, |workspace, cx| {
            workspace.preferences.extensions.entry(extension).or_default();
            workspace.save_preferences(cx);
            cx.notify();
        });
    }

    /// Calls the window when it is pressed, with the mouse or a key.
    fn press(&self, button: Stateful<Div>, press: Press) -> Stateful<Div> {
        let workspace = self.workspace.clone();
        button
            .tab_index(0)
            .cursor_pointer()
            .border_1()
            .border_color(gpui_kit::transparent_black())
            .focus_visible(|button| button.border_color(theme::accent()))
            .on_click(move |event, window, cx| {
                _ = workspace.update(cx, |workspace, cx| press(workspace, event, window, cx));
            })
    }

    fn run(&self, button: Stateful<Div>, command: Command) -> Stateful<Div> {
        self.press(
            button,
            Rc::new(move |workspace, _, window, cx| workspace.run(command.clone(), window, cx)),
        )
    }

    fn switch(&self, id: &'static str, is_on: bool, press: Press) -> impl IntoElement + use<> {
        let track = div()
            .id(id)
            .debug_selector(move || id.into())
            .flex_none()
            .w(px(38.))
            .h(px(22.))
            .p(px(2.))
            .rounded_full()
            .flex()
            .items_center()
            .when(is_on, |track| track.justify_end().bg(theme::accent()))
            .when(!is_on, |track| track.bg(theme::button()))
            .child(div().size(px(16.)).rounded_full().bg(if is_on {
                theme::strip_button_text()
            } else {
                theme::menu_faint()
            }));
        self.press(track, press)
    }

    /// One of a few, all of them in view.
    fn choice(&self, id: impl Into<SharedString>, options: Vec<(SharedString, bool, Press)>) -> Div {
        let id: SharedString = id.into();
        let parts = options
            .into_iter()
            .enumerate()
            .map(|(index, (label, is_chosen, press))| {
                let name = format!("{id}-{index}");
                let part = div()
                    .id(SharedString::from(name.clone()))
                    .debug_selector(move || name)
                    .px(px(10.))
                    .h(px(24.))
                    .flex()
                    .items_center()
                    .rounded(px(4.))
                    .whitespace_nowrap()
                    .map(|part| {
                        if is_chosen {
                            part.bg(theme::accent()).text_color(theme::strip_button_text())
                        } else {
                            part.text_color(theme::menu_text())
                                .hover(|part| part.bg(theme::button_hover()))
                        }
                    })
                    .child(label);
                self.press(part, press)
            });
        div()
            .flex()
            .flex_wrap()
            .gap(px(2.))
            .p(px(2.))
            .rounded(px(6.))
            .bg(theme::field())
            .children(parts)
    }

    /// Opens a list, or does something.
    fn button(
        &self,
        id: impl Into<SharedString>,
        text: impl Into<SharedString>,
        opens: bool,
        press: Press,
    ) -> Stateful<Div> {
        let id: SharedString = id.into();
        let name = id.to_string();
        let button = div()
            .id(id)
            .debug_selector(move || name)
            .flex_none()
            .px(px(12.))
            .h(px(28.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(5.))
            .bg(theme::button())
            .hover(|button| button.bg(theme::button_hover()))
            .text_color(theme::menu_text())
            .child(text.into())
            .when(opens, |button| {
                button.child(div().text_color(theme::menu_faint()).child("▾"))
            });
        self.press(button, press)
    }

    fn look(&self, workspace: &Workspace) -> Vec<Group> {
        let shown = workspace.theme();
        let themes = workspace.themes().map(|theme| {
            let press: Press =
                Rc::new(move |workspace, _, window, cx| workspace.run(Command::Theme(theme), window, cx));
            (theme.name().into(), theme == shown, press)
        });
        let mut colours =
            Group::new(tr("Couleurs", "Colours"), "").row(tr("Thème", "Theme"), self.choice("theme", themes.collect()));
        if workspace.offers_materials() {
            let shown = workspace.material();
            let materials = [None].into_iter().chain(Material::ALL.map(Some)).map(|material| {
                let press: Press =
                    Rc::new(move |workspace, _, window, cx| workspace.run(Command::Material(material), window, cx));
                let name = material.map_or(tr("Uni", "Solid"), Material::name);
                (name.into(), material == shown, press)
            });
            colours = colours.row(
                tr("Derrière les barres", "Behind the bars"),
                self.choice("material", materials.collect()),
            );
        }
        let size = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(self.run(small_button("smaller", "−"), Command::SmallerText))
            .child(
                div()
                    .w(px(34.))
                    .text_center()
                    .child(format!("{}", workspace.preferences.text_size)),
            )
            .child(self.run(small_button("larger", "+"), Command::LargerText));
        let ink: Press = Rc::new(|workspace, _, window, cx| workspace.run(Command::Ink, window, cx));
        let text = Group::new(tr("Texte", "Text"), "")
            .row(tr("Taille du texte", "Text size"), size)
            .row(
                tr("Effet d'écriture", "Typing Effect"),
                self.switch("ink", workspace.preferences.ink, ink),
            );
        let tongues: Press = Rc::new(|workspace, event, window, cx| {
            workspace.open_menu(Opened::Tongues, Some(event.position()), window, cx);
        });
        let name = win::i18n::language().name();
        let language = Group::new(tr("Langue", "Language"), "").row(
            tr("Langue du programme", "Language of the program"),
            self.button("tongue-setting", name, true, tongues),
        );
        vec![colours, text, language]
    }

    fn writing(&self, workspace: &Workspace) -> Vec<Group> {
        let preferences = &workspace.preferences;
        let wrap: Press = Rc::new(|workspace, _, _, cx| {
            workspace.preferences.wrap = !workspace.preferences.wrap;
            workspace.apply_preferences(cx);
            cx.notify();
        });
        let save: Press = Rc::new(|workspace, _, _, cx| {
            let on = !workspace.preferences.auto_save;
            workspace.tabs.update(cx, |tabs, cx| tabs.set_auto_save(on, cx));
            workspace.set_auto_save(on, cx);
        });
        let keep: Press = Rc::new(|workspace, _, _, cx| {
            let forget = !workspace.preferences.forget_tabs;
            workspace.tabs.update(cx, |tabs, cx| tabs.set_forget(forget, cx));
            workspace.set_forget(forget, cx);
        });
        vec![
            Group::new(tr("Texte", "Text"), "").row(
                tr("Retour à la ligne", "Word Wrap"),
                self.switch("wrap", preferences.wrap, wrap),
            ),
            Group::new(tr("Enregistrement", "Saving"), "")
                .row(
                    tr("Enregistrement automatique", "Automatic saving"),
                    self.switch("saves", preferences.auto_save, save),
                )
                .row(
                    tr("Garder les onglets", "Keep the tabs"),
                    self.switch("keeps", !preferences.forget_tabs, keep),
                ),
        ]
    }

    fn files(&self, workspace: &Workspace, cx: &App) -> Vec<Group> {
        let mut groups: Vec<_> = Kind::ALL.map(|kind| self.kind(kind, workspace)).into();
        let mut others = Group::new(
            tr("Autres extensions", "Other extensions"),
            tr(
                "Le retour à la ligne et les couleurs des textes qui ont cette extension.",
                "The word wrap and the colours of the texts with this extension.",
            ),
        );
        for (index, (extension, rule)) in workspace.preferences.extensions.iter().enumerate() {
            others = others.row(format!(".{extension}"), self.rule(index, extension, rule));
        }
        let can_add = typed_extension(&self.extension.read(cx).value()).is_some();
        let field = div()
            .w(px(110.))
            .h(px(28.))
            .flex()
            .items_center()
            .rounded(px(5.))
            .bg(theme::field())
            .child(
                Input::new(&self.extension)
                    .appearance(false)
                    .small()
                    .text_color(theme::text()),
            );
        let add: Press = Rc::new(|workspace, _, window, cx| {
            if let Some(settings) = workspace.settings.clone() {
                // The page asks the window, which is busy with this.
                window.defer(cx, move |window, cx| {
                    settings.update(cx, |settings, cx| settings.add_extension(window, cx));
                });
            }
        });
        let add = div().when(!can_add, |add| add.opacity(0.5)).child(self.button(
            "add-extension",
            tr("Ajouter", "Add"),
            false,
            add,
        ));
        others = others.row(
            tr("Ajouter une extension", "Add an extension"),
            div().flex().items_center().gap(px(6.)).child(field).child(add),
        );
        groups.push(others);
        groups
    }

    fn kind(&self, kind: Kind, workspace: &Workspace) -> Group {
        let (title, about) = match kind {
            Kind::Markdown => ("Markdown", ".md"),
            Kind::Json => ("JSON", ".json"),
            Kind::Svg => ("SVG", ".svg"),
            Kind::Diagram => ("draw.io", ".drawio"),
            Kind::Pdf => ("PDF", ".pdf"),
            Kind::Word => ("Word", ".docx"),
        };
        let opening = workspace.opening(kind);
        let mut group = Group::new(title, about);
        if kind.is_text() {
            let now = opening.view.unwrap_or(kind.view());
            let views = [
                (tr("Texte", "Text"), View::Text),
                (tr("Côte à côte", "Side by side"), View::Side),
                (tr("Aperçu seul", "Preview only"), View::Preview),
            ];
            let views = views.map(|(label, view)| {
                let press: Press = Rc::new(move |workspace, _, _, cx| {
                    workspace.change_opening(kind, cx, |opening| opening.view = Some(view));
                });
                (label.into(), view == now, press)
            });
            let now = opening.side.unwrap_or(workspace.preferences.preview_side);
            let sides = [
                (tr("À droite", "Right"), Side::Right),
                (tr("À gauche", "Left"), Side::Left),
                (tr("Dessous", "Below"), Side::Below),
                (tr("Dessus", "Above"), Side::Above),
            ];
            let sides = sides.map(|(label, side)| {
                let press: Press = Rc::new(move |workspace, _, _, cx| {
                    workspace.change_opening(kind, cx, |opening| opening.side = Some(side));
                });
                (label.into(), side == now, press)
            });
            let code = kind.code();
            group = group
                .row(
                    tr("Ouvrir en", "Open as"),
                    self.choice(format!("{code}-view"), views.into()),
                )
                .row(
                    tr(
                        "Place de l'aperçu à côté du texte",
                        "Place of the preview beside the text",
                    ),
                    self.choice(format!("{code}-side"), sides.into()),
                );
        }
        if kind.has_light() {
            let lights = [
                (tr("Comme le programme", "Like the program"), None),
                (tr("Toujours claires", "Always light"), Some(true)),
                (tr("Toujours sombres", "Always dark"), Some(false)),
            ];
            let lights = lights.map(|(label, light)| {
                let press: Press = Rc::new(move |workspace, _, _, cx| {
                    // Also those that are open, whatever their moon was told.
                    for document in &mut workspace.documents {
                        if document.kind(cx) == Some(kind) {
                            document.light = None;
                        }
                    }
                    workspace.change_opening(kind, cx, |opening| opening.light = light);
                });
                (label.into(), light == opening.light, press)
            });
            group = group.row(
                tr("Pages", "Pages"),
                self.choice(format!("{}-light", kind.code()), lights.into()),
            );
        }
        group
    }

    fn rule(&self, index: usize, extension: &str, rule: &Rule) -> impl IntoElement + use<> {
        let wraps = [
            (tr("Comme le programme", "Like the program"), None),
            (tr("Oui", "Yes"), Some(true)),
            (tr("Non", "No"), Some(false)),
        ];
        let wraps = wraps.map(|(label, wrap)| {
            let name = extension.to_owned();
            let press: Press = Rc::new(move |workspace, _, _, cx| {
                workspace.change_rule(&name, cx, |rule| rule.wrap = wrap);
            });
            (label.into(), wrap == rule.wrap, press)
        });
        let languages: Press = Rc::new(move |workspace, event, window, cx| {
            workspace.open_menu(Opened::Rule(index), Some(event.position()), window, cx);
        });
        let language = rule.language.clone();
        let language = language.unwrap_or_else(|| tr("Automatique", "Automatic").to_owned());
        let name = extension.to_owned();
        let remove: Press = Rc::new(move |workspace, _, _, cx| {
            // The open texts go back to what they would be without it.
            workspace.change_rule(&name, cx, |rule| *rule = Rule::default());
            workspace.preferences.extensions.remove(&name);
            workspace.save_preferences(cx);
        });
        let caption = |text: &'static str| div().text_color(theme::menu_faint()).child(text);
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap(px(8.))
            .child(caption(tr("Retour à la ligne", "Word Wrap")))
            .child(self.choice(format!("{extension}-wrap"), wraps.into()))
            .child(self.button(format!("{extension}-language"), language, true, languages))
            .child(self.button(format!("{extension}-remove"), tr("Supprimer", "Remove"), false, remove))
    }

    fn updates(&self, workspace: &Workspace) -> Vec<Group> {
        let automatic: Press = Rc::new(|workspace, _, window, cx| workspace.run(Command::AutomaticUpdates, window, cx));
        let check: Press = Rc::new(|workspace, _, window, cx| workspace.run(Command::CheckUpdates, window, cx));
        vec![
            Group::new(crate::NAME, format!("v{}", crate::version()))
                .row(
                    tr("Mises à jour automatiques", "Automatic Updates"),
                    self.switch("updates", workspace.preferences.automatic_updates, automatic),
                )
                .row(
                    tr("Version", "Version"),
                    self.button(
                        "check",
                        tr("Rechercher une mise à jour", "Check for Updates"),
                        false,
                        check,
                    ),
                ),
        ]
    }

    fn groups(&self, page: Page, workspace: &Workspace, cx: &App) -> Vec<Group> {
        match page {
            Page::Look => self.look(workspace),
            Page::Writing => self.writing(workspace),
            Page::Files => self.files(workspace, cx),
            Page::Updates => self.updates(workspace),
        }
    }
}

fn small_button(id: &'static str, text: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .size(px(28.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(5.))
        .bg(theme::button())
        .hover(|button| button.bg(theme::button_hover()))
        .child(text)
}

fn card(group: Group) -> impl IntoElement {
    let rows = group.rows.into_iter().enumerate().map(|(index, row)| {
        div()
            .w_full()
            .min_h(px(46.))
            .px(px(16.))
            .py(px(8.))
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .when(index > 0, |line| line.border_t_1().border_color(theme::border()))
            .child(div().text_color(theme::menu_text()).child(row.label))
            .child(row.control)
    });
    div()
        .flex_none()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(group.title))
                .child(div().text_color(theme::faint_text()).child(group.about)),
        )
        .child(
            div()
                .w_full()
                .rounded(px(8.))
                .bg(theme::panel())
                .border_1()
                .border_color(theme::border())
                .children(rows),
        )
}

impl Render for Settings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(workspace) = self.workspace.upgrade() else {
            return div().into_any_element();
        };
        let words = self.search.read(cx).value().trim().to_lowercase();
        let shown = workspace.read(cx);
        let (title, groups) = if words.is_empty() {
            (self.page.name(), self.groups(self.page, shown, cx))
        } else {
            let all = Page::all().flat_map(|page| {
                let groups = self.groups(page, shown, cx);
                let is_page = page.name().to_lowercase().contains(&words);
                groups
                    .into_iter()
                    .filter_map(|group| match is_page {
                        true => Some(group),
                        false => group.with(&words),
                    })
                    .collect::<Vec<_>>()
            });
            (tr("Paramètres", "Settings"), all.collect())
        };
        let is_empty = groups.is_empty();
        let note = (words.is_empty() && self.page == Page::Files).then(|| {
            div().flex_none().text_color(theme::faint_text()).child(tr(
                "Pour les fichiers que vous ouvrirez. Dans un fichier ouvert, la lune et Ctrl+Maj+M ne changent que lui.",
                "For the files you will open. In an open file, the moon and Ctrl+Shift+M change only that one.",
            ))
        });
        let pages = Page::all().map(|page| {
            let is_shown = words.is_empty() && page == self.page;
            let name = format!("page-{page:?}");
            div()
                .id(SharedString::from(name.clone()))
                .debug_selector(move || name)
                .tab_index(0)
                .cursor_pointer()
                .px(px(10.))
                .h(px(32.))
                .flex()
                .items_center()
                .rounded(px(5.))
                .border_1()
                .border_color(gpui_kit::transparent_black())
                .focus_visible(|page| page.border_color(theme::accent()))
                .when(is_shown, |page| {
                    page.bg(theme::active_line()).text_color(theme::accent())
                })
                .hover(|page| page.bg(theme::active_line()))
                .child(page.name())
                .on_click(cx.listener(move |settings, _, window, cx| {
                    settings.search.update(cx, |field, cx| field.set_value("", window, cx));
                    settings.show(page, cx);
                }))
        });
        let close: Press = Rc::new(|workspace, _, window, cx| workspace.close_settings(window, cx));
        let side = div()
            .flex_none()
            .w(px(184.))
            .h_full()
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .border_r_1()
            .border_color(theme::border())
            .child(
                div()
                    .h(px(30.))
                    .mb(px(8.))
                    .flex()
                    .items_center()
                    .rounded(px(5.))
                    .bg(theme::field())
                    .child(
                        Input::new(&self.search)
                            .appearance(false)
                            .small()
                            .text_color(theme::text()),
                    ),
            )
            .children(pages);
        let head = div()
            .flex_none()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .child(div().text_size(px(22.)).font_weight(FontWeight::SEMIBOLD).child(title))
            .child(self.button("close-settings", tr("Fermer (Échap)", "Close (Esc)"), false, close));
        let content = div()
            .id("settings")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(
                div()
                    .w_full()
                    .max_w(px(860.))
                    .p(px(24.))
                    .flex()
                    .flex_col()
                    .gap(px(20.))
                    .child(head)
                    .children(note)
                    .children(groups.into_iter().map(card))
                    .when(is_empty, |list| {
                        list.child(
                            div()
                                .text_color(theme::faint_text())
                                .child(tr("Aucun résultat", "No match")),
                        )
                    }),
            );
        let workspace = self.workspace.clone();
        div()
            .size_full()
            .flex()
            .bg(theme::ground())
            .text_color(theme::text())
            .capture_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    _ = workspace.update(cx, |workspace, cx| workspace.close_settings(window, cx));
                }
            })
            .child(side)
            .child(content)
            .into_any_element()
    }
}

impl Workspace {
    pub fn show_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.end_part(cx);
        let this = cx.entity();
        self.settings = Some(cx.new(|cx| Settings::new(&this, window, cx)));
        self.focus_text(window, cx);
        cx.notify();
    }

    pub fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.take().is_some() {
            self.focus_text(window, cx);
            cx.notify();
        }
    }

    pub fn change_opening(&mut self, kind: Kind, cx: &mut Context<Self>, change: impl FnOnce(&mut files::Opening)) {
        change(self.preferences.openings.entry(kind.code().to_owned()).or_default());
        self.light_pages(cx);
        self.save_preferences(cx);
        cx.notify();
    }

    /// Also for the texts that are open.
    pub fn change_rule(&mut self, extension: &str, cx: &mut Context<Self>, change: impl FnOnce(&mut Rule)) {
        let rule = self.preferences.extensions.entry(extension.to_owned()).or_default();
        let before = rule.language.clone();
        change(rule);
        if before != rule.language {
            for document in &mut self.documents {
                let path = document.path.as_deref();
                if extension_of(path) != extension {
                    continue;
                }
                let Body::Text(editor) = &document.body else { continue };
                let rules = &self.preferences.extensions;
                editor.update(cx, |editor, cx| {
                    let first = first_line(&editor.text());
                    editor.set_language(language_of(rules, path, &first), cx);
                });
                document.previewed = None;
            }
        }
        self.apply_preferences(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    // Not the one of GPUI.
    use core::prelude::v1::test;

    use super::*;

    #[test]
    fn an_extension_is_typed_as_people_write_it() {
        for text in ["log", ".log", "*.LOG", "  Log "] {
            assert_eq!(typed_extension(text).as_deref(), Some("log"), "{text}");
        }
        for text in ["", ".", "*.*", "a b", "tar.gz", "c:\\a"] {
            assert_eq!(typed_extension(text), None, "{text}");
        }
    }

    #[test]
    fn the_rule_of_an_extension_decides_the_language() {
        let mut rules = Rules::new();
        let of = |rules: &Rules, name: &str| language_of(rules, Some(Path::new(name)), "").name().to_owned();
        assert_eq!(of(&rules, "a.rs"), "Rust");
        let rule = Rule {
            language: Some("INI".to_owned()),
            wrap: None,
        };
        rules.insert("rs".to_owned(), rule);
        assert_eq!(of(&rules, "A.RS"), "INI");
        assert_eq!(of(&rules, "a.py"), "Python");
        // One that a later version may have.
        rules.get_mut("rs").unwrap().language = Some("Nothing".to_owned());
        assert_eq!(of(&rules, "a.rs"), "Rust");
    }
}
