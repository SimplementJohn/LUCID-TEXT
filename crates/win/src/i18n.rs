//! The language of the texts. French and English stay next to the widget that shows them: `tr("Ouvrir", "Open")`. The
//! others are in `languages/<code>.txt`, found by the English text.

use std::{
    collections::HashMap,
    sync::{
        OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
};

type Texts = HashMap<String, String>;

/// Its code, its name in itself, and its texts.
struct Spoken(&'static str, &'static str, &'static str);

macro_rules! spoken {
    ($($code:literal $name:literal),* $(,)?) => {
        &[
            Spoken("en", "English", ""),
            Spoken("fr", "Français", ""),
            $(Spoken($code, $name, include_str!(concat!("../languages/", $code, ".txt")))),*
        ]
    };
}

const LANGUAGES: &[Spoken] = spoken![
    "be" "Беларуская",
    "bg" "Български",
    "ca" "Català",
    "cs" "Čeština",
    "da" "Dansk",
    "de" "Deutsch",
    "el" "Ελληνικά",
    "es" "Español",
    "et" "Eesti",
    "fi" "Suomi",
    "ga" "Gaeilge",
    "hr" "Hrvatski",
    "hu" "Magyar",
    "is" "Íslenska",
    "it" "Italiano",
    "ko" "한국어",
    "lt" "Lietuvių",
    "lv" "Latviešu",
    "mk" "Македонски",
    "mt" "Malti",
    "nb" "Norsk",
    "nl" "Nederlands",
    "pl" "Polski",
    "pt" "Português",
    "ro" "Română",
    "ru" "Русский",
    "sk" "Slovenčina",
    "sl" "Slovenščina",
    "sq" "Shqip",
    "sr" "Srpski",
    "sv" "Svenska",
    "tr" "Türkçe",
    "uk" "Українська",
];

/// A place in `LANGUAGES`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Language(usize);

const NOT_CHOSEN: usize = usize::MAX;
static LANGUAGE: AtomicUsize = AtomicUsize::new(NOT_CHOSEN);

impl Language {
    pub const ENGLISH: Self = Self(0);
    pub const FRENCH: Self = Self(1);

    /// In the order of their names.
    pub fn all() -> Vec<Self> {
        let mut all: Vec<_> = (0..LANGUAGES.len()).map(Self).collect();
        // Those with an accent on their first letter stand with the others.
        all.sort_by_key(|language| language.name().replace('Č', "C").replace('Í', "I"));
        all
    }

    /// Of a code or of the name of a locale: `fr`, `pt-BR`, `de_AT.UTF-8`.
    pub fn of(locale: &str) -> Option<Self> {
        let code = locale.split(['-', '_', '.', '@']).next()?.to_lowercase();
        let code = match code.as_str() {
            "no" | "nn" => "nb",
            // So close that who reads one reads the other.
            "bs" => "hr",
            code => code,
        };
        LANGUAGES.iter().position(|spoken| spoken.0 == code).map(Self)
    }

    pub fn code(self) -> &'static str {
        LANGUAGES[self.0].0
    }

    pub fn name(self) -> &'static str {
        LANGUAGES[self.0].1
    }

    /// English when nothing is closer.
    pub fn of_system() -> Self {
        static SYSTEM: OnceLock<Language> = OnceLock::new();
        *SYSTEM.get_or_init(|| locale().and_then(|locale| Self::of(&locale)).unwrap_or(Self::ENGLISH))
    }

    /// Read once, when the language is first used.
    fn texts(self) -> &'static Texts {
        static TEXTS: [OnceLock<Texts>; LANGUAGES.len()] = [const { OnceLock::new() }; LANGUAGES.len()];
        TEXTS[self.0].get_or_init(|| read(LANGUAGES[self.0].2))
    }

    /// Which of the forms of a word goes with this number.
    fn form(self, number: usize) -> usize {
        let (one, ten) = (number % 10, number % 100);
        let teen = (11..=14).contains(&ten);
        match self.code() {
            "fr" => usize::from(number > 1),
            "ko" | "hu" | "tr" => 0,
            "is" | "mk" => usize::from(one != 1 || ten == 11),
            "cs" | "sk" => match number {
                1 => 0,
                2..=4 => 1,
                _ => 2,
            },
            "pl" => match (number, one) {
                (1, _) => 0,
                (_, 2..=4) if !teen => 1,
                _ => 2,
            },
            "be" | "hr" | "ru" | "sr" | "uk" => match one {
                1 if !teen => 0,
                2..=4 if !teen => 1,
                _ => 2,
            },
            "sl" => match ten {
                1 => 0,
                2 => 1,
                3 | 4 => 2,
                _ => 3,
            },
            "lt" | "lv" => match one {
                _ if (11..=19).contains(&ten) || one == 0 => 2,
                1 => 0,
                _ => 1,
            },
            "ro" => match (number, ten) {
                (1, _) => 0,
                (0, _) | (_, 1..=19) => 1,
                _ => 2,
            },
            "mt" => match (number, ten) {
                (1, _) => 0,
                (0, _) | (_, 2..=10) => 1,
                _ => 2,
            },
            _ => usize::from(number != 1),
        }
    }
}

