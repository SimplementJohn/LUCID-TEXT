//! Files that are saved without being asked. It never opens a question: somebody may be typing.
//! What only the user can decide waits for Ctrl+S, or for the tab to be closed.

use std::{
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};

use files::{SaveError, Stamp};
use gpui_kit::*;
use ui_kit::tr;

use crate::{
    document::{Document, same_path},
    notice::Refusal,
    workspace::{RECENT, Workspace},
};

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
    format: Format,
    /// Where it is: a draft goes with its first line.
    saved: Result<(PathBuf, Stamp), SaveError>,
    is_gone: bool,
}

type Format = (files::Encoding, files::LineEnding);

impl Document {
    /// The work of one save, for another thread. `drafts`: the folder for a text without a place.
    fn save_itself(&self, drafts: Option<PathBuf>, cx: &App) -> Option<impl FnOnce() -> Done + Send + 'static> {
        let editor = self.editor()?.read(cx);
        let (text, version) = (editor.text(), editor.version());
        let extension = editor.language().is_json().then_some("json");
        let format = (self.encoding, self.line_ending);
        let (path, expected) = (self.path.clone(), self.stamp.clone());
        let drafts = drafts.filter(|_| self.is_draft || path.is_none());
        if path.is_none() && drafts.is_none() {
            return None;
        }
        Some(move || {
            let place = path.clone();
            let saved = match (path, drafts) {
                (path, Some(folder)) => {
                    let current = path.as_deref().zip(expected.as_ref());
                    files::save_draft(&folder, &text, extension, format, current)
                }
                (Some(path), None) => write(&path, &text, format, expected.as_ref()).map(|stamp| (path, stamp)),
                (None, None) => Err(std::io::Error::from(std::io::ErrorKind::NotFound).into()),
            };
            let is_gone = saved.is_err() && place.is_some_and(|place| !place.exists());
            Done {
                version,
                format,
                saved,
                is_gone,
            }
        })
    }
}

fn write(
    path: &Path,
    text: &buffer::Rope,
    (encoding, line_ending): Format,
    expected: Option<&Stamp>,
) -> Result<Stamp, SaveError> {
    // It was not there when the tab was opened: somebody else made it.
    if expected.is_none() && path.exists() {
        return Err(SaveError::Changed);
    }
    files::save(path, text, encoding, line_ending, expected)
}

