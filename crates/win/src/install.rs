//! Installing the program for the current user, without administrator rights: its place, the Start menu, its entry in
//! the settings of Windows, and the files it can open.
//!
//! The program is offered in "Open with" and in the default apps of Windows. What opens a file stays the choice of the
//! user: no default is ever changed.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use windows::{
    Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
            CoUninitialize, IPersistFile,
        },
        UI::Shell::{
            ASSOCF_NONE, ASSOCSTR_PROGID, AssocQueryStringW, FOLDERID_Desktop, FOLDERID_Programs,
            FOLDERID_UserProgramFiles, IShellLinkW, KF_FLAG_CREATE, SHCNE_ASSOCCHANGED, SHCNE_UPDATEITEM, SHCNF_IDLIST,
            SHCNF_PATHW, SHChangeNotify, SHGetKnownFolderPath, ShellLink,
        },
    },
    core::{GUID, HSTRING, Interface, PWSTR},
};

use crate::{
    i18n::tr,
    registry::{delete_if_empty, delete_key, delete_value, set_number, set_string, string},
    shell,
};

const NAME: &str = "LUCID-TEXT";
/// What it was called up to 0.10: its shortcuts and its entry would stay beside the new ones.
const OLD_NAME: &str = "LUCID TEXT";
const FOLDER: &str = "Lucid Text";
const EXE: &str = "lucid-text.exe";
/// Our keys under `Software` and in the list of installed programs.
const KEY: &str = "LucidText";
/// What Windows calls the files that this program opens.
const FILE_KIND: &str = "LucidText.Document";
/// Those that say whether it is the default program.
const MAIN_EXTENSIONS: [&str; 2] = [".md", ".txt"];
/// Those it is offered for.
const EXTENSIONS: [&str; 48] = [
    ".md",
    ".markdown",
    ".txt",
    ".text",
    ".log",
    ".ini",
    ".cfg",
    ".conf",
    ".csv",
    ".tsv",
    ".json",
    ".drawio",
    ".toml",
    ".xml",
    ".yaml",
    ".yml",
    ".html",
    ".css",
    ".js",
    ".ts",
    ".rs",
    ".py",
    ".c",
    ".h",
    ".cpp",
    ".hpp",
    ".cs",
    ".java",
    ".go",
    ".sh",
    ".ps1",
    ".sql",
    ".diff",
    ".patch",
    ".svg",
    ".pdf",
    ".png",
    ".jpg",
    ".jpeg",
    ".gif",
    ".bmp",
    ".ico",
    ".webp",
    ".dio",
    ".docx",
    ".docm",
    ".dotx",
    ".dotm",
];

/// Where everything goes. The tests have their own.
pub struct Installation {
    folder: PathBuf,
    start_menu: PathBuf,
    desktop: PathBuf,
    /// Under HKEY_CURRENT_USER.
    software: String,
}

/// The file that an update of the running program replaces.
pub fn updatable() -> Option<PathBuf> {
    std::env::current_exe().ok()
}

impl Installation {
    /// `%LOCALAPPDATA%\Programs\Lucid Text`, and the Start menu of the user.
    pub fn for_user() -> io::Result<Self> {
        Ok(Self {
            folder: known_folder(&FOLDERID_UserProgramFiles)?.join(FOLDER),
            start_menu: known_folder(&FOLDERID_Programs)?,
            desktop: known_folder(&FOLDERID_Desktop)?,
            software: "Software".into(),
        })
    }

    /// The installed program, whether it is there or not.
    pub fn program(&self) -> PathBuf {
        self.folder.join(EXE)
    }

    /// The running program is the installed one.
    pub fn is_running(&self) -> bool {
        let same = |a: PathBuf, b: PathBuf| Some(fs::canonicalize(a).ok()? == fs::canonicalize(b).ok()?);
        std::env::current_exe().is_ok_and(|current| same(current, self.program()) == Some(true))
    }

