//! The program as its own installer: a copy named `...-setup.exe`, or `--install`. It has no window, only questions.

use std::{io, path::Path, process::Command};

use ui_kit::tr;
use win::{
    install::{Installation, choose_default_program, is_default_program},
    window::{ask, tell},
};

use crate::{NAME, version};

/// A browser may have put a number behind the name.
pub fn is_setup(program: &Path) -> bool {
    let name = program.file_stem().map(|name| name.to_string_lossy().to_lowercase());
    cfg!(windows) && name.is_some_and(|name| name.starts_with("lucid-text") && name.contains("-setup"))
}

/// `is_quiet`: no question, no answer and no start, for scripts.
pub fn install(is_quiet: bool) {
    if !is_quiet && !ask(NAME, &question()) {
        return;
    }
    let installed = Installation::for_user().and_then(|installation| {
        installation.install(&std::env::current_exe()?, version())?;
        Ok(installation.program())
    });
    let program = match installed {
        Ok(program) => program,
        Err(error) => {
            log::error!("not installed: {error}");
            if !is_quiet {
                let text = tr(
                    "L'installation n'a pas pu se terminer",
                    "The installation could not finish",
                );
                tell(NAME, &format!("{text} : {error}"), false);
            }
            std::process::exit(1);
        }
    };
    if is_quiet {
        return;
    }
    finish();
    if let Err(error) = start(&program) {
        log::error!("the installed program does not start: {error}");
        let text = tr(
            "LUCID TEXT est en place, mais ne démarre pas. Lancez-le depuis le menu de vos applications.",
            "LUCID TEXT is in place, but does not start. Start it from the menu of your applications.",
        );
        tell(NAME, text, false);
    }
}

fn question() -> String {
    let title = tr("Installer LUCID TEXT", "Install LUCID TEXT");
    let text = tr(
        "Il sera dans le menu Démarrer, dans « Ouvrir avec » et dans la liste des programmes du Panneau de configuration, \
         d'où vous pourrez le désinstaller. Pour votre compte seulement, sans droits d'administrateur.\n\nUne version déjà \
         installée est remplacée. Vos onglets et vos réglages restent.",
        "It will be in the Start menu, in \"Open with\" and in the list of programs of the Control Panel, where you can \
         uninstall it. For your account only, without administrator rights.\n\nA version that is installed already is \
         replaced. Your tabs and your settings stay.",
    );
    format!("{title} {}{}\n\n{text}", version(), tr(" ?", "?"))
}

fn finish() {
    let done = tr(
        "LUCID TEXT est installé.\n\nSi une de ses fenêtres est déjà ouverte, fermez-la et relancez-le depuis le menu \
         Démarrer.",
        "LUCID TEXT is installed.\n\nIf one of its windows is open already, close it and start it again from the Start \
         menu.",
    );
    if is_default_program() {
        return tell(NAME, done, true);
    }
    let offer = tr(
        "Ouvrir aussi vos fichiers .md et .txt avec lui d'un double-clic ? Windows demande que vous le choisissiez \
         vous-même : dans la page qui s'ouvre, cherchez LUCID TEXT, cliquez sur .md, puis « Définir par défaut ».",
        "Also open your .md and .txt files with it by a double-click? Windows wants you to choose it yourself: in the page \
         that opens, look for LUCID TEXT, click .md, then \"Set default\".",
    );
    if ask(NAME, &format!("{done}\n\n{offer}")) {
        choose_default_program();
    }
}

fn start(program: &Path) -> io::Result<()> {
    Command::new(program).spawn().map(drop)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn the_name_says_that_it_installs() {
        for (name, wanted) in [
            ("lucid-text-0.4.0-windows-x64-setup.exe", true),
            ("Lucid-Text-0.4.0-windows-x64-Setup (1).exe", true),
            ("lucid-text-0.4.0-windows-x64.exe", false),
            ("lucid-text.exe", false),
        ] {
            // The folder says nothing.
            assert_eq!(is_setup(&Path::new(r"C:\my-setup").join(name)), wanted, "{name}");
        }
    }
}
