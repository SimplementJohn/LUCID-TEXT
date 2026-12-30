//! The bar of the tabs.

mod icon;
mod list;
#[cfg(test)]
mod tests;

use gpui_kit::{prelude::FluentBuilder, *};
use ui_kit::{fonts, hint_view, theme, tr};

use icon::Icon;

/// Of the bar, in pixels.
pub const HEIGHT: f32 = 32.;
const TAB_HEIGHT: f32 = 28.;
/// Tabs share the room between these widths, then the bar scrolls.
const WIDEST: f32 = 200.;
const NARROWEST: f32 = 110.;
const BUTTON: f32 = 24.;
/// Near an end of the bar, a carried tab scrolls it.
const EDGE: f32 = 24.;

/// What the bar shows of an open text.
#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub id: u64,
    pub title: SharedString,
    /// Under the mouse, and in the list: the whole path.
    pub hint: SharedString,
    pub modified: bool,
}

/// What the user asks for. The bar itself changes nothing but its button.
#[derive(Clone, Debug, PartialEq)]
pub enum TabEvent {
    Select(u64),
    Close(u64),
    /// `to` is the index the tab has afterwards.
    Move {
        id: u64,
        to: usize,
    },
    New,
    /// Whether the tabs are forgotten when the program closes.
    Forget(bool),
    /// Whether changed files are saved without Ctrl+S.
    AutoSave(bool),
    /// Look for a new version, or show the one there is.
    Update,
}

pub struct TabBar {
    tabs: Vec<Tab>,
    active: u64,
    forget: bool,
    auto_save: bool,
    /// What is said about a new version, when there is one.
    has_updates: bool,
    update: Option<SharedString>,
    scroll: ScrollHandle,
    /// The gap where the carried tab would land, from 0 to the number of tabs.
    landing: Option<usize>,
    /// While the list of all the tabs is open.
    list: Option<ScrollHandle>,
    window_width: Pixels,
}

impl EventEmitter<TabEvent> for TabBar {}

/// A tab under the mouse.
struct Carried {
    id: u64,
    title: SharedString,
}

impl Render for Carried {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w(px(WIDEST))
            .px(px(12.))
            .py(px(5.))
            .rounded(px(6.))
            .bg(theme::tab_hover())
            .text_color(theme::tab_text_active())
            .font_family(fonts::text())
            .text_size(px(fonts::size()))
            .truncate()
            .child(self.title.clone())
    }
}

impl TabBar {
    pub fn new(_: &mut Context<Self>) -> Self {
        Self {
            tabs: Vec::new(),
            active: 0,
            forget: false,
            auto_save: false,
            has_updates: true,
            update: None,
            scroll: ScrollHandle::new(),
            landing: None,
            list: None,
            window_width: px(0.),
        }
    }

    pub fn set_tabs(&mut self, tabs: Vec<Tab>, active: u64, cx: &mut Context<Self>) {
        if self.tabs == tabs && self.active == active {
            return;
        }
        let before = (self.active, self.active_index(), self.tabs.len());
        self.tabs = tabs;
        self.active = active;
        // A new title or a first change leaves the bar where the user scrolled it.
        if before != (active, self.active_index(), self.tabs.len()) {
            self.show_active();
        }
        cx.notify();
    }

    pub fn set_forget(&mut self, forget: bool, cx: &mut Context<Self>) {
        if self.forget != forget {
            self.forget = forget;
            cx.notify();
        }
    }

    pub fn set_auto_save(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.auto_save != on {
            self.auto_save = on;
            cx.notify();
        }
    }

    /// Whether the program looks for new versions of itself.
    pub fn set_updates(&mut self, has: bool, cx: &mut Context<Self>) {
        self.has_updates = has;
        cx.notify();
    }

    pub fn set_update(&mut self, update: Option<SharedString>, cx: &mut Context<Self>) {
        if self.update != update {
            self.update = update;
            cx.notify();
        }
    }

