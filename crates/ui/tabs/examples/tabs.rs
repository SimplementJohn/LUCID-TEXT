//! The bar with made-up tabs: `tabs [number] [forget] [list] [carry] [hint]`. It does what is asked, and prints it.
//! `list`: the list of all the tabs is open. `carry`: a tab is being moved. `hint`: the mouse is on the last button.

// No console window beside the one to look at.
#![windows_subsystem = "windows"]

use std::time::Duration;

use gpui_kit::*;
use tabs::{HEIGHT, Tab, TabBar, TabEvent};
use ui_kit::theme;

const TITLES: [&str; 6] = [
    "README.md",
    "main.rs",
    "Notes de la réunion du 3 mars avec toute l’équipe.md",
    "sans titre",
    "serveur.log",
    "日本語.txt",
];

struct Example {
    bar: Entity<TabBar>,
    tabs: Vec<Tab>,
    active: u64,
}

impl Example {
    fn show(&mut self, cx: &mut Context<Self>) {
        let (tabs, active) = (self.tabs.clone(), self.active);
        self.bar.update(cx, |bar, cx| bar.set_tabs(tabs, active, cx));
    }

    fn act(&mut self, _: Entity<TabBar>, event: &TabEvent, cx: &mut Context<Self>) {
        println!("{event:?}");
        match *event {
            TabEvent::Select(id) => self.active = id,
            TabEvent::Close(id) => {
                self.tabs.retain(|tab| tab.id != id);
                if self.active == id {
                    self.active = self.tabs.last().map_or(0, |tab| tab.id);
                }
            }
            TabEvent::Move { id, to } => {
                if let Some(from) = self.tabs.iter().position(|tab| tab.id == id) {
                    let tab = self.tabs.remove(from);
                    self.tabs.insert(to, tab);
                }
            }
            TabEvent::New => {
                let id = self.tabs.iter().map(|tab| tab.id).max().unwrap_or(0) + 1;
                self.tabs.push(tab(id));
                self.active = id;
            }
            TabEvent::Update => println!("update"),
            TabEvent::Forget(_) | TabEvent::AutoSave(_) => {}
        }
        self.show(cx);
    }
}

fn tab(id: u64) -> Tab {
    let title = TITLES[id as usize % TITLES.len()];
    Tab {
        id,
        title: title.into(),
        hint: format!("C:\\Exemple\\Projet {id}\\{title}").into(),
        modified: id % 3 == 1,
    }
}

impl Render for Example {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(theme::ground()).child(self.bar.clone())
    }
}

/// Presses the left button, and lets go only without a place to go to.
fn press(position: Point<Pixels>, to: Option<Point<Pixels>>, window: &mut Window, cx: &mut App) {
    let down = MouseDownEvent {
        position,
        click_count: 1,
        ..Default::default()
    };
    window.dispatch_event(PlatformInput::MouseDown(down), cx);
    let Some(to) = to else {
        let up = MouseUpEvent {
            position,
            click_count: 1,
            ..Default::default()
        };
        window.dispatch_event(PlatformInput::MouseUp(up), cx);
        return;
    };
    for position in [position + point(px(10.), px(0.)), to] {
        point_at(position, Some(MouseButton::Left), window, cx);
    }
}

fn point_at(position: Point<Pixels>, pressed_button: Option<MouseButton>, window: &mut Window, cx: &mut App) {
    let along = MouseMoveEvent {
        position,
        pressed_button,
        ..Default::default()
    };
    window.dispatch_event(PlatformInput::MouseMove(along), cx);
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| arguments.iter().any(|argument| argument == name);
    let (forget, list, carry, hint) = (has("forget"), has("list"), has("carry"), has("hint"));
    let count = arguments.iter().find_map(|argument| argument.parse().ok()).unwrap_or(4);
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let bounds = Bounds::centered(None, size(px(1000.), px(320.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            // The user may be typing elsewhere.
            focus: false,
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, move |window, cx| {
            // A mouse of its own, so that a picture can be taken without the real one.
            window
                .spawn(cx, async move |cx| {
                    cx.background_executor().timer(Duration::from_millis(500)).await;
                    _ = cx.update(|window, cx| {
                        let right = window.viewport_size().width;
                        let middle = px(HEIGHT / 2.);
                        if list {
                            press(point(right - px(48.), middle), None, window, cx);
                        }
                        if carry {
                            let to = point(px(560.), middle + px(6.));
                            press(point(px(100.), middle), Some(to), window, cx);
                        }
                        if hint {
                            point_at(point(right - px(18.), middle), None, window, cx);
                        }
                    });
                })
                .detach();
            cx.new(|cx| {
                let bar = cx.new(TabBar::new);
                bar.update(cx, |bar, cx| bar.set_forget(forget, cx));
                cx.subscribe(&bar, Example::act).detach();
                let mut example = Example {
                    bar,
                    tabs: (1..=count).map(tab).collect(),
                    active: count.min(3),
                };
                example.show(cx);
                example
            })
        })
        .detach_and_log_err(cx);
    });
}
