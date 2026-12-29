//! Files that are saved without being asked. It never opens a question: somebody may be typing.
//! What only the user can decide waits for Ctrl+S, or for the tab to be closed.

use std::{
    collections::HashMap,
    path::Path,
    sync::mpsc,
    time::{Duration, Instant},
};

use files::{SaveError, Stamp};
use gpui_kit::*;
use ui_kit::tr;

use crate::{document::Document, workspace::Workspace};

/// Without a key: then the text is written.
const PAUSE: Duration = Duration::from_secs(1);
/// Who types without a pause is saved after so many of them.
const PAUSES: usize = 10;
/// A large file on a slow drive is not written all the time.
const LONGEST_REST: Duration = Duration::from_secs(60);
/// A drive that was away may be back.
const AGAIN: Duration = Duration::from_secs(20);

/// What the background tells after a save.
struct Done {
    version: u64,
    format: (files::Encoding, files::LineEnding),
    saved: Result<Stamp, SaveError>,
}

impl Document {
    /// It has a file, and this version was not refused already.
    pub fn can_save_itself(&self, cx: &App) -> bool {
        let Some(editor) = self.editor().filter(|_| self.path.is_some()) else {
            return false;
        };
        let editor = editor.read(cx);
        editor.is_modified() && self.refused != Some(editor.version())
    }

    /// The work of one save, for another thread.
    fn save_itself(&self, cx: &App) -> Option<impl FnOnce() -> Done + Send + 'static> {
        let editor = self.editor()?.read(cx);
        let (text, version) = (editor.text(), editor.version());
        let format = (self.encoding, self.line_ending);
        let (path, expected) = (self.path.clone()?, self.stamp.clone());
        Some(move || Done {
            version,
            format,
            saved: write(&path, &text, format, expected.as_ref()),
        })
    }
}

fn write(
    path: &Path,
    text: &buffer::Rope,
    (encoding, line_ending): (files::Encoding, files::LineEnding),
    expected: Option<&Stamp>,
) -> Result<Stamp, SaveError> {
    // It was not there when the tab was opened: somebody else made it.
    if expected.is_none() && path.exists() {
        return Err(SaveError::Changed);
    }
    files::save(path, text, encoding, line_ending, expected)
}

impl Workspace {
    pub fn set_auto_save(&mut self, on: bool, cx: &mut Context<Self>) {
        self.preferences.auto_save = on;
        self.save_preferences_now();
        let text = if on {
            tr("Enregistrement automatique activé", "Automatic saving is on")
        } else {
            tr("Enregistrement automatique désactivé", "Automatic saving is off")
        };
        self.say(text, true, cx);
        self.saves_soon(cx);
    }

    /// After a change. One task waits for a pause, saves, and ends when nothing is left.
    pub fn saves_soon(&mut self, cx: &mut Context<Self>) {
        self.changes += 1;
        if !self.preferences.auto_save || self.is_demo || self.auto_timer.is_some() || !self.has_to_save(cx) {
            return;
        }
        self.auto_timer = Some(cx.spawn(async move |this, cx| {
            loop {
                let mut before = None;
                for _ in 0..PAUSES {
                    let Ok(changes) = this.read_with(cx, |this, _| this.changes) else {
                        return;
                    };
                    if before.replace(changes) == Some(changes) {
                        break;
                    }
                    cx.background_executor().timer(PAUSE).await;
                }
                let start = Instant::now();
                if this.update(cx, |this, cx| this.save_quietly(cx)).is_err() {
                    return;
                }
                while this.read_with(cx, |this, _| this.writers.is_saving()).unwrap_or(false) {
                    cx.background_executor().timer(Duration::from_millis(50)).await;
                }
                let rest = (start.elapsed() * 5).min(LONGEST_REST);
                cx.background_executor().timer(rest).await;
                let goes_on = this.update(cx, |this, cx| {
                    let goes_on = this.preferences.auto_save && this.has_to_save(cx);
                    if !goes_on {
                        this.auto_timer = None;
                    }
                    goes_on
                });
                if !goes_on.unwrap_or(false) {
                    return;
                }
            }
        }));
    }

    fn has_to_save(&self, cx: &App) -> bool {
        self.documents.iter().any(|document| document.can_save_itself(cx))
    }

