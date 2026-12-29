//! In the menu of the desktop, for the current user: no administrator rights.
//!
//! A package of the system (`.deb`) did that already, for everybody, and the system updates it. An AppImage is one file
//! that the user puts anywhere: it is copied to a place of its own.

use std::{
    fs, io,
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
};

use super::process::command;

const DESKTOP: &str = include_str!("../../../../packaging/linux/lucid-text.desktop");
const LOGO: &[u8] = include_bytes!("../../../app/assets/icon/lucid-text-256.png");

const ENTRY: &str = "lucid-text.desktop";
const KINDS: [&str; 2] = ["text/markdown", "text/plain"];

/// Where everything goes. The tests have their own.
pub struct Installation {
    /// `~/.local/share`
    data: PathBuf,
}

/// The program is a file of the system.
fn is_packaged() -> bool {
    std::env::current_exe().is_ok_and(|program| program.starts_with("/usr"))
}

/// The file that an update of the running program replaces: an AppImage. The system updates a package, and a build made
/// from source is not ours to replace.
pub fn updatable() -> Option<PathBuf> {
    app_image()
}

/// The AppImage this program runs from.
fn app_image() -> Option<PathBuf> {
    // Checked: a program started by an AppImage inherits its variables.
    let inside = PathBuf::from(std::env::var_os("APPDIR")?);
    let is_ours = std::env::current_exe().is_ok_and(|program| program.starts_with(inside));
    is_ours
        .then(|| std::env::var_os("APPIMAGE").map(PathBuf::from))
        .flatten()
}

impl Installation {
    /// `~/.local/share`, or what `XDG_DATA_HOME` names.
    pub fn for_user() -> io::Result<Self> {
        let absolute = |name: &str| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
        };
        let data = absolute("XDG_DATA_HOME").or_else(|| Some(absolute("HOME")?.join(".local/share")));
        Ok(Self {
            data: data.ok_or(io::ErrorKind::NotFound)?,
        })
    }

    /// The installed program, whether it is there or not.
    pub fn program(&self) -> PathBuf {
        self.folder().join("LUCID-TEXT.AppImage")
    }

    fn folder(&self) -> PathBuf {
        self.data.join("lucid-text")
    }

    /// The running program is the installed one.
    pub fn is_running(&self) -> bool {
        let same = |a: &Path, b: &Path| Some(fs::canonicalize(a).ok()? == fs::canonicalize(b).ok()?);
        is_packaged() || app_image().is_some_and(|image| same(&image, &self.program()) == Some(true))
    }

    /// Also over an older one, even while it runs.
    pub fn install(&self, program: &Path, version: &str) -> io::Result<()> {
        let from = app_image().unwrap_or_else(|| program.to_owned());
        let target = self.program();
        fs::create_dir_all(self.folder())?;
        // Beside, then over the old one, which goes on running.
        let staged = target.with_extension("new");
        fs::copy(from, &staged)?;
        fs::set_permissions(&staged, fs::Permissions::from_mode(0o755))?;
        fs::rename(&staged, &target)?;
        self.register(version)
    }

    /// Desktops of Linux have the menu for that: nothing to add.
    pub fn add_to_desktop(&self) -> io::Result<()> {
        Ok(())
    }

    /// What a new version brings to the menu.
    pub fn refresh(&self, version: &str) -> io::Result<()> {
        let marked = fs::read_to_string(self.entry()).unwrap_or_default();
        if is_packaged() || marked.lines().any(|line| line == mark(version)) {
            return Ok(());
        }
        self.register(version)
    }

    /// Only Windows remembers the names of programs.
    pub fn forget_old_name(&self, _: &Path) -> io::Result<()> {
        Ok(())
    }

    fn entry(&self) -> PathBuf {
        self.data.join("applications/lucid-text.desktop")
    }

    /// Every file but the program.
    fn files(&self, version: &str) -> [(PathBuf, Vec<u8>); 2] {
        let program = quoted(&self.program().to_string_lossy());
        let entry = DESKTOP.replace("Exec=lucid-text", &format!("Exec={program}"));
        [
            (self.entry(), format!("{entry}{}\n", mark(version)).into()),
            (self.data.join("icons/hicolor/256x256/apps/lucid-text.png"), LOGO.into()),
        ]
    }

    fn register(&self, version: &str) -> io::Result<()> {
        for (path, bytes) in self.files(version) {
            if let Some(folder) = path.parent() {
                fs::create_dir_all(folder)?;
            }
            fs::write(path, bytes)?;
        }
        self.tell_desktop();
        Ok(())
    }

    /// The desktop reads the menu again. Without this program, it does at the next sign-in.
    fn tell_desktop(&self) {
        _ = command("update-desktop-database")
            .arg(self.data.join("applications"))
            .status();
    }

    /// Removes what [`Self::install`] wrote. The texts and the settings of the user stay.
    pub fn uninstall(&self) -> io::Result<()> {
        if is_packaged() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "sudo apt remove lucid-text",
            ));
        }
        for (path, _) in self.files("") {
            gone(fs::remove_file(path))?;
        }
        self.tell_desktop();
        gone(fs::remove_file(self.program()))?;
        // Not empty: something of the user's is in it.
        _ = fs::remove_dir(self.folder());
        Ok(())
    }
}

