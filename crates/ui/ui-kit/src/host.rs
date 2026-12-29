//! What the program looks like when it does not have its own colours: another theme, or the one of rustyfiles with its font,
//! the size of its texts and the material of its windows. `app` chooses it, `theme` and `fonts` give it to the views.

use std::sync::{
    Mutex, PoisonError,
    atomic::{AtomicU32, Ordering::Relaxed},
};

use gpui_kit::*;
use win::window::Backdrop;

use crate::{fonts, theme};

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub is_dark: bool,
    /// Ours when empty.
    pub font: String,
    pub text_percent: u32,
    /// `None`: a solid window.
    pub material: Option<Backdrop>,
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
    theme::follow(look, false);
}

/// Gives the window the title bar and the material of the look. Not while GPUI updates: Windows calls it back.
pub fn dress(look: Option<&Look>, window: &AnyWindowHandle, cx: &mut AsyncApp) {
    let is_dark = look.is_none_or(|look| look.is_dark);
    let material = look.and_then(|look| look.material);
    let Ok(hwnd) = window.update(cx, |_, window, _| win::window::hwnd(window)) else {
        return;
    };
    let has_material = win::window::set_backdrop(hwnd, material) && material.is_some();
    win::window::set_dark_title(hwnd, is_dark);
    _ = window.update(cx, |_, window, _| {
        // For GPUI it only means a clear picture. The call below says which material.
        window.set_background_appearance(if has_material {
            WindowBackgroundAppearance::MicaBackdrop
        } else {
            WindowBackgroundAppearance::Opaque
        });
    });
    win::window::set_backdrop(hwnd, material.filter(|_| has_material));
    theme::follow(look, has_material);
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
    // Its root view would paint this over the material.
    theme.background = transparent_black();
}
