//! LUCID-TEXT: starts the program, opens its window, and connects the views.

mod add_on;
mod arguments;
mod autosave;
mod command;
mod demo;
mod dialog;
mod document;
mod early;
mod menu;
mod notice;
mod part;
mod printing;
mod saving;
mod session;
mod settings;
mod setup;
mod side;
mod starts;
mod status;
mod strip;
#[cfg(test)]
mod tests;
mod updates;
mod wizard;
mod workspace;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    time::Instant,
};

use files::{Preferences, Store};
use gpui_kit::*;
use ui_kit::tr;
use win::{
    i18n::Language,
    single_instance::{self, Start},
};

pub use arguments::{Arguments, Demo};
use early::Early;
use starts::{Line, Starts};
use workspace::Workspace;

pub const NAME: &str = "LUCID-TEXT";
/// Of the messages between two starts.
const PROGRAM: &str = "LucidText";

pub fn version() -> &'static str {
    env!("LUCID_TEXT_VERSION")
}

pub fn logo() -> Arc<Image> {
    static LOGO: std::sync::LazyLock<Arc<Image>> = std::sync::LazyLock::new(|| {
        let bytes = include_bytes!("../assets/icon/lucid-text-256.png");
        Arc::new(Image::from_bytes(ImageFormat::Png, bytes.to_vec()))
    });
    LOGO.clone()
}

pub fn start(line: Vec<PathBuf>) {
    let started = Instant::now();
    let folder = std::env::current_dir().unwrap_or_default();
    let line = if add_on::is_running() {
        add_on::own_part(line)
    } else {
        line
    };
    let arguments = Arguments::read(&line, &folder);
    if add_on::is_running() && arguments.uninstall {
        return add_on::uninstall();
    }
    if arguments.version {
        println!("{NAME} {}", version());
        return;
    }
    // Pictures do not depend on what the user has chosen.
    let is_alone = arguments.demo.is_some() || arguments.measure;
    let store = if is_alone { None } else { Store::for_user().ok() };
    let preferences = store.as_ref().map(Store::preferences).unwrap_or_default();
    if let Some(told) = add_on::told() {
        win::i18n::follow(told.language);
    }
    let chosen = preferences.language.as_deref().and_then(Language::of);
    if let Some(language) = arguments.language.or(chosen) {
        win::i18n::choose(language);
    }
    if arguments.uninstall {
        setup::uninstall(arguments.quiet);
        return;
    }
    match arguments.demo {
        Some(Demo::Setup) => return wizard::run(wizard::Page::Welcome, true),
        Some(Demo::Uninstall) => return wizard::run(wizard::Page::Remove, true),
        _ => {}
    }
    let is_setup = !add_on::is_running() && std::env::current_exe().is_ok_and(|program| setup::is_setup(&program));
    if arguments.install || (is_setup && arguments.demo.is_none() && !arguments.measure) {
        setup::install(arguments.quiet);
        return;
    }
    files::set_replace(win::files::replace_file, win::files::is_shared);
    let mut starts = None;
    if !is_alone {
        let files: Vec<String> = arguments
            .files
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        let line = Line::default();
        let sender = line.clone();
        let tell = move |line: Vec<String>| sender.send(line.into_iter().map(PathBuf::from).collect());
        match single_instance::start(PROGRAM, &files, tell) {
            Start::Sent => return,
            Start::Alone(receiver) => {
                starts = receiver.map(|receiver| Starts {
                    _receiver: receiver,
                    line,
                });
            }
        }
    }
    // Until the end of the program.
    let owner = store.as_ref().and_then(Store::own);
    // The grammars are ready when the first file needs them.
    std::thread::spawn(syntax::prepare);
    // Another one that cannot be reached has the tabs, as one that runs with more rights.
    let store = store.filter(|_| owner.is_some());
    let kept = store.clone().filter(|_| !preferences.forget_tabs);
    let early = Early::new(kept, &arguments.files).start();
    let begin = Begin {
        arguments,
        preferences,
        store,
        starts,
        early,
        started,
    };
    run(begin);
    drop(owner);
    // Only now: it reads the tabs this one has written, and it must not give its files to it.
    if let Some(Next { program, files }) = NEXT.lock().unwrap_or_else(PoisonError::into_inner).take()
        && let Err(error) = std::process::Command::new(program).arg("--").args(files).spawn()
    {
        log::error!("the other program does not start: {error}");
        let text = tr(
            "LUCID-TEXT est en place, mais ne démarre pas. Lancez-le depuis le menu de vos applications.",
            "LUCID-TEXT is in place, but does not start. Start it from the menu of your applications.",
        );
        win::window::tell(NAME, text, false);
    }
    // The window is gone, but a printer still waits for its pages.
    win::print::finish();
}

/// The program that goes on after this one, with these files.
pub struct Next {
    pub program: PathBuf,
    pub files: Vec<PathBuf>,
}

static NEXT: Mutex<Option<Next>> = Mutex::new(None);

pub fn go_on_with(next: Next) {
    *NEXT.lock().unwrap_or_else(PoisonError::into_inner) = Some(next);
}

/// What the window needs.
struct Begin {
    arguments: Arguments,
    preferences: Preferences,
    store: Option<Store>,
    starts: Option<Starts>,
    early: Early,
    started: Instant,
}