    fn active_index(&self) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.id == self.active)
    }

    fn show_active(&self) {
        if let Some(index) = self.active_index() {
            self.scroll.scroll_to_item(index);
        }
    }

    /// From the last tab to the first and back.
    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let (Some(index), count) = (self.active_index(), self.tabs.len()) else {
            return;
        };
        let next = (index + if forward { 1 } else { count - 1 }) % count;
        if next != index {
            cx.emit(TabEvent::Select(self.tabs[next].id));
        }
    }

    fn carry(&mut self, event: &DragMoveEvent<Carried>, cx: &mut Context<Self>) {
        let position = event.event.position;
        let landing = event.bounds.contains(&position).then(|| {
            let mut offset = self.scroll.offset();
            if position.x < event.bounds.left() + px(EDGE) {
                offset.x = (offset.x + px(EDGE)).min(px(0.));
            } else if position.x > event.bounds.right() - px(EDGE) {
                offset.x = (offset.x - px(EDGE)).max(-self.scroll.max_offset().x);
            }
            self.scroll.set_offset(offset);
            // The bounds of the items are those without scrolling.
            let x = position.x - offset.x;
            (0..self.tabs.len())
                .take_while(|index| {
                    let bounds = self.scroll.bounds_for_item(*index);
                    bounds.is_some_and(|bounds| x > bounds.center().x)
                })
                .count()
        });
        if landing.is_some() || self.landing != landing {
            self.landing = landing;
            cx.notify();
        }
    }

    fn drop(&mut self, id: u64, cx: &mut Context<Self>) {
        let landing = self.landing.take();
        cx.notify();
        let from = self.tabs.iter().position(|tab| tab.id == id);
        if let (Some(gap), Some(from)) = (landing, from) {
            // The tab leaves its place first.
            let to = if gap > from { gap - 1 } else { gap };
            if to != from {
                cx.emit(TabEvent::Move { id, to });
            }
        }
    }

    fn tab(&self, index: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tab = &self.tabs[index];
        let (id, active) = (tab.id, tab.id == self.active);
        let group = SharedString::from(format!("tab {id}"));
        let hint = tab.hint.clone();
        // Between two tabs that have no ground of their own.
        let line = !active && self.tabs.get(index + 1).is_some_and(|next| next.id != self.active);
        let mark = |at_end: bool| {
            let mark = div().absolute().top_0().bottom_0().w(px(2.)).bg(theme::accent());
            if at_end { mark.right_0() } else { mark.left_0() }
        };
        let last = index + 1 == self.tabs.len();
        div()
            .id(("tab", id))
            .debug_selector(|| format!("tab {id}"))
            .role(Role::Tab)
            .aria_label(tab.title.clone())
            .group(group.clone())
            .relative()
            .flex()
            .items_center()
            .h(px(TAB_HEIGHT))
            .w(px(WIDEST))
            .min_w(px(NARROWEST))
            .flex_shrink_1()
            .pl(px(12.))
            .pr(px(5.))
            .gap(px(4.))
            .rounded_t(px(7.))
            .map(|this| {
                if active {
                    this.bg(theme::tab_active()).text_color(theme::tab_text_active())
                } else {
                    this.text_color(theme::tab_text())
                        .hover(|style| style.bg(theme::tab_hover()).text_color(theme::tab_text_active()))
                }
            })
            .child(div().flex_1().min_w_0().truncate().child(tab.title.clone()))
            .child(self.close_button(tab, group, cx))
            .when(line, |this| {
                this.child(
                    div()
                        .absolute()
                        .right_0()
                        .top(px(7.))
                        .bottom(px(7.))
                        .w(px(1.))
                        .bg(theme::tab_hover()),
                )
            })
            .when(self.landing == Some(index), |this| this.child(mark(false)))
            .when(last && self.landing == Some(index + 1), |this| this.child(mark(true)))
            .when(!hint.is_empty(), |this| {
                this.tooltip(move |_, cx| hint_view(hint.clone(), None, cx))
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    if this.active != id {
                        cx.emit(TabEvent::Select(id));
                    }
                }),
            )
            .on_aux_click(cx.listener(move |_, event: &ClickEvent, _, cx| {
                if event.is_middle_click() {
                    cx.emit(TabEvent::Close(id));
                }
            }))
            .on_drag(
                Carried {
                    id,
                    title: tab.title.clone(),
                },
                |carried, _, _, cx| {
                    cx.new(|_| Carried {
                        id: carried.id,
                        title: carried.title.clone(),
                    })
                },
            )
    }

    /// A cross; a dot while the text is modified and the mouse is elsewhere.
    fn close_button(&self, tab: &Tab, group: SharedString, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let id = tab.id;
        let color = if id == self.active {
            theme::tab_text_active()
        } else {
            theme::tab_text()
        };
        div()
            .id(("close", id))
            .debug_selector(|| format!("close {id}"))
            .role(Role::Button)
            .aria_label(tr("Fermer", "Close"))
            .relative()
            .flex_none()
            .size(px(18.))
            .rounded(px(4.))
            .hover(|style| style.bg(theme::button_hover()))
            .when(tab.modified, |this| {
                let dot = div().absolute().inset_0().child(icon::draw(Icon::Dot, color));
                this.child(dot.group_hover(group.clone(), |style| style.invisible()))
            })
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(icon::draw(Icon::Cross, color))
                    .when(tab.modified, |this| {
                        this.invisible().group_hover(group, |style| style.visible())
                    }),
            )
            // Neither selects the tab nor picks it up.
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(TabEvent::Close(id))))
    }

    fn update_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let title = tr("Mises à jour", "Updates");
        let update = self.update.clone();
        button("update", title)
            .w(px(30.))
            .map(|this| {
                let (icon, colour) = if update.is_some() {
                    (Icon::Info, theme::accent())
                } else {
                    (Icon::Download, theme::tab_text())
                };
                this.hover(|style| style.bg(theme::tab_hover()))
                    .child(icon::draw(icon, colour))
            })
            .tooltip(move |_, cx| hint_view(update.clone().unwrap_or(title.into()), None, cx))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(TabEvent::Update)))
    }

    fn save_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let on = self.auto_save;
        let title = tr("Enregistrement automatique", "Automatic saving");
        let explanation = if on {
            tr(
                "Activé : vos textes s'enregistrent seuls, peu après la frappe. Un texte sans emplacement va dans les brouillons : Fichier > Récents. Cliquez pour arrêter.",
                "On: your texts save themselves, shortly after you type. A text without a place goes to the drafts: File > Open Recent. Click to stop.",
            )
        } else {
            tr(
                "Désactivé : un texte s'enregistre avec Ctrl+S. Cliquez pour qu'il s'enregistre seul, aussi quand le PC s'éteint.",
                "Off: a text is saved with Ctrl+S. Click and it saves itself, also when the computer shuts down.",
            )
        };
        button("auto-save", title)
            .map(|this| switch(this, Icon::Disk, on))
            .tooltip(move |_, cx| hint_view(title.into(), Some(explanation.into()), cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_auto_save(!on, cx);
                cx.emit(TabEvent::AutoSave(!on));
            }))
    }

    fn forget_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let on = self.forget;
        let title = tr("Ne pas garder les onglets", "Do not keep tabs");
        let explanation = if on && self.auto_save {
            tr(
                "Activé : les onglets ne reviendront pas. Vos textes, eux, sont enregistrés par la disquette : éteignez-la aussi pour ne rien laisser.",
                "On: the tabs will not come back. Your texts are saved by the disk beside it: turn that off too to leave nothing.",
            )
        } else if on {
            tr(
                "Activé : à la fermeture, tout est oublié. Les onglets et les textes non enregistrés ne reviendront pas. Cliquez pour les garder.",
                "On: everything is forgotten on closing. Tabs and unsaved texts will not come back. Click to keep them.",
            )
        } else {
            tr(
                "Désactivé : les onglets et les textes non enregistrés reviennent au prochain démarrage. Cliquez pour ne plus rien garder.",
                "Off: tabs and unsaved texts come back at the next start. Click to keep nothing.",
            )
        };
        button("forget", title)
            .map(|this| switch(this, Icon::Ghost, on))
            .tooltip(move |_, cx| hint_view(title.into(), Some(explanation.into()), cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_forget(!on, cx);
                cx.emit(TabEvent::Forget(!on));
            }))
    }
}

