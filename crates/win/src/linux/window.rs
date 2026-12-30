//! Windows of the program, and what the user set for all of them. GPUI talks to X11 and Wayland by itself: what it does
//! already is left to it here.

use std::path::Path;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use super::process::open;
use crate::address;

/// The number of the X window behind a GPUI window, 0 under Wayland, and when there is none (tests).
pub fn hwnd(window: &impl HasWindowHandle) -> isize {
    match window.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Xcb(handle)) => handle.window.get() as isize,
        Ok(RawWindowHandle::Xlib(handle)) => handle.window as isize,
        _ => 0,
    }
}

/// The desktop finds the logo itself, by the `app_id` of the window: `lucid-text`, as the name of the `.desktop` file.
pub fn set_app_icon(_: isize) {}

/// The title bar belongs to the desktop, which has one theme for all.
pub fn set_dark_title(_: isize, _: bool) {}

/// What the system draws behind a window. Here nothing does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backdrop {
    Mica,
    MicaAlt,
    Acrylic,
}

pub fn set_backdrop(_: isize, _: Option<Backdrop>) -> bool {
    false
}

pub fn has_backdrops(_: isize) -> bool {
    false
}

/// Only Windows has rustyfiles with its add-ons.
pub fn close_programs_of(_: &Path, _: std::time::Duration) {}

/// Whether the user wants animations. GTK and KDE each have their own setting. This one is common to those who want
/// none.
pub fn has_animations() -> bool {
    std::env::var("GTK_ENABLE_ANIMATIONS").as_deref() != Ok("0")
}

/// Whether the caret blinks. The desktops have no common setting for it.
pub fn caret_blinks() -> bool {
    true
}

/// Opens a web page in the browser of the user, or a letter in the mail program. Ignores anything but http, https and
/// mailto.
pub fn open_url(url: &str) {
    if let Some(address) = address::of_web(url) {
        open(address.as_ref());
    }
}

/// Opens the folder of a file. The file managers have no common way to select the file in it.
pub fn reveal(path: &Path) {
    if let Some(folder) = path.parent().filter(|folder| folder.is_dir()) {
        open(folder.as_os_str());
    }
}

/// The program was started with a command, in a terminal: that is the answer.
pub fn ask(_: &str, _: &str) -> bool {
    true
}

/// In the terminal.
pub fn tell(_: &str, text: &str, is_good: bool) {
    if is_good {
        println!("{text}");
    } else {
        eprintln!("{text}");
    }
}

/// Does nothing here: `Window::activate_window` of GPUI asks the desktop, under X11 and Wayland.
pub fn bring_to_front(_: isize) {}
