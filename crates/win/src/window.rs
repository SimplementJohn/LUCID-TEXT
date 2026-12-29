//! Windows of the program, and what the user set for all of them. Call these on the thread of the window.

use std::{
    collections::HashMap,
    path::Path,
    sync::{Mutex, PoisonError},
};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
            WindowsAndMessaging::{
                GetCaretBlinkTime, ICON_BIG, ICON_SMALL, IDYES, IMAGE_ICON, IsIconic, LR_DEFAULTCOLOR, LoadImageW,
                MB_ICONERROR, MB_ICONINFORMATION, MB_ICONQUESTION, MB_SETFOREGROUND, MB_YESNO, MESSAGEBOX_RESULT,
                MESSAGEBOX_STYLE, MessageBoxW, SM_CXICON, SM_CXSMICON, SPI_GETCLIENTAREAANIMATION, SW_RESTORE,
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SendMessageW, SetForegroundWindow, ShowWindow,
                SystemParametersInfoW, WM_SETICON,
            },
        },
    },
    core::{BOOL, HSTRING, PCWSTR},
};

use crate::{address, shell};

/// The HWND behind a GPUI window, 0 when there is none (tests).
pub fn hwnd(window: &impl HasWindowHandle) -> isize {
    match window.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
        _ => 0,
    }
}

fn handle(hwnd: isize) -> HWND {
    HWND(hwnd as *mut _)
}

/// Sets the title bar and taskbar icon to the logo, when the program carries it: examples and tests do not.
pub fn set_app_icon(hwnd: isize) {
    let hwnd = handle(hwnd);
    // SAFETY: plain queries and messages; the icons are never destroyed, so the window can keep them.
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        if dpi == 0 {
            return;
        }
        for (kind, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
            if let Some(icon) = app_icon(GetSystemMetricsForDpi(metric, dpi)) {
                SendMessageW(hwnd, WM_SETICON, Some(WPARAM(kind as usize)), Some(LPARAM(icon)));
            }
        }
    }
}

/// Icons shared by every window, one per size, kept until the process ends.
fn app_icon(size: i32) -> Option<isize> {
    static ICONS: Mutex<Option<HashMap<i32, isize>>> = Mutex::new(None);
    let mut icons = ICONS.lock().unwrap_or_else(PoisonError::into_inner);
    let icons = icons.get_or_insert_default();
    if let Some(&icon) = icons.get(&size) {
        return Some(icon);
    }
    // Resource 1, see crates/app/assets/icon/app.rc.
    let name = PCWSTR(std::ptr::without_provenance(1));
    // SAFETY: a number instead of a name is allowed here, and the program stays loaded.
    let icon = unsafe {
        let program = GetModuleHandleW(None).ok()?;
        LoadImageW(Some(program.into()), name, IMAGE_ICON, size, size, LR_DEFAULTCOLOR).ok()?
    };
    icons.insert(size, icon.0 as isize);
    Some(icon.0 as isize)
}

/// The title bar, dark or light whatever Windows is.
pub fn set_dark_title(hwnd: isize, dark: bool) {
    let dark = BOOL::from(dark);
    // SAFETY: the value has the size given with it; an invalid window makes the call fail.
    _ = unsafe {
        DwmSetWindowAttribute(
            handle(hwnd),
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const dark).cast(),
            size_of::<BOOL>() as u32,
        )
    };
}

/// Whether the user wants animations.
pub fn has_animations() -> bool {
    let mut on = BOOL(1);
    // SAFETY: the output is a BOOL, as this query asks for. On failure it stays at true.
    _ = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    on.as_bool()
}

/// Whether the caret blinks.
pub fn caret_blinks() -> bool {
    // SAFETY: a plain query. It says `INFINITE` for a caret that stays.
    unsafe { GetCaretBlinkTime() != u32::MAX }
}

/// Opens a web page in the browser of the user, or a letter in the mail program. Ignores anything but http, https and
/// mailto: the shell would run it.
pub fn open_url(url: &str) {
    if let Some(address) = address::of_web(url) {
        shell::open(address);
    }
}

/// Shows a file in the file manager. Never opens it.
pub fn reveal(path: &Path) {
    shell::reveal(path);
}

/// Restored if it was minimized. From a task: GPUI must not be updating.
pub fn bring_to_front(hwnd: isize) {
    let hwnd = handle(hwnd);
    // SAFETY: plain window calls; Windows may refuse the foreground.
    unsafe {
        if IsIconic(hwnd).as_bool() {
            _ = ShowWindow(hwnd, SW_RESTORE);
        }
        _ = SetForegroundWindow(hwnd);
    }
}

/// A question of a program that has no window of its own. Waits for the answer.
pub fn ask(title: &str, text: &str) -> bool {
    message(title, text, MB_YESNO | MB_ICONQUESTION) == IDYES
}

/// The same, with nothing to answer.
pub fn tell(title: &str, text: &str, is_good: bool) {
    message(title, text, if is_good { MB_ICONINFORMATION } else { MB_ICONERROR });
}

fn message(title: &str, text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    // SAFETY: both texts end with a NUL and outlive the call.
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            &HSTRING::from(title),
            style | MB_SETFOREGROUND,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_invalid_window_is_ignored() {
        for hwnd in [0, 1] {
            set_app_icon(hwnd);
            set_dark_title(hwnd, true);
            bring_to_front(hwnd);
        }
        // A test has no logo.
        assert_eq!(app_icon(16), None);
    }
}
