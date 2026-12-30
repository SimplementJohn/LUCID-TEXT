//! What the program remembers between two starts, as JSON in the folder of its settings.

use std::{
    collections::BTreeMap,
    env,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::DeserializeOwned};
use serde_json::{Map, Value, json};

use crate::{Encoding, LineEnding, Stamp};

/// Of the files. A file with a higher one is of a later version of the program.
const VERSION: u64 = 1;
const MAX_RECENT: usize = 15;

const SESSION: &str = "session.json";
/// The last good one, for when `SESSION` is damaged.
const PREVIOUS: &str = "session.previous.json";
/// One that could not be read. It may hold texts, so it is not written over.
const UNREADABLE: &str = "session.unreadable.json";
const PREFERENCES: &str = "preferences.json";
const RECENT: &str = "recent.json";
const LOCK: &str = "lock";
/// Locked as long as the program that has the tabs runs.
const OWNER: &str = "owner";
const DRAFTS: &str = "drafts";

/// The open tabs.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Session {
    pub tabs: Vec<SavedTab>,
    /// An index of `tabs`.
    pub active: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedTab {
    #[serde(with = "any_path")]
    pub path: Option<PathBuf>,
    /// Only when it is not saved in the file.
    pub text: Option<String>,
    pub encoding: Encoding,
    pub line_ending: LineEnding,
    pub stamp: Option<Stamp>,
    pub caret: usize,
    pub top_line: f32,
    pub preview: u8,
    pub language: Option<String>,
}

/// Where the preview is, seen from the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    #[default]
    Right,
    Below,
    Left,
    Above,
}

/// What a tab shows of its file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum View {
    #[default]
    Text,
    /// The text and its preview.
    Side,
    Preview,
}

/// How the files of one kind open. `None`: as the program does without being told.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Opening {
    pub view: Option<View>,
    pub side: Option<Side>,
    /// Pages as on paper, or in dark colours.
    pub light: Option<bool>,
}

/// How the texts with one extension open.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    pub wrap: Option<bool>,
    /// The name of a language for the colours.
    pub language: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    /// The tabs are not remembered.
    pub forget_tabs: bool,
    /// Changed texts are written without Ctrl+S.
    pub auto_save: bool,
    pub wrap: bool,
    pub text_size: f32,
    /// The typing effect.
    pub ink: bool,
    pub automatic_updates: bool,
    /// For the kinds that say nothing else.
    pub preview_side: Side,
    /// By the code of the kind.
    pub openings: BTreeMap<String, Opening>,
    /// By the extension, in small letters and without its dot.
    pub extensions: BTreeMap<String, Rule>,
    /// The code of the one that was chosen. `None`: the one of the system.
    pub language: Option<String>,
    /// The code of the one that was chosen. `None`: the first one.
    pub theme: Option<String>,
    /// The code of what shows through the bars. `None`: nothing.
    pub material: Option<String>,
    /// Left, top, width, height.
    pub window: Option<[i32; 4]>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            forget_tabs: true,
            auto_save: true,
            wrap: false,
            text_size: 14.,
            ink: true,
            automatic_updates: true,
            preview_side: Side::Right,
            openings: BTreeMap::new(),
            extensions: BTreeMap::new(),
            language: None,
            theme: None,
            material: None,
            window: None,
        }
    }
}

/// Several programs may use the same folder at once.
#[derive(Clone, Debug)]
pub struct Store {
    folder: PathBuf,
}

