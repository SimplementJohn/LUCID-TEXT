//! What the program looks like when it does not have its own colours: another theme, or the one of rustyfiles with its font,
//! the size of its texts and the material of its windows. `app` chooses it, `theme` and `fonts` give it to the views.

use std::{
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicU32, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

use gpui_kit::*;
use win::{
    glass::{Glass, State},
    window::Backdrop,
};

use crate::{fonts, theme, tr};

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub is_dark: bool,
    /// Ours when empty.
    pub font: String,
    pub text_percent: u32,
    pub window: Rgba,
    pub content: Rgba,
    pub card: Rgba,
    pub text: Rgba,
    pub text_secondary: Rgba,
    pub accent: Rgba,
    pub accent_text: Rgba,
    pub hover: Rgba,
    pub pressed: Rgba,
    pub danger: Rgba,
}

/// What shows through the bars.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    Mica,
    MicaAlt,
    Acrylic,
    /// HyperGlass, the glass of rustyfiles.
    Glass,
}

impl Material {
    /// Those the user can choose. rustyfiles may tell the other one.
    pub const ALL: [Self; 3] = [Self::Mica, Self::Acrylic, Self::Glass];

    /// For the preferences, and in the file of rustyfiles.
    pub fn code(self) -> &'static str {
        match self {
            Self::Mica => "mica",
            Self::MicaAlt => "mica_alt",
            Self::Acrylic => "acrylic",
            Self::Glass => "glass",
        }
    }

    pub fn of(code: &str) -> Option<Self> {
        [Self::Mica, Self::MicaAlt, Self::Acrylic, Self::Glass]
            .into_iter()
            .find(|material| material.code() == code)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Mica => "Mica",
            Self::MicaAlt => "Mica Alt",
            Self::Acrylic => tr("Acrylique", "Acrylic"),
            Self::Glass => "HyperGlass",
        }
    }
}

/// What is behind the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Behind {
    /// `None`: a solid window.
    pub material: Option<Material>,
    pub glass: Glass,
    /// How far the bars cover the glass, in percent.
    pub surface: u8,
}

impl Behind {
    pub const SOLID: Self = Self {
        material: None,
        // Those of rustyfiles at first.
        glass: Glass {
            frost: 52,
            tint: 50,
            refraction: 67,
            saturation: 62,
        },
        surface: 50,
    };

    /// How much of the colour of a bar lies over the material.
    fn wash(&self, look: Option<&Look>) -> f32 {
        if self.material == Some(Material::Glass) {
            // As the bars of rustyfiles: their text can be read whatever is behind.
            return 0.4 + 0.3 * f32::from(self.surface.min(100)) / 100.;
        }
        let told = look.map(|look| look.window.a);
        told.filter(|alpha| *alpha < 1.).unwrap_or(0.55)
    }
}

/// In percent.
static SIZE: AtomicU32 = AtomicU32::new(100);
static FONT: Mutex<&str> = Mutex::new("");

pub(crate) fn font() -> Option<&'static str> {
    Some(*FONT.lock().unwrap_or_else(PoisonError::into_inner)).filter(|font| !font.is_empty())
}

pub(crate) fn size() -> f32 {
    SIZE.load(Relaxed) as f32 / 100.
}

/// Before the first window opens. Then [`dress`] for each window. `None`: our own look.
pub fn follow(look: Option<&Look>) {
    let name = look.map_or("", |look| look.font.as_str());
    {
        let mut font = FONT.lock().unwrap_or_else(PoisonError::into_inner);
        if *font != name {
            // It changes a few times at most, when the user tries fonts, and GPUI wants names that stay.
            *font = String::leak(name.to_owned());
        }
    }
    // The bars have one height: larger letters would be cut off.
    SIZE.store(look.map_or(100, |look| look.text_percent.clamp(80, 125)), Relaxed);
    theme::follow(look, None);
}

/// Counts the calls of [`dress`]: only the last one looks after its glass.
static TURN: AtomicU32 = AtomicU32::new(0);
/// The first picture of the glass takes about 50 ms, and is looked for often until then.
const FIRST_PICTURE: Duration = Duration::from_millis(300);

/// After the glass stopped: a locked computer or a graphics card that starts again has none for a moment.
const AGAIN: [Duration; 3] = [
    Duration::from_secs(5),
    Duration::from_secs(30),
    Duration::from_secs(120),
];

