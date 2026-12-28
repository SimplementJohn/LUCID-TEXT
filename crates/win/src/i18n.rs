//! The language of the texts. They stay next to the widget that shows them: `tr("Ouvrir", "Open")`.

use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    English,
    French,
}

static LANGUAGE: OnceLock<Language> = OnceLock::new();

/// Before the first text: in place of the language of the system.
pub fn choose(language: Language) {
    _ = LANGUAGE.set(language);
}

/// English when nothing is closer.
pub fn language() -> Language {
    *LANGUAGE.get_or_init(of_system)
}

#[cfg(windows)]
fn of_system() -> Language {
    // SAFETY: no argument, no failure.
    let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
    // The low ten bits are the language, the others the country.
    if id & 0x3FF == 0x0C {
        Language::French
    } else {
        Language::English
    }
}

#[cfg(not(windows))]
fn of_system() -> Language {
    let given = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    let locale = given("LC_ALL")
        .or_else(|| given("LC_MESSAGES"))
        .or_else(|| given("LANG"));
    if locale.is_some_and(|locale| locale.starts_with("fr")) {
        Language::French
    } else {
        Language::English
    }
}

pub fn tr(french: &'static str, english: &'static str) -> &'static str {
    match language() {
        Language::English => english,
        Language::French => french,
    }
}
