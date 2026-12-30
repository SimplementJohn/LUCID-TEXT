//! What comes back at the next start, unless the user wants nothing kept.

use std::{
    io,
    path::PathBuf,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use buffer::Rope;
use files::{SavedTab, Session, Store};
use gpui_kit::*;
use ui_kit::tr;

use crate::{
    document::View,
    early::{self, Early, TOGETHER},
    workspace::Workspace,
};

/// After the last change.
const PAUSE: Duration = Duration::from_millis(900);
const LONGEST_PAUSE: Duration = Duration::from_secs(15);

/// Puts writes in order: an older one that comes late is dropped.
#[derive(Default)]
pub struct Writer {
    asked: AtomicU64,
    written: Mutex<u64>,
}

impl Writer {
    fn ask(&self) -> u64 {
        self.asked.fetch_add(1, Ordering::Relaxed) + 1
    }

    pub fn write(&self, turn: u64, write: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
        let mut written = self.written.lock().unwrap_or_else(PoisonError::into_inner);
        if turn <= *written {
            return Ok(());
        }
        write()?;
        *written = turn;
        Ok(())
    }

    /// Adds to what is there, unless it was replaced since.
    pub fn add(&self, turn: u64, write: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
        let written = self.written.lock().unwrap_or_else(PoisonError::into_inner);
        if turn <= *written { Ok(()) } else { write() }
    }

    /// For a write in the background.
    pub fn turn(self: &Arc<Self>) -> (Arc<Self>, u64) {
        (self.clone(), self.ask())
    }
}

/// What goes to the disk in the background.
#[derive(Default)]
pub struct Writers {
    pub session: Arc<Writer>,
    pub recent: Arc<Writer>,
    pub preferences: Arc<Writer>,
    /// One more owner for each text that is being saved.
    saves: Arc<()>,
}

impl Writers {
    /// Nothing of the tabs and of the names of files stays, also when one of the two fails.
    fn clear(&self, store: &Store) -> io::Result<()> {
        let session = self.session.write(self.session.ask(), || store.clear_session());
        let recent = self.recent.write(self.recent.ask(), || store.clear_recent());
        session.and(recent)
    }

    /// Under way until the result is dropped.
    pub fn save(&self) -> Arc<()> {
        self.saves.clone()
    }

    pub fn is_saving(&self) -> bool {
        Arc::strong_count(&self.saves) > 1
    }

    /// Only when the program ends: it stops the window.
    pub fn wait_for_saves(&self, patience: Duration) {
        let start = Instant::now();
        while self.is_saving() && start.elapsed() < patience {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// A tab, and its text while it is not saved. Making one string of it is left to the background.
type Kept = Vec<(SavedTab, Option<Rope>)>;

fn session(kept: Kept, active: usize) -> Session {
    let tabs = kept.into_iter().map(|(tab, text)| SavedTab {
        text: text.map(|text| text.to_string()),
        ..tab
    });
    Session {
        tabs: tabs.collect(),
        active,
    }
}

impl Workspace {
    fn kept(&self, cx: &App) -> (Kept, usize) {
        let documents: Vec<_> = self
            .documents
            .iter()
            .filter(|document| !document.is_blank(cx))
            .collect();
        let active = documents.iter().position(|document| document.id == self.active);
        let kept = documents.iter().map(|document| {
            let editor = document.editor().map(|editor| editor.read(cx));
            let text = editor
                .filter(|editor| editor.is_modified() || document.path.is_none())
                .map(|editor| editor.text());
            let tab = SavedTab {
                path: document.path.clone(),
                text: None,
                encoding: document.encoding,
                line_ending: document.line_ending,
                stamp: document.stamp.clone(),
                caret: editor.map_or(0, |editor| editor.caret_offset()),
                top_line: editor.map_or(0., |editor| editor.top_line()),
                preview: match document.view {
                    View::Text => 0,
                    View::Side => 1,
                    View::Preview => 2,
                },
                language: editor.map(|editor| editor.language().name().to_owned()),
            };
            (tab, text)
        });
        (kept.collect(), active.unwrap_or_default())
    }

    /// Writes the tabs down a moment later.
    pub fn session_changed(&mut self, cx: &mut Context<Self>) {
        if self.preferences.forget_tabs || self.is_restoring || self.store.is_none() {
            return;
        }
        self.session_is_old = true;
        // Not later with each key: who writes without a pause must not lose it all in a crash.
        if self.session_timer.is_some() {
            return;
        }
        self.session_timer = Some(cx.spawn(async move |this, cx| {
            let mut pause = PAUSE;
            loop {
                cx.background_executor().timer(pause).await;
                match this.update(cx, |this, cx| this.write_session(cx)) {
                    Ok(Some(written)) => {
                        // Large texts that were never saved: the disk does not work without a pause.
                        let start = Instant::now();
                        written.await;
                        pause = (start.elapsed() * 10).clamp(PAUSE, LONGEST_PAUSE);
                    }
                    _ => return,
                }
            }
        }));
    }

    /// `None` when all is written.
    fn write_session(&mut self, cx: &mut Context<Self>) -> Option<Task<()>> {
        let store = self
            .store
            .clone()
            .filter(|_| self.session_is_old && !self.preferences.forget_tabs);
        let Some(store) = store else {
            self.session_timer = None;
            return None;
        };
        self.session_is_old = false;
        let (kept, active) = self.kept(cx);
        let (writer, turn) = self.writers.session.turn();
        Some(cx.background_executor().spawn(async move {
            let session = session(kept, active);
            if let Err(error) = writer.write(turn, || store.save_session(&session)) {
                log::error!("the session is not saved: {error}");
            }
        }))
    }

    /// Before the window closes.
    pub fn keep_session_now(&mut self, cx: &mut Context<Self>) -> io::Result<()> {
        self.session_timer = None;
        let Some(store) = self.store.clone() else { return Ok(()) };
        let (kept, active) = self.kept(cx);
        let mut session = session(kept, active);
        if self.is_restoring {
            // The tabs of the last time are not back yet: they stay, and what was written meanwhile goes after them.
            if session.tabs.is_empty() {
                return Ok(());
            }
            // Read once: closing the window and ending the program both come here.
            let old = self
                .not_restored
                .get_or_insert_with(|| store.session().unwrap_or_default());
            let mut old = old.clone();
            session.active += old.tabs.len();
            old.tabs.append(&mut session.tabs);
            session.tabs = old.tabs;
        }
        let writer = &self.writers.session;
        writer.write(writer.ask(), || store.save_session(&session))
    }

    pub fn set_forget(&mut self, forget: bool, cx: &mut Context<Self>) {
        self.preferences.forget_tabs = forget;
        self.save_preferences_now();
        if !forget {
            self.say(
                tr(
                    "Les onglets reviendront au prochain lancement",
                    "The tabs will be back at the next start",
                ),
                true,
                cx,
            );
            return self.session_changed(cx);
        }
        self.session_timer = None;
        if let Some(store) = self.store.clone() {
            self.recent.clear();
            self.list_drafts(cx);
            if let Err(error) = self.writers.clear(&store) {
                log::error!("the session is not cleared: {error}");
                let text = tr(
                    "La mémoire des onglets n'est pas effacée",
                    "The kept tabs are not erased",
                );
                return self.say(format!("{text} : {error}"), false, cx);
            }
        }
        self.say(
            if self.preferences.auto_save {
                tr(
                    "Les onglets ne reviendront pas. Vos textes restent dans Fichier > Récents",
                    "The tabs will not come back. Your texts stay in File > Open Recent",
                )
            } else {
                tr(
                    "Rien ne sera gardé à la fermeture",
                    "Nothing will be kept when you close",
                )
            },
            true,
            cx,
        );
    }

    /// The tabs of the last time, then the files of the command line.
    pub fn restore(&mut self, files: Vec<PathBuf>, early: Early, window: &mut Window, cx: &mut Context<Self>) {
        let store = self.store.clone().filter(|_| !self.preferences.forget_tabs);
        if store.is_none() {
            // What a crash may have left.
            if let Some(store) = self.store.clone() {
                let (session, recent) = (self.writers.session.turn(), self.writers.recent.turn());
                cx.background_executor()
                    .spawn(async move {
                        let session = session.0.write(session.1, || store.clear_session());
                        let recent = recent.0.write(recent.1, || store.clear_recent());
                        if let Err(error) = session.and(recent) {
                            log::error!("the session is not cleared: {error}");
                        }
                    })
                    .detach();
            }
        }
        self.is_restoring = store.is_some();
        if let Some(read) = early.ready() {
            return self.put_back(read, files, window, cx);
        }
        if store.is_none() {
            // Nothing comes back: there is something to write in at once.
            self.add_text(None, Rope::new(), window, cx);
            if files.is_empty() {
                return;
            }
        }
        cx.spawn_in(window, async move |this, cx| {
            let read = cx.background_executor().spawn(async move { early.wait() }).await;
            _ = this.update_in(cx, |this, window, cx| this.put_back(read, files, window, cx));
        })
        .detach();
    }

    /// `files`: all of the command line. The first ones are in `read`.
    fn put_back(&mut self, read: early::Read, mut files: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let (tabs, active, missing) = read.tabs;
        if self.is_restoring {
            let mut ids = Vec::new();
            self.together(window, cx, |this, window, cx| {
                for (tab, loaded) in tabs {
                    this.restore_tab(tab, loaded, window, cx);
                    ids.push(this.active);
                }
                if let Some(id) = active.and_then(|index| ids.get(index)) {
                    this.select(*id, window, cx);
                }
            });
            self.is_restoring = false;
        }
        if self.documents.is_empty() {
            self.add_text(None, Rope::new(), window, cx);
        }
        if !files.is_empty() {
            let rest = files.split_off(files.len().min(TOGETHER));
            self.add_files(files, read.files, window, cx);
            if !rest.is_empty() {
                self.open_files(rest, window, cx);
            }
        }
        self.session_changed(cx);
        self.saves_soon(cx);
        if missing > 0 {
            let text = tr("Fichiers introuvables", "Files that are gone");
            self.say(format!("{text} : {missing}"), false, cx);
        }
    }

    /// A moment later: the wheel changes the size of the text many times in a row.
    pub fn save_preferences(&mut self, cx: &mut Context<Self>) {
        self.preferences_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            let written = this.update(cx, |this, cx| {
                let store = this.store.clone()?;
                let preferences = this.preferences.clone();
                let (writer, turn) = this.writers.preferences.turn();
                Some(cx.background_executor().spawn(async move {
                    if let Err(error) = writer.write(turn, || store.save_preferences(&preferences)) {
                        log::warn!("the preferences are not saved: {error}");
                    }
                }))
            });
            if let Ok(Some(written)) = written {
                written.await;
            }
        }));
        cx.notify();
    }

    pub fn save_preferences_now(&mut self) {
        self.preferences_timer = None;
        let Some(store) = self.store.clone() else { return };
        let writer = &self.writers.preferences;
        if let Err(error) = writer.write(writer.ask(), || store.save_preferences(&self.preferences)) {
            log::warn!("the preferences are not saved: {error}");
        }
    }

    pub fn remember_window(&mut self, window: &Window, cx: &mut Context<Self>) {
        // Of a window over the whole screen, this is the place it would go back to.
        let (WindowBounds::Windowed(bounds) | WindowBounds::Maximized(bounds) | WindowBounds::Fullscreen(bounds)) =
            window.window_bounds();
        let whole = |length: Pixels| length.as_f32().round() as i32;
        let place = [
            whole(bounds.origin.x),
            whole(bounds.origin.y),
            whole(bounds.size.width),
            whole(bounds.size.height),
        ];
        if self.preferences.window == Some(place) {
            return;
        }
        self.preferences.window = Some(place);
        self.save_preferences(cx);
    }
}

pub type Read = (Vec<(SavedTab, Option<files::Loaded>)>, Option<usize>, usize);

/// Reads the files again, and leaves out those that are gone.
pub fn read(store: &Store) -> Read {
    let Some(session) = store.session() else {
        return (Vec::new(), None, 0);
    };
    let is_read = |tab: &SavedTab| tab.text.is_none() && tab.path.is_some();
    let paths: Vec<PathBuf> = session
        .tabs
        .iter()
        .filter(|tab| is_read(tab))
        .filter_map(|tab| tab.path.clone())
        .collect();
    let mut texts = files::load_all(&paths).into_iter();
    let (mut tabs, mut active, mut missing) = (Vec::new(), None, 0);
    for (index, tab) in session.tabs.into_iter().enumerate() {
        let loaded = if is_read(&tab) {
            let Some(Ok(loaded)) = texts.next() else {
                missing += 1;
                continue;
            };
            Some(loaded)
        } else {
            None
        };
        if index == session.active {
            active = Some(tabs.len());
        }
        tabs.push((tab, loaded));
    }
    (tabs, active, missing)
}

#[cfg(test)]
mod tests {
    // Not everything: GPUI has a `test` macro of its own.
    use super::{SavedTab, Session, Store, Writer, read};

    #[test]
    fn a_late_write_does_not_undo_a_newer_one() {
        let writer = Writer::default();
        let (old, new) = (writer.ask(), writer.ask());
        let mut wrote = Vec::new();
        let mut write = |turn, what| {
            let done = writer.write(turn, || {
                wrote.push(what);
                Ok(())
            });
            done.unwrap();
        };
        write(new, "new");
        write(old, "old");
        assert_eq!(wrote, ["new"]);
    }

    #[test]
    fn files_that_are_gone_are_left_out_but_unsaved_texts_stay() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::at(folder.path().join("store"));
        let there = folder.path().join("there.md");
        std::fs::write(&there, "x").unwrap();
        let tab = |path: Option<std::path::PathBuf>, text: Option<&str>| SavedTab {
            path,
            text: text.map(Into::into),
            encoding: files::Encoding::Utf8,
            line_ending: files::LineEnding::Lf,
            stamp: None,
            caret: 0,
            top_line: 0.,
            preview: 0,
            language: None,
        };
        let gone = folder.path().join("gone.md");
        let tabs = vec![
            tab(Some(gone.clone()), None),
            tab(Some(gone), Some("kept")),
            tab(Some(there), None),
        ];
        store.save_session(&Session { tabs, active: 2 }).unwrap();
        let (tabs, active, missing) = read(&store);
        assert_eq!((tabs.len(), active, missing), (2, Some(1), 1));
        assert_eq!(tabs[0].0.text.as_deref(), Some("kept"));
        assert!(tabs[1].1.is_some());
    }
}