    /// Also over an older one, even while it runs. May take a while.
    pub fn install(&self, program: &Path, version: &str) -> io::Result<()> {
        // Not a copy of the file: the mark of a download would come along, and Windows would warn again.
        let bytes = fs::read(program)?;
        fs::create_dir_all(&self.folder)?;
        let target = self.program();
        // Windows can rename a running program, not write to it. The next start deletes the old one.
        let old = target.with_extension("old.exe");
        let replaces = target.exists();
        if replaces {
            _ = fs::remove_file(&old);
            fs::rename(&target, &old)?;
        }
        if let Err(error) = fs::write(&target, bytes) {
            _ = fs::remove_file(&target);
            if replaces {
                _ = fs::rename(&old, &target);
            }
            return Err(error);
        }
        self.register(version)?;
        shortcut(&self.shortcut(), &target)?;
        self.leave_old_name()
    }

    /// Only when the user wants it. [`Self::uninstall`] removes it.
    pub fn add_to_desktop(&self) -> io::Result<()> {
        shortcut(&self.desktop_shortcut(), &self.program())
    }

    /// The updates change the version. Writes only when needed.
    pub fn refresh(&self, version: &str) -> io::Result<()> {
        if string(&self.entry(), "DisplayVersion").as_deref() == Some(version) {
            return Ok(());
        }
        self.register(version)?;
        self.leave_old_name()
    }

    /// The shortcuts keep their place on the Desktop: they get the new name.
    fn leave_old_name(&self) -> io::Result<()> {
        delete_value(&self.registered(), OLD_NAME)?;
        for new in [self.shortcut(), self.desktop_shortcut()] {
            let old = new.with_file_name(format!("{OLD_NAME}.lnk"));
            if old.exists() {
                if new.exists() {
                    fs::remove_file(old)?;
                } else {
                    fs::rename(old, new)?;
                }
            }
        }
        self.forget_old_name(&self.program())?;
        tell_explorer();
        for changed in [self.program(), self.shortcut(), self.desktop_shortcut()] {
            draw_again(&changed);
        }
        Ok(())
    }

    /// Explorer remembers the name of each program that it once offered, also of a copy that is not installed.
    pub fn forget_old_name(&self, program: &Path) -> io::Result<()> {
        let names = format!(
            r"{}\Classes\Local Settings\Software\Microsoft\Windows\Shell\MuiCache",
            self.software
        );
        let program = format!("{}.FriendlyAppName", program.display());
        if string(&names, &program).as_deref() == Some(OLD_NAME) {
            delete_value(&names, &program)?;
        }
        Ok(())
    }

