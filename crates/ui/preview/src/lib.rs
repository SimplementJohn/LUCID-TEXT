//! What a Markdown text looks like, and the bytes of a file that is no text.

mod address;
mod diagram;
mod document;
mod drawio;
mod dusk;
mod hex;
mod html;
mod json;
mod outline;
mod pack;
mod pages;
mod parse;
mod part;
mod pictures;
mod render;
mod route;
mod scroll;
mod stage;
mod stencil;
mod table;
#[cfg(test)]
mod tests;
mod view;

pub use diagram::{DiagramEvent, DiagramView};
pub use hex::HexView;
pub use pages::{PagesView, is_picture};
pub use part::{Caret, place_in_source};
pub use table::{TableEvent, TableView};
pub use view::{Preview, PreviewEvent};
