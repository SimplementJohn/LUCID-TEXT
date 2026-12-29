//! What a Markdown text looks like, and the bytes of a file that is no text.

mod address;
mod document;
mod hex;
mod html;
mod json;
mod parse;
mod part;
mod pictures;
mod render;
mod scroll;
mod table;
#[cfg(test)]
mod tests;
mod view;

pub use hex::HexView;
pub use part::{Caret, place_in_source};
pub use table::{TableEvent, TableView};
pub use view::{Preview, PreviewEvent};