    /// Now, in the background: every changed text that has a file.
    pub fn save_quietly(&mut self, cx: &mut Context<Self>) {
        if !self.preferences.auto_save || self.is_demo {
            return;
        }
        let mut works = Vec::new();
        for document in &mut self.documents {
            if document.is_saving || !document.can_save_itself(cx) {
                continue;
            }
            if let Some(work) = document.save_itself(cx) {
                document.is_saving = true;
                works.push((document.id, work));
            }
        }
        for (id, work) in works {
            let under_way = self.writers.save();
            cx.spawn(async move |this, cx| {
                let done = cx.background_executor().spawn(async move {
                    let _under_way = under_way;
                    work()
                });
                let done = done.await;
                _ = this.update(cx, |this, cx| this.saved_itself(id, done, cx));
            })
            .detach();
        }
    }

    fn saved_itself(&mut self, id: u64, done: Done, cx: &mut Context<Self>) {
        let Some(document) = self.document_mut(id) else { return };
        document.is_saving = false;
        match done.saved {
            Ok(stamp) => {
                document.stamp = Some(stamp);
                let is_other_format = (document.encoding, document.line_ending) != done.format;
                if let Some(editor) = document.editor().cloned() {
                    editor.update(cx, |editor, cx| {
                        editor.mark_saved(done.version, cx);
                        if is_other_format {
                            editor.mark_modified(cx);
                        }
                    });
                }
                self.show_tabs(cx);
                self.session_changed(cx);
            }
            Err(error) => {
                document.refused = Some(done.version);
                let name = document.title(cx);
                let why = match error {
                    SaveError::Changed => tr(
                        "un autre programme a changé ce fichier. Ctrl+S pour choisir",
                        "another program changed this file. Ctrl+S to choose",
                    ),
                    SaveError::Unencodable { .. } => tr(
                        "un caractère n'existe pas dans son encodage. Ctrl+S pour choisir",
                        "a character does not exist in its encoding. Ctrl+S to choose",
                    ),
                    SaveError::Io(_) => {
                        self.try_again(id, done.version, cx);
                        tr(
                            "le fichier ne peut pas être écrit. Ctrl+S pour choisir",
                            "the file cannot be written. Ctrl+S to choose",
                        )
                    }
                };
                let text = tr("Pas enregistré", "Not saved");
                self.say(format!("{text}, {name} : {why}"), false, cx);
            }
        }
    }

    fn try_again(&mut self, id: u64, version: u64, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(AGAIN).await;
            _ = this.update(cx, |this, cx| {
                if let Some(document) = this.document_mut(id)
                    && document.refused == Some(version)
                {
                    document.refused = None;
                    this.saves_soon(cx);
                }
            });
        })
        .detach();
    }

    /// The system shuts down: nothing can be asked, and the window waits. Whether something was written.
    pub fn save_before_the_end(&mut self, patience: Duration, cx: &mut Context<Self>) -> bool {
        if !self.preferences.auto_save || self.is_demo {
            return false;
        }
        let (sender, done) = mpsc::channel();
        let start = Instant::now();
        let mut left = 0;
        for document in &self.documents {
            // One under way ends by itself. A refused one is tried again: it only fails once more.
            if document.is_saving || document.path.is_none() || !document.is_modified(cx) {
                continue;
            }
            if let Some(work) = document.save_itself(cx) {
                let (id, sender, under_way) = (document.id, sender.clone(), self.writers.save());
                left += 1;
                std::thread::spawn(move || {
                    let _under_way = under_way;
                    _ = sender.send((id, work()));
                });
            }
        }
        let mut written = HashMap::new();
        while left > 0
            && let Ok((id, done)) = done.recv_timeout(patience.saturating_sub(start.elapsed()))
        {
            left -= 1;
            if let Ok(stamp) = done.saved {
                written.insert(id, (stamp, done.version));
            }
        }
        let any = !written.is_empty();
        for document in &mut self.documents {
            let Some((stamp, version)) = written.remove(&document.id) else {
                continue;
            };
            document.stamp = Some(stamp);
            if let Some(editor) = document.editor().cloned() {
                editor.update(cx, |editor, cx| editor.mark_saved(version, cx));
            }
        }
        any
    }
}
