//! What is read while the window opens. The graphics driver takes longer than that, so the texts are mostly there for the
//! first picture.

use std::{
    io,
    path::PathBuf,
    sync::mpsc::{self, Receiver},
    thread,
};

use files::{Loaded, Store};

use crate::session;

/// Files that are read before the first of them is shown.
pub const TOGETHER: usize = 64;

/// The tabs of the last time, and the first files of the command line, in their order.
pub struct Read {
    pub tabs: session::Read,
    pub files: Vec<(PathBuf, io::Result<Loaded>)>,
}

/// What to read, and who does it already.
pub struct Early {
    /// `None`: no tabs are kept.
    store: Option<Store>,
    files: Vec<PathBuf>,
    under_way: Option<Receiver<Read>>,
}

impl Early {
    pub fn new(store: Option<Store>, files: &[PathBuf]) -> Self {
        Self {
            store,
            files: files.iter().take(TOGETHER).cloned().collect(),
            under_way: None,
        }
    }

    /// Reads in a thread of its own from now on: the ones of GPUI are not there yet.
    pub fn start(mut self) -> Self {
        let (sender, read) = mpsc::channel();
        let (store, files) = (self.store.clone(), self.files.clone());
        let work = move || _ = sender.send(read_all(store.as_ref(), files));
        if thread::Builder::new().name("early".into()).spawn(work).is_ok() {
            self.under_way = Some(read);
        }
        self
    }

    /// Without waiting. `None`: not all of it is there.
    pub fn ready(&self) -> Option<Read> {
        self.under_way.as_ref()?.try_recv().ok()
    }

    /// Blocks: not for the interface thread.
    pub fn wait(self) -> Read {
        let read = self.under_way.and_then(|read| read.recv().ok());
        read.unwrap_or_else(|| read_all(self.store.as_ref(), self.files))
    }
}

fn read_all(store: Option<&Store>, files: Vec<PathBuf>) -> Read {
    thread::scope(|scope| {
        let given = scope.spawn(|| files::load_all(&files));
        let tabs = store.map(session::read).unwrap_or_default();
        let given = given.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        Read {
            tabs,
            files: files.iter().cloned().zip(given).collect(),
        }
    })
}
