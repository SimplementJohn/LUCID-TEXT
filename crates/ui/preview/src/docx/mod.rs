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

/// Whether [`DocxView`] has something to say about a file: a document, whatever its name is, or an old one, or one with a
/// password.
pub fn is_docx(bytes: &[u8]) -> bool {
    zip::has_document(bytes) || zip::old(bytes).is_some()
}
