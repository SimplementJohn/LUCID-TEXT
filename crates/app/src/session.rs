//! What comes back at the next start, unless the user wants nothing kept.

use std::{
    io,
    path::PathBuf,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use buffer::Rope;
use files::{SavedTab, Session, Store};
use gpui_kit::*;
use ui_kit::tr;

use crate::{document::View, workspace::Workspace};

/// After the last change.
const PAUSE: Duration = Duration::from_millis(900);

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

    fn write(&self, turn: u64, write: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
        let mut written = self.written.lock().unwrap_or_else(PoisonError::into_inner);
        if turn <= *written {
            return Ok(());
        }
        write()?;
        *written = turn;
        Ok(())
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
        self.session_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            _ = this.update(cx, |this, cx| {
                if this.preferences.forget_tabs {
                    return;
                }
                let Some(store) = this.store.clone() else { return };
                let (kept, active) = this.kept(cx);
                let (writer, turn) = (this.writer.clone(), this.writer.ask());
                cx.background_executor()
                    .spawn(async move {
                        let session = session(kept, active);
                        if let Err(error) = writer.write(turn, || store.save_session(&session)) {
                            log::error!("the session is not saved: {error}");
                        }
                    })
                    .detach();
            });
        }));
    }

    /// Before the window closes.
    pub fn keep_session_now(&mut self, cx: &mut Context<Self>) -> io::Result<()> {
        self.session_timer = None;
        let Some(store) = self.store.clone() else { return Ok(()) };
        // The old session is still the right one.
        if self.is_restoring {
            return Ok(());
        }
        let (kept, active) = self.kept(cx);
        let session = session(kept, active);
        self.writer.write(self.writer.ask(), || store.save_session(&session))
    }

    pub fn set_forget(&mut self, forget: bool, cx: &mut Context<Self>) {
        self.preferences.forget_tabs = forget;
        self.save_preferences(cx);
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
            let cleared = self.writer.write(self.writer.ask(), || {
                store.clear_session()?;
                store.clear_recent()
            });
            if let Err(error) = cleared {
                log::error!("the session is not cleared: {error}");
                let text = tr(
                    "La mémoire des onglets n'est pas effacée",
                    "The kept tabs are not erased",
                );
                return self.say(format!("{text} : {error}"), false, cx);
            }
        }
        self.say(
            tr(
                "Rien ne sera gardé à la fermeture",
                "Nothing will be kept when you close",
            ),
            true,
            cx,
        );
    }

    /// The tabs of the last time, then the files of the command line.
    pub fn restore(&mut self, files: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let store = self.store.clone().filter(|_| !self.preferences.forget_tabs);
        let Some(store) = store else {
            self.first_tab(files, window, cx);
            return;
        };
        self.is_restoring = true;
        cx.spawn_in(window, async move |this, cx| {
            let work = cx.background_executor().spawn(async move { read(&store) });
            let (tabs, active, missing) = work.await;
            _ = this.update_in(cx, |this, window, cx| {
                let mut ids = Vec::new();
                for (tab, loaded) in tabs {
                    this.restore_tab(tab, loaded, window, cx);
                    ids.push(this.active);
                }
                if let Some(id) = active.and_then(|index| ids.get(index)) {
                    this.select(*id, window, cx);
                }
                this.is_restoring = false;
                this.first_tab(files, window, cx);
                if missing > 0 {
                    let text = tr("Fichiers introuvables", "Files that are gone");
                    this.say(format!("{text} : {missing}"), false, cx);
                }
            });
        })
        .detach();
    }

    fn first_tab(&mut self, files: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        if self.documents.is_empty() {
            self.add_text(None, Rope::new(), window, cx);
        }
        if !files.is_empty() {
            self.open_files(files, window, cx);
        }
    }

    pub fn save_preferences(&self, cx: &mut Context<Self>) {
        let Some(store) = self.store.clone() else { return };
        let preferences = self.preferences.clone();
        // Small, and in order.
        if let Err(error) = store.save_preferences(&preferences) {
            log::warn!("the preferences are not saved: {error}");
        }
        cx.notify();
    }

    pub fn remember_window(&mut self, window: &Window, cx: &mut Context<Self>) {
        let (bounds, maximized) = match window.window_bounds() {
            WindowBounds::Windowed(bounds) => (bounds, false),
            WindowBounds::Maximized(bounds) | WindowBounds::Fullscreen(bounds) => (bounds, true),
        };
        let whole = |length: Pixels| length.as_f32().round() as i32;
        let place = [
            whole(bounds.origin.x),
            whole(bounds.origin.y),
            whole(bounds.size.width),
            whole(bounds.size.height),
        ];
        let before = (self.preferences.window, self.preferences.maximized);
        if before == (Some(place), maximized) {
            return;
        }
        (self.preferences.window, self.preferences.maximized) = (Some(place), maximized);
        self.window_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            _ = this.update(cx, |this, cx| this.save_preferences(cx));
        }));
    }
}

type Read = (Vec<(SavedTab, Option<files::Loaded>)>, Option<usize>, usize);

/// Reads the files again, and leaves out those that are gone.
fn read(store: &Store) -> Read {
    let Some(session) = store.session() else {
        return (Vec::new(), None, 0);
    };
    let (mut tabs, mut active, mut missing) = (Vec::new(), None, 0);
    for (index, tab) in session.tabs.into_iter().enumerate() {
        let loaded = match (&tab.text, &tab.path) {
            (None, Some(path)) => match files::load(path) {
                Ok(loaded) => Some(loaded),
                Err(_) => {
                    missing += 1;
                    continue;
                }
            },
            _ => None,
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
