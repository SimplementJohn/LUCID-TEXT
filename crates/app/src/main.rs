#![windows_subsystem = "windows"]

fn main() {
    let line = std::env::args_os().skip(1).map(Into::into);
    app::start(line.collect());
}