/// Gives the window the title bar and the material of the look. Not while GPUI updates: Windows calls it back.
pub fn dress(look: Option<&Look>, behind: Behind, window: &AnyWindowHandle, cx: &mut AsyncApp) {
    let turn = TURN.fetch_add(1, Relaxed) + 1;
    let Ok(hwnd) = window.update(cx, |_, window, _| win::window::hwnd(window)) else {
        return;
    };
    let is_dark = look.is_none_or(|look| look.is_dark);
    win::window::set_dark_title(hwnd, is_dark);
    let backdrop = match behind.material {
        None => None,
        Some(Material::Mica) => Some(Backdrop::Mica),
        Some(Material::MicaAlt) => Some(Backdrop::MicaAlt),
        // Under the glass until it has a picture, and in its place where it does not work.
        Some(Material::Acrylic | Material::Glass) => Some(Backdrop::Acrylic),
    };
    let wash = behind.wash(look);
    if behind.material != Some(Material::Glass) {
        win::glass::detach(hwnd);
        return put_behind(look, backdrop, wash, window, cx);
    }
    // Where it cannot even start, the state below is `Failed`, and it is tried again.
    win::glass::attach(hwnd, is_dark, behind.glass);
    let mut is_shown = win::glass::state(hwnd) == State::Running;
    if is_shown {
        show_glass(look, wash, window, cx);
    } else {
        put_behind(look, backdrop, wash, window, cx);
    }
    let (look, window, mut started) = (look.cloned(), *window, Instant::now());
    let mut again = AGAIN.into_iter();
    cx.spawn(async move |cx| {
        loop {
            let pause = match is_shown {
                // It may stop later: the graphics card can go away.
                true => 1000,
                false if started.elapsed() < FIRST_PICTURE => 8,
                false => 50,
            };
            cx.background_executor().timer(Duration::from_millis(pause)).await;
            if TURN.load(Relaxed) != turn {
                break;
            }
            if window.update(cx, |_, _, _| ()).is_err() {
                win::glass::detach(hwnd);
                break;
            }
            match win::glass::state(hwnd) {
                State::Starting => {}
                State::Running if is_shown => {}
                State::Running => {
                    is_shown = true;
                    show_glass(look.as_ref(), wash, &window, cx);
                }
                State::Failed | State::Off => {
                    win::glass::detach(hwnd);
                    is_shown = false;
                    put_behind(look.as_ref(), backdrop, wash, &window, cx);
                    let Some(pause) = again.next() else { break };
                    cx.background_executor().timer(pause).await;
                    if TURN.load(Relaxed) != turn {
                        break;
                    }
                    win::glass::attach(hwnd, is_dark, behind.glass);
                    started = Instant::now();
                }
            }
        }
    })
    .detach();
}

/// A material of Windows, or a solid window: also where this Windows has no material.
fn put_behind(look: Option<&Look>, backdrop: Option<Backdrop>, wash: f32, window: &AnyWindowHandle, cx: &mut AsyncApp) {
    let hwnd = window.update(cx, |_, window, _| win::window::hwnd(window));
    let backdrop = backdrop.filter(|_| hwnd.is_ok_and(|hwnd| win::window::set_backdrop(hwnd, backdrop)));
    paint(look, backdrop, backdrop.map(|_| wash), window, cx);
}

/// Nothing of Windows between the glass and the picture of the window.
fn show_glass(look: Option<&Look>, wash: f32, window: &AnyWindowHandle, cx: &mut AsyncApp) {
    paint(look, None, Some(wash), window, cx);
}

/// `wash`: the picture of the window is clear, but for so much of the colour of a bar.
fn paint(
    look: Option<&Look>,
    backdrop: Option<Backdrop>,
    wash: Option<f32>,
    window: &AnyWindowHandle,
    cx: &mut AsyncApp,
) {
    let hwnd = window.update(cx, |_, window, _| {
        // For GPUI it only means a clear picture. The call below says which material.
        window.set_background_appearance(if wash.is_some() {
            WindowBackgroundAppearance::MicaBackdrop
        } else {
            WindowBackgroundAppearance::Opaque
        });
        win::window::hwnd(window)
    });
    let Ok(hwnd) = hwnd else { return };
    win::window::set_backdrop(hwnd, backdrop);
    theme::follow(look, wash);
    _ = window.update(cx, |_, window, cx| {
        start_widgets(cx);
        window.refresh();
    });
}

/// The fields of GPUI Component have the colours around them.
pub fn start_widgets(cx: &mut App) {
    use component::{Theme, ThemeMode};
    let mode = if theme::is_dark() {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    Theme::change(mode, None, cx);
    let theme = Theme::global_mut(cx);
    theme.font_family = fonts::text().into();
    // Its root view paints this one over the material, and not the colour of the same name.
    theme.tokens.background = transparent_black().into();
}
