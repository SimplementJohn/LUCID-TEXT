//! Installing the program, finding a new version, and putting it in place. The program never restarts by itself: somebody
//! may be writing. The strip offers it.

use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
    time::Duration,
};

use gpui_kit::*;
use ui_kit::tr;
use updater::{Paths, Release};
use win::install::{Installation, choose_default_program, is_default_program};

use crate::{
    command::Command,
    dialog::Choice,
    workspace::{Opened, Workspace},
};

const FIRST_CHECK: Duration = Duration::from_secs(5);
const EVERY: Duration = Duration::from_secs(4 * 60 * 60);
const PROGRESS_EVERY: Duration = Duration::from_millis(200);
/// The server has not said how large the file is.
const UNKNOWN: u8 = u8::MAX;

/// The texts are version numbers.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Nothing,
    Downloading {
        version: String,
        percent: Option<u8>,
    },
    /// There is a new version, that this program cannot install.
    Available(String),
    /// In place: the next start runs it.
    Ready(String),
}

impl State {
    fn version(&self) -> Option<&str> {
        match self {
            State::Nothing => None,
            State::Downloading { version, .. } | State::Available(version) | State::Ready(version) => Some(version),
        }
    }
}

pub struct Updates {
    state: State,
    is_working: bool,
    /// The strip of this version was sent away. A newer one shows it again.
    postponed: Option<String>,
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
            is_working: false,
            postponed: None,
            is_installed,
            can_be_installed: installation.is_ok() && !is_installed && !crate::add_on::is_running(),
        }
    }

    fn is_postponed(&self) -> bool {
        self.postponed.is_some() && self.postponed.as_deref() == self.state.version()
    }

    /// What the strip under the tabs tells.
    pub fn strip(&self) -> Option<&State> {
        (self.state != State::Nothing && !self.is_postponed()).then_some(&self.state)
    }

    /// For the status bar, once the strip was sent away.
    pub fn shown(&self) -> Option<SharedString> {
        self.told().filter(|_| self.is_postponed())
    }

    /// For the button beside the tabs.
    pub fn told(&self) -> Option<SharedString> {
        let version = self.state.version()?;
        let text = match self.state {
            State::Ready(_) => tr("La version {} est prête", "Version {} is ready"),
            _ => tr("La version {} est disponible", "Version {} is available"),
        };
        Some(text.replace("{}", version).into())
    }

    pub fn postpone(&mut self, later: bool) {
        self.postponed = self.state.version().filter(|_| later).map(Into::into);
    }

    /// A made-up version, for the pictures of the README.
    pub fn show_demo(&mut self, cx: &mut Context<Workspace>) {
        self.state = State::Ready("9.9.9".into());
        cx.notify();
    }
}

fn program() -> std::io::Result<PathBuf> {
    win::install::updatable().ok_or_else(|| std::io::ErrorKind::Unsupported.into())
}

fn install(release: &Release, percent: &AtomicU8) -> Result<(), updater::Error> {
    let bytes = updater::download(release, &|received, total| {
        percent.store(share(received, total), Ordering::Relaxed);
    })?;
    Ok(updater::install(&Paths::beside(&program()?), &bytes)?)
}

fn share(received: u64, total: Option<u64>) -> u8 {
    match total {
        Some(total) if total > 0 => (received.saturating_mul(100) / total).min(100) as u8,
        _ => UNKNOWN,
    }
}

