//! The strip under the tabs: a new version, and what can be done about it.

use gpui_kit::{prelude::*, *};
use ui_kit::{theme, tr};

use crate::{command::Command, updates::State, workspace::Workspace};

impl Workspace {
    pub fn strip(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let state = self.updates.strip()?;
        let with = |text: &str, version: &str| text.replace("{}", version);
        let news = (tr("Nouveautés", "What's New"), Command::OpenRelease);
        let later = (tr("Plus tard", "Later"), Command::PostponeUpdate(true));
        let (text, share, actions) = match state {
            State::Nothing => return None,
            State::Downloading { version, percent } => {
                let text = with(
                    tr(
                        "La version {} est disponible. Téléchargement...",
                        "Version {} is available. Downloading...",
                    ),
                    version,
                );
                let done = percent.map(|percent| format!(" {percent} %")).unwrap_or_default();
                (text + &done, *percent, vec![news, later])
            }
            State::Ready(version) => {
                let text = tr("La version {} est prête.", "Version {} is ready.");
                let restart = (tr("Redémarrer", "Restart"), Command::Restart);
                (with(text, version), None, vec![restart, news, later])
            }
            State::Available(version) => {
                let text = tr("La version {} est disponible.", "Version {} is available.");
                let download = (tr("Télécharger...", "Download..."), Command::OpenRelease);
                (with(text, version), None, vec![download, later])
            }
        };
        // The first one is what most want, once there is something to do.
        let has_main = !matches!(state, State::Downloading { .. });
        let bar = share.map(|percent| {
            div()
                .absolute()
                .left_0()
                .bottom_0()
                .h(px(2.))
                .w(relative(f32::from(percent) / 100.))
                .bg(theme::accent())
        });
        Some(row("strip", text, theme::menu_text(), actions, has_main, cx).children(bar))
    }

    /// Under the other one: a text that is not safe yet.
    pub fn notice_strip(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let notice = self.notice(cx)?;
        let colour = if notice.is_grave() {
            theme::danger()
        } else {
            theme::menu_text()
        };
        let text = notice.text().to_owned();
        Some(row("notice", text, colour, notice.actions(), true, cx))
    }
}

/// `has_main`: the first button is what most want.
fn row(
    name: &'static str,
    text: String,
    colour: Rgba,
    actions: Vec<(&'static str, Command)>,
    has_main: bool,
    cx: &mut Context<Workspace>,
) -> Div {
    let buttons = actions.into_iter().enumerate().map(|(index, (label, command))| {
        let is_main = has_main && index == 0;
        div()
            .id((name, index))
            .debug_selector(move || format!("{name}-{index}"))
            .flex_none()
            .px(px(10.))
            .h(px(22.))
            .flex()
            .items_center()
            .rounded(px(4.))
            .map(|button| {
                if is_main {
                    button
                        .bg(theme::strip_button())
                        .text_color(theme::strip_button_text())
                        .hover(|button| button.bg(theme::strip_button_hover()))
                } else {
                    button.hover(|button| button.bg(theme::button_hover()))
                }
            })
            .child(label)
            .on_click(cx.listener(move |this, _, window, cx| this.run(command.clone(), window, cx)))
    });
    div()
        .relative()
        .flex_none()
        .w_full()
        .h(px(32.))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(4.))
        .whitespace_nowrap()
        .bg(theme::strip())
        .text_color(theme::menu_text())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .pl(px(6.))
                .truncate()
                .text_color(colour)
                .child(text),
        )
        .children(buttons)
}
