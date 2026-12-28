//! Colours of languages, line by line, without any interface code.

mod highlighter;
mod kinds;
mod language;

pub use highlighter::{Highlighted, Highlighter, highlight_block};
pub use kinds::{Kind, Span};
pub use language::{Language, prepare};