/// Makes Markdown and text files open with this program. There is no page to choose it: this does it.
pub fn choose_default_program() {
    let done = command("xdg-mime").arg("default").arg(ENTRY).args(KINDS).status();
    if !done.is_ok_and(|status| status.success()) {
        log::warn!("the desktop does not change what opens the files");
    }
}

/// Whether Markdown and text files open with this program already.
pub fn is_default_program() -> bool {
    KINDS.iter().all(|kind| {
        let answer = command("xdg-mime")
            .args(["query", "default", kind])
            .stdout(std::process::Stdio::piped())
            .output();
        answer.is_ok_and(|answer| String::from_utf8_lossy(&answer.stdout).trim() == ENTRY)
    })
}

fn gone(removed: io::Result<()>) -> io::Result<()> {
    match removed {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn mark(version: &str) -> String {
    format!("X-LucidText-Version={version}")
}

/// For the `Exec` line, which has its own rules on top of those of its file.
fn quoted(path: &str) -> String {
    let mut quoted = String::from('"');
    for character in path.chars() {
        match character {
            '"' | '`' | '$' => quoted.push_str("\\\\"),
            '\\' => quoted.push_str("\\\\\\"),
            '%' => quoted.push('%'),
            _ => {}
        }
        quoted.push(character);
    }
    quoted + "\""
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_and_removes_every_file() {
        let folder = tempfile::tempdir().unwrap();
        let installation = Installation {
            data: folder.path().join("a b"),
        };
        let program = folder.path().join("given");
        fs::write(&program, "program").unwrap();
        installation.install(&program, "1.2.3").unwrap();
        installation.install(&program, "1.2.4").unwrap();
        assert_eq!(fs::read(installation.program()).unwrap(), b"program");
        let mode = fs::metadata(installation.program()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
        let entry = fs::read_to_string(installation.entry()).unwrap();
        let line = format!("Exec=\"{}\" %F", installation.program().display());
        assert!(entry.lines().any(|found| found == line), "{entry}");
        assert!(entry.ends_with("X-LucidText-Version=1.2.4\n"));
        installation.uninstall().unwrap();
        installation.uninstall().unwrap();
        assert!(installation.files("").iter().all(|(path, _)| !path.exists()));
        assert!(!installation.folder().exists());
    }

    #[test]
    fn a_path_cannot_leave_its_quotes() {
        assert_eq!(quoted("/a b/100%"), "\"/a b/100%%\"");
        assert_eq!(quoted("/a\"$b"), "\"/a\\\\\"\\\\$b\"");
    }
}
