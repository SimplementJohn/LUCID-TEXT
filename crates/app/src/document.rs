//! One tab: a text or the bytes of a file that is none, and what is known of its file.

use std::path::{Path, PathBuf};

use buffer::Rope;
use editor::Editor;
pub use files::View;
use files::{Encoding, LineEnding, Stamp};
use gpui_kit::*;
use preview::{DiagramView, DocxView, HexView, PagesView, Preview, TableView, is_docx, is_picture};
use ui_kit::tr;

use crate::notice::{Notice, Refusal};

pub fn next_view(view: View) -> View {
    match view {
        View::Text => View::Side,
        View::Side => View::Preview,
        View::Preview => View::Text,
    }
}

/// As a kept tab has it.
pub fn view_from(number: u8) -> View {
    match number {
        1 => View::Side,
        2 => View::Preview,
        _ => View::Text,
    }
}

/// What the user can choose how to open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Markdown,
    Json,
    Svg,
    Diagram,
    Pdf,
    Word,
}

impl Kind {
    pub const ALL: [Self; 6] = [
        Self::Markdown,
        Self::Json,
        Self::Svg,
        Self::Diagram,
        Self::Pdf,
        Self::Word,
    ];

    /// For the preferences.
    pub fn code(self) -> &'static str {
        match self {
            Self::Markdown => "markdown",
            Self::Json => "json",
            Self::Svg => "svg",
            Self::Diagram => "drawio",
            Self::Pdf => "pdf",
            Self::Word => "docx",
        }
    }

    /// Without being told.
    pub fn view(self) -> View {
        match self {
            Self::Markdown | Self::Json | Self::Svg => View::Text,
            // Nobody opens a diagram to read its XML.
            Self::Diagram | Self::Pdf | Self::Word => View::Preview,
        }
    }

    /// It has a text, which the preview can stand beside.
    pub fn is_text(self) -> bool {
        !matches!(self, Self::Pdf | Self::Word)
    }

    /// Its pages can be light or dark.
    pub fn has_light(self) -> bool {
        matches!(self, Self::Diagram | Self::Pdf | Self::Word)
    }
}

pub enum Body {
    Text(Entity<Editor>),
    Bytes(Entity<HexView>),
}

impl Body {
    pub fn is_docx(&self, cx: &App) -> bool {
        matches!(self, Self::Bytes(view) if is_docx(&view.read(cx).bytes()))
    }
}

pub struct Document {
    pub id: u64,
    pub path: Option<PathBuf>,
    /// The file is one of ours, until the user chooses a place.
    pub is_draft: bool,
    pub body: Body,
    pub encoding: Encoding,
    pub line_ending: LineEnding,
    /// What the file was when it was last read or written. `None`: it was not there.
    pub stamp: Option<Stamp>,
    pub view: View,
    /// What the moon over its pages was told. It counts for this tab only.
    pub light: Option<bool>,
    /// Made when it is first shown.
    pub preview: Option<Entity<Preview>>,
    /// The preview of a JSON text.
    pub table: Option<Entity<TableView>>,
    /// The preview of a draw.io file.
    pub diagram: Option<Entity<DiagramView>>,
    /// A picture, the pages of a PDF file, or the preview of an SVG text.
    pub pages: Option<Entity<PagesView>>,
    /// The pages of a Word document.
    pub docx: Option<Entity<DocxView>>,
    /// The bytes are a Word document. Asked once: it takes a look at their end.
    pub is_docx: bool,
    /// The version of the text the preview has.
    pub previewed: Option<u64>,
    pub is_saving: bool,
    /// The version that could not be saved. The next try is for another one, or for the user.
    pub refused: Option<(u64, Refusal)>,
    /// The strip that the user has put away.
    pub hidden: Option<Notice>,
    pub subscriptions: Vec<Subscription>,
}

impl Document {
    pub fn editor(&self) -> Option<&Entity<Editor>> {
        match &self.body {
            Body::Text(editor) => Some(editor),
            Body::Bytes(_) => None,
        }
    }

