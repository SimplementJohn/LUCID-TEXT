//! The strip over a text that is not safe in a place of the user: what is the matter, and the way out.

use gpui_kit::*;
use ui_kit::tr;

use crate::{command::Command, document::Document, workspace::Workspace};

/// Why a file could not be written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refusal {
    /// By another program.
    Changed,
    Gone,
    /// The encoding lacks a character.
    Character,
    Disk,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Notice {
    Refused(Refusal),
    /// In our folder, not yet where the user wants it.
    Draft,
    /// Without a file, and it comes back with the tabs.
    Kept,
    /// Without a file, and nothing keeps it.
    Lost,
    /// Another window has the folder where texts are kept, or there is none.
    Alone,
}

impl Workspace {
    /// Of the text in front. Nothing for one that is safe, or whose strip was put away.
    pub fn notice(&self, cx: &App) -> Option<Notice> {
        let document = self.active().filter(|_| !self.is_demo)?;
        self.notice_of(document, cx)
            .filter(|notice| document.hidden != Some(*notice))
    }

    fn notice_of(&self, document: &Document, cx: &App) -> Option<Notice> {
        document.editor()?;
        if document.is_blank(cx) {
            return None;
        }
        if let Some((_, refusal)) = document.refused {
            return Some(Notice::Refused(refusal));
        }
        if document.is_draft {
            return Some(Notice::Draft);
        }
        if document.path.is_some() {
            return None;
        }
        if self.store.is_none() {
            return Some(Notice::Alone);
        }
        match (self.preferences.auto_save, self.preferences.forget_tabs) {
            // A draft in a moment.
            (true, _) => None,
            (false, false) => Some(Notice::Kept),
            (false, true) => Some(Notice::Lost),
        }
    }

    pub fn hide_notice(&mut self, cx: &mut Context<Self>) {
        let notice = self.notice(cx);
        let id = self.active;
        if let Some(document) = self.document_mut(id) {
            document.hidden = notice;
        }
        cx.notify();
    }
}

impl Notice {
    /// Something may be lost, more than a place that is not chosen yet.
    pub fn is_grave(self) -> bool {
        !matches!(self, Self::Draft | Self::Kept)
    }

    pub fn text(self) -> &'static str {
        match self {
            Self::Draft => tr(
                "Ce texte n'a pas encore d'emplacement sur votre PC. En attendant, il est gardé dans les brouillons.",
                "This text has no place on your computer yet. Until then, it is kept in the drafts.",
            ),
            Self::Kept => tr(
                "Ce texte n'est dans aucun fichier. Il reviendra au prochain lancement, dans LUCID-TEXT seulement.",
                "This text is in no file. It comes back at the next start, in LUCID-TEXT only.",
            ),
            Self::Lost => tr(
                "Ce texte n'est enregistré nulle part : il sera perdu à la fermeture.",
                "This text is saved nowhere: it will be lost when you close.",
            ),
            Self::Alone => tr(
                "Cette fenêtre ne peut pas garder ce texte : enregistrez-le pour ne pas le perdre.",
                "This window cannot keep this text: save it, or it will be lost.",
            ),
            Self::Refused(Refusal::Changed) => tr(
                "Pas enregistré : un autre programme a changé ce fichier.",
                "Not saved: another program changed this file.",
            ),
            Self::Refused(Refusal::Gone) => tr(
                "Pas enregistré : le fichier n'est plus à cet endroit.",
                "Not saved: the file is no longer in its place.",
            ),
            Self::Refused(Refusal::Character) => tr(
                "Pas enregistré : un caractère n'existe pas dans l'encodage de ce fichier.",
                "Not saved: the encoding of this file lacks a character.",
            ),
            Self::Refused(Refusal::Disk) => tr(
                "Pas enregistré : l'emplacement est plein, absent ou protégé.",
                "Not saved: the place is full, away or protected.",
            ),
        }
    }

    /// The first one is the way out.
    pub fn actions(self) -> Vec<(&'static str, Command)> {
        let save_as = (tr("Enregistrer sous...", "Save As..."), Command::SaveAs);
        let later = (tr("Plus tard", "Later"), Command::HideNotice);
        match self {
            Self::Draft | Self::Alone | Self::Refused(Refusal::Disk) => vec![save_as, later],
            Self::Kept | Self::Lost => vec![
                save_as,
                (
                    tr("Enregistrer automatiquement", "Save automatically"),
                    Command::SaveByItself,
                ),
                later,
            ],
            // The question has every choice.
            Self::Refused(_) => vec![(tr("Choisir...", "Choose..."), Command::Save), save_as, later],
        }
    }
}
