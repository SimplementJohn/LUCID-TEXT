//! The editor alone in a window: `editor [file] [find] [replace] [goto] [wrap] [line=N] [keys=K,K] [ink] [measure]`.
//! `keys`: presses them, as `keys=ctrl-d,ctrl-d,x`.
//! `ink`: types by itself, to look at the letters on their way. `measure`: prints how long the given file, or a text
//! of 100 MB, takes to open, to edit in its middle and to prepare for each frame, then ends.

use std::{
    fmt::Write as _,
    path::Path,
    time::{Duration, Instant},
};

use editor::{Editor, Rope};
use gpui_kit::{
    component::{Theme, ThemeMode},
    *,
};
use syntax::Language;

/// About 100 MB of lines that are all different.
fn big_text() -> String {
    let mut text = String::with_capacity(101 << 20);
    let mut line = 0usize;
    while text.len() < 100 << 20 {
        line += 1;
        _ = writeln!(
            text,
            "{line:08} the quick brown fox jumps over the lazy dog, café {}",
            line * 7919
        );
    }
    text
}

fn main() -> std::io::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| arguments.iter().any(|argument| argument == name);
    let [find, replace, goto, wrap, ink, measure] = ["find", "replace", "goto", "wrap", "ink", "measure"].map(has);
    let line = arguments
        .iter()
        .find_map(|one| one.strip_prefix("line=")?.parse::<f32>().ok());
    let keys = arguments.iter().find_map(|one| one.strip_prefix("keys="));
    // They are only read as long as the program runs.
    let keys: &'static str = keys.unwrap_or_default().to_owned().leak();
    let path = arguments.iter().find(|one| Path::new(one).is_file());

    let content = match path {
        Some(path) => std::fs::read_to_string(path)?.replace("\r\n", "\n"),
        None if measure => big_text(),
        None => String::new(),
    };
    let started = Instant::now();
    let text = Rope::from_str(&content);
    if measure {
        println!("rope of {} MB: {:?}", content.len() >> 20, started.elapsed());
    }
    let first_line = content.lines().next().unwrap_or_default();
    let language = Language::of(path.map(Path::new), first_line);
    drop(content);

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            editor::init(cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size(px(900.), px(600.)), cx)),
                ..WindowOptions::default()
            };
            let opened = Instant::now();
            let window = gpui_kit::open_window(options, cx, move |window, cx| {
                window.set_window_title("Editor");
                let editor = cx.new(|cx| {
                    let mut editor = Editor::new(text, window, cx);
                    editor.set_language(language, cx);
                    editor.set_wrap(wrap, cx);
                    if let Some(line) = line {
                        editor.set_top_line(line, cx);
                    }
                    if find || replace {
                        editor.show_find(replace, window, cx);
                    } else if goto {
                        editor.show_goto(window, cx);
                    } else {
                        editor.focus_handle(cx).focus(window, cx);
                    }
                    editor
                });
                if measure {
                    println!("editor and its window: {:?}", opened.elapsed());
                }
                editor
            });
            cx.on_window_closed(|cx, _| cx.quit()).detach();
            cx.spawn(async move |cx| {
                let Ok((window, editor)) = window.await else { return };
                for name in keys.split(',').filter(|name| !name.is_empty()) {
                    wait(60, cx).await;
                    let Ok(key) = Keystroke::parse(name) else { continue };
                    let pressed = |_, window: &mut Window, cx: &mut App| _ = window.dispatch_keystroke(key, cx);
                    _ = window.update(cx, pressed);
                }
                if measure {
                    measurements(window, &editor, cx).await;
                    cx.update(|cx| cx.quit());
                } else if ink {
                    type_softly(window, &editor, cx).await;
                }
            })
            .detach();
        });
    Ok(())
}

async fn wait(milliseconds: u64, cx: &AsyncApp) {
    cx.background_executor()
        .timer(Duration::from_millis(milliseconds))
        .await;
}

async fn type_softly(window: AnyWindowHandle, editor: &Entity<Editor>, cx: &mut AsyncApp) {
    for letter in "the quick brown fox jumps ".chars().cycle() {
        wait(70, cx).await;
        let typed = window.update(cx, |_, window, cx| {
            editor.update(cx, |editor, cx| {
                editor.replace_text_in_range(None, letter.encode_utf8(&mut [0; 4]), window, cx);
            });
        });
        if typed.is_err() {
            return;
        }
    }
}

async fn measurements(window: AnyWindowHandle, editor: &Entity<Editor>, cx: &mut AsyncApp) {
    wait(500, cx).await;
    let frame = |cx: &mut AsyncApp| editor.read_with(cx, |editor, _| editor.preparation());
    println!("a frame at the start: {:?}", frame(cx));
    let middle = editor.read_with(cx, |editor, _| editor.text().len() / 2);
    editor.update(cx, |editor, cx| editor.set_caret_offset(middle, cx));
    wait(300, cx).await;
    println!(
        "the first frame in the middle, or one of its next ones: {:?}",
        frame(cx)
    );
    let mut edits = Vec::new();
    let mut frames = Vec::new();
    for _ in 0..50 {
        let edit = window.update(cx, |_, window, cx| {
            let started = Instant::now();
            editor.update(cx, |editor, cx| editor.replace_text_in_range(None, "x", window, cx));
            started.elapsed()
        });
        edits.extend(edit);
        wait(30, cx).await;
        frames.push(frame(cx));
    }
    for (name, mut times) in [("an edit in the middle", edits), ("the frame after it", frames)] {
        times.sort();
        if let (Some(middle), Some(last)) = (times.get(times.len() / 2), times.last()) {
            println!("{name}: {middle:?}, at most {last:?}");
        }
    }
    for wrap in [true, false] {
        editor.update(cx, |editor, cx| editor.set_wrap(wrap, cx));
        let mut frames = Vec::new();
        for step in 0..60 {
            let line = step as f32 * 1003.7;
            editor.update(cx, |editor, cx| editor.set_top_line(line, cx));
            wait(20, cx).await;
            frames.push(frame(cx));
        }
        frames.sort();
        println!(
            "a frame of other lines, wrap {wrap}: {:?}, at most {:?}",
            frames[30], frames[59]
        );
    }
}
