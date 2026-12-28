//! Finds a new version and puts it in place for the next start. The program never restarts by itself: somebody may be
//! writing.

use std::{path::PathBuf, time::Duration};

use gpui_kit::*;
use ui_kit::tr;
use updater::{Paths, Release};
use win::install::Installation;

use crate::{dialog::Choice, workspace::Workspace};

const FIRST_CHECK: Duration = Duration::from_secs(5);
const EVERY: Duration = Duration::from_secs(4 * 60 * 60);

#[derive(Clone, Debug, PartialEq)]
enum State {
    Nothing,
    Working,
    /// There is a new version, that this program cannot install.
    Available(String),
    Ready(String),
}

pub struct Updates {
    state: State,
    /// This very program is the installed one.
    is_installed: bool,
    can_be_installed: bool,
}

impl Updates {
    pub fn new() -> Self {
        let installation = Installation::for_user();
        let is_installed = installation.as_ref().is_ok_and(Installation::is_running);
        Self {
            state: State::Nothing,
            is_installed,
            can_be_installed: installation.is_ok() && !is_installed,
        }
    }

    /// For the status bar.
    pub fn shown(&self) -> Option<SharedString> {
        let (text, version) = match &self.state {
            State::Nothing | State::Working => return None,
            State::Available(version) => (tr("disponible", "is available"), version),
            State::Ready(version) => (
                tr("prête au prochain lancement", "is ready for the next start"),
                version,
            ),
        };
        Some(format!("Version {version} {text}").into())
    }
}

fn program() -> std::io::Result<PathBuf> {
    win::install::updatable().ok_or_else(|| std::io::ErrorKind::Unsupported.into())
}

fn install(release: &Release) -> Result<(), updater::Error> {
    let bytes = updater::download(release, &|_, _| ())?;
    Ok(updater::install(&Paths::beside(&program()?), &bytes)?)
}

impl Workspace {
    pub fn follow_updates(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .spawn(async {
                    if let Ok(program) = program() {
                        updater::clean_up(&Paths::beside(&program));
                    }
                    if let Ok(installation) = Installation::for_user()
                        && installation.is_running()
                        && let Err(error) = installation.refresh(crate::version())
                    {
                        log::warn!("the installation is not refreshed: {error}");
                    }
                })
                .await;
            cx.background_executor().timer(FIRST_CHECK).await;
            loop {
                let alive = this.update(cx, |this, cx| {
                    if this.preferences.automatic_updates {
                        this.check_for_updates(false, cx);
                    }
                });
                if alive.is_err() {
                    break;
                }
                cx.background_executor().timer(EVERY).await;
            }
        })
        .detach();
    }

    /// `asked`: by the user, who wants an answer in any case.
    pub fn check_for_updates(&mut self, asked: bool, cx: &mut Context<Self>) {
        if self.is_demo || matches!(self.updates.state, State::Working | State::Ready(_)) {
            return;
        }
        let before = std::mem::replace(&mut self.updates.state, State::Working);
        if asked {
            self.say(tr("Recherche...", "Looking..."), true, cx);
        }
        // The output of a compiler is not ours to change.
        let can_install = updater::is_official() || self.updates.is_installed;
        cx.spawn(async move |this, cx| {
            let work = cx.background_executor().spawn(async move {
                let Some(release) = updater::check(crate::version())? else {
                    return Ok(State::Nothing);
                };
                let version = release.version.to_string();
                if !can_install {
                    return Ok(State::Available(version));
                }
                match install(&release) {
                    Ok(()) => Ok(State::Ready(version)),
                    Err(error) => {
                        log::warn!("version {version} is not installed: {error}");
                        Ok(State::Available(version))
                    }
                }
            });
            let found: Result<State, updater::Error> = work.await;
            _ = this.update(cx, |this, cx| {
                match found {
                    Ok(state) => {
                        if asked && state == State::Nothing {
                            this.say(tr("C'est la dernière version", "This is the latest version"), true, cx);
                        }
                        this.updates.state = state;
                    }
                    Err(error) => {
                        log::warn!("updates cannot be checked: {error}");
                        this.updates.state = before;
                        if asked {
                            this.say(tr("GitHub ne répond pas", "GitHub does not answer"), false, cx);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn can_install(&self, _: &App) -> bool {
        self.updates.can_be_installed && !self.is_demo
    }

    /// Copies the program for this user, with an entry in the menu of the system.
    pub fn install(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        let choices = vec![
            Choice::new(tr("Installer", "Install"), move |_, cx| {
                _ = this.update(cx, |this, cx| {
                    let installed = Installation::for_user()
                        .and_then(|installation| installation.install(&program()?, crate::version()));
                    match installed {
                        Ok(()) => {
                            this.updates.can_be_installed = false;
                            this.say(tr("Installé", "Installed"), true, cx);
                        }
                        Err(error) => {
                            let text = tr("Pas installé", "Not installed");
                            this.say(format!("{text} : {error}"), false, cx);
                        }
                    }
                });
            }),
            Choice::nothing(tr("Annuler", "Cancel")),
        ];
        let text = tr(
            "Pour votre compte seulement, sans droits d'administrateur. LUCID TEXT sera proposé dans « Ouvrir avec » \
             pour les textes et les fichiers Markdown.",
            "For your account only, without administrator rights. LUCID TEXT will be offered in \"Open with\" for texts \
             and Markdown files.",
        );
        self.ask(
            tr("Installer LUCID TEXT ?", "Install LUCID TEXT?"),
            text,
            choices,
            window,
            cx,
        );
    }
}