/// A button that stays on.
fn switch(button: Stateful<Div>, icon: Icon, on: bool) -> Stateful<Div> {
    let button = button
        .w(px(30.))
        .aria_toggled(if on { Toggled::True } else { Toggled::False });
    if on {
        button.bg(theme::accent()).child(icon::draw(icon, theme::ground()))
    } else {
        button
            .hover(|style| style.bg(theme::tab_hover()))
            .child(icon::draw(icon, theme::tab_text()))
    }
}

/// A button of the bar, without its picture.
fn button(id: &'static str, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(|| id.into())
        .role(Role::Button)
        .aria_label(label)
        .relative()
        .flex_none()
        .size(px(BUTTON))
        .rounded(px(5.))
}

fn icon_button(id: &'static str, icon: Icon, hint: &'static str) -> Stateful<Div> {
    button(id, hint)
        .child(icon::draw(icon, theme::tab_text()))
        .hover(|style| style.bg(theme::tab_hover()))
        .tooltip(move |_, cx| hint_view(hint.into(), None, cx))
}

impl Render for TabBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = window.viewport_size().width;
        if self.window_width != width {
            self.window_width = width;
            self.show_active();
        }
        // Dropped elsewhere, or given up.
        if !cx.has_active_drag() {
            self.landing = None;
        }
        let tabs: Vec<_> = (0..self.tabs.len())
            .map(|index| self.tab(index, cx).into_any_element())
            .collect();
        let empty = div()
            .id("empty")
            .debug_selector(|| "empty".into())
            .flex_1()
            // Also there at the end of a bar that scrolls.
            .min_w(px(BUTTON))
            .h_full()
            .on_click(cx.listener(|_, event: &ClickEvent, _, cx| {
                if event.click_count() == 2 {
                    cx.emit(TabEvent::New);
                }
            }))
            .on_aux_click(cx.listener(|_, event: &ClickEvent, _, cx| {
                if event.is_middle_click() {
                    cx.emit(TabEvent::New);
                }
            }));
        let strip = div()
            .id("strip")
            .debug_selector(|| "strip".into())
            .role(Role::TabList)
            .flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .items_end()
            .overflow_x_scroll()
            .track_scroll(&self.scroll)
            .children(tabs)
            .child(empty)
            .on_drag_move(cx.listener(|this, event, _, cx| this.carry(event, cx)))
            .on_drop(cx.listener(|this, carried: &Carried, _, cx| this.drop(carried.id, cx)));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.))
            .w_full()
            .h(px(HEIGHT))
            .px(px(4.))
            .bg(theme::tab_bar())
            .font_family(fonts::text())
            .text_size(px(fonts::size()))
            // The text below keeps the focus.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .child(
                icon_button("previous", Icon::Left, tr("Onglet précédent", "Previous tab"))
                    .on_click(cx.listener(|this, _, _, cx| this.step(false, cx))),
            )
            .child(
                icon_button("next", Icon::Right, tr("Onglet suivant", "Next tab"))
                    .on_click(cx.listener(|this, _, _, cx| this.step(true, cx))),
            )
            .child(strip)
            .child(
                icon_button("new", Icon::Plus, tr("Nouvel onglet", "New tab"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(TabEvent::New))),
            )
            .child(
                icon_button("all", Icon::Down, tr("Tous les onglets", "All tabs"))
                    .on_click(cx.listener(|this, _, _, cx| this.open_list(cx)))
                    .children(self.list(window, cx)),
            )
            .children(self.has_updates.then(|| self.update_button(cx)))
            .child(self.save_button(cx))
            .child(self.forget_button(cx))
    }
}
