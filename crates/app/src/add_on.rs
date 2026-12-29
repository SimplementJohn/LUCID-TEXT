//! The program as an add-on of rustyfiles, which installs it, updates it and removes it. Its rules are in
//! `docs/addons.md` there, our side is in `docs/decisions/0016`.

use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
    time::{Duration, SystemTime},
};

use gpui_kit::*;
use serde_json::Value;
use ui_kit::host::{Behind, Look, Material};
use win::{glass::Glass, i18n::Language};

use crate::workspace::Workspace;

/// Its name in the list of rustyfiles, which names its folder and the program.
const ID: &str = "lucid-text";
/// Where rustyfiles says its look is.
const LOOK: &str = "RUSTYFILES_LOOK";
const EVERY: Duration = Duration::from_secs(1);
/// rustyfiles waits two minutes before it ends the program by force.
const PATIENCE: Duration = Duration::from_secs(100);

/// The file with the look of rustyfiles. `None`: this program is not an add-on.
fn look_file() -> Option<&'static Path> {
    static FILE: OnceLock<Option<PathBuf>> = OnceLock::new();
    let file = FILE.get_or_init(|| {
        let beside = folder_of_add_ons(&std::env::current_exe().ok()?)?.join("look.json");
        let named = std::env::var_os(LOOK).map(PathBuf::from);
        Some(named.filter(|path| path.is_absolute()).unwrap_or(beside))
    });
    file.as_deref()
}

pub fn is_running() -> bool {
    look_file().is_some()
}

/// Of `<add-ons>\lucid-text\<version>\lucid-text.exe`. The variable alone proves nothing: whatever an add-on starts gets
/// it too.
fn folder_of_add_ons(program: &Path) -> Option<PathBuf> {
    let own = program.parent()?.parent()?;
    let is_ours = own.file_name()?.eq_ignore_ascii_case(ID) && own.join("installed.json").is_file();
    is_ours.then(|| own.parent().map(Path::to_owned))?
}

/// The command line without what rustyfiles adds to it: `--theme dark --lang en`, and what a later one may add. The file
/// with the look says more.
pub fn own_part(line: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut own = Vec::new();
    let mut line = line.into_iter().peekable();
    while let Some(argument) = line.next() {
        match argument.to_str() {
            Some("--") => {
                own.push(argument);
                own.extend(line);
                break;
            }
            Some("--theme" | "--lang") => {
                _ = line.next_if(|value| !value.to_string_lossy().starts_with("--"));
            }
            // It cannot be installed from here, and its removal has nothing to ask.
            Some("--install" | "--quiet") => {}
            Some(option) if option.starts_with("--") && !crate::arguments::is_known(option) => {}
            _ => own.push(argument),
        }
    }
    own
}

/// Before rustyfiles removes the program: a window of ours closes as if the user had closed it, and keeps or asks about
/// what is not saved. Nothing else is outside of the folder but the settings and the drafts, which stay.
pub fn uninstall() {
    let own = std::env::current_exe().ok();
    if let Some(folder) = own.as_deref().and_then(Path::parent).and_then(Path::parent) {
        win::window::close_programs_of(folder, PATIENCE);
    }
}

/// What the file says.
#[derive(Clone, Debug, PartialEq)]
pub struct Told {
    pub look: Look,
    pub behind: Behind,
    pub language: Language,
}

/// A field that is missing or wrong has a plain value: a later rustyfiles may write others.
fn parse(text: &str) -> Option<Told> {
    let file: Value = serde_json::from_str(text).ok()?;
    let is_dark = file["theme"].as_str()? != "light";
    let plain = ui_kit::theme::plain_look(is_dark);
    let colour = |name: &str, plain: Rgba| file["colors"][name].as_str().and_then(colour).unwrap_or(plain);
    let look = Look {
        is_dark,
        font: file["font"].as_str().unwrap_or_default().to_owned(),
        text_percent: file["text_percent"]
            .as_u64()
            .map_or(100, |value| value.min(1000) as u32),
        window: colour("window", plain.window),
        content: colour("content", plain.content),
        card: colour("card", plain.card),
        text: colour("text", plain.text),
        text_secondary: colour("text_secondary", plain.text_secondary),
        accent: colour("accent", plain.accent),
        accent_text: colour("accent_text", plain.accent_text),
        hover: colour("hover", plain.hover),
        pressed: colour("pressed", plain.pressed),
        danger: colour("danger", plain.danger),
    };
    let plain = Behind::SOLID;
    let percent = |name: &str, plain: u8| file["glass"][name].as_u64().map_or(plain, |value| value.min(100) as u8);
    let behind = Behind {
        material: file["material"].as_str().and_then(Material::of),
        glass: Glass {
            frost: percent("frost", plain.glass.frost),
            tint: percent("tint", plain.glass.tint),
            refraction: percent("refraction", plain.glass.refraction),
            saturation: percent("saturation", plain.glass.saturation),
        },
        surface: percent("surface", plain.surface),
    };
    let language = file["language"].as_str().and_then(Language::of);
    Some(Told {
        look,
        behind,
        language: language.unwrap_or(Language::ENGLISH),
    })
}

