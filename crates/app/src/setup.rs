//! The program as its own installer: a copy named `...-setup.exe`, `--install` and `--uninstall`. With a window under
//! Windows, in the terminal under Linux, and without a word with `--quiet`.

use std::{io, path::Path};

use ui_kit::tr;
use win::{
    install::Installation,
    window::{ask, tell},
};

use crate::{
    NAME, version,
    wizard::{self, Page},
};

/// A browser may have put a number behind the name.
pub fn is_setup(program: &Path) -> bool {
    let name = program.file_stem().map(|name| name.to_string_lossy().to_lowercase());
    cfg!(windows) && name.is_some_and(|name| name.starts_with("lucid-text") && name.contains("-setup"))
}

pub fn install(is_quiet: bool) {
    if cfg!(windows) && !is_quiet {
        return wizard::run(Page::Welcome, false);
    }
    let work = || Installation::for_user()?.install(&std::env::current_exe()?, version());
    let question = tr("Installer LUCID-TEXT ?", "Install LUCID-TEXT?");
    let done = tr("LUCID-TEXT est installé.", "LUCID-TEXT is installed.");
    in_terminal(is_quiet, question, done, work);
}

pub fn uninstall(is_quiet: bool) {
    if cfg!(windows) && !is_quiet {
        return wizard::run(Page::Remove, false);
    }
    let question = tr(
        "Désinstaller LUCID-TEXT ?\n\nVos fichiers, vos onglets gardés et vos réglages restent.",
        "Uninstall LUCID-TEXT?\n\nYour files, your kept tabs and your settings stay.",
    );
    let done = tr("LUCID-TEXT est désinstallé.", "LUCID-TEXT is uninstalled.");
    in_terminal(is_quiet, question, done, || Installation::for_user()?.uninstall());
}

fn in_terminal(is_quiet: bool, question: &str, done: &str, work: impl FnOnce() -> io::Result<()>) {
    if !is_quiet && !ask(NAME, question) {
        return;
    }
    let result = work();
    if let Err(error) = &result {
        log::error!("the setup failed: {error}");
    }
    if !is_quiet {
        match &result {
            Ok(()) => tell(NAME, done, true),
            Err(error) => {
                let text = tr("Cela n'a pas pu se terminer", "This could not finish");
                tell(NAME, &format!("{text} : {error}"), false);
            }
        }
    }
    if result.is_err() {
        std::process::exit(1);
    }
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
