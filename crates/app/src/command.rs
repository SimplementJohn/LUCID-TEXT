//! Everything a menu or a key can ask for, in one place.

use files::{Encoding, LineEnding};
use gpui_kit::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    New,
    Open,
    OpenRecent(usize),
    ClearRecent,
    ShowDrafts,
    HideNotice,
    SaveByItself,
    Save,
    SaveAs,
    CloseTab,
    ReopenTab,
    Quit,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Find,
    Replace,
    GotoLine,
    NextTab,
    PreviousTab,
    NextPreview,
    Wrap,
    Ink,
    LargerText,
    SmallerText,
    NormalText,
    GitHub,
    CheckUpdates,
    AutomaticUpdates,
    Install,
    /// What opens the files of the user.
    ChooseDefault,
    /// Goes on with the version that was put in place.
    Restart,
    /// The page of the new version.
    OpenRelease,
    /// The strip goes away, or comes back.
    PostponeUpdate(bool),
    About,
    /// Reads the file again with another encoding.
    ReadAs(Encoding),
    SaveIn(Encoding),
    EndLines(LineEnding),
    Speak(syntax::Language),
    /// The list of the languages of the program.
    Theme(ui_kit::theme::Theme),
    /// `None`: a solid window.
    Material(Option<ui_kit::host::Material>),
    ShowTongues,
    /// The language of the program. `None`: the one of the system.
    Tongue(Option<win::i18n::Language>),
}

/// A key or the menu asks for a command.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = lucid, no_json)]
pub struct Run(pub Command);

const KEYS: [(&str, Command); 19] = [
    ("ctrl-n", Command::New),
    ("ctrl-t", Command::New),
    ("ctrl-o", Command::Open),
    ("ctrl-s", Command::Save),
    ("ctrl-shift-s", Command::SaveAs),
    ("ctrl-w", Command::CloseTab),
    ("ctrl-f4", Command::CloseTab),
    ("ctrl-shift-t", Command::ReopenTab),
    ("ctrl-q", Command::Quit),
    ("ctrl-tab", Command::NextTab),
    ("ctrl-pagedown", Command::NextTab),
    ("ctrl-shift-tab", Command::PreviousTab),
    ("ctrl-pageup", Command::PreviousTab),
    ("ctrl-shift-m", Command::NextPreview),
    ("alt-z", Command::Wrap),
    ("ctrl-=", Command::LargerText),
    ("ctrl-+", Command::LargerText),
    ("ctrl--", Command::SmallerText),
    ("ctrl-0", Command::NormalText),
];

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys(KEYS.map(|(keys, command)| KeyBinding::new(keys, Run(command), None)));
}