/// `#RRGGBB` or `#RRGGBBAA`.
fn colour(text: &str) -> Option<Rgba> {
    let digits = text.strip_prefix('#')?;
    if !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(digits, 16).ok()?;
    match digits.len() {
        6 => Some(rgba(value << 8 | 0xff)),
        8 => Some(rgba(value)),
        _ => None,
    }
}

/// `None` also when this program is not an add-on.
pub fn told() -> Option<Told> {
    parse(&std::fs::read_to_string(look_file()?).ok()?)
}

impl Workspace {
    /// The file is small and changes when the user changes the look: its time is enough to see it.
    pub fn follow_rustyfiles(&self, window: &Window, cx: &mut Context<Self>) {
        let Some(file) = look_file() else { return };
        cx.spawn_in(window, async move |this, cx| {
            let mut seen: Option<SystemTime> = None;
            loop {
                let changed = cx
                    .background_executor()
                    .spawn(async move {
                        let time = std::fs::metadata(file).and_then(|data| data.modified()).ok();
                        // The first time also: it may have changed since the start.
                        (time != seen).then(|| (time, told()))
                    })
                    .await;
                // One that cannot be read is tried again.
                if let Some((time, Some(told))) = changed {
                    seen = time;
                    _ = this.update_in(cx, |this, window, cx| this.take_look(told, window, cx));
                }
                if this.upgrade().is_none() {
                    break;
                }
                cx.background_executor().timer(EVERY).await;
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    // Not the one of GPUI.
    use core::prelude::v1::test;

    use super::*;

    const FILE: &str = r##"{
        "version": 1, "theme": "dark", "theme_setting": "system", "language": "fr-FR", "accent": "#DB9EE5",
        "font": "Segoe UI Variable Text", "text_percent": 112, "material": "glass",
        "glass": { "frost": 87, "tint": 100, "refraction": 42, "saturation": 61, "surface": 40 },
        "colors": { "window": "#20202066", "card": "#2C2C2C", "accent": "#DB9EE5", "text": "red" },
        "later": [1, 2]
    }"##;

    #[test]
    fn the_look_is_read() {
        let Told { look, behind, language } = parse(FILE).unwrap();
        assert_eq!(language, Language::FRENCH);
        assert!(look.is_dark);
        assert_eq!((look.font.as_str(), look.text_percent), ("Segoe UI Variable Text", 112));
        assert_eq!(behind.material, Some(Material::Glass));
        assert_eq!(
            (behind.glass.frost, behind.glass.refraction, behind.surface),
            (87, 42, 40)
        );
        assert_eq!(u32::from(look.window), 0x2020_2066);
        assert_eq!(u32::from(look.accent), 0xdb9e_e5ff);
        // Wrong, then missing.
        let plain = ui_kit::theme::plain_look(true);
        assert_eq!((look.text, look.hover), (plain.text, plain.hover));
    }

    #[test]
    fn a_file_from_another_version_is_no_trouble() {
        for text in ["", "{", "[]", "{}", r#"{"theme": 4}"#] {
            assert_eq!(parse(text), None, "{text}");
        }
        let told = parse(r#"{"theme": "light", "material": "jelly", "language": "ja-JP"}"#).unwrap();
        assert!(!told.look.is_dark);
        assert_eq!(told.behind, Behind::SOLID);
        assert_eq!(told.language, Language::ENGLISH);
        for wrong in ["", "#", "#12345", "#+12345", "#ééé", "123456"] {
            assert_eq!(colour(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn what_rustyfiles_adds_to_the_line_is_taken_out() {
        let own = |line: &str| {
            let own = own_part(line.split_whitespace().map(PathBuf::from).collect());
            own.iter()
                .map(|part| part.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(own("--theme dark --lang fr --glow a.md b.txt"), ["a.md", "b.txt"]);
        assert_eq!(own("--theme --lang"), [""; 0]);
        assert_eq!(own("--uninstall"), ["--uninstall"]);
        assert_eq!(own("--install --quiet"), [""; 0]);
        assert_eq!(
            own("--demo=json --theme system -- --lang"),
            ["--demo=json", "--", "--lang"]
        );
    }

    #[test]
    fn only_the_folder_of_the_add_on_makes_it_one() {
        let folder = tempfile::tempdir().unwrap();
        let version = folder.path().join("lucid-text").join("1.0.0");
        std::fs::create_dir_all(&version).unwrap();
        let program = version.join("lucid-text.exe");
        assert_eq!(folder_of_add_ons(&program), None);
        std::fs::write(folder.path().join("lucid-text/installed.json"), "{}").unwrap();
        assert_eq!(folder_of_add_ons(&program).as_deref(), Some(folder.path()));
        assert_eq!(folder_of_add_ons(Path::new("lucid-text.exe")), None);
        assert!(!is_running());
    }
}
