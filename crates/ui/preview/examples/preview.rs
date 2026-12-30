//! Shows a file: `preview <file> [line] [hex]`. A Markdown text as it looks, else its bytes.

// No console window beside the one to look at.
#![windows_subsystem = "windows"]

use std::path::{Path, PathBuf};

use gpui_kit::*;
use preview::{HexView, Preview, PreviewEvent};
use ropey::Rope;

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| arguments.iter().any(|argument| argument == name);
    let Some(path) = arguments.first().map(PathBuf::from) else {
        return;
    };
    let line = arguments.iter().find_map(|argument| argument.parse().ok());
    let Ok(bytes) = std::fs::read(&path) else {
        return;
    };
    let text = String::from_utf8(bytes).map_err(|error| error.into_bytes());
    let content = match text {
        Ok(text) if !has("hex") => Ok(text),
        Ok(text) => Err(text.into_bytes()),
        Err(bytes) => Err(bytes),
    };
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let bounds = Bounds::centered(None, size(px(1000.), px(900.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..WindowOptions::default()
        };
        match content {
            Err(bytes) => gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| {
                    let view = HexView::new(bytes.into(), cx);
                    window.focus(&view.focus_handle(cx), cx);
                    view
                })
            })
            .detach_and_log_err(cx),
            Ok(text) => gpui_kit::open_window(options, cx, move |window, cx| {
                let view = cx.new(|cx| {
                    let mut view = Preview::new(window, cx);
                    let base = path.parent().map(Path::to_owned);
                    view.set_text(Rope::from_str(&text), base, cx);
                    if let Some(line) = line {
                        view.scroll_to_line(line, cx);
                    }
                    window.focus(&view.focus_handle(cx), cx);
                    view
                });
                cx.subscribe(&view, |_, event, _| match event {
                    PreviewEvent::Write { .. } | PreviewEvent::Check(_) => println!("{event:?}"),
                    PreviewEvent::Scrolled(line) => println!("line {line}"),
                    PreviewEvent::Open(address) => println!("open {address}"),
                })
                .detach();
                view
            })
            .detach_and_log_err(cx),
        }
    });
}
