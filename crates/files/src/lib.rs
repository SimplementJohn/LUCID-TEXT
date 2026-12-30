//! Files on the disk: encodings, saving without losing anything, and what the program remembers.

mod draft;
mod encoding;
mod load;
mod name;
mod save;
mod stamp;
mod store;

pub use draft::{drafts, remove_draft, save_draft};
pub use encoding::{Encoding, LineEnding};
pub use load::{Content, Loaded, load, load_all, load_as};
pub use name::suggested_name;
pub use save::{SaveError, save, set_replace};
pub use stamp::{Stamp, stamp};
pub use store::{Opening, Preferences, Rule, SavedTab, Session, Side, Store, View};