fn run(begin: Begin) {
    let application = gpui_kit::application().with_quit_mode(QuitMode::LastWindowClosed);
    application.run(move |cx| {
        start_widgets(cx);
        command::bind_keys(cx);
        editor::init(cx);
        open(begin, cx);
    });
}

/// The search bar uses the fields of GPUI Component.
fn start_widgets(cx: &mut App) {
    use component::{Theme, ThemeRegistry};
    // It looks for a font that no computer has when its theme names none: a quarter of a second at each start. Any
    // other spelling than its own default counts as a name, and systems do not tell capital letters from small ones.
    let mut theme = Theme::default();
    theme.font_family = ui_kit::fonts::text().into();
    theme.mono_font_family = ui_kit::fonts::MONO.to_lowercase().into();
    cx.set_global(theme);
    gpui_kit::init(cx);
    let themes = ThemeRegistry::global(cx);
    let (dark, light) = (
        themes.default_dark_theme().clone(),
        themes.default_light_theme().clone(),
    );
    let theme = Theme::global_mut(cx);
    (theme.dark_theme, theme.light_theme) = (dark, light);
    ui_kit::host::start_widgets(cx);
}

fn open(begin: Begin, cx: &mut App) {
    let Begin {
        arguments,
        preferences,
        store,
        starts,
        early,
        started,
    } = begin;
    let options = WindowOptions {
        window_bounds: Some(bounds(&preferences, cx)),
        titlebar: Some(TitlebarOptions {
            title: Some(NAME.into()),
            ..Default::default()
        }),
        window_min_size: Some(size(px(420.), px(260.))),
        app_id: Some("lucid-text".into()),
        ..Default::default()
    };
    let measures = arguments.measure;
    let opened = gpui_kit::open_window(options, cx, move |window, cx| {
        cx.new(|cx| Workspace::new(arguments, preferences, store, starts, early, window, cx))
    });
    cx.spawn(async move |cx| {
        let (window, workspace) = match opened.await {
            Ok(opened) => opened,
            Err(error) => {
                log::error!("the window does not open: {error:#}");
                cx.update(|cx| cx.quit());
                return;
            }
        };
        let hwnd = window.update(cx, |_, window, _| win::window::hwnd(window));
        // Windows calls GPUI back in these: no update may be running.
        if let Ok(hwnd) = hwnd {
            win::window::set_app_icon(hwnd);
        }
        let (look, behind) = workspace.read_with(cx, |workspace, _| (workspace.look(), workspace.behind()));
        ui_kit::host::dress(look.as_ref(), behind, &window, cx);
        if measures {
            _ = window.update(cx, |_, window, _| {
                window.on_next_frame(move |_, cx| {
                    println!("{:.0} ms", started.elapsed().as_secs_f64() * 1000.);
                    cx.quit();
                });
            });
        }
    })
    .detach();
}

/// Of a window that has no place yet.
const FIRST_SIZE: Size<Pixels> = size(px(1080.), px(700.));

/// Where the window was, unless that monitor is gone. Never over the whole screen: an editor opens beside the rest.
fn bounds(preferences: &Preferences, cx: &App) -> WindowBounds {
    let saved = preferences.window.map(|[x, y, width, height]| {
        let length = |value: i32| px(value as f32);
        Bounds::new(point(length(x), length(y)), size(length(width), length(height)))
    });
    let displays: Vec<_> = cx.displays().iter().map(|display| display.bounds()).collect();
    if let Some(saved) = saved.filter(|saved| is_usable(*saved, &displays)) {
        return WindowBounds::Windowed(saved);
    }
    let most = cx
        .primary_display()
        .map(|display| display.bounds().size.map(|side| side * 0.8));
    let most = most.unwrap_or(FIRST_SIZE);
    let first = size(FIRST_SIZE.width.min(most.width), FIRST_SIZE.height.min(most.height));
    WindowBounds::centered(None, first, cx)
}

/// Its title can be reached, and it leaves something of the screen.
fn is_usable(window: Bounds<Pixels>, displays: &[Bounds<Pixels>]) -> bool {
    let title = Bounds::new(window.origin, size(window.size.width, px(40.)));
    window.size.width >= px(300.)
        && window.size.height >= px(200.)
        && displays.iter().any(|display| {
            let common = display.intersect(&title);
            let fills =
                window.size.width >= display.size.width * 0.9 && window.size.height >= display.size.height * 0.85;
            common.size.width >= px(100.) && common.size.height >= px(20.) && !fills
        })
}

#[cfg(test)]
mod window_tests {
    // Not the one of GPUI.
    use core::prelude::v1::test;

    use super::*;

    #[test]
    fn a_window_as_large_as_the_screen_is_not_opened_again() {
        let place =
            |x: f32, y: f32, width: f32, height: f32| Bounds::new(point(px(x), px(y)), size(px(width), px(height)));
        let displays = [place(0., 0., 1920., 1080.), place(1920., 0., 1280., 1024.)];
        assert!(is_usable(place(100., 80., 1200., 800.), &displays));
        // One half of the screen was chosen by hand.
        assert!(is_usable(place(960., 0., 960., 1040.), &displays));
        assert!(is_usable(place(2000., 50., 900., 700.), &displays));
        assert!(!is_usable(place(-8., -8., 1936., 1056.), &displays));
        assert!(!is_usable(place(0., 0., 1920., 1000.), &displays));
        assert!(!is_usable(place(4000., 50., 900., 700.), &displays));
        assert!(!is_usable(place(100., 100., 90., 20.), &displays));
    }
}
