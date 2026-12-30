//! Paper: what the program wants on a sheet, and how it gets to a printer. Only Windows has printers for now.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

#[cfg(windows)]
mod direct2d;
#[cfg(windows)]
mod printer;

/// Red, green, blue and how much of it covers what is below, a byte each.
pub type Colour = u32;

#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub family: Arc<str>,
    /// In 1/96 of an inch, as every length here.
    pub size: f32,
    /// 400 is normal, 700 bold.
    pub weight: u16,
    pub is_italic: bool,
    /// More room after each letter.
    pub spacing: f32,
    /// Letters do not move towards each other and do not melt together. For who adds up the widths of single ones.
    pub is_loose: bool,
}

#[derive(Clone, Debug)]
pub enum Mark {
    /// One line. `base` is what the letters stand on.
    Text {
        x: f32,
        base: f32,
        text: String,
        face: Arc<Face>,
        colour: Colour,
    },
    Fill {
        points: Vec<(f32, f32)>,
        colour: Colour,
    },
    /// `dash`: how long the parts and the holes are.
    Line {
        points: Vec<(f32, f32)>,
        width: f32,
        colour: Colour,
        dash: Option<(f32, f32)>,
    },
    /// Blue, green, red and opacity, a byte each. Only what is in `seen` is printed. Both: left, top, right, bottom.
    Picture {
        place: [f32; 4],
        seen: [f32; 4],
        width: u32,
        height: u32,
        pixels: Pixels,
    },
}

/// The bytes of a picture, wherever they are kept.
#[derive(Clone)]
pub struct Pixels(pub Arc<dyn AsRef<[u8]> + Send + Sync>);

impl std::fmt::Debug for Pixels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} bytes", self.0.as_ref().as_ref().len())
    }
}

/// A page. One that is larger than the paper is made smaller, and a wide one lies on its side.
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub width: f32,
    pub height: f32,
    pub marks: Vec<Mark>,
}

/// What the user chose, standing upright or not.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paper {
    pub width: f32,
    pub height: f32,
    /// What the printer cannot reach, on the worst side.
    pub edge: f32,
}

/// Something that has pages. It is asked on a thread of its own, and only for the pages that are wanted.
pub trait Pages: Send {
    /// How many there are on this paper. Slow. `stop` tells that nobody waits any more.
    fn count(&mut self, paper: Paper, stop: &dyn Fn() -> bool) -> usize;
    /// Slow. `None`: it cannot be drawn.
    fn sheet(&mut self, index: usize) -> Option<Sheet>;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ending {
    /// So many pages are with the printer.
    Printed(usize),
    /// The user did not want it, before or while it went on.
    Stopped,
    Failed,
}

/// How far it is, for who shows it.
#[derive(Default)]
pub struct Progress {
    stop: AtomicBool,
    done: AtomicUsize,
    all: AtomicUsize,
    ending: Mutex<Option<Ending>>,
}

impl Progress {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// Pages that are done, and all of them. `None`: the user still chooses, or the pages are not counted yet.
    pub fn pages(&self) -> Option<(usize, usize)> {
        let all = self.all.load(Ordering::Relaxed);
        (all > 0).then(|| (self.done.load(Ordering::Relaxed), all))
    }

    pub fn ending(&self) -> Option<Ending> {
        *self.ending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn end(&self, ending: Ending) {
        *self.ending.lock().unwrap_or_else(PoisonError::into_inner) = Some(ending);
    }
}

static RUNNING: Mutex<Vec<JoinHandle<()>>> = Mutex::new(Vec::new());

/// Whether [`start`] can do anything.
pub fn can_print() -> bool {
    cfg!(windows)
}

/// Asks for a printer, then prints. Returns at once. `owner`: the window that waits while the user chooses. `name`: for
/// the list of the printer.
pub fn start(owner: isize, name: String, pages: Box<dyn Pages>) -> Arc<Progress> {
    let progress = Arc::new(Progress::default());
    let shown = progress.clone();
    let work = move || {
        // A page that panics must not leave the window waiting for ever.
        let print = std::panic::AssertUnwindSafe(|| print(owner, &name, pages, &shown));
        shown.end(std::panic::catch_unwind(print).unwrap_or(Ending::Failed));
    };
    match std::thread::Builder::new().name("print".into()).spawn(work) {
        Ok(thread) => {
            let mut running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
            running.retain(|thread| !thread.is_finished());
            running.push(thread);
        }
        Err(error) => {
            log::warn!("no thread to print: {error}");
            progress.end(Ending::Failed);
        }
    }
    progress
}

/// Until the printer has all it was promised. For the end of the program: without it half of a document would come out.
pub fn finish() {
    let running = std::mem::take(&mut *RUNNING.lock().unwrap_or_else(PoisonError::into_inner));
    for thread in running {
        _ = thread.join();
    }
}

#[cfg(windows)]
fn print(owner: isize, name: &str, mut pages: Box<dyn Pages>, progress: &Progress) -> Ending {
    printer::ask_and_print(owner, name, pages.as_mut(), progress).unwrap_or_else(|error| {
        log::warn!("not printed: {error}");
        Ending::Failed
    })
}

#[cfg(not(windows))]
fn print(_: isize, _: &str, _: Box<dyn Pages>, _: &Progress) -> Ending {
    Ending::Failed
}

/// Without a question, to a printer of this name that writes a file, and gives what it wrote.
#[cfg(windows)]
pub fn to_bytes(printer: &str, name: &str, pages: &mut dyn Pages) -> Option<Vec<u8>> {
    let written = printer::print_to_bytes(printer, name, pages, &Progress::default());
    written.inspect_err(|error| log::warn!("not printed: {error}")).ok()
}