pub fn refusal(error: &SaveError, is_gone: bool) -> Refusal {
    match error {
        SaveError::Changed if is_gone => Refusal::Gone,
        SaveError::Changed => Refusal::Changed,
        SaveError::Unencodable { .. } => Refusal::Character,
        SaveError::Io(_) => Refusal::Disk,
    }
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
        self.documents.iter().any(|document| self.can_save_itself(document, cx))
    }

    /// It has something to save, a place for it, and this version was not refused already.
    pub fn can_save_itself(&self, document: &Document, cx: &App) -> bool {
        let Some(editor) = document.editor() else { return false };
        !self.is_demo
            && (document.path.is_some() || self.store.is_some())
            && document.has_unsaved(cx)
            && document
                .refused
                .is_none_or(|(version, _)| version != editor.read(cx).version())
    }

    /// Whether the file is in our folder, and not where the user put it.
    pub fn is_draft(&self, path: &Path) -> bool {
        self.store
            .as_ref()
            .is_some_and(|store| path.parent().is_some_and(|parent| same_path(parent, &store.drafts())))
    }

    /// They stay in the menu, also when no tab is kept: a text that saved itself must be found again.
    pub fn list_drafts(&mut self, cx: &mut Context<Self>) {
        let Some(store) = self.store.clone() else { return };
        cx.spawn(async move |this, cx| {
            let work = cx
                .background_executor()
                .spawn(async move { files::drafts(&store.drafts()) });
            let drafts = work.await;
            _ = this.update(cx, |this, _| {
                for draft in drafts {
                    if this.recent.len() < RECENT && !this.recent.iter().any(|known| same_path(known, &draft)) {
                        this.recent.push(draft);
                    }
                }
            });
        })
        .detach();
    }

    /// The text is elsewhere now, or empty.
    pub fn drop_draft(&mut self, path: PathBuf, known: Stamp, cx: &mut Context<Self>) {
        self.recent.retain(|recent| !same_path(recent, &path));
        self.closed.retain(|closed| !same_path(closed, &path));
        let under_way = self.writers.save();
        cx.background_executor()
            .spawn(async move {
                let _under_way = under_way;
                files::remove_draft(&path, &known);
            })
            .detach();
    }

    /// Now, in the background: every changed text that has a file.
    pub fn save_quietly(&mut self, cx: &mut Context<Self>) {
        if !self.preferences.auto_save || self.is_demo {
            return;
        }
        let drafts = self.store.as_ref().map(files::Store::drafts);
        let mut works = Vec::new();
        for document in &self.documents {
            if document.is_saving || !self.can_save_itself(document, cx) {
                continue;
            }
            if let Some(work) = document.save_itself(drafts.clone(), cx) {
                works.push((document.id, work));
            }
        }
        for (id, work) in works {
            if let Some(document) = self.document_mut(id) {
                document.is_saving = true;
            }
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
            Ok((path, stamp)) => {
                document.stamp = Some(stamp);
                document.refused = None;
                let old = document.path.replace(path.clone());
                let is_new = !old.as_deref().is_some_and(|old| same_path(old, &path));
                // Without a place or with another name, it was a draft and still is.
                document.is_draft |= is_new;
                let is_other_format = (document.encoding, document.line_ending) != done.format;
                if let Some(editor) = document.editor().cloned() {
                    editor.update(cx, |editor, cx| {
                        editor.mark_saved(done.version, cx);
                        if is_other_format {
                            editor.mark_modified(cx);
                        }
                    });
                }
                if is_new {
                    if let Some(old) = old {
                        self.recent.retain(|recent| !same_path(recent, &old));
                    }
                    self.note_recent(vec![path], cx);
                }
                self.show_tabs(cx);
                self.session_changed(cx);
            }
            // The strip under the tabs says it, with the ways out.
            Err(error) => {
                let refusal = refusal(&error, done.is_gone);
                document.refused = Some((done.version, refusal));
                if refusal == Refusal::Disk {
                    self.try_again(id, done.version, cx);
                }
                if id != self.active
                    && let Some(document) = self.document(id)
                {
                    let text = tr("Pas enregistré", "Not saved");
                    self.say(format!("{text} : {}", document.title(cx)), false, cx);
                }
                cx.notify();
            }
        }
    }

    fn try_again(&mut self, id: u64, version: u64, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(AGAIN).await;
            _ = this.update(cx, |this, cx| {
                if let Some(document) = this.document_mut(id)
                    && let Some((refused, refusal)) = document.refused
                    && refused == version
                {
                    // The strip stays until it worked.
                    document.refused = Some((u64::MAX, refusal));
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
        let drafts = self.store.as_ref().map(files::Store::drafts);
        for document in &self.documents {
            // One under way ends by itself. A refused one is tried again: it only fails once more.
            if document.is_saving || !document.has_unsaved(cx) {
                continue;
            }
            if let Some(work) = document.save_itself(drafts.clone(), cx) {
                let (id, sender, under_way) = (document.id, sender.clone(), self.writers.save());
                left += 1;
                std::thread::spawn(move || {
                    let _under_way = under_way;
                    _ = sender.send((id, work()));
                });
            }
        }
        let mut any = false;
        while left > 0
            && let Ok((id, done)) = done.recv_timeout(patience.saturating_sub(start.elapsed()))
        {
            left -= 1;
            any |= done.saved.is_ok();
            self.saved_itself(id, done, cx);
        }
        any
    }
}
