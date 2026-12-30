//! Ctrl+S, and everything that stops it from losing a text.

use std::path::{Path, PathBuf};

use files::{Content, Encoding, SaveError};
use gpui_kit::*;
use ui_kit::tr;

use crate::{dialog::Choice, document::Document, notice::Refusal, settings::language_of, workspace::Workspace};

/// What became of an open file.
enum Found {
    Changed,
    Gone,
    Back,
}

impl Workspace {
    /// At once and without a question, unless something would be lost. `closes`: the tab goes when it worked.
    pub fn save(&mut self, id: u64, closes: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(document) = self.document(id) else { return };
        match document.path.clone() {
            // It has no place yet: this is the moment to choose one.
            Some(_) if document.is_draft => self.save_as(id, closes, window, cx),
            Some(path) if document.editor().is_some() => self.write(id, path, false, closes, window, cx),
            Some(_) => {}
            None => self.save_as(id, closes, window, cx),
        }
    }

    pub fn save_as(&mut self, id: u64, closes: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(document) = self.document(id) else { return };
        let Some(editor) = document.editor() else { return };
        let (folder, name) = match document.path.as_ref().filter(|_| !document.is_draft) {
            Some(path) => (
                path.parent().unwrap_or(Path::new("")).to_owned(),
                path.file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            ),
            None => {
                let near = self.recent.iter().find(|path| !self.is_draft(path));
                let near = near.and_then(|path| path.parent());
                let folder = near.map_or_else(|| std::env::home_dir().unwrap_or_default(), Path::to_owned);
                (folder, files::suggested_name(&editor.read(cx).text()))
            }
        };
        let chosen = cx.prompt_for_new_path(&folder, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            // The system asked already whether to replace a file that is there.
            if let Ok(Ok(Some(path))) = chosen.await {
                _ = this.update_in(cx, |this, window, cx| this.write(id, path, true, closes, window, cx));
            }
        })
        .detach();
    }

    /// `replaces`: whatever the file became since it was read.
    fn write(
        &mut self,
        id: u64,
        path: PathBuf,
        replaces: bool,
        closes: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(document) = self.document_mut(id) else { return };
        let Some(editor) = document.editor().cloned() else {
            return;
        };
        // The one under way ends first.
        if std::mem::replace(&mut document.is_saving, true) {
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(50))
                    .await;
                _ = this.update_in(cx, |this, window, cx| {
                    this.write(id, path, replaces, closes, window, cx);
                });
            })
            .detach();
            return;
        }
        let (text, version) = (editor.read(cx).text(), editor.read(cx).version());
        let (encoding, line_ending) = (document.encoding, document.line_ending);
        let expected = document.stamp.clone();
        let target = path.clone();
        let under_way = self.writers.save();
        cx.spawn_in(window, async move |this, cx| {
            let work = cx.background_executor().spawn(async move {
                let _under_way = under_way;
                // It was not there when the tab was opened: somebody else made it.
                if !replaces && expected.is_none() && target.exists() {
                    return Err(SaveError::Changed);
                }
                let expected = expected.as_ref().filter(|_| !replaces);
                files::save(&target, &text, encoding, line_ending, expected)
            });
            let saved = work.await;
            _ = this.update_in(cx, |this, window, cx| {
                let (is_draft, rules) = (this.is_draft(&path), this.preferences.extensions.clone());
                let Some(document) = this.document_mut(id) else { return };
                document.is_saving = false;
                match saved {
                    Ok(stamp) => {
                        let is_new = !document.is_at(&path);
                        let (old, known) = (document.path.replace(path.clone()), document.stamp.replace(stamp));
                        let left = old.zip(known).filter(|_| document.is_draft && is_new);
                        document.is_draft = is_draft;
                        document.refused = None;
                        // The folder of the pictures may be another one.
                        document.previewed = None;
                        let is_other_format = (document.encoding, document.line_ending) != (encoding, line_ending);
                        editor.update(cx, |editor, cx| {
                            if is_new {
                                let first = crate::document::first_line(&editor.text());
                                editor.set_language(language_of(&rules, Some(&path), &first), cx);
                            }
                            editor.mark_saved(version, cx);
                            if is_other_format {
                                editor.mark_modified(cx);
                            }
                        });
                        this.say(tr("Enregistré", "Saved"), true, cx);
                        // The text has its place now.
                        if let Some((old, known)) = left {
                            this.drop_draft(old, known, cx);
                        }
                        this.note_recent(vec![path], cx);
                        this.session_changed(cx);
                        // What was typed meanwhile is not on the disk.
                        if closes && !editor.read(cx).is_modified() {
                            this.remove(id, window, cx);
                        } else {
                            this.show_tabs(cx);
                        }
                    }
                    Err(error) => this.not_saved(id, path, replaces, closes, error, window, cx),
                }
            });
        })
        .detach();
    }

    #[allow(clippy::too_many_arguments)]
    fn not_saved(
        &mut self,
        id: u64,
        path: PathBuf,
        replaces: bool,
        closes: bool,
        error: SaveError,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Closing the tab then asks, with a way out that loses the changes.
        if let Some(document) = self.document_mut(id) {
            let refusal = crate::autosave::refusal(&error, false);
            document.refused = document.editor().map(|editor| (editor.read(cx).version(), refusal));
        }
        let this = cx.weak_entity();
        let other_name = {
            let this = this.clone();
            Choice::new(tr("Enregistrer sous...", "Save As..."), move |window, cx| {
                _ = this.update(cx, |this, cx| this.save_as(id, closes, window, cx));
            })
        };
        let cancel = Choice::nothing(tr("Annuler", "Cancel"));
        let name = path.display().to_string();
        match error {
            SaveError::Changed => {
                let reloads = this.clone();
                let choices = vec![
                    other_name,
                    Choice::new(tr("Garder le mien", "Keep mine"), move |window, cx| {
                        _ = this.update(cx, |this, cx| this.write(id, path, true, closes, window, cx));
                    }),
                    Choice::new(tr("Recharger le fichier", "Reload the file"), move |window, cx| {
                        _ = reloads.update(cx, |this, cx| this.reload(id, None, window, cx));
                    }),
                    cancel,
                ];
                let title = tr(
                    "Un autre programme a changé ce fichier",
                    "Another program changed this file",
                );
                self.ask(title, name, choices, window, cx);
            }
            SaveError::Unencodable { character, line } => {
                let encoding = self.document(id).map_or(Encoding::Utf8, |document| document.encoding);
                let text = tr(
                    "« {character} », ligne {line}, n'existe pas en {encoding}. En UTF-8, tout est gardé.",
                    "\"{character}\", line {line}, does not exist in {encoding}. UTF-8 keeps everything.",
                )
                .replace("{line}", &(line + 1).to_string())
                .replace("{encoding}", encoding.name())
                // Last: it is of the text, and could be a brace.
                .replace("{character}", &character.to_string());
                let choices = vec![
                    Choice::new(tr("Enregistrer en UTF-8", "Save in UTF-8"), move |window, cx| {
                        _ = this.update(cx, |this, cx| {
                            if let Some(document) = this.document_mut(id) {
                                document.encoding = Encoding::Utf8;
                            }
                            this.write(id, path, replaces, closes, window, cx);
                        });
                    }),
                    cancel,
                ];
                let title = tr(
                    "Un caractère ne peut pas être enregistré",
                    "A character cannot be saved",
                );
                self.ask(title, text, choices, window, cx);
            }
            SaveError::Io(error) => {
                let title = tr("Le fichier n'est pas enregistré", "The file is not saved");
                self.ask(title, format!("{name}\n{error}"), vec![other_name, cancel], window, cx);
            }
        }
    }

    /// Takes what is on the disk. Undo brings the text back.
    pub fn reload(&mut self, id: u64, encoding: Option<Encoding>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.document(id).and_then(|document| document.path.clone()) else {
            return;
        };
        let version = |document: &Document, cx: &App| document.editor().map(|editor| editor.read(cx).version());
        let before = self.document(id).and_then(|document| version(document, cx));
        cx.spawn_in(window, async move |this, cx| {
            let from = path.clone();
            let work = cx.background_executor().spawn(async move {
                match encoding {
                    Some(encoding) => files::load_as(&from, encoding),
                    None => files::load(&from),
                }
            });
            let loaded = work.await;
            _ = this.update_in(cx, |this, window, cx| {
                let Some(document) = this.document_mut(id) else { return };
                // Something was typed meanwhile: that comes first.
                if version(document, cx) != before {
                    return;
                }
                match loaded {
                    Ok(loaded) => {
                        let Content::Text {
                            text,
                            encoding,
                            line_ending,
                        } = loaded.content
                        else {
                            return this.say(
                                tr("Ce fichier n'est plus un texte", "This file is no longer a text"),
                                false,
                                cx,
                            );
                        };
                        document.stamp = Some(loaded.stamp);
                        document.refused = None;
                        document.encoding = encoding;
                        document.line_ending = line_ending;
                        if let Some(editor) = document.editor().cloned() {
                            editor.update(cx, |editor, cx| editor.replace_all_text(text, cx));
                        }
                        this.say(tr("Rechargé", "Reloaded"), true, cx);
                        this.show_tabs(cx);
                        this.session_changed(cx);
                    }
                    Err(error) => {
                        let title = tr("Ce fichier ne s'ouvre pas", "This file does not open");
                        let choices = vec![Choice::nothing("OK")];
                        this.ask(title, format!("{}\n{error}", path.display()), choices, window, cx);
                    }
                }
            });
        })
        .detach();
    }

    pub fn read_as(&mut self, encoding: Encoding, window: &mut Window, cx: &mut Context<Self>) {
        self.reload(self.active, Some(encoding), window, cx);
    }

    /// The window is in front again: other programs may have changed what is open.
    pub fn look_at_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_demo {
            return;
        }
        let open: Vec<_> = self
            .documents
            .iter()
            .filter(|document| !document.is_saving && document.editor().is_some())
            .filter_map(|document| {
                let place = (document.path.clone()?, document.stamp.clone()?);
                Some((document.id, place.0, place.1, document.refused.is_some()))
            })
            .collect();
        cx.spawn_in(window, async move |this, cx| {
            let work = cx.background_executor().spawn(async move {
                let look =
                    |(id, path, known, was_refused): (u64, PathBuf, files::Stamp, bool)| match files::stamp(&path) {
                        Ok(now) if now != known => Some((id, known, Found::Changed)),
                        // A drive that was away, or a program that put the file back.
                        Ok(_) if was_refused => Some((id, known, Found::Back)),
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some((id, known, Found::Gone)),
                        _ => None,
                    };
                open.into_iter().filter_map(look).collect::<Vec<_>>()
            });
            let changed = work.await;
            _ = this.update_in(cx, |this, window, cx| {
                for (id, known, found) in changed {
                    let Some(document) = this.document_mut(id) else {
                        continue;
                    };
                    // Saved by us meanwhile.
                    if document.stamp.as_ref() != Some(&known) || document.is_saving {
                        continue;
                    }
                    let version = document.editor().map(|editor| editor.read(cx).version());
                    let refusal = match found {
                        Found::Back => {
                            document.refused = document.refused.filter(|(_, refusal)| *refusal == Refusal::Character);
                            this.saves_soon(cx);
                            continue;
                        }
                        Found::Changed if !document.is_modified(cx) => {
                            this.reload(id, None, window, cx);
                            continue;
                        }
                        // On both sides: the next save asks, and the strip says so already.
                        Found::Changed => Refusal::Changed,
                        Found::Gone => Refusal::Gone,
                    };
                    document.refused = version.map(|version| (version, refusal));
                    if let Some(editor) = document.editor().cloned() {
                        editor.update(cx, |editor, cx| editor.mark_modified(cx));
                        this.show_tabs(cx);
                    }
                }
            });
        })
        .detach();
    }
}