impl Store {
    /// `%APPDATA%\Lucid Text`, or `lucid-text` in the configuration folder of Linux.
    pub fn for_user() -> io::Result<Self> {
        let folder = |name: &str| env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute());
        let found = if cfg!(windows) {
            folder("APPDATA").map(|folder| folder.join("Lucid Text"))
        } else {
            folder("XDG_CONFIG_HOME")
                .or_else(|| Some(folder("HOME")?.join(".config")))
                .map(|folder| folder.join("lucid-text"))
        };
        found
            .map(Self::at)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no folder for the settings"))
    }

    pub fn at(folder: PathBuf) -> Self {
        Self { folder }
    }

    /// Of the texts that were never given a place.
    pub fn drafts(&self) -> PathBuf {
        self.folder.join(DRAFTS)
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The tabs belong to one program at a time: two would overwrite each other's. Holds them until the file is
    /// dropped, or the program ends in any way. `None`: another one has them.
    pub fn own(&self) -> Option<File> {
        _ = fs::create_dir_all(&self.folder);
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.folder.join(OWNER))
            .ok()?;
        for _ in 0..50 {
            match file.try_lock() {
                // Some drives have no locks.
                Ok(()) | Err(fs::TryLockError::Error(_)) => return Some(file),
                // The one before may be ending.
                Err(fs::TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(10)),
            }
        }
        None
    }

    /// `None` when nothing was kept, or nothing of it can be read.
    pub fn session(&self) -> Option<Session> {
        let _lock = self.lock();
        [SESSION, PREVIOUS].iter().find_map(|name| as_session(self.read(name)?))
    }

    pub fn save_session(&self, session: &Session) -> io::Result<()> {
        let bytes = with_version("session", session)?;
        fs::create_dir_all(&self.folder)?;
        let _lock = self.lock();
        let current = self.folder.join(SESSION);
        if current.exists() {
            let readable = self.read(SESSION).and_then(as_session).is_some();
            // When this fails, only the older copy is missing.
            _ = fs::rename(&current, self.folder.join(if readable { PREVIOUS } else { UNREADABLE }));
        }
        self.replace(SESSION, &bytes)
    }

    /// Deletes every copy, also what a crash may have left.
    pub fn clear_session(&self) -> io::Result<()> {
        self.clear("session.")
    }

    fn clear(&self, start: &str) -> io::Result<()> {
        let _lock = self.lock();
        let entries = match fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        };
        let mut result = Ok(());
        for entry in entries {
            let entry = entry?;
            if entry.file_name().to_string_lossy().starts_with(start) {
                result = result.and(patiently(|| fs::remove_file(entry.path())));
            }
        }
        result
    }

    pub fn preferences(&self) -> Preferences {
        let _lock = self.lock();
        let given = self.read(PREFERENCES).and_then(|mut file| file.remove("preferences"));
        let is_told = given.as_ref().is_some_and(|given| given["forget_tabs"].is_boolean());
        let old = |name: &str| given.as_ref().is_some_and(|given| given[name] == true);
        // Until 0.15 there was one choice for all documents, and one for diagrams.
        let (light_pages, light_diagrams) = (old("light_pages"), old("light_diagrams"));
        let mut preferences: Preferences = given.map(lenient).unwrap_or_default();
        for (is_light, kind) in [(light_pages, "pdf"), (light_pages, "docx"), (light_diagrams, "drawio")] {
            if is_light {
                preferences.openings.entry(kind.to_owned()).or_default().light = Some(true);
            }
        }
        // The file is lost or damaged, but tabs were kept: a default must not erase them.
        if !is_told && [SESSION, PREVIOUS].iter().any(|name| self.folder.join(name).exists()) {
            preferences.forget_tabs = false;
        }
        preferences.text_size = preferences.text_size.clamp(6., 100.);
        preferences
    }

    pub fn save_preferences(&self, preferences: &Preferences) -> io::Result<()> {
        let bytes = with_version("preferences", preferences)?;
        fs::create_dir_all(&self.folder)?;
        let _lock = self.lock();
        self.replace(PREFERENCES, &bytes)
    }

    /// The files opened last, newest first.
    pub fn recent(&self) -> Vec<PathBuf> {
        let _lock = self.lock();
        self.read_recent()
    }

    pub fn add_recent(&self, path: &Path) -> io::Result<()> {
        self.add_all_recent(&[path.to_owned()])
    }

    /// The last one becomes the newest. One write for all of them.
    pub fn add_all_recent(&self, paths: &[PathBuf]) -> io::Result<()> {
        fs::create_dir_all(&self.folder)?;
        let _lock = self.lock();
        let mut recent = self.read_recent();
        for path in paths {
            let path = std::path::absolute(path)?;
            recent.retain(|other| !is_same(other, &path));
            recent.insert(0, path);
        }
        // A draft that has another name now, or a place of its own.
        let drafts = self.drafts();
        recent.retain(|path| !path.starts_with(&drafts) || path.exists());
        recent.truncate(MAX_RECENT);
        let recent: Vec<RecentFile> = recent.into_iter().map(|path| RecentFile { path: Some(path) }).collect();
        self.replace(RECENT, &with_version("files", &recent)?)
    }

    pub fn clear_recent(&self) -> io::Result<()> {
        self.clear("recent.")
    }

    fn read_recent(&self) -> Vec<PathBuf> {
        let files = self.read(RECENT).and_then(|mut file| file.remove("files"));
        let Some(Value::Array(files)) = files else {
            return Vec::new();
        };
        let files = files.into_iter().filter_map(|file| lenient::<RecentFile>(file).path);
        files.take(MAX_RECENT).collect()
    }

    /// `None` for a file that is missing, damaged, or of a later version.
    fn read(&self, name: &str) -> Option<Map<String, Value>> {
        let bytes = match fs::read(self.folder.join(name)) {
            Ok(bytes) => bytes,
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    log::warn!("{name} cannot be read: {error}");
                }
                return None;
            }
        };
        // Without the error: it can quote the file.
        let Ok(Value::Object(file)) = serde_json::from_slice(&bytes) else {
            log::warn!("{name} is damaged");
            return None;
        };
        let version = file.get("version").and_then(Value::as_u64);
        if version.is_none_or(|version| version > VERSION) {
            log::warn!("{name} is of another version");
            return None;
        }
        Some(file)
    }

    /// The new file takes the name once complete: a crash leaves the old one or the new one.
    fn replace(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let mut file = tempfile::Builder::new()
            // So that `clear_session` finds it.
            .prefix(&format!("{name}."))
            .suffix(".tmp")
            .tempfile_in(&self.folder)?;
        file.write_all(bytes)?;
        file.as_file().sync_all()?;
        let file = file.into_temp_path();
        patiently(|| fs::rename(&file, self.folder.join(name)))
    }

    /// One program at a time. Without a lock after a moment, or on a drive that has none, the work goes on: each file
    /// is still replaced as a whole.
    fn lock(&self) -> Option<File> {
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.folder.join(LOCK))
            .ok()?;
        for _ in 0..200 {
            match file.try_lock() {
                Ok(()) => return Some(file),
                Err(fs::TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(10)),
                Err(fs::TryLockError::Error(_)) => break,
            }
        }
        log::warn!("the settings are locked by another program");
        None
    }
}

