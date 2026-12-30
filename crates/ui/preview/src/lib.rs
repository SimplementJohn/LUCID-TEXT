//! What a Markdown text looks like, and the bytes of a file that is no text.

mod address;
mod contents;
mod diagram;
mod document;
mod docx;
mod drawio;
mod dusk;
mod film;
mod find;
mod hex;
mod html;
mod json;
mod outline;
mod pack;
mod pages;
mod parse;
mod part;
mod pdf;
mod pictures;
mod print;
mod render;
mod route;
mod scroll;
mod stage;
mod stencil;
mod table;
#[cfg(test)]
mod tests;
mod view;

pub use contents::LightEvent;
pub use diagram::{DiagramEvent, DiagramView};
pub use docx::{DocxEvent, DocxView, is_docx};
pub use hex::HexView;
pub use pages::{PagesView, is_picture};
pub use part::{Caret, place_in_source};
pub use print::{Printable, print_text};
pub use table::{TableEvent, TableView};
pub use view::{Preview, PreviewEvent};
