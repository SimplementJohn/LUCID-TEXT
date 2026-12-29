//! HyperGlass, the glass of rustyfiles: its own crate draws the screen behind a window, bent and frosted, below the
//! picture of the window. See `docs/decisions/0017`.

use std::sync::{Mutex, MutexGuard, PoisonError};

/// In percent, as rustyfiles has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glass {
    pub frost: u8,
    pub tint: u8,
    pub refraction: u8,
    pub saturation: u8,
}

/// What a window shows of its glass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Off,
    /// Nothing yet: a clear window would show the desktop as it is.
    Starting,
    Running,
    Failed,
}

/// The windows that have it, and whether it is the dark one.
static WINDOWS: Mutex<Vec<(isize, bool)>> = Mutex::new(Vec::new());

fn windows() -> MutexGuard<'static, Vec<(isize, bool)>> {
    WINDOWS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn state(hwnd: isize) -> State {
    match rf_glass::state(hwnd) {
        rf_glass::GlassState::Off => State::Off,
        rf_glass::GlassState::Starting => State::Starting,
        rf_glass::GlassState::Running => State::Running,
        rf_glass::GlassState::Failed(error) => {
            log::warn!("no glass: {error}");
            State::Failed
        }
    }
}

/// Also changes the glass that is there. What became of it is in [`state`], also later.
pub fn attach(hwnd: isize, is_dark: bool, glass: Glass) {
    rf_glass::set_look(rf_glass::LookParams {
        frost: glass.frost.into(),
        tint: glass.tint.into(),
        refraction: glass.refraction.into(),
        saturation: glass.saturation.into(),
    });
    // Making it anew would blink.
    if windows().contains(&(hwnd, is_dark)) && matches!(state(hwnd), State::Starting | State::Running) {
        return;
    }
    detach(hwnd);
    windows().push((hwnd, is_dark));
    rf_glass::attach(hwnd, is_dark);
}

/// Nothing for a window without glass.
pub fn detach(hwnd: isize) {
    let mut windows = windows();
    let before = windows.len();
    windows.retain(|(known, _)| *known != hwnd);
    if windows.len() < before {
        rf_glass::detach(hwnd);
    }
}
