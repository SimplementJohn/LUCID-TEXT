//! Word documents: what they say, where it goes on pages, and the view of these. They are only read.

mod chart;
mod draw;
mod flow;
mod grid;
mod layout;
mod look;
mod math;
mod measure;
mod model;
mod outline;
mod page;
mod paint;
mod read;
mod rows;
mod shown;
mod styles;
mod symbols;
#[cfg(test)]
mod tests;
mod view;
mod xml;
mod zip;

pub use view::{DocxEvent, DocxView};

// For the pages on paper.
pub(crate) use flow::lay;
pub(crate) use look::Shades;
pub(crate) use model::{Dash, Document, Insets, Look, Outline, Underline};
pub(crate) use page::{Item, Page, Pages as PagesOfWord, Text};
pub(crate) use shown::load as load_picture;
pub(crate) use zip::Zip;

/// Whether [`DocxView`] has something to say about a file: a document, whatever its name is, or an old one, or one with a
/// password.
pub fn is_docx(bytes: &[u8]) -> bool {
    zip::has_document(bytes) || zip::old(bytes).is_some()
}
