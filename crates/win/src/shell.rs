//! What the shell of Windows does for us, each time on a thread of its own: it handles messages meanwhile. On the thread
//! of the windows they would come back into GPUI in the middle of an update, which ends the program.

use std::{
    path::{Path, PathBuf},
    thread::JoinHandle,
};

use windows::{
    Win32::{
        System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize},
        UI::{
            Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems, ShellExecuteW},
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
    core::{HSTRING, PCWSTR, w},
};

fn in_background(work: impl FnOnce() + Send + 'static) -> Option<JoinHandle<()>> {
    let started = std::thread::Builder::new().name("shell".into()).spawn(move || {
        // SAFETY: balanced below, on the same thread.
        let entered = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok();
        work();
        if entered {
            // SAFETY: after the last use of COM on this thread.
            unsafe { CoUninitialize() };
        }
    });
    started
        .inspect_err(|error| log::warn!("no thread for the shell: {error}"))
        .ok()
}

/// The caller has checked the address.
pub(crate) fn open(address: String) {
    in_background(move || execute(w!("open"), &HSTRING::from(address)));
}

/// For a program that ends right after. Never on the thread of the windows.
pub(crate) fn open_and_wait(address: String) {
    if let Some(thread) = in_background(move || execute(w!("open"), &HSTRING::from(address))) {
        _ = thread.join();
    }
}

fn execute(verb: PCWSTR, target: &HSTRING) {
    // SAFETY: every string ends with a NUL and outlives the call.
    let result = unsafe { ShellExecuteW(None, verb, target, None, None, SW_SHOWNORMAL) };
    // Windows says so.
    if result.0 as usize <= 32 {
        log::warn!("Windows does not open it: {}", result.0 as usize);
    }
}

/// The folder of a file, with the file selected.
pub(crate) fn reveal(path: &Path) {
    let path = plain(path);
    in_background(move || {
        // SAFETY: the string ends with a NUL. The list is ours to free, and null when there is no such file.
        let shown = unsafe {
            let item = ILCreateFromPathW(&HSTRING::from(path.as_path()));
            let shown = !item.is_null() && SHOpenFolderAndSelectItems(item, None, 0).is_ok();
            ILFree(Some(item));
            shown
        };
        // "explore" only opens folders: it never runs a program.
        if !shown && let Some(folder) = path.parent().filter(|folder| folder.is_dir()) {
            execute(w!("explore"), &HSTRING::from(folder));
        }
    });
}

/// The shell does not know the form that `canonicalize` gives.
fn plain(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{share}").into();
    }
    text.strip_prefix(r"\\?\").map_or_else(|| path.into(), PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shell_gets_paths_it_knows() {
        let plain = |path: &str| plain(Path::new(path)).display().to_string();
        assert_eq!(plain(r"\\?\C:\a\b.md"), r"C:\a\b.md");
        assert_eq!(plain(r"\\?\UNC\server\share\b.md"), r"\\server\share\b.md");
        assert_eq!(plain(r"\\server\share\b.md"), r"\\server\share\b.md");
        assert_eq!(plain(r"C:\a\b.md"), r"C:\a\b.md");
    }
}
