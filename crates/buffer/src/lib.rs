//! The text of a tab: a rope, the selections, undo, search. No interface code.
//!
//! Lines end with `\n` in here. Offsets are bytes.

mod buffer;
mod edits;
pub mod motion;
pub mod search;
mod selection;
#[cfg(test)]
mod tests;

pub use buffer::{Buffer, Change, Kind, Position};
pub use edits::{Copied, Indent, characters};
pub use ropey::Rope;
pub use selection::{Selection, Selections};

/// The only line break there is in a text.
pub const LF: ropey::LineType = ropey::LineType::LF;
