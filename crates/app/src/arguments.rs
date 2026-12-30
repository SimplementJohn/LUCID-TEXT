//! The command line.

use std::path::{Path, PathBuf};

use ui_kit::{host::Material, theme::Theme};
use win::i18n::Language;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Arguments {
    /// Made-up texts, and nothing of the user's.
    pub demo: Option<Demo>,
    /// In place of the one of the system.
    pub language: Option<Language>,
    /// In place of the one that was chosen, for the pictures.
    pub theme: Option<Theme>,
    pub material: Option<Material>,
    /// With the demo: prints what is seen into this PDF file, without a question, then ends.
    pub print_to: Option<PathBuf>,
    pub install: bool,
    pub uninstall: bool,
    /// Uninstalls without a question.
    pub quiet: bool,
    pub version: bool,
    /// Writes how long the first frame took, then ends.
    pub measure: bool,
    pub files: Vec<PathBuf>,
}

/// What the demo shows, for the pictures of the README.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Demo {
    Text,
    Side,
    Menu,
    Dialog,
    Tabs,
    Update,
    Write,
    Json,
    Diagram,
    Svg,
    Picture,
    Pdf,
    Docx,
    /// The question behind the button of the updates.
    News,
    /// The list of that button when there is nothing new.
    Updates,
    /// The list of the languages of the program.
    Language,
    /// The page of the settings, and the one about the kinds of files.
    Settings,
    Files,
    Setup,
    Uninstall,
}

impl Arguments {
    /// `folder`: where the program was started, for relative paths.
    pub fn read(line: &[PathBuf], folder: &Path) -> Self {
        let mut arguments = Self::default();
        let mut only_files = false;
        for argument in line {
            match argument.to_str() {
                _ if only_files => arguments.files.push(folder.join(argument)),
                Some("--") => only_files = true,
                Some("--demo") => arguments.demo = Some(Demo::Text),
                Some("--demo=side") => arguments.demo = Some(Demo::Side),
                Some("--demo=menu") => arguments.demo = Some(Demo::Menu),
                Some("--demo=dialog") => arguments.demo = Some(Demo::Dialog),
                Some("--demo=tabs") => arguments.demo = Some(Demo::Tabs),
                Some("--demo=update") => arguments.demo = Some(Demo::Update),
                Some("--demo=write") => arguments.demo = Some(Demo::Write),
                Some("--demo=json") => arguments.demo = Some(Demo::Json),
                Some("--demo=drawio") => arguments.demo = Some(Demo::Diagram),
                Some("--demo=svg") => arguments.demo = Some(Demo::Svg),
                Some("--demo=picture") => arguments.demo = Some(Demo::Picture),
                Some("--demo=pdf") => arguments.demo = Some(Demo::Pdf),
                Some("--demo=docx") => arguments.demo = Some(Demo::Docx),
                Some("--demo=news") => arguments.demo = Some(Demo::News),
                Some("--demo=updates") => arguments.demo = Some(Demo::Updates),
                Some("--demo=setup") => arguments.demo = Some(Demo::Setup),
                Some("--demo=uninstall") => arguments.demo = Some(Demo::Uninstall),
                Some("--demo=settings") => arguments.demo = Some(Demo::Settings),
                Some("--demo=files") => arguments.demo = Some(Demo::Files),
                Some("--demo=language") => arguments.demo = Some(Demo::Language),
                Some(told) if told.starts_with("--lang=") => arguments.language = Language::of(&told[7..]),
                Some(told) if told.starts_with("--theme=") => arguments.theme = Theme::of(&told[8..]),
                Some(told) if told.starts_with("--material=") => arguments.material = Material::of(&told[11..]),
                Some(told) if told.starts_with("--print-to=") => arguments.print_to = Some(folder.join(&told[11..])),
                Some("--install") => arguments.install = true,
                Some("--uninstall") => arguments.uninstall = true,
                Some("--quiet") => arguments.quiet = true,
                Some("--version") => arguments.version = true,
                Some("--measure") => arguments.measure = true,
                _ => arguments.files.push(folder.join(argument)),
            }
        }
        arguments
    }
}

/// Whether an option means something here.
pub fn is_known(option: &str) -> bool {
    let read = Arguments::read(&[option.into()], Path::new(""));
    option.starts_with("--lang=")
        || option.starts_with("--theme=")
        || option.starts_with("--material=")
        || (read.files.is_empty() && read != Arguments::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_found_from_the_folder_of_the_start() {
        let folder = std::env::temp_dir();
        let line = ["--demo", "a.md", "--", "--version"].map(PathBuf::from);
        let arguments = Arguments::read(&line, &folder);
        assert_eq!(arguments.demo, Some(Demo::Text));
        assert_eq!(arguments.files, [folder.join("a.md"), folder.join("--version")]);
        assert!(!arguments.version);
    }

    #[test]
    fn a_language_is_asked_by_its_code() {
        let language = |text: &str| Arguments::read(&[PathBuf::from(text)], Path::new("")).language;
        assert_eq!(language("--lang=ko"), Language::of("ko"));
        assert_eq!(language("--lang=pt-BR"), Language::of("pt"));
        assert_eq!(language("--lang=??"), None);
    }

    #[test]
    fn a_whole_path_stays_as_it_is() {
        let whole = std::env::temp_dir().join("b.txt");
        let arguments = Arguments::read(std::slice::from_ref(&whole), Path::new("elsewhere"));
        assert_eq!(arguments.files, [whole]);
    }
}