/// Virus scanners and indexers hold a new file for a moment.
fn patiently(work: impl Fn() -> io::Result<()>) -> io::Result<()> {
    for _ in 0..10 {
        match work() {
            Err(error) if cfg!(windows) && error.kind() == io::ErrorKind::PermissionDenied => {
                thread::sleep(Duration::from_millis(20));
            }
            result => return result,
        }
    }
    work()
}

fn with_version(name: &str, content: &impl Serialize) -> io::Result<Vec<u8>> {
    Ok(serde_json::to_vec(&json!({ "version": VERSION, name: content }))?)
}

fn as_session(mut file: Map<String, Value>) -> Option<Session> {
    let Value::Object(mut session) = file.remove("session")? else {
        return None;
    };
    let Value::Array(tabs) = session.remove("tabs")? else {
        return None;
    };
    // One damaged tab does not take the others with it.
    let tabs: Vec<SavedTab> = tabs.into_iter().map(lenient).collect();
    let active = session.get("active").and_then(Value::as_u64).unwrap_or(0) as usize;
    Some(Session {
        active: active.min(tabs.len().saturating_sub(1)),
        tabs,
    })
}

/// A field that does not fit has the value of the default.
fn lenient<T: Serialize + DeserializeOwned + Default>(given: Value) -> T {
    if let Ok(whole) = T::deserialize(&given) {
        return whole;
    }
    let (Value::Object(given), Ok(Value::Object(mut whole))) = (given, serde_json::to_value(T::default())) else {
        return T::default();
    };
    for (name, value) in given {
        // Alone, so that a large text is not copied for each of its neighbours.
        let alone = Value::Object(Map::from_iter([(name, value)]));
        if T::deserialize(&alone).is_ok()
            && let Value::Object(alone) = alone
        {
            whole.extend(alone);
        }
    }
    T::deserialize(Value::Object(whole)).unwrap_or_default()
}

#[derive(Default, Serialize, Deserialize)]
struct RecentFile {
    #[serde(with = "any_path")]
    path: Option<PathBuf>,
}

fn is_same(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        let folded = |path: &Path| path.to_string_lossy().replace('/', "\\").to_lowercase();
        folded(a) == folded(b)
    } else {
        a == b
    }
}

/// A path that is no valid Unicode is a list of numbers: it must not keep the whole session from being written.
mod any_path {
    use super::*;

    #[derive(Serialize, Deserialize)]
    #[serde(untagged)]
    enum Written {
        Text(String),
        Units(Vec<u16>),
    }

    pub fn serialize<S: Serializer>(path: &Option<PathBuf>, serializer: S) -> Result<S::Ok, S::Error> {
        path.as_ref()
            .map(|path| match path.to_str() {
                Some(text) => Written::Text(text.to_owned()),
                None => Written::Units(units(path)),
            })
            .serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<PathBuf>, D::Error> {
        let written = Option::<Written>::deserialize(deserializer)?;
        Ok(written.and_then(|written| match written {
            Written::Text(text) => Some(text.into()),
            Written::Units(units) => from_units(&units),
        }))
    }

    #[cfg(windows)]
    fn units(path: &Path) -> Vec<u16> {
        std::os::windows::ffi::OsStrExt::encode_wide(path.as_os_str()).collect()
    }

    #[cfg(windows)]
    fn from_units(units: &[u16]) -> Option<PathBuf> {
        let path: std::ffi::OsString = std::os::windows::ffi::OsStringExt::from_wide(units);
        Some(path.into())
    }

    #[cfg(unix)]
    fn units(path: &Path) -> Vec<u16> {
        let bytes = std::os::unix::ffi::OsStrExt::as_bytes(path.as_os_str());
        bytes.iter().map(|byte| u16::from(*byte)).collect()
    }

    #[cfg(unix)]
    fn from_units(units: &[u16]) -> Option<PathBuf> {
        let bytes: Result<Vec<u8>, _> = units.iter().map(|unit| u8::try_from(*unit)).collect();
        let path: std::ffi::OsString = std::os::unix::ffi::OsStringExt::from_vec(bytes.ok()?);
        Some(path.into())
    }
}