/// The language of rustyfiles, for its add-on.
static HOST: AtomicUsize = AtomicUsize::new(NOT_CHOSEN);

/// From now on [`by_default`] is this one.
pub fn follow(language: Language) {
    HOST.store(language.0, Ordering::Relaxed);
}

/// The language for who has chosen none.
pub fn by_default() -> Language {
    match HOST.load(Ordering::Relaxed) {
        NOT_CHOSEN => Language::of_system(),
        index => Language(index),
    }
}

/// In place of the language of the system, from the next text on.
pub fn choose(language: Language) {
    LANGUAGE.store(language.0, Ordering::Relaxed);
}

pub fn language() -> Language {
    match LANGUAGE.load(Ordering::Relaxed) {
        NOT_CHOSEN => {
            let language = by_default();
            choose(language);
            language
        }
        index => Language(index),
    }
}

#[cfg(windows)]
fn locale() -> Option<String> {
    use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
    let mut name = [0_u16; 85];
    // SAFETY: no argument for the first; the second writes in a buffer whose length it is given.
    let length = unsafe { LCIDToLocaleName(u32::from(GetUserDefaultUILanguage()), Some(&mut name), 0) };
    // The zero at the end is counted.
    let length = usize::try_from(length).ok()?.checked_sub(1)?;
    Some(String::from_utf16_lossy(&name[..length]))
}

#[cfg(not(windows))]
fn locale() -> Option<String> {
    let given = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    given("LC_ALL")
        .or_else(|| given("LC_MESSAGES"))
        .or_else(|| given("LANG"))
}

/// Lines `English = Translation`, with `\n` for a new line.
fn read(file: &'static str) -> Texts {
    let whole = |text: &str| text.replace(r"\n", "\n");
    file.lines()
        .filter_map(|line| line.split_once(" = "))
        .map(|(english, text)| (whole(english), whole(text)))
        .collect()
}

/// English where a translation is missing.
fn find(english: &'static str) -> &'static str {
    language().texts().get(english).map_or(english, String::as_str)
}

pub fn tr(french: &'static str, english: &'static str) -> &'static str {
    match language() {
        Language::ENGLISH => english,
        Language::FRENCH => french,
        _ => find(english),
    }
}

/// The word that goes behind this number, from its forms: `tr_count(rows, "ligne|lignes", "row|rows")`.
pub fn tr_count(number: usize, french: &'static str, english: &'static str) -> &'static str {
    let text = tr(french, english);
    let form = language().form(number);
    // One form for all numbers is written once.
    text.split('|')
        .nth(form)
        .or(text.split('|').next_back())
        .unwrap_or(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locale_gives_its_language() {
        let code = |locale: &str| Language::of(locale).map(Language::code);
        assert_eq!(code("fr-FR"), Some("fr"));
        assert_eq!(code("ko-KR"), Some("ko"));
        assert_eq!(code("de_AT.UTF-8"), Some("de"));
        assert_eq!(code("sr-Latn-RS"), Some("sr"));
        assert_eq!(code("nn-NO"), Some("nb"));
        assert_eq!(code("C"), None);
        assert_eq!(code("ja-JP"), None);
        assert_eq!(code(""), None);
    }

    #[test]
    fn every_language_is_there_once() {
        let mut codes: Vec<_> = Language::all().into_iter().map(Language::code).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), LANGUAGES.len());
        for language in Language::all() {
            assert_eq!(Language::of(language.code()), Some(language));
        }
    }

    #[test]
    fn a_number_has_its_form() {
        let forms = |code: &str, numbers: &[usize]| -> Vec<usize> {
            let language = Language::of(code).unwrap();
            numbers.iter().map(|number| language.form(*number)).collect()
        };
        assert_eq!(forms("en", &[0, 1, 2]), [1, 0, 1]);
        assert_eq!(forms("fr", &[0, 1, 2]), [0, 0, 1]);
        assert_eq!(forms("pl", &[1, 3, 5, 12, 21, 22]), [0, 1, 2, 2, 2, 1]);
        assert_eq!(forms("ru", &[1, 3, 5, 11, 21, 112]), [0, 1, 2, 2, 0, 2]);
        assert_eq!(forms("cs", &[1, 4, 5, 22]), [0, 1, 2, 2]);
        assert_eq!(forms("sl", &[1, 2, 4, 5, 101]), [0, 1, 2, 3, 0]);
        assert_eq!(forms("lt", &[1, 2, 10, 11, 21]), [0, 1, 2, 2, 0]);
        assert_eq!(forms("ro", &[1, 2, 19, 20, 101]), [0, 1, 1, 2, 1]);
    }

    /// The forms a file writes are the ones its language asks for, or one for all numbers.
    #[test]
    fn words_that_are_counted_have_all_their_forms() {
        for language in Language::all() {
            let most = (0..200).map(|number| language.form(number)).max().unwrap() + 1;
            for (english, text) in language.texts() {
                let forms = text.split('|').count();
                let is_right = if english.contains('|') {
                    forms == 1 || forms == most
                } else {
                    forms == 1
                };
                assert!(is_right, "{}: {text}", language.code());
            }
        }
    }
}
