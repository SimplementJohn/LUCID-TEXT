use std::{
    ffi::OsStr,
    process::{Command, Stdio},
};

/// `xdg-open` and the like, without a word in our terminal.
pub(crate) fn command(program: &str) -> Command {
    let mut command = Command::new(program);
    // An AppImage adds its own libraries: other programs must not take them.
    command.env_remove("LD_LIBRARY_PATH");
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command
}

pub(crate) fn open(target: &OsStr) {
    match command("xdg-open").arg(target).spawn() {
        // Waits, or the finished program would stay in the list of the system.
        Ok(mut child) => _ = std::thread::spawn(move || child.wait()),
        Err(error) => log::warn!("the desktop does not open it: {:?}", error.kind()),
    }
}
