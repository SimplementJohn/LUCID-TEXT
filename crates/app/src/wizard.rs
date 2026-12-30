//! The window that installs or uninstalls the program, page after page, as people know it from Windows.

use std::{io, path::PathBuf, process::Command, time::Duration};

use files::Store;
use gpui_kit::{prelude::*, *};
use ui_kit::{fonts, theme, tr};
use win::install::{Installation, choose_default_program, is_default_program};

use crate::{NAME, version};

const WIDTH: f32 = 620.;
const HEIGHT: f32 = 420.;
/// A page that only flashes looks like a fault.
const SHORTEST: Duration = Duration::from_millis(900);

#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    Welcome,
    Options,
    Installing,
    Installed,
    Remove,
    Removing,
    Removed,
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Check {
    Desktop,
    Launch,
    Default,
}

pub struct Wizard {
    page: Page,
    /// Nothing is written: for the pictures and the tests.
    is_demo: bool,
    checked: Vec<Check>,
    is_default: bool,
    /// A window of the program is open: a new start would only bring that one to the front.
    is_open: bool,
    /// The check box with the keyboard.
    at: Option<usize>,
    focus: FocusHandle,
}

/// Returns when the window is closed.
pub fn run(page: Page, is_demo: bool) {
    let application = gpui_kit::application().with_quit_mode(QuitMode::LastWindowClosed);
    application.run(move |cx| {
        crate::start_widgets(cx);
        let title = if page == Page::Remove {
            tr("Désinstallation de LUCID-TEXT", "Uninstall LUCID-TEXT")
        } else {
            tr("Installation de LUCID-TEXT", "LUCID-TEXT Setup")
        };
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(WIDTH), px(HEIGHT)), cx)),
            titlebar: Some(TitlebarOptions {
                title: Some(title.into()),
                ..Default::default()
            }),
            is_resizable: false,
            app_id: Some("lucid-text".into()),
            ..Default::default()
        };
        let opened = gpui_kit::open_window(options, cx, move |window, cx| {
            let wizard = cx.new(|cx| Wizard::new(page, is_demo, cx));
            window.focus(&wizard.read(cx).focus.clone(), cx);
            let asked = wizard.clone();
            // Half an installation is worse than a second of waiting.
            window.on_window_should_close(cx, move |_, cx| !asked.read(cx).is_working());
            wizard
        });
        cx.spawn(async move |cx| match opened.await {
            Ok((window, _)) => {
                if let Ok(hwnd) = window.update(cx, |_, window, _| win::window::hwnd(window)) {
                    win::window::set_app_icon(hwnd);
                    win::window::set_dark_title(hwnd, false);
                }
            }
            Err(error) => {
                log::error!("the window does not open: {error:#}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}

impl Wizard {
    pub fn new(page: Page, is_demo: bool, cx: &mut Context<Self>) -> Self {
        Self {
            page,
            is_demo,
            checked: vec![Check::Desktop, Check::Launch],
            is_default: true,
            is_open: false,
            at: None,
            focus: cx.focus_handle(),
        }
    }

    fn is_working(&self) -> bool {
        matches!(self.page, Page::Installing | Page::Removing)
    }

    fn checks(&self) -> Vec<Check> {
        match self.page {
            Page::Options => vec![Check::Desktop],
            Page::Installed if self.is_default => vec![Check::Launch],
            Page::Installed => vec![Check::Launch, Check::Default],
            _ => Vec::new(),
        }
    }

    fn is_checked(&self, check: Check) -> bool {
        self.checked.contains(&check)
    }

    fn toggle(&mut self, check: Check, cx: &mut Context<Self>) {
        if self.is_checked(check) {
            self.checked.retain(|other| *other != check);
        } else {
            self.checked.push(check);
        }
        cx.notify();
    }

    fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        self.at = None;
        cx.notify();
    }

    /// The button that goes on.
    fn next(&mut self, cx: &mut Context<Self>) {
        match self.page {
            Page::Welcome => self.go(Page::Options, cx),
            Page::Options => self.install(cx),
            Page::Remove => self.remove(cx),
            Page::Installed => self.finish(cx),
            Page::Removed | Page::Failed(_) => cx.quit(),
            Page::Installing | Page::Removing => {}
        }
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        if !self.is_working() {
            cx.quit();
        }
    }

    fn install(&mut self, cx: &mut Context<Self>) {
        self.go(Page::Installing, cx);
        let (is_demo, has_desktop) = (self.is_demo, self.is_checked(Check::Desktop));
        self.work(cx, Page::Installed, move || {
            if is_demo {
                return Ok((false, false));
            }
            let installation = Installation::for_user()?;
            installation.install(&std::env::current_exe()?, version())?;
            if has_desktop && let Err(error) = installation.add_to_desktop() {
                // The program is there all the same.
                log::warn!("no shortcut on the desktop: {error}");
            }
            let is_open = Store::for_user().is_ok_and(|store| store.own().is_none());
            Ok((is_default_program(), is_open))
        });
    }

    fn remove(&mut self, cx: &mut Context<Self>) {
        self.go(Page::Removing, cx);
        let is_demo = self.is_demo;
        self.work(cx, Page::Removed, move || {
            if !is_demo {
                Installation::for_user()?.uninstall()?;
            }
            Ok((true, false))
        });
    }

    fn work(
        &mut self,
        cx: &mut Context<Self>,
        then: Page,
        work: impl FnOnce() -> io::Result<(bool, bool)> + Send + 'static,
    ) {
        let work = cx.background_executor().spawn(async move { work() });
        let shown = cx.background_executor().timer(SHORTEST);
        cx.spawn(async move |this, cx| {
            let done = work.await;
            shown.await;
            _ = this.update(cx, |this, cx| match done {
                Ok((is_default, is_open)) => {
                    (this.is_default, this.is_open) = (is_default, is_open);
                    this.go(then, cx);
                }
                Err(error) => {
                    log::error!("the setup failed: {error}");
                    this.go(Page::Failed(error.to_string()), cx);
                }
            });
        })
        .detach();
    }

    fn finish(&mut self, cx: &mut Context<Self>) {
        if self.is_demo {
            return cx.quit();
        }
        let chooses = !self.is_default && self.is_checked(Check::Default);
        let launches = self.is_checked(Check::Launch);
        let work = cx.background_executor().spawn(async move {
            if chooses {
                choose_default_program();
            }
            if launches {
                let started = installed_program().and_then(|program| Command::new(program).spawn());
                if let Err(error) = started {
                    log::error!("the installed program does not start: {error}");
                }
            }
        });
        cx.spawn(async move |_, cx| {
            // The end of this program would stop it.
            work.await;
            cx.update(|cx| cx.quit());
        })
        .detach();
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let checks = self.checks();
        match event.keystroke.key.as_str() {
            "enter" => self.next(cx),
            "escape" => self.cancel(cx),
            "space" => match self.at.and_then(|at| checks.get(at)) {
                Some(check) => self.toggle(*check, cx),
                None => self.next(cx),
            },
            "tab" => {
                let next = self.at.map_or(0, |at| at + 1);
                self.at = (next < checks.len()).then_some(next);
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn title(&self) -> String {
        match &self.page {
            Page::Welcome => tr("Installer LUCID-TEXT", "Install LUCID-TEXT"),
            Page::Options => tr("Prêt à installer", "Ready to install"),
            Page::Installing => tr("Installation en cours", "Installing"),
            Page::Installed => tr("LUCID-TEXT est installé", "LUCID-TEXT is installed"),
            Page::Remove => tr("Désinstaller LUCID-TEXT", "Uninstall LUCID-TEXT"),
            Page::Removing => tr("Désinstallation en cours", "Uninstalling"),
            Page::Removed => tr("LUCID-TEXT est désinstallé", "LUCID-TEXT is uninstalled"),
            Page::Failed(_) => tr("Cela n'a pas pu se terminer", "This could not finish"),
        }
        .into()
    }

    fn texts(&self) -> Vec<String> {
        match &self.page {
            Page::Welcome => vec![
                format!(
                    "{} {}.",
                    tr(
                        "Cet assistant installe LUCID-TEXT",
                        "This wizard installs LUCID-TEXT",
                    ),
                    version()
                ),
                tr(
                    "Vos fichiers, vos onglets et vos réglages ne changent pas. Une version déjà installée est remplacée.",
                    "Your files, your tabs and your settings do not change. A version that is installed already is replaced.",
                )
                .into(),
                tr("Cliquez sur Suivant pour continuer.", "Click Next to go on.").into(),
            ],
            Page::Options => {
                let folder = installed_program().ok();
                let folder = folder.as_deref().and_then(std::path::Path::parent);
                vec![
                    format!(
                        "{}\n{}",
                        tr("Dossier :", "Folder:"),
                        // The name of a real user is not for pictures.
                        folder
                            .filter(|_| !self.is_demo)
                            .map_or(r"C:\Users\Ada\AppData\Local\Programs\Lucid Text".into(), |folder| {
                                folder.display().to_string()
                            })
                    ),
                    tr(
                        "Pour votre compte seulement, sans droits d'administrateur. LUCID-TEXT sera dans le menu Démarrer \
                         et dans le Panneau de configuration, d'où vous pourrez le désinstaller.",
                        "For your account only, without administrator rights. LUCID-TEXT will be in the Start menu and in \
                         the Control Panel, where you can uninstall it.",
                    )
                    .into(),
                ]
            }
            Page::Installing => vec![tr("LUCID-TEXT est copié sur votre ordinateur...", "LUCID-TEXT is copied to your computer...").into()],
            Page::Installed => {
                let mut texts = vec![
                    tr(
                        "Il se met à jour tout seul et vous le dit.",
                        "It keeps itself up to date and tells you.",
                    )
                    .to_owned(),
                ];
                if self.is_open {
                    let open = tr(
                        "Une fenêtre de LUCID-TEXT est déjà ouverte. Fermez-la avant de cliquer sur Terminer, pour passer \
                         à cette version. Vos onglets reviendront.",
                        "A window of LUCID-TEXT is open already. Close it before you click Finish, to go on with this \
                         version. Your tabs will come back.",
                    );
                    texts.push(open.into());
                }
                texts
            }
            Page::Remove => vec![
                tr(
                    "LUCID-TEXT sera retiré de votre ordinateur.",
                    "LUCID-TEXT will be removed from your computer.",
                )
                .into(),
                tr(
                    "Vos fichiers, vos onglets gardés et vos réglages restent.",
                    "Your files, your kept tabs and your settings stay.",
                )
                .into(),
            ],
            Page::Removing => vec![tr("LUCID-TEXT est retiré...", "LUCID-TEXT is removed...").into()],
            Page::Removed => vec![
                tr(
                    "Vos fichiers et vos réglages sont toujours là.",
                    "Your files and your settings are still there.",
                )
                .into(),
            ],
            Page::Failed(error) => vec![error.clone()],
        }
    }

    fn check_box(&self, index: usize, check: Check, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let label = match check {
            Check::Desktop => tr("Créer un raccourci sur le Bureau", "Make a shortcut on the desktop"),
            Check::Launch => tr("Lancer LUCID-TEXT", "Start LUCID-TEXT"),
            Check::Default => tr(
                "Ouvrir mes fichiers .md et .txt avec LUCID-TEXT (Windows ouvrira la page où le choisir)",
                "Open my .md and .txt files with LUCID-TEXT (Windows will open the page to choose it)",
            ),
        };
        let is_checked = self.is_checked(check);
        div()
            .id(("check", index))
            .flex()
            .gap(px(9.))
            .cursor_pointer()
            .child(
                div()
                    .flex_none()
                    .mt(px(1.))
                    .size(px(17.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(3.))
                    .border_1()
                    .border_color(if is_checked || self.at == Some(index) {
                        theme::setup_accent()
                    } else {
                        theme::setup_faint()
                    })
                    .when(is_checked, |square| square.bg(theme::setup_accent()))
                    .text_color(theme::setup_page())
                    .text_size(px(12.))
                    .children(is_checked.then_some("✓")),
            )
            .child(div().flex_1().min_w_0().child(label))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle(check, cx)))
    }

    fn buttons(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let next = match self.page {
            Page::Welcome => Some(tr("Suivant >", "Next >")),
            Page::Options => Some(tr("Installer", "Install")),
            Page::Remove => Some(tr("Désinstaller", "Uninstall")),
            Page::Installed | Page::Removed => Some(tr("Terminer", "Finish")),
            Page::Failed(_) => Some(tr("Fermer", "Close")),
            Page::Installing | Page::Removing => None,
        };
        let button = |id: &'static str, label: &'static str, is_main: bool| {
            div()
                .id(id)
                .min_w(px(96.))
                .px(px(14.))
                .py(px(6.))
                .flex()
                .justify_center()
                .rounded(px(4.))
                .border_1()
                .map(|button| {
                    if is_main {
                        button
                            .bg(theme::setup_accent())
                            .border_color(theme::setup_accent())
                            .text_color(theme::setup_page())
                            .hover(|button| button.bg(theme::setup_accent_hover()))
                    } else {
                        button
                            .bg(theme::setup_page())
                            .border_color(theme::setup_line())
                            .hover(|button| button.bg(theme::setup_line()))
                    }
                })
                .child(label)
        };
        let back = (self.page == Page::Options).then(|| {
            button("back", tr("< Précédent", "< Back"), false)
                .on_click(cx.listener(|this, _, _, cx| this.go(Page::Welcome, cx)))
        });
        let has_cancel = matches!(self.page, Page::Welcome | Page::Options | Page::Remove);
        let cancel = has_cancel.then(|| {
            button("cancel", tr("Annuler", "Cancel"), false).on_click(cx.listener(|this, _, _, cx| this.cancel(cx)))
        });
        let next = next.map(|label| button("next", label, true).on_click(cx.listener(|this, _, _, cx| this.next(cx))));
        div()
            .flex_none()
            .h(px(58.))
            .px(px(20.))
            .flex()
            .items_center()
            .justify_end()
            .gap(px(8.))
            .bg(theme::setup_foot())
            .border_t_1()
            .border_color(theme::setup_line())
            .children(back)
            .children(next)
            .children(cancel)
    }
}

fn installed_program() -> io::Result<PathBuf> {
    Ok(Installation::for_user()?.program())
}

impl Render for Wizard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let side = div()
            .flex_none()
            .w(px(180.))
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(14.))
            .bg(theme::ground())
            .child(img(crate::logo()).size(px(112.)))
            .child(
                div()
                    .text_size(px(17.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::tab_text_active())
                    .child(NAME),
            )
            .child(
                div()
                    .text_color(theme::faint_text())
                    .child(format!("{} {}", tr("Version", "Version"), version())),
            );
        let checks: Vec<_> = self
            .checks()
            .into_iter()
            .enumerate()
            .map(|(index, check)| self.check_box(index, check, cx).into_any_element())
            .collect();
        // How long it takes is not known, only that it goes on.
        let progress = self.is_working().then(|| {
            div()
                .relative()
                .w_full()
                .h(px(8.))
                .mt(px(8.))
                .rounded(px(4.))
                .overflow_hidden()
                .bg(theme::setup_line())
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .h_full()
                        .w(relative(0.35))
                        .rounded(px(4.))
                        .bg(theme::setup_accent())
                        .with_animation(
                            "progress",
                            Animation::new(Duration::from_millis(1800)).repeat(),
                            // There and back, never out of sight.
                            |bar, part| bar.left(relative(0.65 * (1. - (2. * part - 1.).abs()))),
                        ),
                )
        });
        let page = div()
            .flex_1()
            .min_w_0()
            .p(px(28.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                div()
                    .text_size(px(20.))
                    .line_height(px(27.))
                    .font_weight(FontWeight::BOLD)
                    .child(self.title()),
            )
            .children(self.texts())
            .children(progress)
            .children(checks);
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::setup_page())
            .text_color(theme::setup_text())
            .font_family(fonts::text())
            .text_size(px(13.))
            .line_height(px(19.))
            .child(div().flex_1().min_h_0().flex().child(side).child(page))
            .child(self.buttons(cx))
    }
}

#[cfg(test)]
mod tests {
    // Not the one of GPUI.
    use core::prelude::v1::test;

    use super::*;

    fn opened(page: Page, cx: &mut TestAppContext) -> (Entity<Wizard>, &mut VisualTestContext) {
        let (wizard, cx) = cx.add_window_view(|_, cx| Wizard::new(page, true, cx));
        cx.update(|window, cx| window.focus(&wizard.read(cx).focus.clone(), cx));
        (wizard, cx)
    }

    #[gpui_kit::test]
    fn goes_from_page_to_page(cx: &mut TestAppContext) {
        let (wizard, cx) = opened(Page::Welcome, cx);
        let page = |cx: &mut VisualTestContext| wizard.read_with(cx, |wizard, _| wizard.page.clone());
        cx.simulate_keystrokes("enter");
        assert_eq!(page(cx), Page::Options);
        cx.simulate_keystrokes("tab space");
        wizard.read_with(cx, |wizard, _| assert!(!wizard.is_checked(Check::Desktop)));
        cx.simulate_keystrokes("enter");
        assert_eq!(page(cx), Page::Installing);
        // Nothing stops it halfway.
        cx.simulate_keystrokes("escape enter");
        assert_eq!(page(cx), Page::Installing);
        cx.executor().advance_clock(SHORTEST * 2);
        cx.run_until_parked();
        assert_eq!(page(cx), Page::Installed);
        // The default app is asked for, never taken.
        wizard.read_with(cx, |wizard, _| {
            assert_eq!(wizard.checks(), [Check::Launch, Check::Default]);
            assert!(!wizard.is_checked(Check::Default));
        });
    }

    #[gpui_kit::test]
    fn uninstalls_after_a_question(cx: &mut TestAppContext) {
        let (wizard, cx) = opened(Page::Remove, cx);
        cx.simulate_keystrokes("enter");
        cx.executor().advance_clock(SHORTEST * 2);
        cx.run_until_parked();
        wizard.read_with(cx, |wizard, _| assert_eq!(wizard.page, Page::Removed));
    }
}