    /// Removes what [`Self::install`] wrote. The texts and the settings of the user stay.
    pub fn uninstall(&self) -> io::Result<()> {
        delete_key(&format!(r"{}\Classes\{FILE_KIND}", self.software))?;
        delete_key(&format!(r"{}\{KEY}", self.software))?;
        for extension in EXTENSIONS {
            let offered = self.offered(extension);
            delete_value(&offered, FILE_KIND)?;
            // Made by us, unless another program has something there.
            delete_if_empty(&offered);
            delete_if_empty(&format!(r"{}\Classes\{extension}", self.software));
        }
        self.leave_old_name()?;
        delete_value(&self.registered(), NAME)?;
        tell_explorer();
        for shortcut in [self.shortcut(), self.desktop_shortcut()] {
            match fs::remove_file(shortcut) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
        self.remove_program()?;
        // Last, so that a failure can be tried again from the settings of Windows.
        delete_key(&self.entry())
    }

    /// A running program cannot delete itself, but it can leave its folder: Windows empties the other one.
    fn remove_program(&self) -> io::Result<()> {
        let program = self.program();
        if program.exists() {
            let gone = std::env::temp_dir().join(format!("lucid-text-removed-{}.exe", std::process::id()));
            fs::rename(&program, gone).or_else(|_| fs::remove_file(&program))?;
        }
        for other in ["old.exe", "new.exe"] {
            _ = fs::remove_file(program.with_extension(other));
        }
        // Not empty: something of the user's is in it.
        _ = fs::remove_dir(&self.folder);
        Ok(())
    }

    fn shortcut(&self) -> PathBuf {
        self.start_menu.join(format!("{NAME}.lnk"))
    }

    fn desktop_shortcut(&self) -> PathBuf {
        self.desktop.join(format!("{NAME}.lnk"))
    }

    fn entry(&self) -> String {
        format!(r"{}\Microsoft\Windows\CurrentVersion\Uninstall\{KEY}", self.software)
    }

    fn registered(&self) -> String {
        format!(r"{}\RegisteredApplications", self.software)
    }

    fn offered(&self, extension: &str) -> String {
        format!(r"{}\Classes\{extension}\OpenWithProgids", self.software)
    }

    fn register(&self, version: &str) -> io::Result<()> {
        let program = self.program().display().to_string();
        let quoted = format!("\"{program}\"");
        let kind = format!(r"{}\Classes\{FILE_KIND}", self.software);
        let capabilities = format!(r"{}\{KEY}\Capabilities", self.software);
        let entry = self.entry();
        let description = tr(
            "Éditeur de texte très rapide, avec un aperçu Markdown",
            "A very fast text editor, with a Markdown preview",
        );

        set_string(&kind, "", tr("Document texte", "Text document"))?;
        set_string(&format!(r"{kind}\DefaultIcon"), "", &format!("{program},0"))?;
        // What "Open with" shows.
        set_string(&format!(r"{kind}\shell\open"), "FriendlyAppName", NAME)?;
        set_string(&format!(r"{kind}\shell\open\command"), "", &format!("{quoted} \"%1\""))?;

        set_string(&capabilities, "ApplicationName", NAME)?;
        set_string(&capabilities, "ApplicationDescription", description)?;
        for extension in EXTENSIONS {
            set_string(&self.offered(extension), FILE_KIND, "")?;
            set_string(&format!(r"{capabilities}\FileAssociations"), extension, FILE_KIND)?;
        }
        set_string(&self.registered(), NAME, &capabilities)?;

        set_string(&entry, "DisplayName", NAME)?;
        set_string(&entry, "DisplayVersion", version)?;
        set_string(&entry, "DisplayIcon", &program)?;
        set_string(&entry, "Publisher", NAME)?;
        set_string(&entry, "InstallLocation", &self.folder.display().to_string())?;
        set_string(&entry, "UninstallString", &format!("{quoted} --uninstall"))?;
        set_string(&entry, "QuietUninstallString", &format!("{quoted} --uninstall --quiet"))?;
        let page = env!("CARGO_PKG_REPOSITORY");
        set_string(&entry, "URLInfoAbout", page)?;
        set_string(&entry, "HelpLink", &format!("{page}/issues"))?;
        set_string(&entry, "URLUpdateInfo", &format!("{page}/releases"))?;
        // In kilobytes.
        let size = fs::metadata(self.program())?.len().div_ceil(1024);
        set_number(&entry, "EstimatedSize", u32::try_from(size).unwrap_or(u32::MAX))?;
        for value in ["NoModify", "NoRepair"] {
            set_number(&entry, value, 1)?;
        }
        tell_explorer();
        Ok(())
    }
}

/// Opens the page of the Windows settings where the user chooses what opens the files: only the user can. Returns once it
/// is asked for, so that the program may end. Windows sometimes forgets the name and shows the list of every program.
pub fn choose_default_program() {
    let name = NAME.replace(' ', "%20");
    shell::open_and_wait(format!("ms-settings:defaultapps?registeredAppUser={name}"));
}

/// Whether Markdown and text files open with this program already.
pub fn is_default_program() -> bool {
    MAIN_EXTENSIONS
        .iter()
        .all(|extension| opened_by(extension).as_deref() == Some(FILE_KIND))
}

/// The kind that Windows gives to the files of this extension.
fn opened_by(extension: &str) -> Option<String> {
    // Longer than any name a program may register.
    let mut kind = [0u16; 512];
    let mut length = kind.len() as u32;
    // SAFETY: the extension ends with a NUL, and the buffer has the length given.
    let found = unsafe {
        AssocQueryStringW(
            ASSOCF_NONE,
            ASSOCSTR_PROGID,
            &HSTRING::from(extension),
            None,
            Some(PWSTR(kind.as_mut_ptr())),
            &mut length,
        )
    };
    let end = kind.iter().position(|unit| *unit == 0).unwrap_or(kind.len());
    found.is_ok().then(|| String::from_utf16_lossy(&kind[..end]))
}

fn known_folder(id: &GUID) -> io::Result<PathBuf> {
    // SAFETY: the returned string is null-terminated and ours to free once copied.
    unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_CREATE, None)?;
        let text = path.to_string();
        CoTaskMemFree(Some(path.0.cast()));
        Ok(text.map_err(io::Error::other)?.into())
    }
}