impl Workspace {
    pub fn follow_updates(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .spawn(async {
                    let program = program();
                    if let Ok(program) = &program {
                        updater::clean_up(&Paths::beside(program));
                    }
                    let Ok(installation) = Installation::for_user() else {
                        return;
                    };
                    if let Ok(program) = &program
                        && let Err(error) = installation.forget_old_name(program)
                    {
                        log::warn!("the old name is still known: {error}");
                    }
                    if installation.is_running()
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
        if self.is_demo {
            return;
        }
        if asked {
            // The answer may be there already.
            self.updates.postpone(false);
            cx.notify();
        }
        if self.updates.is_working || matches!(self.updates.state, State::Ready(_)) {
            return;
        }
        self.updates.is_working = true;
        if asked {
            self.say(tr("Recherche...", "Looking..."), true, cx);
        }
        // The output of a compiler is not ours to change, and the system takes care of its packages.
        let is_ours = updater::is_official() || self.updates.is_installed;
        let can_install = updater::has_key() && is_ours && program().is_ok();
        cx.spawn(async move |this, cx| {
            let work = cx
                .background_executor()
                .spawn(async { updater::check(crate::version()) });
            let found = match work.await {
                Ok(Some(release)) if can_install => Ok(put_in_place(release, &this, cx).await),
                Ok(Some(release)) => Ok(State::Available(release.version.to_string())),
                Ok(None) => Ok(State::Nothing),
                Err(error) => Err(error),
            };
            _ = this.update(cx, |this, cx| {
                this.updates.is_working = false;
                match found {
                    Ok(state) => {
                        if asked && state == State::Nothing {
                            this.say(tr("C'est la dernière version", "This is the latest version"), true, cx);
                        }
                        this.updates.state = state;
                    }
                    // What the strip offers stays there.
                    Err(error) => {
                        log::warn!("updates cannot be checked: {error}");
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

    /// The button beside the tabs: what can be done about the new version, or a list when there is none.
    pub fn ask_about_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (version, is_ready) = match &self.updates.state {
            State::Ready(version) => (version.clone(), true),
            State::Available(version) => (version.clone(), false),
            State::Nothing | State::Downloading { .. } => return self.open_menu(Opened::Updates, None, window, cx),
        };
        let run = |label: &'static str, command: Command, cx: &mut Context<Self>| {
            let this = cx.weak_entity();
            Choice::new(label, move |window, cx| {
                _ = this.update(cx, |this, cx| this.run(command, window, cx));
            })
        };
        let (title, text, main) = if is_ready {
            let text = if self.preferences.forget_tabs && self.preferences.auto_save {
                tr(
                    "LUCID-TEXT enregistre vos textes, se ferme et se rouvre aussitôt avec les mêmes.",
                    "LUCID-TEXT saves your texts, closes, and opens again at once with the same ones.",
                )
            } else if self.preferences.forget_tabs {
                tr(
                    "LUCID-TEXT se ferme et se rouvre aussitôt, avec les fichiers ouverts. Vos onglets ne sont pas \
                     gardés : si un texte n'est pas enregistré, il vous sera d'abord demandé quoi en faire.",
                    "LUCID-TEXT closes and opens again at once, with the open files. Your tabs are not kept: if a text is \
                     not saved, you are first asked what to do with it.",
                )
            } else {
                tr(
                    "LUCID-TEXT se ferme et se rouvre aussitôt, avec tous vos onglets et vos textes non enregistrés.",
                    "LUCID-TEXT closes and opens again at once, with all your tabs and the texts you did not save.",
                )
            };
            let title = tr("La version {} est prête", "Version {} is ready");
            let restart = tr("Redémarrer maintenant", "Restart Now");
            (title, text, run(restart, Command::Restart, cx))
        } else {
            let title = tr("La version {} est disponible", "Version {} is available");
            let text = tr(
                "Cette copie ne peut pas se mettre à jour seule. La page de la version s'ouvre dans votre navigateur.",
                "This copy cannot update itself. The page of the version opens in your browser.",
            );
            (
                title,
                text,
                run(tr("Télécharger...", "Download..."), Command::OpenRelease, cx),
            )
        };
        let mut choices = vec![main];
        if is_ready {
            choices.push(run(tr("Nouveautés", "What's New"), Command::OpenRelease, cx));
        }
        choices.push(Choice::nothing(tr("Plus tard", "Later")));
        self.ask(title.replace("{}", &version), text, choices, window, cx);
    }

    pub fn open_release(&self) {
        // The page of a made-up version does not exist.
        if let Some(version) = self.updates.state.version().filter(|_| !self.is_demo) {
            win::window::open_url(&updater::page_of(version));
        }
    }

    pub fn restart(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match program() {
            Ok(program) => self.go_on_with(program, window, cx),
            Err(error) => log::error!("the new version does not start: {error}"),
        }
    }

    pub fn can_install(&self, _: &App) -> bool {
        self.updates.can_be_installed && !self.is_demo
    }

    /// Windows offers only installed programs.
    pub fn can_be_default(&self) -> bool {
        self.updates.is_installed && !self.is_demo
    }

    /// Copies the program for this user, with an entry in the menu of the system.
    pub fn install(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        let choices = vec![
            Choice::new(tr("Installer", "Install"), move |window, cx| {
                _ = this.update(cx, |this, cx| this.copy_program(window, cx));
            }),
            Choice::nothing(tr("Annuler", "Cancel")),
        ];
        let text = if cfg!(windows) {
            tr(
                "LUCID-TEXT sera copié dans vos programmes et ajouté au menu Démarrer, pour votre compte seulement, sans \
                 droits d'administrateur. Il sera proposé dans « Ouvrir avec » pour les textes et les fichiers Markdown. \
                 Vous pourrez le désinstaller depuis les Paramètres de Windows.",
                "LUCID-TEXT will be copied to your programs and added to the Start menu, for your account only, without \
                 administrator rights. It will be offered in \"Open with\" for texts and Markdown files. You can uninstall \
                 it from the Windows settings.",
            )
        } else {
            tr(
                "LUCID-TEXT sera copié dans votre dossier personnel et ajouté au menu de vos applications, sans droits \
                 d'administrateur.",
                "LUCID-TEXT will be copied to your home folder and added to the menu of your applications, without \
                 administrator rights.",
            )
        };
        let title = tr("Installer LUCID-TEXT ?", "Install LUCID-TEXT?");
        self.ask(title, text, choices, window, cx);
    }

    fn copy_program(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Not twice at a time.
        if !std::mem::take(&mut self.updates.can_be_installed) {
            return;
        }
        self.say(tr("Installation...", "Installing..."), true, cx);
        let work = cx.background_executor().spawn(async {
            let installation = Installation::for_user()?;
            installation.install(&std::env::current_exe()?, crate::version())?;
            Ok::<_, std::io::Error>((installation.program(), is_default_program()))
        });
        cx.spawn_in(window, async move |this, cx| {
            let installed = work.await;
            _ = this.update_in(cx, |this, window, cx| match installed {
                Ok((program, true)) => this.go_on_with(program, window, cx),
                Ok((program, false)) => this.installed(program, window, cx),
                Err(error) => {
                    log::error!("not installed: {error}");
                    this.updates.can_be_installed = true;
                    let text = tr("Pas installé", "Not installed");
                    this.say(format!("{text} : {error}"), false, cx);
                }
            });
        })
        .detach();
    }

    fn installed(&mut self, program: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let title = tr("LUCID-TEXT est installé", "LUCID-TEXT is installed");
        // The installed one goes on, so that the updates go to it.
        let reopens = tr(
            "La fenêtre se rouvre ensuite avec le programme installé, et vos onglets.",
            "The window then opens again with the installed program, and your tabs.",
        );
        self.offer_default(title, Some((program, reopens)), window, cx);
    }

    pub fn ask_to_choose_default(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let work = cx.background_executor().spawn(async { is_default_program() });
        cx.spawn_in(window, async move |this, cx| {
            let is_default = work.await;
            _ = this.update_in(cx, |this, window, cx| {
                if is_default {
                    let text = tr(
                        "Vos fichiers .md et .txt s'ouvrent déjà avec LUCID-TEXT",
                        "Your .md and .txt files open with LUCID-TEXT already",
                    );
                    return this.say(text, true, cx);
                }
                let title = tr("Application par défaut", "Default app");
                this.offer_default(title, None, window, cx);
            });
        })
        .detach();
    }

    /// `then`: the program that goes on after the answer, whatever it is, and the words that say so.
    fn offer_default(
        &mut self,
        title: &'static str,
        then: Option<(PathBuf, &'static str)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dialog.is_some() {
            // Another question came first. Nothing is lost: the Start menu has the program now.
            return self.say(title, true, cx);
        }
        let how = if cfg!(windows) {
            tr(
                "Pour ouvrir vos fichiers .md et .txt d'un double-clic avec LUCID-TEXT, Windows demande que vous le \
                 choisissiez vous-même. Dans la page qui s'ouvre, cherchez LUCID-TEXT si toutes les applications sont \
                 affichées. Cliquez sur .md, choisissez LUCID-TEXT, puis « Définir par défaut ». Faites de même pour .txt \
                 et les autres.",
                "To open your .md and .txt files with LUCID-TEXT by a double-click, Windows wants you to choose it \
                 yourself. In the page that opens, look for LUCID-TEXT if it shows every app. Click .md, choose \
                 LUCID-TEXT, then \"Set default\". Do the same for .txt and the others.",
            )
        } else {
            tr(
                "Voulez-vous que vos fichiers Markdown et texte s'ouvrent avec LUCID-TEXT ?",
                "Do you want your Markdown and text files to open with LUCID-TEXT?",
            )
        };
        let (program, text) = match then {
            Some((program, reopens)) => (Some(program), format!("{how}\n\n{reopens}")),
            None => (None, how.to_owned()),
        };
        let this = cx.weak_entity();
        let answer = move |chooses: bool| {
            let (this, program) = (this.clone(), program.clone());
            move |window: &mut Window, cx: &mut App| {
                let work = cx.background_executor().spawn(async move {
                    if chooses {
                        choose_default_program();
                    }
                });
                let Some(program) = program else { return work.detach() };
                let end = window.spawn(cx, async move |cx| {
                    // The end of this program would stop it.
                    work.await;
                    _ = this.update_in(cx, |this, window, cx| this.go_on_with(program, window, cx));
                });
                end.detach();
            }
        };
        let choose = if cfg!(windows) {
            tr("Choisir...", "Choose...")
        } else {
            tr("Oui", "Yes")
        };
        let choices = vec![
            Choice::new(choose, answer(true)),
            Choice::new(tr("Plus tard", "Later"), answer(false)),
        ];
        self.ask(title, text, choices, window, cx);
    }
}

/// Downloads, checks and puts in place, while the strip shows how much arrived.
async fn put_in_place(release: Release, this: &WeakEntity<Workspace>, cx: &mut AsyncApp) -> State {
    let version = release.version.to_string();
    let percent = Arc::new(AtomicU8::new(UNKNOWN));
    let work = cx.background_executor().spawn({
        let percent = percent.clone();
        async move { install(&release, &percent) }
    });
    // Stops when it goes, before the next state is shown.
    let _shown = {
        let (this, version) = (this.clone(), version.clone());
        cx.spawn(async move |cx| {
            loop {
                let percent = Some(percent.load(Ordering::Relaxed)).filter(|percent| *percent != UNKNOWN);
                let state = State::Downloading {
                    version: version.clone(),
                    percent,
                };
                let shown = this.update(cx, |this, cx| {
                    if this.updates.state != state {
                        this.updates.state = state;
                        cx.notify();
                    }
                });
                if shown.is_err() {
                    break;
                }
                cx.background_executor().timer(PROGRESS_EVERY).await;
            }
        })
    };
    match work.await {
        Ok(()) => State::Ready(version),
        Err(error) => {
            log::warn!("version {version} is not installed: {error}");
            State::Available(version)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{State, UNKNOWN, Updates, share};

    #[test]
    fn a_version_sent_away_stays_away_until_the_next_one() {
        let mut updates = Updates::new();
        updates.postpone(true);
        assert!(updates.strip().is_none() && updates.shown().is_none());
        updates.state = State::Available("1.2.3".into());
        assert!(updates.strip().is_some() && updates.shown().is_none());
        assert!(updates.told().is_some_and(|text| text.contains("1.2.3")));
        updates.postpone(true);
        assert!(updates.strip().is_none() && updates.shown().is_some());
        // The same version, once it is in place.
        updates.state = State::Ready("1.2.3".into());
        assert!(updates.strip().is_none());
        updates.state = State::Ready("1.3.0".into());
        assert!(updates.strip().is_some());
        updates.postpone(true);
        updates.postpone(false);
        assert!(updates.strip().is_some());
    }

    #[test]
    fn the_share_of_a_download_is_a_percentage() {
        assert_eq!(share(0, Some(200)), 0);
        assert_eq!(share(50, Some(200)), 25);
        assert_eq!(share(500, Some(200)), 100);
        assert_eq!(share(5, None), UNKNOWN);
        assert_eq!(share(5, Some(0)), UNKNOWN);
    }
}