    /// `None`: a text without a preview of its own, a picture, or bytes.
    pub fn kind(&self, cx: &App) -> Option<Kind> {
        let Some(editor) = self.editor() else {
            return match self.is_docx {
                true => Some(Kind::Word),
                false => self.has_pages(cx).then_some(Kind::Pdf),
            };
        };
        if self.is_svg(cx) {
            Some(Kind::Svg)
        } else if self.is_diagram(cx) {
            Some(Kind::Diagram)
        } else if self.is_json(cx) {
            Some(Kind::Json)
        } else {
            editor.read(cx).language().is_markdown().then_some(Kind::Markdown)
        }
    }

    pub fn is_json(&self, cx: &App) -> bool {
        self.editor().is_some_and(|editor| editor.read(cx).language().is_json())
    }

    /// By its name, or by how it begins.
    pub fn is_diagram(&self, cx: &App) -> bool {
        let Some(editor) = self.editor() else { return false };
        let extension = self.path.as_deref().and_then(Path::extension);
        if let Some(extension) = extension {
            return ["drawio", "dio"].iter().any(|own| extension.eq_ignore_ascii_case(own))
                || ((self.is_draft || extension.eq_ignore_ascii_case("xml"))
                    && begins_as_diagram(&editor.read(cx).text()));
        }
        begins_as_diagram(&editor.read(cx).text())
    }

    /// Pages to read: a Word file or a PDF.
    pub fn has_pages(&self, cx: &App) -> bool {
        self.is_docx || matches!(&self.body, Body::Bytes(view) if view.read(cx).bytes().starts_with(b"%PDF-"))
    }

    /// A file that is shown as what it is: a picture, a PDF, or a Word document.
    pub fn is_picture(&self, cx: &App) -> bool {
        self.is_docx || matches!(&self.body, Body::Bytes(view) if is_picture(&view.read(cx).bytes()))
    }

    /// By its name, or by how it begins.
    pub fn is_svg(&self, cx: &App) -> bool {
        let Some(editor) = self.editor() else { return false };
        match self
            .path
            .as_deref()
            .and_then(Path::extension)
            .filter(|_| !self.is_draft)
        {
            Some(extension) => extension.eq_ignore_ascii_case("svg"),
            None => {
                let start: String = editor.read(cx).text().chars().take(200).collect();
                let start = start.trim_start();
                start.starts_with("<svg") || (start.starts_with("<?xml") && start.contains("<svg"))
            }
        }
    }

    pub fn is_modified(&self, cx: &App) -> bool {
        self.editor().is_some_and(|editor| editor.read(cx).is_modified())
    }

    /// Without a name and without a text: nobody misses it.
    pub fn is_blank(&self, cx: &App) -> bool {
        self.path.is_none() && self.editor().is_some_and(|editor| editor.read(cx).text().len() == 0)
    }

    /// Closing it would lose something.
    pub fn has_unsaved(&self, cx: &App) -> bool {
        self.is_modified(cx) && !self.is_blank(cx)
    }

    pub fn is_at(&self, path: &Path) -> bool {
        self.path.as_deref().is_some_and(|own| same_path(own, path))
    }

    pub fn title(&self, cx: &App) -> SharedString {
        if let Some(name) = self
            .path
            .as_deref()
            .and_then(Path::file_name)
            .filter(|_| !self.is_draft)
        {
            return name.to_string_lossy().into_owned().into();
        }
        let first = self.editor().map(|editor| {
            let text = editor.read(cx).text();
            text.chars().take(80).take_while(|c| *c != '\n').collect::<String>()
        });
        let first = first.unwrap_or_default();
        let name = first.trim().trim_start_matches('#').trim_start();
        if name.is_empty() {
            tr("sans titre", "untitled").into()
        } else {
            name.chars().take(32).collect::<String>().into()
        }
    }
}

fn begins_as_diagram(text: &Rope) -> bool {
    let start: String = text.chars().take(200).collect();
    start.contains("<mxfile") || start.contains("<mxGraphModel")
}

/// Windows does not tell capital letters from small ones.
pub fn same_path(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

/// The first line, for the language of a file.
pub fn first_line(text: &buffer::Rope) -> String {
    text.chars().take(200).take_while(|c| *c != '\n').collect()
}