/// On a thread of its own, for the COM apartment.
fn shortcut(place: &Path, program: &Path) -> io::Result<()> {
    let (place, program) = (HSTRING::from(place), HSTRING::from(program));
    let write = move || -> windows::core::Result<()> {
        // SAFETY: balanced below, after the last COM object is gone. Every string outlives its call.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let written = (|| {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                link.SetPath(&program)?;
                link.cast::<IPersistFile>()?.Save(&place, true)
            })();
            CoUninitialize();
            written
        }
    };
    let written = std::thread::spawn(write).join();
    Ok(written.map_err(|_| io::Error::other("the shortcut thread stopped"))??)
}

/// Explorer keeps the pictures of files: a new version may have another logo.
fn draw_again(path: &Path) {
    let path = HSTRING::from(path);
    // SAFETY: the path ends with a NUL and lives longer than the call.
    unsafe { SHChangeNotify(SHCNE_UPDATEITEM, SHCNF_PATHW, Some(path.as_ptr().cast()), None) };
}

/// Explorer reads the lists again.
fn tell_explorer() {
    // SAFETY: this event has no items.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nothing outside of a folder and a key of its own.
    struct Test {
        installation: Installation,
        folder: tempfile::TempDir,
    }

    impl Test {
        fn new(name: &str) -> Self {
            let folder = tempfile::tempdir().unwrap();
            let start_menu = folder.path().join("menu");
            fs::create_dir(&start_menu).unwrap();
            let desktop = folder.path().join("desktop");
            fs::create_dir(&desktop).unwrap();
            Self {
                installation: Installation {
                    folder: folder.path().join("programs").join(FOLDER),
                    start_menu,
                    desktop,
                    software: format!(r"Software\LucidText-test-{}-{name}", std::process::id()),
                },
                folder,
            }
        }

        fn read(&self, key: &str, name: &str) -> Option<String> {
            string(&format!(r"{}\{key}", self.installation.software), name)
        }
    }

    impl Drop for Test {
        fn drop(&mut self) {
            _ = delete_key(&self.installation.software);
        }
    }

    #[test]
    fn installs_twice_and_leaves_nothing_behind() {
        let test = Test::new("install");
        let source = test.folder.path().join("downloaded.exe");
        fs::write(&source, "first").unwrap();
        test.installation.install(&source, "1.0.0").unwrap();
        fs::write(&source, "second").unwrap();
        test.installation.install(&source, "1.1.0").unwrap();
        let program = test.installation.program();
        assert_eq!(fs::read_to_string(&program).unwrap(), "second");
        assert!(test.installation.shortcut().exists());
        assert!(!test.installation.is_running());
        assert!(!test.installation.desktop_shortcut().exists());
        test.installation.add_to_desktop().unwrap();
        assert!(test.installation.desktop_shortcut().exists());

        let program = program.display().to_string();
        assert_eq!(
            test.read(&format!(r"Classes\{FILE_KIND}\shell\open\command"), ""),
            Some(format!("\"{program}\" \"%1\""))
        );
        // Offered, without taking the files from the program the user has.
        for extension in [".md", ".markdown", ".txt", ".log"] {
            let class = format!(r"Classes\{extension}");
            assert_eq!(
                test.read(&format!(r"{class}\OpenWithProgids"), FILE_KIND).as_deref(),
                Some("")
            );
            assert_eq!(test.read(&class, ""), None);
            assert_eq!(
                test.read(&format!(r"{KEY}\Capabilities\FileAssociations"), extension)
                    .as_deref(),
                Some(FILE_KIND)
            );
        }
        let entry = |name| string(&test.installation.entry(), name);
        assert_eq!(entry("UninstallString"), Some(format!("\"{program}\" --uninstall")));
        assert_eq!(
            entry("QuietUninstallString"),
            Some(format!("\"{program}\" --uninstall --quiet"))
        );
        assert!(entry("URLInfoAbout").is_some_and(|page| page.starts_with("https://")));
        assert_eq!(number(&test.installation.entry(), "EstimatedSize"), Some(1));
        assert_eq!(entry("DisplayVersion").as_deref(), Some("1.1.0"));
        test.installation.refresh("1.2.0").unwrap();
        assert_eq!(entry("DisplayVersion").as_deref(), Some("1.2.0"));

        test.installation.uninstall().unwrap();
        assert!(!test.installation.folder.exists() && !test.installation.shortcut().exists());
        assert!(!test.installation.desktop_shortcut().exists());
        assert_eq!(test.read("RegisteredApplications", NAME), None);
        assert_eq!(entry("DisplayVersion"), None);
        // Not even an empty key.
        for extension in EXTENSIONS {
            let class = format!(r"{}\Classes\{extension}", test.installation.software);
            assert!(!exists(&class), "{extension}");
        }
        // From a second window of the settings.
        test.installation.uninstall().unwrap();
    }

    #[test]
    fn the_name_of_older_versions_goes_away() {
        let test = Test::new("name");
        let source = test.folder.path().join("downloaded.exe");
        fs::write(&source, "program").unwrap();
        test.installation.install(&source, "0.10.0").unwrap();
        let old = |new: PathBuf| new.with_file_name(format!("{OLD_NAME}.lnk"));
        let (menu, desktop) = (test.installation.shortcut(), test.installation.desktop_shortcut());
        fs::rename(&menu, old(menu.clone())).unwrap();
        fs::write(old(desktop.clone()), "").unwrap();
        set_string(&test.installation.registered(), OLD_NAME, "").unwrap();
        test.installation.refresh("0.11.0").unwrap();
        assert!(menu.exists() && desktop.exists());
        assert!(!old(menu).exists() && !old(desktop).exists());
        assert_eq!(test.read("RegisteredApplications", OLD_NAME), None);
        assert!(test.read("RegisteredApplications", NAME).is_some());
        // What Explorer remembers goes only when it is the old name.
        let names = r"Classes\Local Settings\Software\Microsoft\Windows\Shell\MuiCache";
        let copy = Path::new(r"D:\copy\lucid-text.exe");
        let value = format!("{}.FriendlyAppName", copy.display());
        for (name, left) in [(OLD_NAME, None), ("Mine", Some("Mine"))] {
            set_string(&format!(r"{}\{names}", test.installation.software), &value, name).unwrap();
            test.installation.forget_old_name(copy).unwrap();
            assert_eq!(test.read(names, &value).as_deref(), left);
        }
    }

    #[test]
    fn an_extension_nobody_knows_is_not_ours() {
        // Windows has a kind of its own for these.
        assert_ne!(opened_by(".lucid-text-nobody").as_deref(), Some(FILE_KIND));
    }

    fn number(key: &str, name: &str) -> Option<u32> {
        use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};

        let (mut number, mut length) = (0u32, 4);
        // SAFETY: the output has the length given.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                &HSTRING::from(key),
                &HSTRING::from(name),
                RRF_RT_REG_DWORD,
                None,
                Some((&raw mut number).cast()),
                Some(&mut length),
            )
        };
        status.is_ok().then_some(number)
    }

    fn exists(key: &str) -> bool {
        use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_READ, RegCloseKey, RegOpenKeyExW};

        let mut opened = HKEY::default();
        // SAFETY: the output is valid, and the key is closed once.
        unsafe {
            let status = RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(key), None, KEY_READ, &mut opened);
            status.is_ok() && RegCloseKey(opened).is_ok()
        }
    }

    #[test]
    fn what_belongs_to_others_stays() {
        let test = Test::new("others");
        let source = test.folder.path().join("downloaded.exe");
        fs::write(&source, "program").unwrap();
        let class = format!(r"{}\Classes\.md", test.installation.software);
        set_string(&class, "", "Another.Program").unwrap();
        set_string(&test.installation.offered(".txt"), "Another.Program", "").unwrap();
        test.installation.install(&source, "1.0.0").unwrap();
        let notes = test.installation.folder.join("notes.txt");
        fs::write(&notes, "of the user").unwrap();
        assert_eq!(string(&class, "").as_deref(), Some("Another.Program"));

        test.installation.uninstall().unwrap();
        assert_eq!(string(&class, "").as_deref(), Some("Another.Program"));
        let offered = test.installation.offered(".txt");
        assert_eq!(string(&offered, "Another.Program").as_deref(), Some(""));
        assert_eq!(string(&offered, FILE_KIND), None);
        assert_eq!(fs::read_to_string(notes).unwrap(), "of the user");
    }
}
