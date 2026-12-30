//! Windows of the program, and what the user set for all of them. Call these on the thread of the window.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, WAIT_OBJECT_0, WPARAM},
        Graphics::Dwm::{
            DWM_SYSTEMBACKDROP_TYPE, DWMSBT_AUTO, DWMSBT_MAINWINDOW, DWMSBT_TABBEDWINDOW, DWMSBT_TRANSIENTWINDOW,
            DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmExtendFrameIntoClientArea,
            DwmGetWindowAttribute, DwmSetWindowAttribute,
        },
        System::{
            LibraryLoader::GetModuleHandleW,
            Threading::{
                OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
                QueryFullProcessImageNameW, WaitForSingleObject,
            },
        },
        UI::{
            Controls::MARGINS,
            HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
            WindowsAndMessaging::{
                EnumWindows, GetCaretBlinkTime, GetWindowThreadProcessId, ICON_BIG, ICON_SMALL, IDYES, IMAGE_ICON,
                IsIconic, IsWindowVisible, LR_DEFAULTCOLOR, LoadImageW, MB_ICONERROR, MB_ICONINFORMATION,
                MB_ICONQUESTION, MB_SETFOREGROUND, MB_YESNO, MESSAGEBOX_RESULT, MESSAGEBOX_STYLE, MessageBoxW,
                PostMessageW, SM_CXICON, SM_CXSMICON, SPI_GETCLIENTAREAANIMATION, SW_RESTORE,
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SendMessageW, SetForegroundWindow, ShowWindow,
                SystemParametersInfoW, WM_CLOSE, WM_SETICON,
            },
        },
    },
    core::{BOOL, HSTRING, PCWSTR, PWSTR},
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

/// What Windows draws behind a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backdrop {
    Mica,
    MicaAlt,
    Acrylic,
}

/// Windows 11 has them since 22H2.
pub fn has_backdrops(hwnd: isize) -> bool {
    let mut kind = DWMSBT_AUTO;
    // SAFETY: the buffer has the size given with it; an invalid window makes the call fail.
    unsafe {
        DwmGetWindowAttribute(
            handle(hwnd),
            DWMWA_SYSTEMBACKDROP_TYPE,
            (&raw mut kind).cast(),
            size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
        )
    }
    .is_ok()
}

/// Also puts it behind the content, not only behind the title bar. `false`: this Windows has none, before 11 22H2, and
/// the window must not be transparent.
pub fn set_backdrop(hwnd: isize, backdrop: Option<Backdrop>) -> bool {
    let kind = match backdrop {
        None => DWMSBT_AUTO,
        Some(Backdrop::Mica) => DWMSBT_MAINWINDOW,
        Some(Backdrop::MicaAlt) => DWMSBT_TABBEDWINDOW,
        Some(Backdrop::Acrylic) => DWMSBT_TRANSIENTWINDOW,
    };
    // -1: the whole window.
    let margin = if backdrop.is_some() { -1 } else { 0 };
    let margins = MARGINS {
        cxLeftWidth: margin,
        cxRightWidth: margin,
        cyTopHeight: margin,
        cyBottomHeight: margin,
    };
    // SAFETY: each value has the size given with it; an invalid window makes the calls fail.
    unsafe {
        DwmSetWindowAttribute(
            handle(hwnd),
            DWMWA_SYSTEMBACKDROP_TYPE,
            (&raw const kind).cast(),
            size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
        )
        .and_then(|()| DwmExtendFrameIntoClientArea(handle(hwnd), &margins))
        .is_ok()
    }
}

/// Asks the windows of the programs in this folder to close, as their cross does, and waits until these programs have
/// ended. Ours is not asked.
pub fn close_programs_of(folder: &Path, patience: Duration) {
    unsafe extern "system" fn add(hwnd: HWND, found: LPARAM) -> BOOL {
        // SAFETY: the address of the list below, which outlives the call of EnumWindows.
        let found = unsafe { &mut *(found.0 as *mut Vec<HWND>) };
        // SAFETY: any window may be asked.
        if unsafe { IsWindowVisible(hwnd) }.as_bool() {
            found.push(hwnd);
        }
        BOOL(1)
    }
    let mut windows: Vec<HWND> = Vec::new();
    // SAFETY: `add` runs before the call returns.
    _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut windows as isize)) };
    let until = Instant::now() + patience;
    let mut asked = Vec::new();
    for hwnd in windows {
        let mut id = 0;
        // SAFETY: writes the number of the process. A window that is gone leaves 0.
        unsafe { GetWindowThreadProcessId(hwnd, Some(&raw mut id)) };
        if id == 0 || id == std::process::id() {
            continue;
        }
        let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
        // SAFETY: the handle is closed below.
        let Ok(process) = (unsafe { OpenProcess(access, false, id) }) else {
            continue;
        };
        let mut name = [0_u16; 1024];
        let mut length = name.len() as u32;
        // SAFETY: writes in a buffer whose length it is given.
        let named = unsafe {
            QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(name.as_mut_ptr()), &raw mut length)
        };
        let program = PathBuf::from(String::from_utf16_lossy(&name[..length as usize]));
        if named.is_ok() && program.starts_with(folder) {
            // SAFETY: a message without addresses.
            _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            asked.push(process);
        } else {
            // SAFETY: opened above, not used again.
            _ = unsafe { CloseHandle(process) };
        }
    }
    for process in asked {
        let left = until.saturating_duration_since(Instant::now()).as_millis() as u32;
        // SAFETY: opened above, not used again.
        unsafe {
            if WaitForSingleObject(process, left) != WAIT_OBJECT_0 {
                log::warn!("a window did not close");
            }
            _ = CloseHandle(process);
        }
    }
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
